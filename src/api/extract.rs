//! Authentication and validated-header extractors.

use std::{future::Future, ops::Deref, str::FromStr as _};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{FromRequest, FromRequestParts, Path, Query, Request, rejection::JsonRejection},
    http::{HeaderMap, HeaderName, Method, StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use secrecy::SecretString;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, MapAccess, Visitor, value::MapAccessDeserializer},
};

use crate::{
    AppError, AppResult,
    application::{
        auth::AuthContext,
        ports::{AuthRequirement, PresentedCredential},
        state::AppState,
    },
    domain::IdempotencyKey,
};

static IDEMPOTENCY_KEY: HeaderName = HeaderName::from_static("idempotency-key");
static IF_MATCH: HeaderName = HeaderName::from_static("if-match");

/// A request authenticated with Silicon Accounts: the account's own access token
/// (`Authorization: Bearer`), or a User verification proof from another app
/// (`Authorization: Proof sap_…`) on the routes that accept one.
pub struct Authenticated(pub AuthContext);

pub use crate::domain::ConversationAccess;

/// Validated required idempotency header.
pub struct Idempotency(pub IdempotencyKey);

/// Validated optional idempotency header (routes that are idempotent by themselves).
pub struct OptionalIdempotency(pub Option<IdempotencyKey>);

/// A JSON envelope whose `type` the handler checks itself (a route that accepts several).
pub struct ApiEnvelope<T> {
    /// The envelope's `type`.
    pub kind: String,
    /// The envelope's `data`.
    pub data: T,
}

/// Parsed optimistic-concurrency version.
pub struct IfMatch(pub Option<i64>);

/// Path parameters whose deserialization failures use the public error shape.
pub struct ApiPath<T>(pub T);

#[derive(Clone)]
struct ResolvedPath(std::collections::HashMap<String, String>);

/// Query parameters whose deserialization failures use the public error shape.
pub struct ApiQuery<T>(pub T);

/// JSON input whose parser failures use the public error shape and status.
pub struct ApiJson<T>(pub T);

/// Safe, machine-readable rejection for malformed request input: what was wrong with the
/// request (the parser's own words about the client's input, never DM's internals) and
/// where the route's shape is described.
#[derive(Debug)]
pub struct ApiInputRejection {
    status: StatusCode,
    code: &'static str,
    message: String,
    hint: Option<&'static str>,
}

#[derive(Serialize)]
struct InputErrorEnvelope {
    error: InputErrorDetail,
}

#[derive(Serialize)]
struct InputErrorDetail {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<&'static str>,
}

/// Where every route's request shape is described.
const SHAPE_HINT: &str =
    "openapi.yaml (dm docs openapi) shows this route's fields, with an example for every route.";

/// The parser's words about the input, kept short (they may quote the input itself), without
/// axum's own preface ("Failed to deserialize query string: …").
fn detail(error: &impl std::fmt::Display) -> String {
    let text = error.to_string();
    let text = match text.split_once(": ") {
        Some((preface, rest)) if preface.starts_with("Failed to ") => rest,
        _ => text.as_str(),
    }
    .trim_end_matches('.');
    let mut short: String = text.chars().take(300).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short
}

