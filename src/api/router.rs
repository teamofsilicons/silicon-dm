//! Axum router construction.

use std::time::Duration;

use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    http::{HeaderName, HeaderValue, Method, StatusCode, Uri, header},
    response::Response,
    routing::{delete, get, post, put},
};
use tower::ServiceBuilder;
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::{
        CompressionLayer,
        predicate::{NotForContentType, Predicate as _, SizeAbove},
    },
    cors::{AllowCredentials, AllowOrigin},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    sensitive_headers::SetSensitiveRequestHeadersLayer,
    timeout::TimeoutLayer,
    trace::TraceLayer,
};

use super::{extract::BodyLimit, groups, handlers, health, me, receipts, speech, webhook};
use crate::{AppError, application::state::AppState};

/// Margin added to the longest sync wait before the request is cut off.
const SYNC_TIMEOUT_MARGIN: Duration = Duration::from_secs(15);
/// Rendering speech takes 2 to 6 seconds, at most three minutes.
const SPEECH_TIMEOUT: Duration = Duration::from_secs(200);
/// A transcription includes uploading the audio (up to `DM_TRANSCRIBE_MAX_BYTES`).
const TRANSCRIPTION_TIMEOUT: Duration = Duration::from_secs(610);

/// The largest body of a request that carries no message or draft. The largest real ones are a
/// pack of 120 stickers with long links, about 260 KB, and a list of 100 accounts.
const MAX_SMALL_BODY_BYTES: usize = 1024 * 1024;

/// The largest body of a request that carries a message or a draft: a text and a transcript of
/// 100,000 characters each, 100 attachments with every detail and the longest links and names,
/// about 2.5 MB, and room for `metadata`.
const MAX_MESSAGE_BODY_BYTES: usize = 3 * 1024 * 1024;

/// Takes bodies of at most `bytes`, and names that limit to who sends more. The innermost counts.
fn at_most(bytes: usize) -> (DefaultBodyLimit, Extension<BodyLimit>) {
    let limit = BodyLimit {
        bytes,
        of_a_message: false,
    };
    (DefaultBodyLimit::max(bytes), Extension(limit))
}

