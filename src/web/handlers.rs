use axum::{extract::{Path, State, Query}, response::IntoResponse, Json};
use serde::Deserialize;
use uuid::Uuid;
use std::time::Duration;

use crate::web::dto::*;
use crate::domain::traits::{NewProxy, ProxyFilter, FeedbackStatus};
use crate::domain::entities::ProxyKind;
use crate::AppState;

#[derive(Deserialize)]
pub struct ListQuery {
    active: Option<bool>,
    kind: Option<ProxyKind>,
    provider: Option<String>,
}

pub async fn health() -> &'static str { "ok" }

pub async fn add_proxies(State(state): State<AppState>, Json(req): Json<AddProxiesRequest>) -> impl IntoResponse {
    let items = req.proxies.into_iter().map(|p| NewProxy {
        host: p.host,
        port: p.port,
        login: p.login,
        pass: p.pass,
        kind: p.kind,
        country: p.country,
        provider: p.provider,
        max_concurrency: p.max_concurrency.unwrap_or(1),
    }).collect::<Vec<_>>();

    match state.svc.add_proxies(items).await {
        Ok(proxies) => {
            let out: Vec<ProxyOutput> = proxies.into_iter().map(ProxyOutput::from).collect();
            Json(out).into_response()
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_proxies(State(state): State<AppState>, Query(q): Query<ListQuery>) -> impl IntoResponse {
    let filter = ProxyFilter { active: q.active, kind: q.kind, provider: q.provider };
    match state.svc.list_proxies(filter).await {
        Ok(proxies) => {
            let out: Vec<ProxyOutput> = proxies.into_iter().map(ProxyOutput::from).collect();
            Json(out).into_response()
        }
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn lease(State(state): State<AppState>, Json(req): Json<LeaseRequest>) -> impl IntoResponse {
    let ttl = Duration::from_secs(req.ttl_seconds.unwrap_or(120).max(10) as u64);
    match state.svc.issue_best_for_key(&req.key, req.kind, ttl).await {
        Ok(lease) => {
            let resp = LeaseResponse {
                lease_id: lease.lease.id,
                proxy: crate::web::dto::ProxyOutput::from(lease.proxy),
                expires_at: lease.lease.expires_at,
            };
            Json(resp).into_response()
        }
        Err(e) => (axum::http::StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn heartbeat(State(state): State<AppState>, Path(lease_id): Path<Uuid>) -> impl IntoResponse {
    match state.svc.heartbeat(lease_id).await {
        Ok(_l) => Json(SimpleOk { ok: true }).into_response(),
        Err(e) => (axum::http::StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn release(State(state): State<AppState>, Path(lease_id): Path<Uuid>) -> impl IntoResponse {
    match state.svc.release(lease_id).await {
        Ok(_) => Json(SimpleOk { ok: true }).into_response(),
        Err(e) => (axum::http::StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn feedback(State(state): State<AppState>, Path(lease_id): Path<Uuid>, Json(req): Json<FeedbackRequest>) -> impl IntoResponse {
    let st = req.status.to_ascii_lowercase();
    let res = match st.as_str() {
        "ok" => state.svc.feedback_ok(lease_id).await,
        "fail" => state.svc.feedback_fail(lease_id, req.cooldown_seconds).await,
        _ => Err(anyhow::anyhow!("unknown status")),
    };
    match res {
        Ok(_) => Json(SimpleOk { ok: true }).into_response(),
        Err(e) => (axum::http::StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}