impl Deref for Authenticated {
    type Target = AuthContext;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The proof scope that lets another app call a route, and whether the route is
/// sensitive enough to check the sign-in with Silicon Accounts live.
pub(crate) fn route_requirement(method: &Method, path: &str) -> AuthRequirement {
    let operation = silicon_dm_protocol::http_type(method.as_str(), path);
    let read = *method == Method::GET;
    let proof_scope = match operation {
        "conversations" | "conversation" | "group" if read => Some("dm.conversations.read"),
        // The sync feed only references messages the account can already read, so an app
        // that may read them can follow new ones (Ting is off by default). Listening reads
        // a message too; its renders are charged to the account either way.
        "messages" | "message" | "bundle" | "sync" | "speech" | "media" | "search"
        | "pinned_messages"
            if read =>
        {
            Some("dm.messages.read")
        }
        "create_conversation"
        | "message.create"
        | "message.updated"
        | "message.deleted"
        | "reaction.add"
        | "reaction.remove"
        | "conversation.pin"
        | "conversation.unpin"
        | "message.pin"
        | "message.unpin" => Some("dm.messages.write"),
        "receipt" | "receipts" => Some("dm.receipts.write"),
        "draft" | "put_draft" | "delete_draft" => Some("dm.drafts.write"),
        _ => None,
    };
    // A send, receipt, invitation or deletion cannot be taken back. Default new
    // writes to live too. Only temporary leases and reversible UI state can wait.
    let live = !read
        && !matches!(
            operation,
            "renew_presence" | "close_presence" | "conversation.pin" | "conversation.unpin"
        );
    AuthRequirement { proof_scope, live }
}

pub(super) async fn authenticate(
    state: &AppState,
    method: &Method,
    headers: &HeaderMap,
    requirement: AuthRequirement,
) -> AppResult<AuthContext> {
    let secret;
    let presented = match website_credential(method, headers, &state.settings.web_url) {
        Some(token) => (Scheme::Bearer, token),
        None => presented_credential(headers)?,
    };
    let credential = match presented {
        (Scheme::Bearer, token) => {
            secret = token;
            PresentedCredential::Bearer(&secret)
        }
        (Scheme::Proof, token) => {
            secret = token;
            PresentedCredential::Proof(&secret)
        }
    };
    let context = state.identity.authenticate(credential, requirement).await?;
    if let Some(expected) =
        optional_single_header(headers, &HeaderName::from_static("x-dm-account"))?
        && expected != context.actor.id.as_str()
    {
        return Err(AppError::refused(
            StatusCode::CONFLICT,
            "account_changed",
            "This page belongs to a different sign-in.",
        )
        .with_hint("Reload DM to open the current account."));
    }
    state.directory().admit(&context).await?;
    Ok(context)
}

impl FromRequestParts<AppState> for Authenticated {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let requirement = route_requirement(&parts.method, parts.uri.path());
        let context = authenticate(state, &parts.method, &parts.headers, requirement).await?;
        if state.ting_enabled() && state.accounts.ting_check_due(context.actor.id.as_str()) {
            crate::infrastructure::ting_enrollment::spawn_enrolment(state, &context);
        }
        // Addresses are resolved to internal keys, and access is decided, before any
        // handler runs. A conversation the caller may not see is reported as not found.
        if let Ok(Path(mut parameters)) =
            Path::<std::collections::HashMap<String, String>>::from_request_parts(parts, state)
                .await
        {
            let create = parts.method == Method::POST && parts.uri.path().ends_with("/messages");
            if let Some(value) = parameters.get("conversation_id").cloned() {
                let (id, access) =
                    super::access::resolve_conversation_path(state, &context, &value, create)
                        .await?;
                if access == ConversationAccess::Invitee {
                    return Err(super::groups::invitation_pending());
                }
                if access == ConversationAccess::Custodian
                    && parts.method != Method::GET
                    && parts.method != Method::DELETE
                {
                    if silicon_dm_protocol::http_type(parts.method.as_str(), parts.uri.path())
                        == "receipts"
                        && access == ConversationAccess::Custodian
                    {
                        return Err(super::receipts::read_only_view());
                    }
                    return Err(custodian_read_only(&parts.method));
                }
                parameters.insert("conversation_id".into(), id.to_string());
                parts.extensions.insert(access);
            }
            if let Some(value) = parameters.get("group_id").cloned() {
                let (id, access) =
                    super::access::resolve_group_path(state, &context, &value).await?;
                parameters.insert("group_id".into(), id.to_string());
                parts.extensions.insert(access);
            }
            if let (Some(conversation), Some(message)) = (
                parameters.get("conversation_id"),
                parameters.get("message_id"),
            ) {
                let conversation = conversation.parse().map_err(|_| AppError::NotFound)?;
                let id = state
                    .store
                    .resolve_message_id(conversation, message)
                    .await?;
                parameters.insert("message_id".into(), id.to_string());
            }
            if let (Some(conversation), Some(bundle)) = (
                parameters.get("conversation_id"),
                parameters.get("bundle_id"),
            ) {
                let id = state
                    .store
                    .resolve_bundle_id(
                        conversation.parse().map_err(|_| AppError::NotFound)?,
                        bundle,
                    )
                    .await?;
                parameters.insert("bundle_id".into(), id.to_string());
            }
            parts.extensions.insert(ResolvedPath(parameters));
        }
        parts.extensions.insert(context.clone());
        parts.extensions.insert(state.store.clone());
        Ok(Self(context))
    }
}