/// Builds the versioned DM router.
#[allow(
    clippy::too_many_lines,
    reason = "all public routes remain visible together"
)]
fn build_api_router(state: AppState) -> Router {
    let message_bytes = MAX_MESSAGE_BODY_BYTES.min(state.settings.server.max_body_bytes);
    let message = (
        DefaultBodyLimit::max(message_bytes),
        Extension(BodyLimit {
            bytes: message_bytes,
            of_a_message: true,
        }),
    );
    let public_api = Router::new()
        .route("/groups", post(groups::create))
        .route("/groups/{group_id}", get(groups::get).patch(groups::update))
        .route(
            "/groups/{group_id}/members",
            post(groups::invite).delete(groups::remove),
        )
        .route(
            "/groups/{group_id}/owners",
            post(groups::add_owners).delete(groups::remove_owners),
        )
        .route("/groups/{group_id}/accept", post(groups::accept))
        .route("/groups/{group_id}/decline", post(groups::decline))
        .route("/groups/{group_id}/leave", post(groups::leave))
        .route("/invitations", get(groups::invitations))
        .route("/memberships/check", post(super::memberships::check))
        .route(
            "/chat-invitations",
            get(super::chat_invitations::list).post(super::chat_invitations::create),
        )
        .route(
            "/chat-invitations/{invitation_id}",
            get(super::chat_invitations::get),
        )
        .route(
            "/chat-invitations/{invitation_id}/accept",
            post(super::chat_invitations::accept),
        )
        .route(
            "/chat-invitations/{invitation_id}/decline",
            post(super::chat_invitations::decline),
        )
        .route(
            "/allow-list",
            get(me::allow_list).post(me::allow).delete(me::disallow),
        )
        .route(
            "/contacts",
            get(super::contacts::list).post(super::contacts::add),
        )
        .route(
            "/contacts/{peer}",
            get(super::contacts::get)
                .put(super::contacts::update)
                .delete(super::contacts::remove),
        )
        .route(
            "/contact-photos",
            post(super::contacts::upload).layer(DefaultBodyLimit::max(
                crate::infrastructure::contacts::PHOTO_LIMIT,
            )),
        )
        .route("/contact-photos/{photo_id}", get(super::contacts::photo))
        .route("/people", get(super::contacts::people))
        .route("/people/lookup", get(super::contacts::lookup))
        .route(
            "/direct-settings",
            get(super::chat_requests::preferences).put(super::chat_requests::configure),
        )
        .route("/chat-requests", get(super::chat_requests::list))
        .route(
            "/chat-requests/{request_id}",
            put(super::chat_requests::answer),
        )
        .route(
            "/interface-guide",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
                    include_str!("../../docs/start/interfaces.md"),
                )
            }),
        )
        .route(
            "/openapi.yaml",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/yaml")],
                    include_str!("../../openapi.yaml"),
                )
            }),
        )
        .route("/me", get(me::me))
        .route("/accounts", get(me::accounts))
        .route("/voices", get(speech::voices))
        .route(
            "/voices/{account}",
            get(speech::voice)
                .put(speech::set_voice)
                .delete(speech::reset_voice),
        )
        .route("/delivery", get(me::delivery_status))
        .route(
            "/messages",
            post(handlers::send_to_recipient).layer(message),
        )
        .route(
            "/reports",
            post(crate::reporting::submit).layer(at_most(64 * 1024)),
        )
        .route("/contracts", get(super::contracts::describe))
        .route(
            "/presence/devices/{device_id}",
            put(super::sync::renew_presence).delete(super::sync::close_presence),
        )
        .route(
            "/conversations",
            get(handlers::list_conversations).post(handlers::create_conversation),
        )
        .route("/search", get(handlers::search_messages))
        .route(
            "/conversations/{conversation_id}",
            get(handlers::get_conversation),
        )
        .route(
            "/conversations/{conversation_id}/receipts",
            post(receipts::record_receipts),
        )
        .route(
            "/conversations/{conversation_id}/presence",
            get(handlers::get_conversation_presence),
        )
        .route(
            "/conversations/{conversation_id}/messages",
            get(handlers::list_messages)
                .post(handlers::send_message)
                .layer(message),
        )
        .route(
            "/conversations/{conversation_id}/media",
            get(handlers::list_media_messages),
        )
        .route(
            "/conversations/{conversation_id}/pinned-messages",
            get(handlers::list_pinned_messages),
        )
        .route(
            "/conversations/{conversation_id}/pin",
            put(handlers::pin_conversation).delete(handlers::unpin_conversation),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}",
            get(handlers::get_message)
                .patch(handlers::edit_message)
                .delete(handlers::delete_message)
                .layer(message),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/receipts",
            post(handlers::record_message_receipt),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/reactions",
            put(super::emoji::react).delete(super::emoji::unreact),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/pin",
            put(handlers::pin_message).delete(handlers::unpin_message),
        )
        .route("/emojis", get(super::emoji::list).post(super::emoji::add))
        .route("/emojis/{name}", delete(super::emoji::remove))
        .route("/stickers", get(super::stickers::installed))
        .route(
            "/stickers/{pack_id}",
            put(super::stickers::install).delete(super::stickers::uninstall),
        )
        .route(
            "/sticker-packs",
            get(super::stickers::store).post(super::stickers::create),
        )
        .route(
            "/sticker-packs/{pack_id}",
            get(super::stickers::get)
                .patch(super::stickers::update)
                .delete(super::stickers::delete),
        )
        .route(
            "/sticker-packs/{pack_id}/stickers",
            post(super::stickers::add_sticker),
        )
        .route(
            "/sticker-packs/{pack_id}/stickers/{sticker_id}",
            delete(super::stickers::remove_sticker),
        )
        .route(
            "/conversations/{conversation_id}/bundles",
            post(handlers::create_message_bundle).layer(message),
        )
        .route(
            "/conversations/{conversation_id}/bundles/{bundle_id}",
            get(handlers::get_message_bundle),
        )
        .route(
            "/conversations/{conversation_id}/draft",
            get(handlers::get_draft)
                .put(handlers::put_draft)
                .delete(handlers::delete_draft)
                .layer(message),
        )
        .route("/presence/{actor_id}", get(handlers::get_presence))
        .route("/gifs/trending", get(handlers::list_trending_gifs))
        .route("/gifs/search", get(handlers::search_gifs))
        .route("/gifs/recent", get(handlers::list_recent_gifs));

    let timed_routes = Router::new()
        .route(
            "/webhook/",
            post(webhook::receive).layer(DefaultBodyLimit::max(1024 * 1024)),
        )
        .route("/live", get(handlers::liveness))
        .route("/ready", get(handlers::readiness))
        .nest("/api/v1", public_api)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            state.settings.server.request_timeout,
        ));
    // Sync may hold a request open up to MAX_WAIT_SECONDS waiting for something new.
    let sync_routes = Router::new()
        .route("/api/v1/sync", get(super::sync::events))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(u64::from(super::sync::MAX_WAIT_SECONDS)) + SYNC_TIMEOUT_MARGIN,
        ));
    // Speech renders through Deepgram (seconds, not milliseconds); transcriptions upload.
    let speech_routes = Router::new()
        .route(
            "/api/v1/conversations/{conversation_id}/messages/{message_id}/speech",
            get(speech::message_speech),
        )
        .route(
            "/api/v1/speech",
            post(speech::render_speech).layer(at_most(64 * 1024)),
        )
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            SPEECH_TIMEOUT,
        ));
    let transcription_routes = Router::new()
        .route("/api/v1/speech/transcriptions", post(speech::transcribe))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            TRANSCRIPTION_TIMEOUT,
        ));
    Router::new()
        .merge(timed_routes)
        .merge(sync_routes)
        .merge(speech_routes)
        .merge(transcription_routes)
        .method_not_allowed_fallback(wrong_method)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::render::responses,
        ))
        .fallback(unknown_route)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            super::contracts::negotiate,
        ))
        .with_state(state)
}

