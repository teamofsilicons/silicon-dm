//! The typed client against a local fixture: credentials, contract header, custodian and
//! allow-list routes, sync with long-poll, errors with hints, and Ting reference hydration.
use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::any,
};
use serde_json::{Value, json};
use silicon_dm_client::{
    Activity, Client, SyncRequest,
    ting::{HydratedTingItem, TingItem, TingReceiverContext, TingRejection},
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone)]
struct Seen {
    method: String,
    path: String,
    query: Option<String>,
    headers: axum::http::HeaderMap,
    body: Value,
}
type Requests = Arc<Mutex<Vec<Seen>>>;

struct Fixture {
    base: String,
    requests: Requests,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Fixture {
    async fn new() -> Result<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let router = Router::new()
            .route("/{*path}", any(handler))
            .with_state(requests.clone());
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Self {
            base,
            requests,
            task,
        })
    }
    fn client(&self) -> Result<Client> {
        Ok(Client::new(&self.base)?.with_token("access-jwt"))
    }
    fn seen(&self) -> Vec<Seen> {
        self.requests.lock().map(|r| r.clone()).unwrap_or_default()
    }
}

fn account(kind: &str, id: &str, uuid: &str) -> Value {
    json!({"type":kind,"id":id,"uuid":uuid})
}

fn delivery() -> Value {
    json!({"transport":"sync","ting_enabled":false,"sync_path":"/v1/sync","sync_long_poll_seconds":30,"dm_websocket_supported":false})
}

