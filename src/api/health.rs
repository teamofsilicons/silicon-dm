//! What a platform asks a running process (the API, or a worker that listens): does it run, and
//! can it work.

use axum::{
    Json, Router,
    body::Body,
    extract::{MatchedPath, State},
    http::{HeaderValue, Request, StatusCode, Version, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    process::Command,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

use crate::application::state::AppState;

/// The health routes alone.
pub(crate) fn build_health_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(metrics))
        .route("/healthz", get(running))
        .route("/readyz", get(can_work))
        .layer(axum::middleware::from_fn(count_requests))
        .layer(from_fn_with_state(state.clone(), leave_connections))
        .with_state(state)
}

static STARTED: OnceLock<Instant> = OnceLock::new();
static REQUESTS_TOTAL: AtomicU64 = AtomicU64::new(0);
static REQUESTS_BY_ENDPOINT: OnceLock<Mutex<BTreeMap<String, u64>>> = OnceLock::new();

/// Counts API requests without counting `/health` itself.
pub(crate) async fn count_requests(
    request: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    STARTED.get_or_init(Instant::now);
    let endpoint = request
        .extensions()
        .get::<MatchedPath>()
        .map(|matched| matched.as_str().to_owned())
        .unwrap_or_else(|| "<unmatched>".to_owned());
    if !matches!(endpoint.as_str(), "/health" | "/healthz" | "/readyz") {
        REQUESTS_TOTAL.fetch_add(1, Ordering::Relaxed);
        let mut by_endpoint = REQUESTS_BY_ENDPOINT
            .get_or_init(|| Mutex::new(BTreeMap::new()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *by_endpoint.entry(endpoint).or_default() += 1;
    }
    next.run(request).await
}

async fn metrics() -> impl IntoResponse {
    Json(snapshot())
}

fn snapshot() -> serde_json::Value {
    let by_endpoint = REQUESTS_BY_ENDPOINT
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .map(|values| values.clone())
        .unwrap_or_default();
    let (memory_used, memory_total) = memory();
    let (storage_used, storage_total) = storage();
    json!({
        "status": "ok",
        "service": "silicon-dm",
        "uptime_seconds": STARTED.get_or_init(Instant::now).elapsed().as_secs(),
        "memory": { "used_bytes": memory_used, "total_bytes": memory_total },
        "storage": { "used_bytes": storage_used, "total_bytes": storage_total },
        "requests_total": REQUESTS_TOTAL.load(Ordering::Relaxed),
        "requests_by_endpoint": by_endpoint,
        "process": { "pid": std::process::id() },
    })
}

fn memory() -> (Option<u64>, Option<u64>) {
    let used = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("VmRSS:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
                    .map(|kb| kb * 1024)
            })
        });
    let total = fs::read_to_string("/proc/meminfo").ok().and_then(|info| {
        info.lines().find_map(|line| {
            line.strip_prefix("MemTotal:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
                .map(|kb| kb * 1024)
        })
    });
    (used, total)
}

fn storage() -> (Option<u64>, Option<u64>) {
    let Ok(output) = Command::new("df").args(["-kP", "/"]).output() else {
        return (None, None);
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(line) = stdout.lines().nth(1) else {
        return (None, None);
    };
    let mut fields = line.split_whitespace();
    let total = fields
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
        .map(|kb| kb * 1024);
    let used = fields
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|kb| kb * 1024);
    (used, total)
}

/// `GET /healthz`: the process runs. It asks nobody else.
async fn running() -> impl IntoResponse {
    answer(StatusCode::OK, "running")
}

#[cfg(test)]
mod tests {
    use super::snapshot;

    #[test]
    fn health_snapshot_has_stable_fields() {
        let value = snapshot();
        for key in [
            "status",
            "service",
            "uptime_seconds",
            "memory",
            "storage",
            "requests_total",
            "requests_by_endpoint",
            "process",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
    }
}

/// `GET /readyz`: this process takes requests and its database answers. A slow neighbour, such
/// as Silicon Accounts, does not count: every copy would stop at once with it.
async fn can_work(State(state): State<AppState>) -> impl IntoResponse {
    if state.lifecycle.stopping.is_cancelled() {
        answer(StatusCode::SERVICE_UNAVAILABLE, "stopping")
    } else if state.store.answers().await {
        answer(StatusCode::OK, "ready")
    } else {
        tracing::warn!("PostgreSQL does not answer: this copy is not ready");
        answer(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
    }
}

fn answer(status: StatusCode, word: &'static str) -> impl IntoResponse {
    (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "status": word })),
    )
}

/// While a process stops, every answer asks the client to open its next connection anew, where
/// a load balancer sends it to a copy that stays.
pub(super) async fn leave_connections(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let one_at_a_time = request.version() <= Version::HTTP_11;
    let mut response = next.run(request).await;
    if one_at_a_time && state.lifecycle.stopping.is_cancelled() {
        response
            .headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    response
}
