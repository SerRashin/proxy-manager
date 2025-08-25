use super::entities::{Lease, LeaseWithProxy, Proxy, ProxyKind};
use super::traits::{FeedbackRepository, LeaseRepository, ProxyRepository};
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone)]
pub struct ProxyService<R: ProxyRepository, L: LeaseRepository, F: FeedbackRepository> {
    repo: Arc<R>,
    leases: Arc<L>,
    feedback: Arc<F>,
}

impl<R, L, F> ProxyService<R, L, F>
where
    R: ProxyRepository + 'static,
    L: LeaseRepository + 'static,
    F: FeedbackRepository + 'static,
{
    pub fn new(repo: R, leases: L, feedback: F) -> Self {
        Self { repo: Arc::new(repo), leases: Arc::new(leases), feedback: Arc::new(feedback) }
    }

    pub async fn add_proxies(&self, proxies: Vec<crate::domain::traits::NewProxy>) -> Result<Vec<Proxy>> {
        self.repo.add_bulk(proxies).await
    }

    pub async fn list_proxies(&self, filter: crate::domain::traits::ProxyFilter) -> Result<Vec<Proxy>> {
        self.repo.list(filter).await
    }

    pub async fn issue_best_for_key(&self, key: &str, kind: Option<ProxyKind>, ttl: Duration) -> Result<LeaseWithProxy> {
        let proxy = self.repo.pick_for_key(key, kind).await?.ok_or_else(|| anyhow::anyhow!("no proxy available"))?;
        let lease = self.leases.create(proxy.id, key, ttl).await?;
        Ok(lease)
    }

    pub async fn heartbeat(&self, lease_id: Uuid) -> Result<Lease> {
        self.leases.heartbeat(lease_id).await
    }

    pub async fn release(&self, lease_id: Uuid) -> Result<()> {
        self.leases.release(lease_id).await
    }

    pub async fn feedback_ok(&self, lease_id: Uuid) -> Result<()> {
        self.feedback.feedback_lease(lease_id, crate::domain::traits::FeedbackStatus::Ok, None).await
    }
    pub async fn feedback_fail(&self, lease_id: Uuid, cooldown_seconds: Option<i64>) -> Result<()> {
        self.feedback.feedback_lease(lease_id, crate::domain::traits::FeedbackStatus::Fail, cooldown_seconds).await
    }
}
