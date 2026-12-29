//! Local API lifecycle accounting, negotiation, and compatibility discovery.
use crate::{AppResult, application::state::AppState, config::endpoints::DM_DOCS_URL};
use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse as _, Response},
};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicI64, Ordering},
    time::{Duration, Instant},
};

/// The HTTP contract this build speaks (`x-dm-contract-version`).
pub(crate) const HTTP_CONTRACT_VERSION: i32 = 4;

pub(super) fn is_retired_socket(path: &str) -> bool {
    matches!(path, "/api/v1/ws" | "/api/v1/ws/shared")
}

/// How updates reach clients: Ting when configured, otherwise `/api/v1/sync` (with a
/// long-poll), which works either way.
pub(super) fn delivery(state: &AppState) -> Value {
    let ting = state.settings.ting.base_url.as_ref();
    json!({
        "transport": if ting.is_some() { "ting" } else { "sync" },
        "ting_enabled": ting.is_some(),
        "ting_api_base_url": ting,
        "ting_notification_type": format!("{}.syncChanged", state.settings.accounts.app_id),
        "ting_receiver_sessions": {"protocol":"v1", "address_lifetime":"connection", "message_target":"account", "recovery":"dm_sync"},
        "enrolment": if ting.is_some() {
            format!("automatic on sign-in (User verification proof, scope {})", crate::infrastructure::ting_enrollment::SUBSCRIBE_SCOPE)
        } else { "none: Ting is not configured for this DM".to_owned() },
        "sync_path": "/api/v1/sync",
        "sync_long_poll_seconds": super::sync::MAX_WAIT_SECONDS,
        "listener_status_header": "x-dm-listeners",
        "presence_path": "/api/v1/presence/devices/{device_id}",
        "receipts_path": "/api/v1/conversations/{conversation_id}/messages/{message_id}/receipts",
        "dm_websocket_supported": false
    })
}

fn retirement_response(delivery: &Value) -> Response {
    (StatusCode::GONE, Json(json!({
        "error":{
            "code":"delivery_moved",
            "message":"DM WebSocket delivery has retired. Receive updates with GET /api/v1/sync?wait=30 (or through Ting where configured). Use DM HTTP routes for messages, receipts, and presence."
        },
        "delivery":delivery
    }))).into_response()
}

pub(super) async fn retired(State(state): State<AppState>) -> Response {
    retirement_response(&delivery(&state))
}