fn custodian_read_only(method: &Method) -> AppError {
    AppError::forbidden(
        "custodian_read_only",
        format!(
            "You can read this conversation because you are custodian of a Silicon in it, but you are not a participant: DM never lets a custodian {method} as its Silicon. Only tombstoning that Silicon's own messages is allowed."
        ),
    )
    .with_hint("Read it here. To remove one of your Silicon's messages: DELETE …/messages/{message}?for=si:x. To write, use a conversation you are in (message the Silicon directly).")
}

/// The conversation access the extractor decided for this request.
impl<S: Send + Sync> FromRequestParts<S> for crate::domain::ConversationAccess {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(
            parts
                .extensions
                .get::<Self>()
                .copied()
                .ok_or(AppError::NotFound),
        )
    }
}

impl FromRequestParts<AppState> for Idempotency {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = optional_single_header(&parts.headers, &IDEMPOTENCY_KEY).and_then(|value| {
            let Some(value) = value else {
                return Err(AppError::invalid(
                    "This change needs an Idempotency-Key header, so that a retry cannot make it twice.",
                )
                .with_hint(IDEMPOTENCY_HINT));
            };
            IdempotencyKey::from_str(value)
                .map(Self)
                .map_err(|error| invalid_idempotency_key(&error))
        });
        std::future::ready(result)
    }
}

impl FromRequestParts<AppState> for OptionalIdempotency {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = optional_single_header(&parts.headers, &IDEMPOTENCY_KEY).and_then(|value| {
            value
                .map(|value| {
                    IdempotencyKey::from_str(value).map_err(|error| invalid_idempotency_key(&error))
                })
                .transpose()
                .map(Self)
        });
        std::future::ready(result)
    }
}

impl FromRequestParts<AppState> for IfMatch {
    type Rejection = AppError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = optional_single_header(&parts.headers, &IF_MATCH).and_then(|raw| {
            let Some(raw) = raw else {
                return Ok(Self(None));
            };
            let unquoted = match raw
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
            {
                Some(value) => value,
                None => raw,
            };
            let version = unquoted
                .parse::<i64>()
                .ok()
                .filter(|version| *version >= 0)
                .ok_or_else(|| {
                    AppError::invalid(
                        "If-Match must be the version you last read: a whole number such as 3 (quoted or not).",
                    )
                    .with_hint(
                        "Read the draft or the group again (its version field), then send that version.",
                    )
                })?;
            Ok(Self(Some(version)))
        });
        std::future::ready(result)
    }
}

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = ApiInputRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(parameters) = parts.extensions.get::<ResolvedPath>() {
            return serde_json::from_value(serde_json::json!(parameters.0))
                .map(Self)
                .map_err(|error| {
                    ApiInputRejection::validation(format!(
                        "The path does not fit this route: {}.",
                        detail(&error)
                    ))
                });
        }
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(value)| Self(value))
            .map_err(|rejection| {
                ApiInputRejection::validation(format!(
                    "The path does not fit this route: {}.",
                    detail(&rejection.body_text())
                ))
            })
    }
}

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = ApiInputRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|rejection| {
                ApiInputRejection::validation(format!(
                    "The query string does not fit this route: {}.",
                    detail(&rejection.body_text())
                ))
            })
    }
}

/// Reads a request's envelope, for every route that takes one. The envelope and its data name
/// their fields: a JSON list would otherwise be read into the fields by position.
///
/// The bytes are read first and their values counted, because a value takes far more memory than
/// its bytes: 2 MiB of `{"a":0},` took more than the 512 MB a pod has.
async fn read_envelope<S: Send + Sync>(
    request: Request,
    state: &S,
) -> Result<silicon_dm_protocol::Envelope<serde_json::Value>, ApiInputRejection> {
    let limit = request.extensions().get::<BodyLimit>().copied();
    let (parts, body) = request.into_parts();
    let bytes = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
        .await
        .map_err(|rejection| ApiInputRejection::from_json(&rejection.into(), limit))?;
    if has_more_values_than(MAX_REQUEST_VALUES, &bytes) {
        return Err(ApiInputRejection {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            code: "payload_too_large",
            message: format!(
                "The request holds more than {MAX_REQUEST_VALUES} JSON values, the most DM takes in one."
            ),
            hint: Some("Send less in metadata, or put the data in a file and attach its link."),
        });
    }
    let Json(Named(envelope)) =
        Json::<Named>::from_request(Request::from_parts(parts, Body::from(bytes)), state)
            .await
            .map_err(|rejection| ApiInputRejection::from_json(&rejection, limit))?;
    if envelope.data.is_array() {
        return Err(ApiInputRejection::validation(
            "The request's data does not fit this route: it is a list, but must be an object with named fields.",
        )
        .with_hint(SHAPE_HINT));
    }
    Ok(envelope)
}

