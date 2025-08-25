use std::{sync::Arc, time::Duration};
use anyhow::Result;
use sqlx::{PgPool, Row, postgres::PgQueryResult};
use uuid::Uuid;
use chrono::{Utc, Duration as ChronoDuration};

use crate::domain::entities::{Proxy, ProxyKind, Lease, LeaseWithProxy};
use crate::domain::traits::{ProxyRepository, LeaseRepository, NewProxy, ProxyFilter, FeedbackRepository, FeedbackStatus};
use crate::domain::scoring::apply_feedback;

#[derive(Clone)]
pub struct Pg {
    pub pool: PgPool,
}
impl Pg {
    pub async fn connect(url: &str) -> Result<Self> {
        let pool = PgPool::connect(url).await?;
        // run migrations
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }
}

#[derive(Clone)]
pub struct PgProxyRepo { pool: PgPool }
#[derive(Clone)]
pub struct PgLeaseRepo { pool: PgPool }
#[derive(Clone)]
pub struct PgFeedbackRepo { pool: PgPool }

impl Pg {
    pub fn proxy_repo(&self) -> PgProxyRepo { PgProxyRepo { pool: self.pool.clone() } }
    pub fn lease_repo(&self) -> PgLeaseRepo { PgLeaseRepo { pool: self.pool.clone() } }
    pub fn feedback_repo(&self) -> PgFeedbackRepo { PgFeedbackRepo { pool: self.pool.clone() } }
}