/// A path DM has no route for: name it, and where the routes are listed.
async fn unknown_route(method: Method, uri: Uri) -> AppError {
    let path: String = uri.path().chars().take(200).collect();
    AppError::not_found(format!("DM has no route {method} {path}."))
        .with_hint("Every route is listed in openapi.yaml (dm docs openapi) and docs/reference/api.md (dm docs api); routes start with /v1/ or /api/v1/, and GET /api/v1/contracts says which contract versions this DM serves.")
}

/// A route DM has, called with a method it does not take (axum adds the `Allow` header).
/// The code stays `http_error`, what a 405 has always answered.
async fn wrong_method(method: Method, uri: Uri) -> AppError {
    let path: String = uri.path().chars().take(200).collect();
    AppError::refused(
        StatusCode::METHOD_NOT_ALLOWED,
        "http_error",
        format!(
            "The route {path} does not take {method}; the Allow header lists the methods it takes."
        ),
    )
    .with_hint("openapi.yaml (dm docs openapi) describes every method of every route.")
}

/// Nothing is cached by default; rendered audio sets its own policy (revalidate by `ETag`).
async fn prevent_response_caching(mut response: Response) -> Response {
    if !response.headers().contains_key(header::CACHE_CONTROL) {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
    }
    response
}

/// Builds the DM router with request ids, tracing, panic isolation and the public
/// `{type, data}` envelope.
pub fn build_router(state: AppState) -> Router {
    let small = at_most(MAX_SMALL_BODY_BYTES.min(state.settings.server.max_body_bytes));
    let website =
        HeaderValue::from_str(&state.settings.web_url.origin().ascii_serialization()).ok();
    let health = health::build_health_router(state.clone());
    let api = build_api_router(state.clone());
    let request_id_header = HeaderName::from_static("x-request-id");
    let middleware = ServiceBuilder::new()
        .layer(SetSensitiveRequestHeadersLayer::new([
            header::AUTHORIZATION,
            header::COOKIE,
        ]))
        .layer(SetRequestIdLayer::new(
            request_id_header.clone(),
            MakeRequestUuid,
        ))
        .layer(
            TraceLayer::new_for_http().make_span_with(|request: &axum::http::Request<_>| {
                tracing::info_span!(
                    "http.request",
                    method = %request.method(),
                    operation = silicon_dm_protocol::http_type(request.method().as_str(), request.uri().path()),
                )
            }),
        )
        .layer(PropagateRequestIdLayer::new(request_id_header))
        .layer(CatchPanicLayer::new());

    let cors = tower_http::cors::CorsLayer::new()
        // Any page may call the API with a token of its own; only the website's pages with their
        // cookie (`website_credential`). A browser refuses `*` beside credentials, so every origin
        // is named back.
        .allow_origin(AllowOrigin::predicate(|_, _| true))
        .allow_credentials(AllowCredentials::predicate(move |origin, _| {
            website.as_ref() == Some(origin)
        }))
        // The longest a browser remembers a preflight (Chrome's own limit), so only the first
        // change at an address pays its round trip.
        .max_age(Duration::from_secs(7_200))
        .allow_methods([
            Method::GET,
            Method::HEAD,
            Method::PUT,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::IF_MATCH,
            header::IF_NONE_MATCH,
            header::RANGE,
            header::IF_RANGE,
            HeaderName::from_static("idempotency-key"),
            HeaderName::from_static("x-dm-account"),
            HeaderName::from_static("x-dm-contract-version"),
        ])
        .expose_headers([
            header::ETAG,
            header::RETRY_AFTER,
            header::CONTENT_RANGE,
            header::ACCEPT_RANGES,
            HeaderName::from_static("x-dm-contract-version"),
            HeaderName::from_static("x-request-id"),
            HeaderName::from_static("x-dm-voice"),
            HeaderName::from_static("x-dm-duration-ms"),
        ]);
    // A page of conversations is 24 KB of JSON, more than a connection's first 14 KB: a far browser
    // waited a second round trip for the rest. Audio is compressed already, and is read in ranges.
    let compression = CompressionLayer::new().compress_when(
        SizeAbove::new(1024)
            .and(NotForContentType::IMAGES)
            .and(NotForContentType::const_new("audio/")),
    );
    let routes = api
        .layer(small)
        .layer(middleware)
        .layer(axum::middleware::from_fn(silicon_dm_protocol::responses))
        .layer(axum::middleware::map_response(prevent_response_caching))
        .layer(compression)
        .layer(cors)
        .layer(axum::middleware::from_fn_with_state(
            state,
            health::leave_connections,
        ))
        .merge(health);

    // Translate before routing so every handler, timeout and contract check
    // sees the same path. Preserve the encoded segments and query verbatim.
    Router::new()
        .fallback_service(routes)
        .layer(axum::middleware::map_request(versioned_path))
}

