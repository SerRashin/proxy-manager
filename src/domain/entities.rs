use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "proxy_kind")]
#[serde(rename_all = "lowercase")]
pub enum ProxyKind {
    #[serde(alias="http")] Http,
    #[serde(alias="https")] Https,
    #[serde(alias="socks5")] Socks5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proxy {
    pub id: Uuid,
    pub host: String,
    pub port: i32,
    pub login: Option<String>,
    pub pass: Option<String>,
    pub kind: ProxyKind,
    pub country: Option<String>,
    pub provider: Option<String>,
    pub max_concurrency: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub last_health_check: Option<DateTime<Utc>>,
    pub last_health_ok: Option<DateTime<Utc>>,
    pub health_fail_streak: i32,
}

impl Proxy {
    pub fn as_url(&self) -> String {
        let scheme = match self.kind {
            ProxyKind::Http => "http",
            ProxyKind::Https => "https",
            ProxyKind::Socks5 => "socks5",
        };
        match (&self.login, &self.pass) {
            (Some(u), Some(p)) if !u.is_empty() => format!("{scheme}://{u}:{p}@{}:{}", self.host, self.port),
            (Some(u), None) if !u.is_empty() => format!("{scheme}://{u}@{}:{}", self.host, self.port),
            _ => format!("{scheme}://{}:{}", self.host, self.port),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lease {
    pub id: Uuid,
    pub proxy_id: Uuid,
    pub key: String,
    pub issued_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub last_heartbeat: Option<DateTime<Utc>>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaseWithProxy {
    pub lease: Lease,
    pub proxy: Proxy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyKeyStats {
    pub proxy_id: Uuid,
    pub key: String,
    pub score: f64,
    pub success_count: i64,
    pub fail_count: i64,
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_fail_at: Option<DateTime<Utc>>,
    pub cool_down_until: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}