#[async_trait::async_trait]
impl ProxyRepository for PgProxyRepo {
    async fn add_bulk(&self, proxies: Vec<NewProxy>) -> Result<Vec<Proxy>> {
        let mut tx = self.pool.begin().await?;
        let mut out = Vec::with_capacity(proxies.len());
        for p in proxies {
            let id = Uuid::new_v4();
            sqlx::query!(
                r#"INSERT INTO proxies (id, host, port, login, pass, kind, country, provider, max_concurrency, is_active)
                   VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, TRUE)"#,
                id, p.host, p.port, p.login, p.pass, p.kind as ProxyKind, p.country, p.provider, p.max_concurrency
            ).execute(&mut *tx).await?;
            let rec = sqlx::query_as!(
                Proxy,
                r#"SELECT id, host, port, login, pass, kind as "kind: _", country, provider, max_concurrency, is_active, created_at, last_health_check, last_health_ok, health_fail_streak
                   FROM proxies WHERE id = $1"#,
                id
            ).fetch_one(&mut *tx).await?;
            out.push(rec);
        }
        tx.commit().await?;
        Ok(out)
    }

    async fn list(&self, filter: ProxyFilter) -> Result<Vec<Proxy>> {
        let mut q = String::from("SELECT id, host, port, login, pass, kind as \"kind: _\", country, provider, max_concurrency, is_active, created_at, last_health_check, last_health_ok, health_fail_streak FROM proxies WHERE 1=1");
        if let Some(active) = filter.active {
            q.push_str(if active { " AND is_active = TRUE" } else { " AND is_active = FALSE" });
        }
        if filter.kind.is_some() {
            q.push_str(" AND kind = $XK");
        }
        if filter.provider.is_some() {
            q.push_str(" AND provider = $XP");
        }
        // Build dynamically:
        let mut idx = 1;
        let mut args = sqlx::postgres::PgArguments::default();
        let mut text = String::from("SELECT id, host, port, login, pass, kind as \"kind: _\", country, provider, max_concurrency, is_active, created_at, last_health_check, last_health_ok, health_fail_streak FROM proxies WHERE 1=1");
        if let Some(active) = filter.active {
            let _ = active; // already inlined
        }
        if let Some(kind) = filter.kind {
            idx += 1;
            text.push_str(&format!(" AND kind = ${}", idx));
            args.add(kind);
        }
        if let Some(provider) = filter.provider {
            idx += 1;
            text.push_str(&format!(" AND provider = ${}", idx));
            args.add(provider);
        }
        text.push_str(" ORDER BY created_at DESC LIMIT 1000");

        let rows = sqlx::query_as_with::<_, Proxy, _>(&text, args).fetch_all(&self.pool).await?;
        Ok(rows)
    }

    async fn set_active(&self, id: Uuid, active: bool) -> Result<()> {
        sqlx::query!("UPDATE proxies SET is_active = $2 WHERE id = $1", id, active).execute(&self.pool).await?;
        Ok(())
    }

    async fn pick_for_key(&self, key: &str, kind: Option<ProxyKind>) -> Result<Option<Proxy>> {
        // Choose best candidate with concurrency and cooldown checks
        // NOTE: For simplicity we compute effective order in SQL with available data.
        let mut tx = self.pool.begin().await?;
        let now = Utc::now();

        let row = if let Some(kind) = kind {
            sqlx::query_as!(
                Proxy,
                r#"
                WITH candidates AS (
                  SELECT p.id, p.host, p.port, p.login, p.pass, p.kind as "kind: _", p.country, p.provider, p.max_concurrency, p.is_active, p.created_at,
                         p.last_health_check, p.last_health_ok, p.health_fail_streak,
                         COALESCE(pks.score, 0) as score,
                         COALESCE((SELECT COUNT(*) FROM leases l WHERE l.proxy_id = p.id AND l.state='active' AND l.expires_at > NOW()), 0) as cur_conc,
                         pks.last_used_at, pks.cool_down_until
                  FROM proxies p
                  LEFT JOIN proxy_key_stats pks ON pks.proxy_id = p.id AND pks.key = $1
                  WHERE p.is_active = TRUE AND p.kind = $2
                    AND (pks.cool_down_until IS NULL OR pks.cool_down_until <= NOW())
                )
                SELECT id, host, port, login, pass, "kind: _", country, provider, max_concurrency, is_active, created_at, last_health_check, last_health_ok, health_fail_streak
                FROM candidates
                WHERE cur_conc < max_concurrency
                ORDER BY (score - 2.0 * (cur_conc::float / GREATEST(max_concurrency,1))) DESC, last_used_at NULLS FIRST
                LIMIT 1
                "#,
                key, kind as ProxyKind
            ).fetch_optional(&mut *tx).await?
        } else {
            sqlx::query_as!(
                Proxy,
                r#"
                WITH candidates AS (
                  SELECT p.id, p.host, p.port, p.login, p.pass, p.kind as "kind: _", p.country, p.provider, p.max_concurrency, p.is_active, p.created_at,
                         p.last_health_check, p.last_health_ok, p.health_fail_streak,
                         COALESCE(pks.score, 0) as score,
                         COALESCE((SELECT COUNT(*) FROM leases l WHERE l.proxy_id = p.id AND l.state='active' AND l.expires_at > NOW()), 0) as cur_conc,
                         pks.last_used_at, pks.cool_down_until
                  FROM proxies p
                  LEFT JOIN proxy_key_stats pks ON pks.proxy_id = p.id AND pks.key = $1
                  WHERE p.is_active = TRUE
                    AND (pks.cool_down_until IS NULL OR pks.cool_down_until <= NOW())
                )
                SELECT id, host, port, login, pass, "kind: _", country, provider, max_concurrency, is_active, created_at, last_health_check, last_health_ok, health_fail_streak
                FROM candidates
                WHERE cur_conc < max_concurrency
                ORDER BY (score - 2.0 * (cur_conc::float / GREATEST(max_concurrency,1))) DESC, last_used_at NULLS FIRST
                LIMIT 1
                "#,
                key
            ).fetch_optional(&mut *tx).await?
        };

        tx.commit().await?;
        Ok(row)
    }

    async fn mark_health_ok(&self, id: Uuid) -> Result<()> {
        sqlx::query!(
            r#"UPDATE proxies SET last_health_check = NOW(), last_health_ok = NOW(), health_fail_streak = 0, is_active = TRUE WHERE id = $1"#,
            id
        ).execute(&self.pool).await?;
        Ok(())
    }

    async fn mark_health_fail(&self, id: Uuid, fail_threshold: i32) -> Result<()> {
        sqlx::query!(
            r#"UPDATE proxies SET last_health_check = NOW(), health_fail_streak = health_fail_streak + 1,
               is_active = CASE WHEN health_fail_streak + 1 >= $2 THEN FALSE ELSE is_active END
               WHERE id = $1"#,
            id, fail_threshold
        ).execute(&self.pool).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl LeaseRepository for PgLeaseRepo {
    async fn create(&self, proxy_id: Uuid, key: &str, ttl: Duration) -> Result<LeaseWithProxy> {
        let mut tx = self.pool.begin().await?;
        let id = Uuid::new_v4();
        let expires_at = Utc::now() + ChronoDuration::from_std(ttl).unwrap();
        sqlx::query!(
            r#"INSERT INTO leases (id, proxy_id, key, expires_at, state) VALUES ($1,$2,$3,$4,'active')"#,
            id, proxy_id, key, expires_at
        ).execute(&mut *tx).await?;

        // upsert stats row & set last_used_at
        sqlx::query!(
            r#"
            INSERT INTO proxy_key_stats (proxy_id, key, last_used_at)
            VALUES ($1,$2, NOW())
            ON CONFLICT (proxy_id, key) DO UPDATE SET last_used_at = NOW()
            "#,
            proxy_id, key
        ).execute(&mut *tx).await?;

        // load joined lease+proxy
        let rec = sqlx::query!(
            r#"
            SELECT l.id as lease_id, l.proxy_id, l.key, l.issued_at, l.expires_at, l.last_heartbeat, l.state,
                   p.id as p_id, p.host, p.port, p.login, p.pass, p.kind as "p_kind: _",
                   p.country, p.provider, p.max_concurrency, p.is_active, p.created_at,
                   p.last_health_check, p.last_health_ok, p.health_fail_streak
            FROM leases l
            JOIN proxies p ON p.id = l.proxy_id
            WHERE l.id = $1
            "#,
            id
        ).fetch_one(&mut *tx).await?;

        tx.commit().await?;

        let lease = Lease { id: rec.lease_id, proxy_id: rec.proxy_id, key: rec.key, issued_at: rec.issued_at, expires_at: rec.expires_at, last_heartbeat: rec.last_heartbeat, state: rec.state };
        let proxy = Proxy {
            id: rec.p_id, host: rec.host, port: rec.port, login: rec.login, pass: rec.pass, kind: rec.p_kind,
            country: rec.country, provider: rec.provider, max_concurrency: rec.max_concurrency,
            is_active: rec.is_active, created_at: rec.created_at,
            last_health_check: rec.last_health_check, last_health_ok: rec.last_health_ok, health_fail_streak: rec.health_fail_streak
        };
        Ok(LeaseWithProxy { lease, proxy })
    }

    async fn heartbeat(&self, lease_id: Uuid) -> Result<Lease> {
        // Extend lease by 60s
        let rec = sqlx::query!(
            r#"UPDATE leases SET last_heartbeat = NOW(), expires_at = GREATEST(expires_at, NOW()) + INTERVAL '60 seconds' WHERE id = $1 RETURNING id, proxy_id, key, issued_at, expires_at, last_heartbeat, state"#,
            lease_id
        ).fetch_optional(&self.pool).await?;
        match rec {
            Some(r) => Ok(Lease { id: r.id, proxy_id: r.proxy_id, key: r.key, issued_at: r.issued_at, expires_at: r.expires_at, last_heartbeat: r.last_heartbeat, state: r.state }),
            None => anyhow::bail!("lease not found")
        }
    }

    async fn release(&self, lease_id: Uuid) -> Result<()> {
        sqlx::query!(r#"UPDATE leases SET state='released' WHERE id = $1"#, lease_id).execute(&self.pool).await?;
        Ok(())
    }

    async fn get_by_id(&self, lease_id: Uuid) -> Result<Option<LeaseWithProxy>> {
        if let Some(rec) = sqlx::query!(
            r#"
            SELECT l.id as lease_id, l.proxy_id, l.key, l.issued_at, l.expires_at, l.last_heartbeat, l.state,
                   p.id as p_id, p.host, p.port, p.login, p.pass, p.kind as "p_kind: _",
                   p.country, p.provider, p.max_concurrency, p.is_active, p.created_at,
                   p.last_health_check, p.last_health_ok, p.health_fail_streak
            FROM leases l
            JOIN proxies p ON p.id = l.proxy_id
            WHERE l.id = $1
            "#, lease_id
        ).fetch_optional(&self.pool).await? {
            let lease = Lease { id: rec.lease_id, proxy_id: rec.proxy_id, key: rec.key, issued_at: rec.issued_at, expires_at: rec.expires_at, last_heartbeat: rec.last_heartbeat, state: rec.state };
            let proxy = Proxy {
                id: rec.p_id, host: rec.host, port: rec.port, login: rec.login, pass: rec.pass, kind: rec.p_kind,
                country: rec.country, provider: rec.provider, max_concurrency: rec.max_concurrency,
                is_active: rec.is_active, created_at: rec.created_at,
                last_health_check: rec.last_health_check, last_health_ok: rec.last_health_ok, health_fail_streak: rec.health_fail_streak
            };
            Ok(Some(LeaseWithProxy { lease, proxy }))
        } else {
            Ok(None)
        }
    }
}

#[async_trait::async_trait]
impl FeedbackRepository for PgFeedbackRepo {
    async fn feedback_lease(&self, lease_id: Uuid, status: FeedbackStatus, cooldown_seconds: Option<i64>) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let rec = sqlx::query!(r#"SELECT proxy_id, key FROM leases WHERE id = $1"#, lease_id).fetch_optional(&mut *tx).await?;
        let (proxy_id, key) = match rec { Some(r) => (r.proxy_id, r.key), None => anyhow::bail!("lease not found") };

        // read current stat
        let stat = sqlx::query!(r#"SELECT score, last_success_at, last_fail_at FROM proxy_key_stats WHERE proxy_id=$1 AND key=$2"#, proxy_id, key)
            .fetch_optional(&mut *tx).await?;

        let now = Utc::now();
        let (old_score, last_event_at) = match stat {
            Some(s) => (s.score, s.last_success_at.or(s.last_fail_at)),
            None => (0.0, None),
        };
        let ok = matches!(status, FeedbackStatus::Ok);
        let new_score = apply_feedback(old_score, ok, last_event_at, now);

        if ok {
            sqlx::query!(
                r#"
                INSERT INTO proxy_key_stats (proxy_id, key, score, success_count, last_success_at)
                VALUES ($1,$2,$3,1,NOW())
                ON CONFLICT (proxy_id, key) DO UPDATE SET
                   score = $3,
                   success_count = proxy_key_stats.success_count + 1,
                   last_success_at = NOW()
                "#, proxy_id, key, new_score
            ).execute(&mut *tx).await?;
        } else {
            let cooldown = cooldown_seconds.unwrap_or(300);
            sqlx::query!(
                r#"
                INSERT INTO proxy_key_stats (proxy_id, key, score, fail_count, last_fail_at, cool_down_until)
                VALUES ($1,$2,$3,1,NOW(), NOW() + make_interval(secs => $4))
                ON CONFLICT (proxy_id, key) DO UPDATE SET
                   score = $3,
                   fail_count = proxy_key_stats.fail_count + 1,
                   last_fail_at = NOW(),
                   cool_down_until = NOW() + make_interval(secs => $4)
                "#, proxy_id, key, new_score, cooldown
            ).execute(&mut *tx).await?;
        }

        sqlx::query!(r#"INSERT INTO events (proxy_id, key, lease_id, kind, meta) VALUES ($1,$2,$3,$4,$5)"#,
            proxy_id, key, lease_id, if ok {"feedback_ok"} else {"feedback_fail"}, serde_json::json!({})
        ).execute(&mut *tx).await?;

        tx.commit().await?;
        Ok(())
    }
}