async fn versioned_path(
    mut request: axum::extract::Request,
) -> Result<axum::extract::Request, AppError> {
    if request.uri().path().starts_with("/v1/") {
        let mut parts = request.uri().clone().into_parts();
        if let Some(path) = parts.path_and_query.take() {
            parts.path_and_query = Some(format!("/api{path}").parse().map_err(AppError::internal)?);
            *request.uri_mut() = Uri::from_parts(parts).map_err(AppError::internal)?;
        }
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    /// The routes registered in this file, as full paths with every `{parameter}` written `{}`.
    fn routes() -> Vec<String> {
        let source = include_str!("router.rs");
        let source = source.split("#[cfg(test)]").next().unwrap_or(source);
        let health = include_str!("health.rs");
        source
            .split(".route(")
            .skip(1)
            .chain(health.split(".route(").skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split_once('"').map(|(path, _)| path))
            .map(|path| {
                // The public routes are nested under /api/v1; the probes and the webhook are not.
                if path.starts_with("/api/v1/")
                    || matches!(
                        path,
                        "/webhook/" | "/live" | "/ready" | "/health" | "/healthz" | "/readyz"
                    )
                {
                    normalized(path)
                } else {
                    normalized(&format!("/api/v1{path}"))
                }
            })
            .collect()
    }

    fn normalized(path: &str) -> String {
        let mut out = String::new();
        let mut in_parameter = false;
        for character in path.chars() {
            match character {
                '{' => {
                    in_parameter = true;
                    out.push_str("{}");
                }
                '}' => in_parameter = false,
                _ if in_parameter => {}
                other => out.push(other),
            }
        }
        out
    }

    /// openapi.yaml lists every route DM serves (retired ones included), so a client reading
    /// the contract never meets a route it does not describe.
    #[test]
    fn openapi_lists_every_route() {
        let openapi = include_str!("../../openapi.yaml");
        let section = openapi
            .split("\npaths:\n")
            .nth(1)
            .and_then(|rest| rest.split("\ncomponents:\n").next());
        assert!(section.is_some(), "openapi.yaml has paths and components");
        let paths: Vec<String> = section
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("  /") && line.ends_with(':'))
            .map(|line| normalized(line.trim().trim_end_matches(':')))
            .collect();
        let mut routes = routes();
        for suffix in ["", "/config", "/file", "/saving"] {
            let path = format!("/api/interface/uploads{suffix}");
            let handler = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("web/app{path}/route.ts"));
            assert!(handler.is_file(), "missing website handler for {path}");
            routes.push(path);
        }
        assert!(routes.len() > 30, "found the routes: {routes:?}");
        let missing: Vec<&String> = routes
            .iter()
            .filter(|route| !paths.contains(route))
            .collect();
        assert!(
            missing.is_empty(),
            "openapi.yaml does not describe {missing:?}; add each with a schema and an example"
        );
        let unknown: Vec<&String> = paths.iter().filter(|path| !routes.contains(path)).collect();
        assert!(
            unknown.is_empty(),
            "openapi.yaml describes routes the router does not have: {unknown:?}"
        );
    }
}