async fn handler(State(requests): State<Requests>, request: Request) -> Response {
    let method = request.method().to_string();
    let path = request.uri().path().to_owned();
    let query = request.uri().query().map(str::to_owned);
    let headers = request.headers().clone();
    let body = to_bytes(request.into_body(), 1024 * 1024)
        .await
        .unwrap_or_default();
    if let Ok(mut seen) = requests.lock() {
        seen.push(Seen {
            method: method.clone(),
            path: path.clone(),
            query: query.clone(),
            headers,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
        });
    }
    let value = match path.as_str() {
        "/v1/accounts" => {
            json!({"app_id":"dm","accounts_url":"https://accounts.teamofsilicons.com",
            "api_base_url":"https://backend.dm.teamofsilicons.com/v1","contract_version":4,
            "sign_in":{"device_flow":true},"proof_scopes":["dm.messages.read"],"delivery":delivery()})
        }
        "/v1/me" => {
            json!({"account":account("silicon","si:cos","K1E"),"custodian":account("carbon","c:ada","Ada"),
            "custodian_of":[],"scopes":[],"via_app":null,"delivery":delivery()})
        }
        "/v1/allow-list" => {
            json!({"silicon":account("silicon","si:cos","K1E"),"items":[{"account":account("carbon","c:bob","B0b"),
                "added_by":account("carbon","c:ada","Ada"),"added_at":"2026-10-10T10:00:00Z"}]})
        }
        "/v1/conversations" => json!({"items":[
            {"id":"c:ada::si:cos","participants":[account("carbon","c:ada","Ada"),
                {"type":"silicon","id":"si:cos","uuid":"K1E","custodian":account("carbon","c:ada","Ada")}],
             "visible_to_custodians":[account("carbon","c:ada","Ada")],"last_message":null,"last_message_status":null,
             "created_at":"2026-10-10T10:00:00Z","updated_at":"2026-10-10T10:00:00Z"},
            {"id":"g:design","participants":[],"group":{"name":"Design","description":"","owners":[account("carbon","c:ada","Ada")]},
             "last_message":null,"created_at":"2026-10-10T10:00:00Z","updated_at":"2026-10-10T10:00:00Z"}],"next_cursor":null}),
        "/v1/groups/g:design/owners" => json!({"name":"Design","description":"","version":3,
            "owners":[account("carbon","c:ada","Ada"),account("carbon","c:bob","B0b")],"members":[],"pending_invitations":[]}),
        "/v1/groups/g:design/leave" | "/v1/groups/g:design/decline" => {
            return StatusCode::NO_CONTENT.into_response();
        }
        "/v1/invitations" => {
            json!({"items":[{"conversation_id":"g:design","name":"Design","description":"",
            "invitee":account("silicon","si:cos","K1E"),"owners":[account("carbon","c:ada","Ada")]}]})
        }
        "/v1/sync" => {
            if query
                .as_deref()
                .is_some_and(|q| q.contains("cursor=expired"))
            {
                return failure(
                    StatusCode::CONFLICT,
                    "sync_reset_required",
                    Some("Get a reset cursor."),
                );
            }
            if query
                .as_deref()
                .is_some_and(|q| q.contains("include=conversations"))
            {
                json!({"events":[{"event_id":"0199f2a1-5d0e-7c11-9a43-0c6f9b8e2d11","sequence":7,
                    "type":"conversation","conversation_id":"g:design","change":"renamed"}],
                    "cursor":"durable-resume-cursor","has_more":false,"upper_sequence":7})
            } else {
                json!({"events":[],"cursor":"durable-resume-cursor","has_more":false,"upper_sequence":7})
            }
        }
        "/v1/conversations/g:design" => json!({"id":"g:design","participants":[],
            "group":{"name":"Design","description":"","owners":[account("carbon","c:ada","Ada")]},
            "last_message":null,"unread_count":2,"last_read_message_id":"00a","draft_version":4,
            "created_at":"2026-10-10T10:00:00Z","updated_at":"2026-10-10T10:00:00Z"}),
        path if path.starts_with("/v1/presence/devices/") => {
            if method == "DELETE" {
                return StatusCode::NO_CONTENT.into_response();
            }
            json!({"presence":{"member_id":"si:cos","member_uuid":"K1E","availability":"online","activity":"typing","last_seen_at":null},
                "lease_expires_at":"2026-10-10T10:02:00Z","activity_expires_at":"2026-10-10T10:00:10Z",
                "conversation_id":"c:ada::si:cos"})
        }
        "/v1/presence/c%3Aada" => {
            json!({"member_id":"c:ada","member_uuid":"a8K","availability":"online","activity":"typing","last_seen_at":null})
        }
        "/v1/conversations/g:design/presence" => json!({"items":[
            {"member_id":"c:ada","member_uuid":"a8K","availability":"online","activity":null,"last_seen_at":null},
            {"member_id":"si:cos","member_uuid":"K1E","availability":"online","activity":"typing","last_seen_at":null}]}),
        "/v1/memberships/check" => json!({"account_uuid":"a8K","items":[
            {"asked":"g:design","member":true,"conversation_id":"g:design",
                "conversation_uuid":"0199c0de-7d2a-7000-8000-00000000d351","is_group":true,"name":"Design"},
            {"asked":"g:other","member":false}]}),
        "/v1/groups/g:design" => json!({"id":"g:design","participants":[],"last_message":null,
            "group":{"name":"Design","description":"","version":3,"owners":[account("carbon","c:ada","Ada")],
                "members":[{"type":"carbon","id":"c:ada","uuid":"a8K","joined_at":"2026-10-10T10:00:00Z"}],
                "pending_invitations":[{"type":"carbon","id":"c:bob","invited_at":"2026-10-11T10:00:00Z",
                    "invited_by":{"type":"carbon","id":"c:ada","uuid":"a8K"}}]},
            "created_at":"2026-10-10T10:00:00Z","updated_at":"2026-10-10T10:00:00Z"}),
        "/v1/messages" => {
            return failure(
                StatusCode::FORBIDDEN,
                "custodian_read_only",
                Some("You read si:other's conversation as its custodian; write in one you are in."),
            );
        }
        "/v1/conversations/c:ada::si:cos/messages/000" => {
            json!({"message-id":"000","conversation_id":"c:ada::si:cos",
            "sender":account("carbon","c:ada","Ada"),"recipient_id":"deliberate@si:cos","routed_to":"deliberate@si:cos",
            "message":null,"attachments":[],
            "created_at":"2026-10-10T10:00:00Z","deleted_at":"2026-10-10T10:01:00Z"})
        }
        "/v1/conversations/c:ada::si:cos/messages/001" => {
            return failure(StatusCode::NOT_FOUND, "not_found", None);
        }
        "/v1/conversations/c:ada::si:cos/messages/002" => {
            return failure(
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
                None,
            );
        }
        _ => return failure(StatusCode::NOT_FOUND, "not_found", None),
    };
    Json(json!({"type":"fixture","data":value})).into_response()
}