/// The most JSON values one request holds: objects, lists and what is in them. The fullest message
/// (100 attachments with every detail) has fewer than 1,000, so there is room for `metadata`.
pub(super) const MAX_REQUEST_VALUES: usize = 2_000;

/// The largest body a route takes, for the answer to a larger one ([`super::router`] sets it).
#[derive(Clone, Copy)]
pub(super) struct BodyLimit {
    pub(super) bytes: usize,
    /// The request carries a message or a draft, so a body over the limit is most likely a text
    /// over its own limit, and the answer says so.
    pub(super) of_a_message: bool,
}

/// Whether a JSON text holds more than `most` values, without building any: every value but the
/// first follows a `,`, `[` or `{`. An empty list or object counts as two.
fn has_more_values_than(most: usize, json: &[u8]) -> bool {
    let mut values = 1;
    let mut in_text = false;
    let mut escaped = false;
    for byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_text => escaped = true,
            b'"' => in_text = !in_text,
            b',' | b'[' | b'{' if !in_text => {
                values += 1;
                if values > most {
                    return true;
                }
            }
            _ => {}
        }
    }
    values > most
}

/// An envelope that was a JSON object.
struct Named(silicon_dm_protocol::Envelope<serde_json::Value>);

impl<'de> Deserialize<'de> for Named {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Named;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an object with type and data")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Named, A::Error> {
                Deserialize::deserialize(MapAccessDeserializer::new(map)).map(Named)
            }
        }
        deserializer.deserialize_map(Fields)
    }
}

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiInputRejection;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let expected =
            silicon_dm_protocol::http_type(request.method().as_str(), request.uri().path());
        let store = request
            .extensions()
            .get::<crate::infrastructure::postgres::PostgresStore>()
            .cloned();
        let context = request.extensions().get::<AuthContext>().cloned();
        let conversation = request
            .extensions()
            .get::<ResolvedPath>()
            .and_then(|p| p.0.get("conversation_id"))
            .and_then(|v| v.parse().ok());
        let mut envelope = read_envelope(request, state).await?;
        if envelope.kind != expected
            && !(expected == "message.create" && envelope.kind == "message.created")
        {
            return Err(ApiInputRejection::validation(format!(
                "This route takes the request type \"{expected}\", but the request's type is \"{}\".",
                envelope.kind.chars().take(64).collect::<String>()
            ))
            .with_hint("Send {\"type\": …, \"data\": {…}} with the type this route names; openapi.yaml (dm docs openapi) has an example for every route."));
        }
        if let (Some(store), Some(context), Some(conversation)) = (store, context, conversation) {
            let _ = &context;
            store
                .resolve_message_input(conversation, &mut envelope.data)
                .await
                .map_err(|_| {
                    ApiInputRejection::validation(
                        "A message this request refers to (its reply) is not in this conversation, or its code is not a message code such as 00a.",
                    )
                    .with_hint("dm messages list CONVERSATION shows each message with its code.")
                })?;
        }
        serde_json::from_value(envelope.data)
            .map(Self)
            .map_err(|error| invalid_data(&error))
    }
}

fn invalid_data(error: &serde_json::Error) -> ApiInputRejection {
    ApiInputRejection::validation(format!(
        "The request's data does not fit this route: {}.",
        detail(error)
    ))
    .with_hint(SHAPE_HINT)
}

impl<S, T> FromRequest<S> for ApiEnvelope<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiInputRejection;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let envelope = read_envelope(request, state).await?;
        let data = serde_json::from_value(envelope.data).map_err(|error| invalid_data(&error))?;
        Ok(Self {
            kind: envelope.kind,
            data,
        })
    }
}