fn selected(request: &Request) -> Result<(&'static str, i32), &'static str> {
    let (family, current, header) = ("http", HTTP_CONTRACT_VERSION, "x-dm-contract-version");
    let mut values = request.headers().get_all(header).iter();
    let first = values.next();
    if values.next().is_some() {
        return Err("Provide exactly one contract version.");
    }
    if let Some(value) = first {
        let version = value.to_str().ok().and_then(|v| v.parse::<i32>().ok());
        if version != Some(current) {
            return Err(
                "Unsupported contract version. Read /api/v1/contracts for compatible versions.",
            );
        }
    }
    Ok((family, current))
}

pub(super) async fn negotiate(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if is_retired_socket(request.uri().path()) {
        return retired(State(state)).await;
    }
    if !request.uri().path().starts_with("/api/v1/") {
        return next.run(request).await;
    }
    let (family,version)=match selected(&request) {
        Ok(selected)=>selected,
        Err(message)=>return (StatusCode::NOT_ACCEPTABLE,Json(json!({"error":{"code":"unsupported_contract","message":message},"compatible":{"http":[HTTP_CONTRACT_VERSION]}}))).into_response(),
    };
    if !request.uri().path().ends_with("/contracts") {
        match admit(&state,family,version).await {
            Ok(true)=>{},
            Ok(false)=>return (StatusCode::GONE,Json(json!({"error":{"code":"contract_sunset","message":"This contract has been retired. Read /api/v1/contracts."}}))).into_response(),
            Err(error)=>return error.into_response(),
        }
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert("x-dm-contract-version", HeaderValue::from_static("4"));
    response
}

/// Requests this process has counted since it last wrote them to `contract_versions`. Every
/// request used to update that one row under its lock, which made it the service's
/// narrowest point; retirement only looks for a week without requests, so a minute is exact
/// enough. A process that stops loses at most that minute's count.
pub struct ContractUsage {
    every: Duration,
    pending: AtomicI64,
    /// When the row was last written, and whether the contract was still accepted then.
    written: tokio::sync::Mutex<Option<(Instant, bool)>>,
}

impl ContractUsage {
    /// Writes the count at most once per `every`.
    #[must_use]
    pub fn every(every: Duration) -> Self {
        Self {
            every,
            pending: AtomicI64::new(0),
            written: tokio::sync::Mutex::new(None),
        }
    }
}

impl Default for ContractUsage {
    fn default() -> Self {
        Self::every(Duration::from_secs(60))
    }
}

/// Counts a request and says whether its contract is still accepted, from what the last
/// write found. DM speaks one contract, so one count covers every request.
/// # Errors
/// Returns storage failures; the requests counted so far stay counted.
pub(crate) async fn admit(state: &AppState, family: &str, version: i32) -> AppResult<bool> {
    let usage = &state.contract_usage;
    usage.pending.fetch_add(1, Ordering::Relaxed);
    let mut written = usage.written.lock().await;
    if let Some((at, accepted)) = *written
        && at.elapsed() < usage.every
    {
        return Ok(accepted);
    }
    let requests = usage.pending.swap(0, Ordering::Relaxed);
    match record(state, family, version, requests).await {
        Ok(accepted) => {
            *written = Some((Instant::now(), accepted));
            Ok(accepted)
        }
        Err(error) => {
            usage.pending.fetch_add(requests, Ordering::Relaxed);
            Err(error)
        }
    }
}

/// Atomically records requests, or sunsets an already-deprecated unused contract.
async fn record(state: &AppState, family: &str, version: i32, requests: i64) -> AppResult<bool> {
    let mut tx = state.store.pool().begin().await?;
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM contract_versions WHERE family=$1 AND version=$2 FOR UPDATE",
    )
    .bind(family)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?;
    if status.as_deref() == Some("deprecated") {
        sqlx::query("UPDATE contract_versions SET status='sunset',sunset_at=clock_timestamp() WHERE family=$1 AND version=$2 AND GREATEST(COALESCE(last_request_at,introduced_at),deprecated_at)<=clock_timestamp()-INTERVAL '7 days'")
            .bind(family).bind(version).execute(&mut *tx).await?;
    }
    let changed=sqlx::query("UPDATE contract_versions SET requests=requests+$3,last_request_at=clock_timestamp() WHERE family=$1 AND version=$2 AND status!='sunset'")
        .bind(family).bind(version).bind(requests).execute(&mut *tx).await?.rows_affected();
    tx.commit().await?;
    Ok(changed == 1)
}

pub(super) async fn describe(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    // This also makes retirement progress when only discovery is requested.
    sqlx::query("UPDATE contract_versions SET status='sunset',sunset_at=clock_timestamp() WHERE status='deprecated' AND GREATEST(COALESCE(last_request_at,introduced_at),deprecated_at)<=clock_timestamp()-INTERVAL '7 days'").execute(state.store.pool()).await?;
    let rows: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT to_jsonb(c) FROM contract_versions c ORDER BY family,version")
            .fetch_all(state.store.pool())
            .await?;
    let mut contracts = json!({"service":"silicon-dm","service_version":env!("CARGO_PKG_VERSION"),"contracts":rows,"compatibility":[{"http":HTTP_CONTRACT_VERSION}],"identity":{"provider":"silicon-accounts","accounts_url":state.identity.issuer().await?,"app_id":state.settings.accounts.app_id,"bearer":"Silicon Accounts access token issued to the app","proof_scopes":crate::config::PROOF_SCOPES},"delivery":delivery(&state),"retired_routes":["/api/v1/ws","/api/v1/ws/shared","/api/v1/auth/*","/api/v1/iam","/api/v1/testing-environments*","/api/v1/delivery/authorization*","/api/v1/delivery/registration","/api/v1/telemetry"],"features":{"interface_guide":"/api/v1/interface-guide", "openapi":"/api/v1/openapi.yaml", "contacts":true, "chat_requests":true, "chat_invitations":{"path":"/api/v1/chat-invitations","recipients":["carbon_id","silicon_id","email"],"expires_after_days":14,"per_hour":20},"groups":{"minimum_client":"0.15.0","id_format":"g:{name-slug} (groups created before contract 4 keep a three-part id such as g:tos:product-design)","ids_immutable":true,"legacy_uuid_aliases":true,"owners":"co-equal","picture_field":"picture_url","permissions":{"field":"permissions","keys":["name","description","picture","invite"],"values":["everyone","owners"],"invite_members":"members who may invite besides the owners while invite is owners","new_groups":"everyone","changed_by":"owners (PATCH /api/v1/groups/{group_id})"},"invitations":"accept or decline","guide":format!("{DM_DOCS_URL}/start/groups/")},"accounts":{"actor_refs":"{type, id: current c:/si: id, uuid, display_name?, pfp_url?}","silicon_custodian":"a Silicon's account reference names its custodian (custodian: an account reference, one level deep)","custodians":"read their Silicons' conversations","custodian_delete":"DELETE /api/v1/conversations/{conversation_id}/messages/{message_id}?for=si:x deletes a message of a Silicon you look after (for is optional)","silicon_allow_list":"/api/v1/allow-list"},"reach":{"anyone_may_start":true,"since":"0.17.1","meaning":"anyone signed in to DM may start a conversation with any account, Carbon or Silicon, and invite any account to a group; an invitation waits for the invitee's answer, except a custodian's own Silicons, who join at once when their custodian invites them","first_contacts_per_hour":super::access::FIRST_CONTACTS_PER_HOUR,"allow_list":"GET, POST and DELETE /api/v1/allow-list answer as before, for older clients, but the list no longer limits anything","retired_codes":["contact_not_allowed"]},"speech":{"minimum_client":"0.17.0","enabled":state.speech.enabled(),"voices_path":"/api/v1/voices","message_field":"speech {script, voice?}","listen_path":"/api/v1/conversations/{conversation_id}/messages/{message_id}/speech","render_path":"/api/v1/speech","transcriptions_path":"/api/v1/speech/transcriptions"},"unread":{"summary_fields":["unread_count","last_read_message_id"],"bulk_receipts_path":"/api/v1/conversations/{conversation_id}/receipts","count_cap":crate::infrastructure::postgres::UNREAD_COUNT_CAP,"list_total":{"field":"unread","fields":["conversations","messages"],"where":"the first page of GET /api/v1/conversations (no cursor; ?for=si:x for a custodian's view)","conversations_counted":crate::infrastructure::postgres::UNREAD_TOTAL_CONVERSATIONS,"meaning":"conversations with an unread message and the unread messages in them (at most count_cap, shown as 999+), across the listed account's most recently active conversations_counted conversations"}},"drafts":{"minimum_client":"0.17.0","summary_field":"draft_version","meaning":"the listed account's draft version in the conversation, or null when it has none (GET …/draft would be 404)"},"routing":{"minimum_client":"0.17.0","message_field":"routed_to","meaning":"the routing address the sender gave (isi@si:handle), or null; recipient_id keeps its older meaning"},"conversation_events":{"minimum_client":"0.17.0","sync_query":"include=conversations","event_type":"conversation","fields":["event_id","sequence","type","conversation_id","change"],"changes":crate::domain::ConversationChange::ALL.map(crate::domain::ConversationChange::as_str),"read":{"change":"read","fields":["unread_count","last_read_message_id"],"meaning":"the account read messages in the conversation (on any of its devices, one by one or in bulk); the event carries its unread_count and last_read_message_id afterwards, so its other devices update their badges without reading the conversation"}},"presence_activity":{"minimum_client":"0.17.0","scope":"conversation","renew_field":"conversation_id","query":"conversation","meaning":"activity (typing, recording…) is about the conversation renew_presence names in conversation_id, and is shown only to accounts in it; GET /api/v1/presence/{account}?conversation=… answers activity about that conversation only, and without it never activity about a conversation the caller is not in"},"attachments":{"max_declared_bytes":crate::domain::MAX_ATTACHMENT_BYTES,"max_items":crate::domain::MAX_ATTACHMENTS,"voice_max_duration_milliseconds":crate::domain::MAX_VOICE_DURATION_MILLISECONDS,"uploads":"DM stores links only; files go to Silicon Briefcase (the website uploads them)"},"reactions":{"minimum_client":"0.18.0","path":"/api/v1/conversations/{conversation_id}/messages/{message_id}/reactions","add":"PUT {type: reaction.add, data: {emoji, image_url?, replace?}}","per_account":"any number of different emoji; replace: true makes the added one the account's only reaction on the message (for interfaces that show one reaction per person)","remove":"DELETE ?emoji=…","message_field":"reactions [{emoji, image_url?, count, accounts}]","emoji":"one Unicode emoji (any, skin tones, flags and ZWJ sequences included), or a custom emoji's :name:","max_per_message":crate::domain::emoji::MAX_REACTIONS_PER_MESSAGE,"delivery":"a reaction delivers its message again, as an edit does (Ting event message.updated)","notice":format!("the message's author also gets {}.reactionAdded when someone else adds an emoji (its data.text reads: Bo reacted 👍 to your message)", state.settings.accounts.app_id)},"custom_emojis":{"minimum_client":"0.18.0","path":"/api/v1/emojis","message_field":"custom_emojis [{name, image_url}]","in_text":":name:","name_format":"2 to 32 of a-z, 0-9 and _ (any case is taken, lowercased)","taken_names":"numbered: party, party1, party2…","max_per_account":crate::domain::emoji::MAX_CUSTOM_EMOJIS}},"policy":{"breaking_changes":"breaking wire changes require a coordinated client upgrade; contract 4 moved identity to Silicon Accounts; unsupported explicit HTTP versions are rejected","additive_changes":"optional fields only","sunset_after_idle_days":7,"deprecation_required":true},"docs":format!("{DM_DOCS_URL}/reference/contracts/")});
    // Set apart from the literal above, which is as deep as `json!` expands.
    contracts["features"]["stickers"] = json!({"minimum_client":"0.19.0","message_field":"sticker {id, pack_id, image_url, emoji?}","send":"POST …/messages {type: message.create, data: {sticker: {id}}}: a message of its own (reply_to_message_id and metadata may go with it), never edited","older_clients":"the picture is also the message's one attachment (attachment_details kind sticker)","added_path":"/api/v1/stickers","add":"PUT /api/v1/stickers/{pack_id}","remove":"DELETE /api/v1/stickers/{pack_id}","store_path":"/api/v1/sticker-packs","store_query":"q, mine, limit, offset","pack_path":"/api/v1/sticker-packs/{pack_id}","create":"POST /api/v1/sticker-packs {type: sticker_pack.create, data: {name, description?, published?, stickers: [{image_url, emoji?}]}}","visibility":"published packs are listed in the store; any pack is read and added by its id, so a sticker received leads to its pack","starter_packs":"an account's first GET /api/v1/stickers adds DM's starter packs","share_link":"link (the pack's page on the website)","max_per_pack":crate::domain::sticker::MAX_STICKERS_PER_PACK,"max_own_packs":crate::domain::sticker::MAX_OWN_STICKER_PACKS,"max_added_packs":crate::domain::sticker::MAX_ADDED_STICKER_PACKS});
    contracts["features"]["speech"]["listen_formats"] = json!({
        "default": "audio/wav",
        "?format=opus": "audio/ogg; codecs=opus, a tenth of the size (audio kept before DM compressed it is still audio/wav)"
    });
    contracts["features"]["pinned_conversations"] = json!({
        "minimum_client": "0.19.0",
        "query": "GET /api/v1/conversations?pinned=true",
        "field": "pinned",
        "pin": "PUT /api/v1/conversations/{conversation}/pin",
        "unpin": "DELETE /api/v1/conversations/{conversation}/pin",
        "many": true,
        "idempotency": "pin and unpin require Idempotency-Key"
    });
    contracts["features"]["message_pins"] = json!({
        "minimum_client": "0.20.0",
        "list": "/api/v1/conversations/{conversation}/pinned-messages",
        "message_field": "pinned (and pinned_at when true)",
        "pin": "PUT /api/v1/conversations/{conversation}/messages/{message}/pin",
        "unpin": "DELETE /api/v1/conversations/{conversation}/messages/{message}/pin",
        "many": true,
        "visible_to": "every participant in the conversation",
        "idempotency": "pin and unpin require Idempotency-Key",
        "delivery": "a pin change delivers the message again as an edit"
    });
    contracts["features"]["message_search"] = json!({
        "minimum_client": "0.19.0",
        "path": "/api/v1/search",
        "query": "q, conversation?, cursor?, limit?",
        "searches": ["message", "voice_transcript", "attachment URL and name", "GIF title and URL"],
        "result": "items are full Message objects, newest first"
    });
    contracts["features"]["media_index"] = json!({
        "minimum_client": "0.19.0",
        "path": "/api/v1/conversations/{conversation}/media",
        "query": "kind=all|files|audio|links, cursor?, limit?",
        "result": "items are full Message objects containing the requested media"
    });
    contracts["features"]["interface_context"] = json!({
        "minimum_client": "0.19.0",
        "message_fields": {"interface": "optional interface name", "interface_url": "optional HTTPS interface URL"},
        "empty": "both fields may be omitted or empty"
    });
    contracts["features"]["sync_updates"] = json!(true);
    Ok(Json(contracts))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negotiation_rejects_unsupported_and_duplicate_versions()
    -> Result<(), Box<dyn std::error::Error>> {
        let (path, header, good) = ("/api/v1/me", "x-dm-contract-version", "4");
        let req = Request::builder()
            .uri(path)
            .header(header, good)
            .body(axum::body::Body::empty())?;
        assert!(selected(&req).is_ok());
        let req = Request::builder()
            .uri(path)
            .header(header, "999")
            .body(axum::body::Body::empty())?;
        assert!(selected(&req).is_err());
        let req = Request::builder()
            .uri(path)
            .header(header, good)
            .header(header, good)
            .body(axum::body::Body::empty())?;
        assert!(selected(&req).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn retired_sockets_return_actionable_http_error_envelopes()
    -> Result<(), Box<dyn std::error::Error>> {
        use axum::{Router, body::Body, routing::get};
        use tower::ServiceExt as _;
        let delivery = json!({"sync_path": "/api/v1/sync", "dm_websocket_supported": false});
        for path in ["/api/v1/ws", "/api/v1/ws/shared"] {
            assert!(is_retired_socket(path));
            let delivery = delivery.clone();
            let router = Router::new()
                .route(
                    path,
                    get(move || async move { retirement_response(&delivery) }),
                )
                .layer(axum::middleware::from_fn(silicon_dm_protocol::responses));
            let response = router
                .oneshot(Request::builder().uri(path).body(Body::empty())?)
                .await?;
            assert_eq!(response.status(), StatusCode::GONE);
            assert!(!response.headers().contains_key("x-dm-protocol-version"));
            let body: Value = serde_json::from_slice(
                &axum::body::to_bytes(response.into_body(), 16 * 1024).await?,
            )?;
            assert_eq!(body["type"], "error");
            assert_eq!(body["data"]["error"]["code"], "delivery_moved");
            assert_eq!(body["data"]["delivery"]["sync_path"], "/api/v1/sync");
            assert_eq!(body["data"]["delivery"]["dm_websocket_supported"], false);
        }
        assert!(!is_retired_socket("/api/v1/sync"));
        Ok(())
    }
}