fn failure(status: StatusCode, code: &str, hint: Option<&str>) -> Response {
    let mut error = json!({"code":code,"message":"fixture error"});
    if let Some(hint) = hint {
        error["hint"] = json!(hint);
    }
    (status, Json(json!({"type":"error","data":{"error":error}}))).into_response()
}

#[tokio::test]
async fn requests_carry_the_bearer_or_proof_and_contract_4_and_discovery_carries_none() -> Result {
    let fixture = Fixture::new().await?;
    let discovery = fixture.client()?.accounts().await?;
    assert_eq!(discovery.app_id, "dm");
    assert_eq!(discovery.contract_version, 4);
    let me = fixture.client()?.me().await?;
    assert_eq!(me.account.uuid.as_deref(), Some("K1E"));
    assert_eq!(me.custodian.and_then(|c| c.uuid).as_deref(), Some("Ada"));
    // The retired telemetry switch is accepted and changes nothing.
    #[allow(deprecated)]
    let opted_in = Client::new(&fixture.base)?.with_telemetry(true);
    opted_in.with_proof("sap_fixture-proof").me().await?;
    let seen = fixture.seen();
    assert!(
        seen[0].headers.get("authorization").is_none(),
        "discovery sends no credential"
    );
    assert_eq!(seen[1].headers["authorization"], "Bearer access-jwt");
    assert_eq!(seen[2].headers["authorization"], "Proof sap_fixture-proof");
    for request in &seen {
        assert_eq!(request.headers["x-dm-contract-version"], "4");
        assert!(request.headers.get("x-org-id").is_none());
        assert_eq!(request.headers["x-dm-telemetry"], "off");
        assert!(request.headers.get("x-dm-source").is_none());
    }
    Ok(())
}

#[tokio::test]
async fn who_is_in_a_conversation_since_when_and_there_now() -> Result {
    let fixture = Fixture::new().await?;
    // Another app asks for itself, with its App verification proof.
    let answer = Client::new(&fixture.base)?
        .with_proof("sap_app-proof")
        .check_memberships("a8K", &["g:design", "g:other"])
        .await?;
    assert_eq!(answer.account_uuid, "a8K");
    assert!(answer.items[0].member);
    assert_eq!(answer.items[0].name.as_deref(), Some("Design"));
    assert!(answer.items[0].conversation_uuid.is_some());
    assert!(!answer.items[1].member);
    assert_eq!(answer.items[1].conversation_uuid, None);
    let asked = &fixture.seen()[0];
    assert_eq!(asked.method, "POST");
    assert_eq!(asked.headers["authorization"], "Proof sap_app-proof");
    assert!(asked.headers.get("idempotency-key").is_none());
    assert_eq!(asked.body["type"], "memberships.check");
    assert_eq!(
        asked.body["data"],
        json!({"account_uuid":"a8K","conversations":["g:design","g:other"]})
    );

    let client = fixture.client()?;
    let there = client.conversation_presence("g:design").await?;
    assert_eq!(there.items.len(), 2);
    assert!(matches!(there.items[1].activity, Some(Activity::Typing)));
    let group = client.group("g:design").await?.group.ok_or("no group")?;
    let members = group.members.ok_or("no members")?;
    assert_eq!(
        members[0].joined_at.as_deref(),
        Some("2026-10-10T10:00:00Z")
    );
    assert!(members[0].invited_by.is_none());
    let invitees = group.pending_invitations.ok_or("no invitations")?;
    assert_eq!(
        invitees[0].invited_by.as_ref().map(|by| by.id.as_str()),
        Some("c:ada")
    );
    assert!(invitees[0].invited_at.is_some());
    Ok(())
}