impl ApiInputRejection {
    fn validation(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "validation_error",
            message: message.into(),
            hint: None,
        }
    }

    fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    fn from_json(rejection: &JsonRejection, limit: Option<BodyLimit>) -> Self {
        let status = rejection.status();
        if status == StatusCode::UNSUPPORTED_MEDIA_TYPE {
            return Self {
                status,
                code: "unsupported_media_type",
                message: "The body must be JSON, sent with Content-Type: application/json.".into(),
                hint: Some("Add the header Content-Type: application/json."),
            };
        }
        if status == StatusCode::PAYLOAD_TOO_LARGE {
            return Self {
                status,
                code: "payload_too_large",
                message: match limit {
                    Some(BodyLimit {
                        bytes,
                        of_a_message: true,
                    }) => format!(
                        "This message is too long (over 100,000 characters, or over {bytes} bytes with everything it carries). Please send it as a file instead."
                    ),
                    Some(BodyLimit { bytes, .. }) => format!(
                        "The body is larger than {bytes} bytes, the most this DM service takes for this request."
                    ),
                    None => {
                        "The body is larger than this DM service takes for this request.".into()
                    }
                },
                hint: Some(
                    "Send less: attachments are links to files, never the files themselves.",
                ),
            };
        }
        if let JsonRejection::JsonDataError(error) = rejection {
            return Self::validation(format!(
                "The body must be one JSON envelope, {{\"type\": …, \"data\": …}}, with nothing else: {}.",
                detail(&error.body_text())
            ))
            .with_hint(SHAPE_HINT);
        }
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_json",
            message: format!(
                "The body is not valid JSON: {}.",
                detail(&rejection.body_text())
            ),
            hint: Some("Send one JSON envelope, {\"type\": …, \"data\": {…}}."),
        }
    }
}

impl IntoResponse for ApiInputRejection {
    fn into_response(self) -> Response {
        let body = InputErrorEnvelope {
            error: InputErrorDetail {
                code: self.code,
                message: self.message,
                hint: self.hint,
            },
        };
        (self.status, Json(body)).into_response()
    }
}

/// Which credential scheme the request used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scheme {
    /// `Authorization: Bearer <access token>`.
    Bearer,
    /// `Authorization: Proof <sap_…>`.
    Proof,
}

fn parse_credential(authorization: &str) -> AppResult<(Scheme, SecretString)> {
    let (scheme, token) = if let Some(token) = authorization.strip_prefix("Bearer ") {
        (Scheme::Bearer, token)
    } else if let Some(token) = authorization.strip_prefix("Proof ") {
        (Scheme::Proof, token)
    } else {
        return Err(missing_credential());
    };
    if token.is_empty()
        || token.contains(',')
        || token.chars().any(char::is_whitespace)
        || token.chars().any(char::is_control)
    {
        return Err(missing_credential());
    }
    Ok((scheme, SecretString::from(token.to_owned())))
}

fn missing_credential() -> AppError {
    AppError::unauthenticated(
        "unauthorized",
        "Send `Authorization: Bearer <Silicon Accounts access token for dm>` (sign in with `dm login`, or through the DM website). Apps acting for an account send `Authorization: Proof <sap_… User verification proof>`.",
    )
    .with_hint("Sign in first: dm login (dm accounts --json shows how), then repeat the request.")
}

pub(super) fn presented_credential(headers: &HeaderMap) -> AppResult<(Scheme, SecretString)> {
    let authorization = optional_single_header(headers, &axum::http::header::AUTHORIZATION)
        .map_err(|_| missing_credential())?
        .ok_or_else(missing_credential)?;
    parse_credential(authorization)
}

