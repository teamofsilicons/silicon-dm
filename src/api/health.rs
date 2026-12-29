//! What a platform asks a running process (the API, or a worker that listens): does it run, and
//! can it work.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, Request, StatusCode, Version, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;

use crate::application::state::AppState;

/// The health routes alone.
pub(crate) fn build_health_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(running))
        .route("/healthz", get(running))
        .route("/readyz", get(can_work))
        .layer(from_fn_with_state(state.clone(), leave_connections))
        .with_state(state)
}

/// `GET /healthz`: the process runs. It asks nobody else.
async fn running() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-store")], "ok")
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