#[tokio::test]
async fn custodian_allow_list_group_and_invitation_routes_use_their_contract() -> Result {
    let fixture = Fixture::new().await?;
    let client = fixture.client()?;
    let conversations = client
        .conversations_for(&Default::default(), Some("si:cos"))
        .await?;
    assert_eq!(conversations.items[0].visible_to_custodians[0].id, "c:ada");
    // A Silicon names its custodian (DM 0.17); a Carbon has none.
    let participants = &conversations.items[0].participants;
    assert_eq!(
        participants[1]
            .custodian
            .as_ref()
            .map(|custodian| custodian.id.as_str()),
        Some("c:ada")
    );
    assert!(participants[0].custodian.is_none());
    let groups = client.groups(&Default::default()).await?;
    assert_eq!(groups.items.len(), 1);
    let list = client.allow(&["c:bob".into()], Some("si:cos")).await?;
    assert_eq!(list.items[0].account.uuid.as_deref(), Some("B0b"));
    assert_eq!(
        list.items[0].added_by.as_ref().map(|a| a.id.as_str()),
        Some("c:ada")
    );
    let owners = client
        .add_group_owners("g:design", &["c:bob".into()], "owner-key")
        .await?;
    assert_eq!(owners.owners.len(), 2);
    assert_eq!(owners.version, Some(3));
    client.leave_group("g:design").await?;
    client
        .decline_invitation("g:design", Some("si:cos"))
        .await?;
    let invitations = client.invitations(None).await?;
    assert_eq!(invitations.items[0].invitee.id, "si:cos");
    let seen = fixture.seen();
    assert_eq!(seen[0].query.as_deref(), Some("for=si%3Acos"));
    assert_eq!(
        (seen[2].method.as_str(), seen[2].query.as_deref()),
        ("POST", Some("for=si%3Acos"))
    );
    assert_eq!(
        seen[2].body,
        json!({"type":"allow_list_add","data":{"account_ids":["c:bob"]}})
    );
    assert_eq!(seen[3].headers["idempotency-key"], "owner-key");
    assert_eq!(seen[3].body["type"], "add_group_owners");
    assert_eq!(seen[4].path, "/v1/groups/g:design/leave");
    assert_eq!(seen[5].query.as_deref(), Some("for=si%3Acos"));
    Ok(())
}

#[tokio::test]
async fn sync_long_polls_and_errors_keep_code_message_and_hint() -> Result {
    let fixture = Fixture::new().await?;
    let client = fixture.client()?;
    let page = client
        .sync(&SyncRequest {
            cursor: Some("c".into()),
            limit: Some(10),
            reset: false,
            wait: Some(30),
            include: None,
        })
        .await?;
    assert_eq!(page.cursor, "durable-resume-cursor");
    assert_eq!(
        fixture.seen()[0].query.as_deref(),
        Some("cursor=c&limit=10&wait=30"),
        "without include, nothing extra is asked for"
    );
    let with_conversations = client
        .sync(&SyncRequest {
            cursor: Some("c".into()),
            include: Some(silicon_dm_client::SYNC_INCLUDE_CONVERSATIONS.to_owned()),
            ..SyncRequest::default()
        })
        .await?;
    assert_eq!(
        fixture.seen()[1].query.as_deref(),
        Some("cursor=c&include=conversations")
    );
    let event = &with_conversations.events[0];
    assert_eq!(event.kind, silicon_dm_client::SyncEventKind::Conversation);
    assert_eq!(event.change.as_deref(), Some("renamed"));
    assert_eq!(
        event.message_id, "",
        "a conversation event names no message"
    );
    let summary = client.conversation("g:design", None).await?;
    assert_eq!(summary.draft_version, Some(4));
    assert_eq!(summary.unread_count, Some(2));
    let reset = client
        .sync(&SyncRequest {
            cursor: Some("expired".into()),
            ..SyncRequest::default()
        })
        .await
        .err()
        .ok_or("expected a reset")?;
    assert!(reset.sync_reset_required());
    assert_eq!(reset.hint(), Some("Get a reset cursor."));
    assert!(
        client
            .sync(&SyncRequest {
                wait: Some(241),
                ..SyncRequest::default()
            })
            .await
            .is_err()
    );
    let refused = client
        .send_to_recipient(
            &silicon_dm_client::MessageCreate {
                recipient_id: Some("si:other".into()),
                text: Some("hello".into()),
                ..Default::default()
            },
            "send-key",
        )
        .await
        .err()
        .ok_or("expected a refusal")?;
    assert_eq!(
        (refused.code(), refused.status()),
        ("custodian_read_only", Some(403))
    );
    assert!(refused.hint().is_some_and(|h| h.contains("custodian")));
    let lease = client
        .renew_presence("device 1", Some(Activity::Typing))
        .await?;
    assert_eq!(lease.presence.member_uuid.as_deref(), Some("K1E"));
    client.close_presence("device 1").await?;
    assert!(
        fixture
            .seen()
            .iter()
            .any(|s| s.path == "/v1/presence/devices/device%201")
    );
    // Activity about one conversation: the lease names it, and so does a read of it.
    let scoped = client
        .renew_presence_in("device 1", Some(Activity::Typing), Some("c:ada::si:cos"))
        .await?;
    assert_eq!(scoped.conversation_id.as_deref(), Some("c:ada::si:cos"));
    let presence = client
        .presence_in("c:ada", Some("c:ada::si:cos"), Some("si:cos"))
        .await?;
    assert!(matches!(presence.activity, Some(Activity::Typing)));
    let seen = fixture.seen();
    let renewal = seen
        .iter()
        .rev()
        .find(|s| s.method == "PUT")
        .ok_or("no renewal")?;
    assert_eq!(renewal.body["data"]["conversation_id"], "c:ada::si:cos");
    assert_eq!(renewal.body["data"]["activity"], "typing");
    let unscoped = seen
        .iter()
        .find(|s| s.method == "PUT")
        .ok_or("no first renewal")?;
    assert!(
        unscoped.body["data"].get("conversation_id").is_none(),
        "an older service refuses the field, so it is sent only when asked: {}",
        unscoped.body
    );
    let read = seen
        .iter()
        .find(|s| s.path == "/v1/presence/c%3Aada")
        .ok_or("no presence read")?;
    assert_eq!(
        read.query.as_deref(),
        Some("conversation=c%3Aada%3A%3Asi%3Acos&for=si%3Acos")
    );
    Ok(())
}

