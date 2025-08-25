use axum::{Router, routing::{get, post}};
use axum::extract::State;
use tracing_subscriber::EnvFilter;
use std::net::SocketAddr;
use tokio::time::{sleep, Duration};
use std::sync::Arc;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

mod config;
mod web;
mod domain;
mod infra;

use config::Config;
use infra::pg_repo::Pg;
use domain::services::ProxyService;
use domain::traits::{ProxyRepository, LeaseRepository, FeedbackRepository};

#[derive(Clone)]
pub struct AppState {
    pub svc: Arc<ProxyService<infra::pg_repo::PgProxyRepo, infra::pg_repo::PgLeaseRepo, infra::pg_repo::PgFeedbackRepo>>,
    pub cfg: Config,
    pub db: Pg,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("sqlx=warn".parse().unwrap()))
        .init();

    let cfg = Config::from_env();
    let db = Pg::connect(&cfg.database_url).await?;

    let svc = ProxyService::new(db.proxy_repo(), db.lease_repo(), db.feedback_repo());
    let state = AppState { svc: Arc::new(svc), cfg: cfg.clone(), db: db.clone() };

    // spawn healthcheck worker
    spawn_health_worker(state.clone());

    let app = Router::new()
        .route("/healthz", get(web::handlers::health))
        .route("/api/proxies", post(web::handlers::add_proxies).get(web::handlers::list_proxies))
        .route("/api/leases", post(web::handlers::lease))
        .route("/api/leases/:id/heartbeat", post(web::handlers::heartbeat))
        .route("/api/leases/:id/release", post(web::handlers::release))
        .route("/api/leases/:id/feedback", post(web::handlers::feedback))
        .with_state(state);

    let addr: SocketAddr = cfg.api_bind.parse().unwrap();
    tracing::info!("listening on {}", addr);
    axum::serve(tokio::net::TcpListener::bind(addr).await?, app).await?;
    Ok(())
}

fn spawn_health_worker(state: AppState) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(state.cfg.healthcheck_interval_secs);
        let timeout = Duration::from_secs(state.cfg.healthcheck_timeout_secs);
        let batch = state.cfg.healthcheck_batch;
        let threshold = state.cfg.healthcheck_fail_threshold;
        let semaphore = Arc::new(Semaphore::new(32)); // parallel checks

        loop {
            // pick a batch of proxies to check: oldest last_health_check first
            let rows = sqlx::query!(
                r#"
                SELECT id, host, port FROM proxies
                WHERE is_active = TRUE OR health_fail_streak > 0
                ORDER BY last_health_check NULLS FIRST, created_at ASC
                LIMIT $1
                "#, batch
            ).fetch_all(&state.db.pool).await.unwrap_or_default();

            let mut handles = vec![];
            for r in rows {
                let permit = semaphore.clone().acquire_owned().await.unwrap();
                let db = state.db.clone();
                let host = r.host.clone();
                let port = r.port;
                let id = r.id;

                let timeout = timeout;
                let th = threshold;
                let h = tokio::spawn(async move {
                    let addr = format!("{}:{}", host, port);
                    let res = tokio::time::timeout(timeout, TcpStream::connect(&addr)).await;
                    drop(permit);
                    match res {
                        Ok(Ok(_stream)) => {
                            let _ = db.proxy_repo().mark_health_ok(id).await;
                        }
                        _ => {
                            let _ = db.proxy_repo().mark_health_fail(id, th).await;
                        }
                    }
                });
                handles.push(h);
            }
            for h in handles { let _ = h.await; }
            sleep(interval).await;
        }
    });
}
