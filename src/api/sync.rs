//! HTTP synchronization and activity leases after notification delivery moves to Ting.

use axum::{Json, extract::State, http::StatusCode};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq as _;
use time::OffsetDateTime;

use super::extract::{ApiJson, ApiPath, ApiQuery, Authenticated, ConversationAccess};
use crate::{
    AppError, AppResult,
    application::{
        auth::{AuthContext, Credential},
        state::AppState,
    },
    domain::{Activity, PageRequest},
    infrastructure::postgres::{PresenceLease, SyncEvent, sync_reset_required},
};

const CURSOR_SECONDS: i64 = 24 * 60 * 60;
/// Longest a sync request may wait for something new.
pub(crate) const MAX_WAIT_SECONDS: u16 = 240;
const CURSOR_VERSION: u8 = 2;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SyncQuery {
    cursor: Option<String>,
    limit: Option<u16>,
    #[serde(default)]
    reset: bool,
    /// Seconds to wait for a new event when there is none yet (0 to 240).
    wait: Option<u16>,
    /// Extra kinds of events, comma-separated: `conversations`. Opt-in, so a client that
    /// does not know an event kind never receives one.
    include: Option<String>,
    watch: Option<String>,
    since: Option<String>,
}

/// The event kinds a client may add with `include`.
pub(crate) const INCLUDABLE: [&str; 2] = ["conversations", "updates"];

/// Whether `include` asks for conversation events; anything it names that DM does not have
/// is refused, so a typo is not silently a feed without them.
fn includes(include: Option<&str>) -> AppResult<(bool, bool)> {
    let mut updates = false;
    let mut conversations = false;
    for kind in include
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
    {
        if kind == "conversations" {
            conversations = true;
        } else if kind == "updates" {
            updates = true;
        } else {
            let shown: String = kind.chars().take(64).collect();
            return Err(AppError::invalid(format!(
                "The sync feed has no event kind \"{shown}\" to include; it can include: {}.",
                INCLUDABLE.join(", ")
            ))
            .with_hint("Ask for conversation events with GET /api/v1/sync?include=conversations; message events always come.")
            .with_details(serde_json::json!({"field": "include", "valid": INCLUDABLE})));
        }
    }
    Ok((conversations, updates))
}

