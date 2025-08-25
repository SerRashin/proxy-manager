use super::entities::{Lease, LeaseWithProxy, Proxy, ProxyKind};
use anyhow::Result;
use async_trait::async_trait;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct ProxyFilter {
    pub active: Option<bool>,
    pub kind: Option<ProxyKind>,
    pub provider: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewProxy {
    pub host: String,
    pub port: i32,
    pub login: Option<String>,
    pub pass: Option<String>,
    pub kind: ProxyKind,
    pub country: Option<String>,
    pub provider: Option<String>,
    pub max_concurrency: i32,
}

#[async_trait]
pub trait ProxyRepository: Send + Sync {
    async fn add_bulk(&self, proxies: Vec<NewProxy>) -> Result<Vec<Proxy>>;
    async fn list(&self, filter: ProxyFilter) -> Result<Vec<Proxy>>;
    async fn set_active(&self, id: Uuid, active: bool) -> Result<()>;
    async fn pick_for_key(&self, key: &str, kind: Option<ProxyKind>) -> Result<Option<Proxy>>;
    async fn mark_health_ok(&self, id: Uuid) -> Result<()>;
    async fn mark_health_fail(&self, id: Uuid, fail_threshold: i32) -> Result<()>;
}

#[async_trait]
pub trait LeaseRepository: Send + Sync {
    async fn create(&self, proxy_id: Uuid, key: &str, ttl: Duration) -> Result<LeaseWithProxy>;
    async fn heartbeat(&self, lease_id: Uuid) -> Result<Lease>;
    async fn release(&self, lease_id: Uuid) -> Result<()>;
    async fn get_by_id(&self, lease_id: Uuid) -> Result<Option<LeaseWithProxy>>;
}

#[derive(Debug, Clone, Copy)]
pub enum FeedbackStatus { Ok, Fail }

#[async_trait]
pub trait FeedbackRepository: Send + Sync {
    async fn feedback_lease(&self, lease_id: Uuid, status: FeedbackStatus, cooldown_seconds: Option<i64>) -> Result<()>;
}
