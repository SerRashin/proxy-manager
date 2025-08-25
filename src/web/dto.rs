use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use crate::domain::entities::{ProxyKind, Proxy};

#[derive(Debug, Deserialize)]
pub struct AddProxiesRequest {
    pub proxies: Vec<ProxyInput>,
}

#[derive(Debug, Deserialize)]
pub struct ProxyInput {
    pub host: String,
    pub port: i32,
    pub login: Option<String>,
    pub pass: Option<String>,
    pub kind: ProxyKind,
    pub country: Option<String>,
    pub provider: Option<String>,
    pub max_concurrency: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct ProxyOutput {
    pub id: Uuid,
    pub host: String,
    pub port: i32,
    pub kind: ProxyKind,
    pub url: String,
    pub country: Option<String>,
    pub provider: Option<String>,
    pub max_concurrency: i32,
    pub is_active: bool,
}

impl From<Proxy> for ProxyOutput {
    fn from(p: Proxy) -> Self {
        Self {
            id: p.id,
            host: p.host,
            port: p.port,
            kind: p.kind,
            url: p.as_url(),
            country: p.country,
            provider: p.provider,
            max_concurrency: p.max_concurrency,
            is_active: p.is_active,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct LeaseRequest {
    pub key: String,
    pub ttl_seconds: Option<i64>,
    pub kind: Option<ProxyKind>, // None => любой
}

#[derive(Debug, Serialize)]
pub struct LeaseResponse {
    pub lease_id: Uuid,
    pub proxy: ProxyOutput,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct FeedbackRequest {
    pub status: String, // "ok" | "fail"
    pub cooldown_seconds: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SimpleOk { pub ok: bool }