/// The access token DM's website gives its own browser for this API (`web/lib/server/session.ts`),
/// sent as a cookie because an `Authorization` header costs a browser a preflight, one more
/// round trip, for every new address. Same-site requests alone carry it (`SameSite=Strict`), and it
/// counts only for the website's own pages: a change must name them in `Origin`, which no page
/// can forge; a read may leave `Origin` out, as an image does. Anything else is as if signed out.
fn website_credential(
    method: &Method,
    headers: &HeaderMap,
    website: &url::Url,
) -> Option<SecretString> {
    if headers.contains_key(axum::http::header::AUTHORIZATION) {
        return None;
    }
    let ours = match headers.get(axum::http::header::ORIGIN) {
        Some(origin) => origin.as_bytes() == website.origin().ascii_serialization().as_bytes(),
        None => method == Method::GET || method == Method::HEAD,
    };
    if !ours {
        return None;
    }
    let name = if website.scheme() == "https" {
        "__Secure-dm_access"
    } else {
        "dm_access"
    };
    let mut tokens = headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(|(key, value)| (key == name).then_some(value));
    // Two of them: another site under the same domain planted one, and nothing says which.
    let (Some(token), None) = (tokens.next(), tokens.next()) else {
        return None;
    };
    parse_credential(&format!("Bearer {token}"))
        .ok()
        .map(|(_, token)| token)
}

/// How to send an idempotency key (every change takes one).
const IDEMPOTENCY_HINT: &str = "Send Idempotency-Key: one new value per change, 8 to 255 visible ASCII characters (a UUID works), and the same value on every retry of that change.";

fn invalid_idempotency_key(error: &crate::domain::IdempotencyKeyError) -> AppError {
    AppError::invalid(format!(
        "The Idempotency-Key header is not usable: {error}."
    ))
    .with_hint(IDEMPOTENCY_HINT)
}