fn reference(message: &str, key: &str) -> Value {
    json!({"id":format!("ting_{message}"),"type":"dm.sync.changed","key":key,"metadata":{},
        "data":{"schema_version":2,"event":"message.created","conversation_id":"c:ada::si:cos","message_id":message,
            "delivery_id":key,"delivery_sequence":1}})
}

#[tokio::test]
async fn ting_references_hydrate_through_http_without_acknowledging_anything() -> Result {
    let fixture = Fixture::new().await?;
    let client = fixture.client()?;
    let me = client.me().await?;
    let receiver = TingReceiverContext::for_account("dm", &me).ok_or("uuid")?;
    let keys = [
        "00000000-0000-4000-8000-000000000001",
        "00000000-0000-4000-8000-000000000002",
        "00000000-0000-4000-8000-000000000003",
    ];
    let mut legacy = reference("000", keys[0]);
    legacy["data"]["org_id"] = json!("tos");
    let batch = json!({"tings":[reference("000", keys[0]),reference("001", keys[1]),reference("002", keys[2]),
        {"id":"other","type":"remind.sync.changed"},legacy]});
    let items = client
        .hydrate_ting_batch(&serde_json::to_vec(&batch)?, &receiver)
        .await?;
    assert!(
        matches!(&items[0], HydratedTingItem::Message { message, .. } if message.deleted_at.is_some()
            && message.routed_to.as_deref() == Some("deliberate@si:cos"))
    );
    assert!(matches!(items[1], HydratedTingItem::Inaccessible { .. }));
    assert!(matches!(&items[2], HydratedTingItem::Failed { error, .. } if error.retryable()));
    assert!(matches!(
        items[3],
        HydratedTingItem::Skipped(TingItem::Unrelated { index: 3 })
    ));
    assert!(matches!(
        items[4],
        HydratedTingItem::Skipped(TingItem::Rejected {
            reason: TingRejection::LegacyReference,
            ..
        })
    ));
    // Only reads: nothing was marked delivered or read.
    assert!(fixture.seen().iter().all(|s| s.method == "GET"));
    Ok(())
}