/// Conversation events say which conversations the account is in, which it is invited to and
/// what changed there: what an app acting for the account reads only with
/// `dm.conversations.read` (the scope `GET /api/v1/conversations` needs). Message events need
/// `dm.messages.read` alone, which the route itself requires.
fn require_conversation_scope(state: &AppState, auth: &AuthContext) -> AppResult<()> {
    const SCOPE: &str = "dm.conversations.read";
    let Credential::Proof {
        issuing_app,
        scopes,
    } = &auth.credential
    else {
        return Ok(());
    };
    if !scopes.contains(SCOPE) {
        return Err(AppError::forbidden(
            "proof_scope_missing",
            format!(
                "The proof from {issuing_app} does not carry the scope {SCOPE} that conversation events (include=conversations) need."
            ),
        )
        .with_hint("Ask for dm.conversations.read with the proof, or read the feed without include=conversations: message events need dm.messages.read only."));
    }
    if !state
        .settings
        .accounts
        .proof_issuers
        .allows(SCOPE, issuing_app)
    {
        return Err(AppError::forbidden(
            "proof_issuer_not_allowed",
            format!(
                "DM does not accept {SCOPE} proofs from {issuing_app}, which conversation events (include=conversations) need; its operator lists the apps it accepts in DM_PROOF_ISSUERS."
            ),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct SyncPage {
    #[serde(skip_serializing_if = "Option::is_none")]
    updates: Option<super::sync_updates::Updates>,
    events: Vec<SyncEvent>,
    cursor: String,
    has_more: bool,
    upper_sequence: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SyncCursor {
    version: u8,
    scope: String,
    position: i64,
    upper: Option<i64>,
    expires_at: i64,
}

/// `GET /api/v1/sync`: references to what changed for the account since its cursor.
/// With `wait=N` an empty answer is held for up to N seconds until something arrives.
pub(super) async fn events(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    headers: axum::http::HeaderMap,
    ApiQuery(mut query): ApiQuery<SyncQuery>,
) -> AppResult<Json<SyncPage>> {
    let limit = PageRequest {
        limit: query.limit,
        cursor: None,
    }
    .validated_limit()?;
    if query.reset && query.cursor.is_some() {
        return Err(AppError::invalid(
            "reset=true starts the feed again at its newest position, so it cannot be combined with a cursor.",
        )
        .with_hint("Send cursor to continue where the last answer left off, or reset=true to start from now (then refresh conversations), not both."));
    }
    let (conversations, updates) = includes(query.include.as_deref())?;
    if updates {
        auth.require_own_session("Inbox and presence updates")?;
    } else if query.watch.is_some() || query.since.is_some() {
        return Err(
            AppError::invalid("watch and since require include=updates.")
                .with_hint("Add updates to include or omit both fields."),
        );
    }
    let watch = match query.watch.as_deref() {
        Some(value) => Some(activity_conversation(&state, &auth, value).await?),
        None => None,
    };
    if conversations {
        require_conversation_scope(&state, &auth)?;
    }
    let wait = query.wait.unwrap_or(0);
    if wait > MAX_WAIT_SECONDS {
        return Err(AppError::invalid(format!(
            "wait must be 0 to {MAX_WAIT_SECONDS} seconds"
        ))
        .with_hint(format!(
            "Use wait={MAX_WAIT_SECONDS}: an answer with no events after the wait is normal; ask again with the cursor it gives."
        )));
    }
    let mut deadline =
        tokio::time::Instant::now() + std::time::Duration::from_secs(u64::from(wait));
    // A stopping copy answers waiting requests at once: the client asks again, and reaches
    // another copy, before this one is gone.
    let stopping = &state.lifecycle.stopping;
    if stopping.is_cancelled() {
        state.lifecycle.pace(deadline).await;
        deadline = tokio::time::Instant::now();
    }
    let mut waited = false;
    loop {
        // Subscribe before reading, so an event committed in between still wakes us.
        let wakeups = state.sync.subscribe();
        let mut activity = state.sync.presence_changes();
        let mut page = page(&state, &auth, &query, limit, conversations).await?;
        let mut changed = false;
        if updates {
            let current = super::sync_updates::snapshot(&state, &auth, watch).await?;
            changed = query.since.as_deref() != Some(current.stamp().as_str());
            page.updates = Some(current);
        }
        if changed
            || !page.events.is_empty()
            || page.has_more
            || query.reset
            || tokio::time::Instant::now() >= deadline
        {
            if waited {
                recheck(
                    &state,
                    &auth,
                    &headers,
                    conversations,
                    changed || !page.events.is_empty(),
                )
                .await?;
            }
            return Ok(Json(page));
        }
        // Advance over skipped events and release an exhausted snapshot. Even at
        // the deadline read once more: the original empty page may now be stale.
        query.cursor = Some(page.cursor);
        waited = true;
        let wake = state
            .sync
            .wait_for(wakeups, &auth.actor, page.upper_sequence, deadline);
        let woken = async {
            let Some(current) = &page.updates else {
                return wake.await;
            };
            tokio::select! {
                () = wake => (),
                () = async {
                    while let Ok(peer) = activity.recv().await {
                        if current.peers.iter().any(|id| id == &*peer) { break; }
                    }
                }, if watch.is_some() => (),
                () = tokio::time::sleep(std::time::Duration::from_secs(60)) => (),
            }
        };
        if stopping.run_until_cancelled(woken).await.is_none() {
            deadline = tokio::time::Instant::now();
        }
    }
}

async fn recheck(
    state: &AppState,
    auth: &AuthContext,
    headers: &axum::http::HeaderMap,
    conversations: bool,
    news: bool,
) -> AppResult<()> {
    // The original request can outlive a sign-in. Ask live before
    // handing over news; even an empty answer checks expiry and cutoffs.
    let mut requirement =
        super::extract::route_requirement(&axum::http::Method::GET, "/api/v1/sync");
    requirement.live = news;
    let fresh =
        super::extract::authenticate(state, &axum::http::Method::GET, headers, requirement).await?;
    if fresh.actor != auth.actor {
        return Err(AppError::unauthenticated(
            "session_revoked",
            "The sign-in changed while waiting. Sign in again.",
        ));
    }
    if conversations {
        require_conversation_scope(state, &fresh)?;
    }
    Ok(())
}

async fn page(
    state: &AppState,
    auth: &AuthContext,
    query: &SyncQuery,
    limit: u16,
    conversations: bool,
) -> AppResult<SyncPage> {
    let scope = cursor_scope(auth)?;
    let key = cursor_key(state);
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let cursor = query
        .cursor
        .as_deref()
        .map(|value| decode_cursor(value, &key, &scope, now))
        .transpose()?;
    let (head, floor) = state.store.sync_head(&auth.actor).await?;
    let after = cursor.as_ref().map_or(floor, |cursor| cursor.position);
    let upper = cursor
        .as_ref()
        .and_then(|cursor| cursor.upper)
        .unwrap_or(head);
    if after > head || upper > head || after < floor {
        return Err(sync_reset_required());
    }
    let (events, position, has_more, upper_sequence) = if query.reset {
        (Vec::new(), head, false, head)
    } else if after == upper {
        (Vec::new(), after, false, upper)
    } else {
        let scan = state
            .store
            .sync_events(&auth.actor, after, upper, limit, conversations)
            .await?;
        (scan.events, scan.position, scan.has_more, upper)
    };
    let next = SyncCursor {
        version: CURSOR_VERSION,
        scope,
        position,
        upper: has_more.then_some(upper_sequence),
        // Keep the original deadline while paging through a fixed snapshot.
        expires_at: cursor
            .filter(|cursor| cursor.upper.is_some())
            .map_or(now + CURSOR_SECONDS, |cursor| cursor.expires_at),
    };
    Ok(SyncPage {
        updates: None,
        events,
        cursor: encode_cursor(&next, &key)?,
        has_more,
        upper_sequence,
    })
}

fn cursor_scope(auth: &AuthContext) -> AppResult<String> {
    let scope = serde_json::to_vec(&(
        "accounts",
        auth.actor.actor_type.as_str(),
        auth.actor.id.as_str(),
    ))
    .map_err(AppError::internal)?;
    Ok(blake3::hash(&scope).to_hex().to_string())
}

fn cursor_key(state: &AppState) -> [u8; 32] {
    state
        .settings
        .data_key
        .derive("silicon-dm authenticated HTTP sync cursor v2")
}

fn encode_cursor(cursor: &SyncCursor, key: &[u8; 32]) -> AppResult<String> {
    let body = serde_json::to_vec(cursor).map_err(AppError::internal)?;
    Ok(format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&body),
        URL_SAFE_NO_PAD.encode(blake3::keyed_hash(key, &body).as_bytes()),
    ))
}

fn decode_cursor(value: &str, key: &[u8; 32], scope: &str, now: i64) -> AppResult<SyncCursor> {
    let invalid = || {
        AppError::invalid(
            "invalid synchronization cursor: it is not one DM gave out (it was changed or cut short)",
        )
        .with_hint("Send the cursor from the last answer exactly as it came, or start again with GET /api/v1/sync?reset=true (dm sync --reset) and refresh conversations.")
    };
    if value.len() > 2048 {
        return Err(invalid());
    }
    let (body, signature) = value.split_once('.').ok_or_else(invalid)?;
    let body = URL_SAFE_NO_PAD.decode(body).map_err(|_| invalid())?;
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| invalid())?;
    if !bool::from(blake3::keyed_hash(key, &body).as_bytes().ct_eq(&signature)) {
        // Cursors from DM 0.14 were signed with a key derived from the retired IAM
        // secret: they fail here once, and the client resets.
        return Err(sync_reset_required());
    }
    let cursor: SyncCursor = serde_json::from_slice(&body).map_err(|_| invalid())?;
    if cursor.version != CURSOR_VERSION
        || cursor.position < 0
        || cursor.upper.is_some_and(|upper| upper < cursor.position)
    {
        return Err(invalid());
    }
    if cursor.scope != scope || cursor.expires_at <= now {
        return Err(sync_reset_required());
    }
    Ok(cursor)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PresenceInput {
    #[serde(default)]
    activity: Option<Activity>,
    /// The conversation the activity is about (an address or UUID of a conversation the
    /// account is in): only accounts in it see the activity. DM 0.17; older services refuse
    /// the field, so clients send it once `GET /api/v1/contracts` announces
    /// `features.presence_activity`.
    #[serde(default)]
    conversation_id: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct DevicePath {
    device_id: String,
}

pub(super) async fn renew_presence(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(device): ApiPath<DevicePath>,
    ApiJson(input): ApiJson<PresenceInput>,
) -> AppResult<Json<PresenceLease>> {
    let conversation = match input.conversation_id.as_deref() {
        Some(value) => Some(activity_conversation(&state, &auth, value).await?),
        None => None,
    };
    state
        .store
        .renew_http_presence(
            &auth,
            &device.device_id,
            input.activity,
            conversation,
            state.settings.realtime.heartbeat_timeout,
            state.settings.realtime.activity_ttl,
        )
        .await
        .map(Json)
}

/// The conversation a device's activity is about: one the account is in. A conversation
/// it reads only as a custodian, or is only invited to, is not where it types.
async fn activity_conversation(
    state: &AppState,
    auth: &AuthContext,
    value: &str,
) -> AppResult<uuid::Uuid> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::invalid(
            "conversation_id is empty: it names the conversation the activity is about.",
        )
        .with_hint(ACTIVITY_CONVERSATION_HINT)
        .with_details(serde_json::json!({"field": "conversation_id"})));
    }
    let (id, access) = super::access::resolve_conversation_path(state, auth, value, false)
        .await
        .map_err(|error| named_field(error, "conversation_id", ACTIVITY_CONVERSATION_HINT))?;
    match access {
        ConversationAccess::Participant => Ok(id),
        ConversationAccess::Custodian => Err(AppError::forbidden(
            "read_only_view",
            "You see this conversation as the custodian of a Silicon in it, not as one of its members: a custodian's view is read only, so your activity (typing, recording…) cannot be about it.",
        )
        .with_hint("Report activity in conversations you are in, or renew the lease without conversation_id.")
        .with_details(serde_json::json!({"field": "conversation_id"}))),
        ConversationAccess::Invitee => Err(super::groups::invitation_pending()
            .with_details(serde_json::json!({"field": "conversation_id"}))),
    }
}

const ACTIVITY_CONVERSATION_HINT: &str = "Send the address or UUID of the conversation the activity happens in, one you are in (GET /api/v1/conversations, dm conversations list), or leave conversation_id out.";

/// A conversation named in a field that could not be resolved: the same code and words, the
/// field it came from, and what to do about that field.
pub(super) fn named_field(error: AppError, field: &str, hint: &str) -> AppError {
    if matches!(error, AppError::NotFound) {
        return AppError::not_found(format!(
            "{field} names no conversation visible to you: it does not exist, or you are not in it (DM does not say which)."
        ))
        .with_hint(hint)
        .with_details(serde_json::json!({"field": field}));
    }
    if error.hint().is_some() {
        error
            .with_hint(hint)
            .with_details(serde_json::json!({"field": field}))
    } else {
        error.with_details(serde_json::json!({"field": field}))
    }
}

pub(super) async fn close_presence(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(device): ApiPath<DevicePath>,
) -> AppResult<StatusCode> {
    state
        .store
        .close_http_presence(&auth, &device.device_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::{SyncCursor, decode_cursor, encode_cursor};

    #[test]
    fn cursor_is_signed_scoped_expiring_and_bound_to_its_scan() -> crate::AppResult<()> {
        let key = [7; 32];
        let cursor = SyncCursor {
            version: 2,
            scope: "actor-org-environment-generation".into(),
            position: 2,
            upper: Some(5),
            expires_at: 100,
        };
        let encoded = encode_cursor(&cursor, &key)?;
        let decoded = decode_cursor(&encoded, &key, &cursor.scope, 99)?;
        assert_eq!(decoded.position, 2);
        assert_eq!(decoded.upper, Some(5));
        assert_eq!(
            decode_cursor(&encoded, &key, "other", 99)
                .err()
                .map(|e| e.code()),
            Some("sync_reset_required")
        );
        assert_eq!(
            decode_cursor(&encoded, &key, &cursor.scope, 100)
                .err()
                .map(|e| e.code()),
            Some("sync_reset_required")
        );
        assert_eq!(
            decode_cursor(&encoded, &[8; 32], &cursor.scope, 99)
                .err()
                .map(|e| e.code()),
            Some("sync_reset_required"),
            "a cursor signed with another key (the IAM-era one) asks for a reset"
        );
        let tampered = format!("{encoded}x");
        assert!(decode_cursor(&tampered, &key, &cursor.scope, 99).is_err());
        Ok(())
    }
}