fn optional_single_header<'a>(
    headers: &'a HeaderMap,
    name: &HeaderName,
) -> AppResult<Option<&'a str>> {
    let values = headers.get_all(name);
    let mut iter = values.iter();
    let Some(first) = iter.next() else {
        return Ok(None);
    };
    if iter.next().is_some() {
        return Err(AppError::validation(format!(
            "header {} must be supplied at most once",
            name.as_str()
        )));
    }
    first
        .to_str()
        .map(Some)
        .map_err(|_| AppError::validation(format!("header {} is invalid", name.as_str())))
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue, Method};

    use super::{
        IDEMPOTENCY_KEY, Scheme, has_more_values_than, optional_single_header, parse_credential,
        presented_credential, route_requirement, website_credential,
    };

    #[test]
    fn json_values_are_counted_outside_of_text() {
        for (json, values) in [
            (r#""a text, with [brackets] and {braces}""#, 1),
            (r#"{"type":"t","data":{"a":0}}"#, 4),
            (r"[1,[2,3],4]", 6),
            (r#"{"m":"\\","n":"\",\",[{"}"#, 3),
        ] {
            assert!(!has_more_values_than(values, json.as_bytes()), "{json}");
            assert!(has_more_values_than(values - 1, json.as_bytes()), "{json}");
        }
    }

    #[test]
    fn the_website_cookie_counts_only_for_the_websites_own_pages() -> Result<(), url::ParseError> {
        use secrecy::ExposeSecret;
        let website = url::Url::parse("https://dm.example")?;
        let token = |method: Method, headers: &[(&'static str, &'static str)]| {
            let mut map = HeaderMap::new();
            for (name, value) in headers {
                map.append(*name, HeaderValue::from_static(value));
            }
            website_credential(&method, &map, &website)
                .map(|token| token.expose_secret().to_owned())
        };
        let cookie = ("cookie", "a=b; __Secure-dm_access=jwt.x.y");
        let ours = ("origin", "https://dm.example");
        let some = Some("jwt.x.y".to_owned());
        assert_eq!(token(Method::GET, &[cookie, ours]), some);
        assert_eq!(token(Method::POST, &[cookie, ours]), some);
        // An image sends no Origin; a change always does.
        assert_eq!(token(Method::GET, &[cookie]), some);
        assert_eq!(token(Method::POST, &[cookie]), None);
        assert_eq!(token(Method::DELETE, &[cookie]), None);
        for origin in ["https://iris.example", "null", "http://dm.example"] {
            assert_eq!(token(Method::GET, &[cookie, ("origin", origin)]), None);
            assert_eq!(token(Method::POST, &[cookie, ("origin", origin)]), None);
        }
        // Planted beside ours, named without the prefix, or beside a real credential.
        let planted = ("cookie", "__Secure-dm_access=other");
        assert_eq!(token(Method::GET, &[cookie, planted, ours]), None);
        assert_eq!(token(Method::GET, &[("cookie", "dm_access=x"), ours]), None);
        assert_eq!(
            token(Method::GET, &[cookie, ours, ("authorization", "Bearer b")]),
            None
        );
        Ok(())
    }

    #[test]
    fn credentials_are_one_exact_bearer_or_proof() {
        assert!(matches!(
            parse_credential("Bearer eyJ.a.b"),
            Ok((Scheme::Bearer, _))
        ));
        assert!(matches!(
            parse_credential("Proof sap_abc"),
            Ok((Scheme::Proof, _))
        ));
        for invalid in [
            "bearer token",
            "Bearer",
            "Bearer ",
            "Bearer  token",
            "Bearer token second",
            "Bearer one,two",
            "Basic ZG06c2VjcmV0",
            "Proof ",
        ] {
            assert!(parse_credential(invalid).is_err(), "accepted {invalid}");
        }
    }

    #[test]
    fn duplicate_security_headers_are_rejected() {
        let mut headers = HeaderMap::new();
        headers.append(&IDEMPOTENCY_KEY, HeaderValue::from_static("abcdefgh"));
        headers.append(&IDEMPOTENCY_KEY, HeaderValue::from_static("ijklmnop"));
        assert!(optional_single_header(&headers, &IDEMPOTENCY_KEY).is_err());

        let mut duplicate_bearers = HeaderMap::new();
        duplicate_bearers.append(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer first"),
        );
        duplicate_bearers.append(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer second"),
        );
        assert!(presented_credential(&duplicate_bearers).is_err());
        assert!(presented_credential(&HeaderMap::new()).is_err());
    }

    #[test]
    fn proofs_are_accepted_only_on_the_documented_routes() {
        let scope = |method: Method, path: &str| route_requirement(&method, path).proof_scope;
        assert_eq!(
            scope(Method::GET, "/api/v1/conversations"),
            Some("dm.conversations.read")
        );
        assert_eq!(
            scope(Method::GET, "/api/v1/conversations/c:a::si:b/messages"),
            Some("dm.messages.read")
        );
        assert_eq!(
            scope(Method::POST, "/api/v1/conversations/c:a::si:b/messages"),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(Method::POST, "/api/v1/messages"),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(
                Method::POST,
                "/api/v1/conversations/x/messages/00a/receipts"
            ),
            Some("dm.receipts.write")
        );
        assert_eq!(
            scope(Method::PUT, "/api/v1/conversations/x/draft"),
            Some("dm.drafts.write")
        );
        assert_eq!(scope(Method::GET, "/api/v1/sync"), Some("dm.messages.read"));
        assert_eq!(
            scope(Method::GET, "/api/v1/search"),
            Some("dm.messages.read")
        );
        assert_eq!(
            scope(Method::GET, "/api/v1/conversations/x/media"),
            Some("dm.messages.read")
        );
        assert_eq!(
            scope(Method::GET, "/api/v1/conversations/x/pinned-messages"),
            Some("dm.messages.read")
        );
        assert_eq!(
            scope(Method::PUT, "/api/v1/conversations/x/pin"),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(Method::DELETE, "/api/v1/conversations/x/pin"),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(
                Method::PUT,
                "/api/v1/conversations/x/messages/00a/reactions"
            ),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(Method::PUT, "/api/v1/conversations/x/messages/00a/pin"),
            Some("dm.messages.write")
        );
        assert_eq!(
            scope(Method::DELETE, "/api/v1/conversations/x/messages/00a/pin"),
            Some("dm.messages.write")
        );
        for (method, path) in [
            (Method::GET, "/api/v1/emojis"),
            (Method::POST, "/api/v1/emojis"),
            (Method::POST, "/api/v1/groups"),
            (Method::PATCH, "/api/v1/groups/g:team"),
            (Method::GET, "/api/v1/me"),
            (Method::POST, "/api/v1/allow-list"),
            (Method::PUT, "/api/v1/presence/devices/laptop"),
            (Method::GET, "/api/v1/presence/c:ada"),
            (Method::GET, "/api/v1/gifs/recent"),
        ] {
            assert_eq!(scope(method.clone(), path), None, "{method} {path}");
        }
        assert!(route_requirement(&Method::DELETE, "/api/v1/conversations/x/messages/00a").live);
        assert!(route_requirement(&Method::PATCH, "/api/v1/groups/g:team").live);
        assert!(!route_requirement(&Method::GET, "/api/v1/conversations").live);
    }
}
