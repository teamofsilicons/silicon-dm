//! Optional invalidations. No activity, names or invitation contents go into a cursor.
//! Compare the caller's current view even after a reconnect or a lost notification.
use serde::Serialize;
use uuid::Uuid;

use crate::{
    AppResult,
    application::{auth::AuthContext, state::AppState},
};

#[derive(Serialize)]
pub(super) struct Updates {
    invitations: String,
    requests: String,
    presence: String,
    #[serde(skip)]
    pub peers: Vec<String>,
}

impl Updates {
    pub fn stamp(&self) -> String {
        format!("{}.{}.{}", self.invitations, self.requests, self.presence)
    }
}

pub(super) async fn snapshot(
    state: &AppState,
    auth: &AuthContext,
    watch: Option<Uuid>,
) -> AppResult<Updates> {
    let viewer = auth.actor.id.as_str();
    let key = state
        .settings
        .data_key
        .derive("silicon-dm sync invalidation v1");
    let stamp = |part: &str, values: &[String]| {
        let mut hash = blake3::Hasher::new_keyed(&key);
        for value in [part, viewer]
            .into_iter()
            .chain(values.iter().map(String::as_str))
        {
            hash.update(value.as_bytes()).update(&[0]);
        }
        hash.finalize().to_hex()[..32].to_owned()
    };
    // Email invitations require a fresh verified address from Accounts. Their
    // regular list refresh remains the authority; never match by an old address.
    let (invitations, requests): (Vec<String>, Vec<String>) = sqlx::query_as(
        "SELECT ARRAY(SELECT id::text FROM chat_invitations WHERE recipient_uuid=$1
            AND status='pending' AND expires_at>now() ORDER BY id),
         ARRAY(SELECT r.id::text FROM chat_requests r JOIN accounts a ON a.uuid=r.sender
            WHERE r.recipient=$1 AND r.status='pending' AND a.status='active' ORDER BY r.id)",
    )
    .bind(viewer)
    .fetch_one(state.store.pool())
    .await?;
    let mut peers = Vec::new();
    let mut visible = Vec::new();
    if let Some(id) = watch {
        // Both memberships must still hold in the snapshot that reads the leases.
        let rows:Vec<(String,bool,Option<String>)> = sqlx::query_as(
            "SELECT p.actor_id, count(l.device_id)>0,
                (array_agg(l.activity::text ORDER BY l.heartbeat_at DESC)
                 FILTER (WHERE l.activity_conversation_id=$1 AND l.activity_expires_at>now()))[1]
             FROM effective_conversation_participants p
             LEFT JOIN client_presence_leases l ON l.actor_id=p.actor_id AND l.actor_kind=p.actor_kind
                AND l.disconnected_at IS NULL AND l.lease_expires_at>now()
             WHERE p.conversation_id=$1 AND p.actor_id<>$2
                AND EXISTS (SELECT FROM effective_conversation_participants mine
                    WHERE mine.conversation_id=$1 AND mine.actor_id=$2)
             GROUP BY p.actor_id ORDER BY p.actor_id"
        ).bind(id).bind(viewer).fetch_all(state.store.pool()).await?;
        visible.push(id.to_string());
        for (peer, online, activity) in rows {
            visible.push(format!("{peer}:{online}:{}", activity.unwrap_or_default()));
            peers.push(peer);
        }
    }
    Ok(Updates {
        invitations: stamp("invitations", &invitations),
        requests: stamp("requests", &requests),
        presence: stamp("presence", &visible),
        peers,
    })
}
