//! Public wire types of DM's HTTP contract 4, independent of the server implementation.
//!
//! Accounts are Silicon Accounts accounts: a Carbon (`c:handle`) or a Silicon (`si:handle`).
//! Responses name them as [`Actor`] `{type, id, uuid, display_name?, pfp_url?}` where `id` is
//! the account's current public id and `uuid` its permanent key. Store the uuid, show the id.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    #[serde(rename = "message-id")]
    pub message_id: String,
    pub sender: Actor,
    pub content: Option<ReplyContent>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplyContent {
    pub message: Option<String>,
    pub attachments: Vec<String>,
    pub voice_transcript: Option<String>,
}

/// JSON object that is preserved with every message and draft.
pub type Metadata = Map<String, Value>;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    Carbon,
    Silicon,
}
impl ActorType {
    /// `"carbon"` or `"silicon"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Carbon => "carbon",
            Self::Silicon => "silicon",
        }
    }
    /// The kind a public id names: `c:` is a Carbon, `si:` a Silicon (an ISI prefix such as
    /// `deliberate@si:cos` is allowed). Anything else (a uuid, a group, a conversation) is `None`.
    pub fn of_id(id: &str) -> Option<Self> {
        let base = id.rsplit_once('@').map_or(id, |(_, base)| base);
        if base.contains("::") {
            None
        } else if base.starts_with("c:") {
            Some(Self::Carbon)
        } else if base.starts_with("si:") {
            Some(Self::Silicon)
        } else {
            None
        }
    }
}

/// An account as DM names it in responses.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Actor {
    #[serde(rename = "type")]
    pub actor_type: ActorType,
    /// The current public id (`c:ada`, `si:scout`); the uuid for a deleted account; the stored
    /// id for an identity from before Silicon Accounts that was never linked to an account.
    pub id: String,
    /// The permanent Silicon Accounts 128-bit UUID (canonical lowercase `UUIDv4`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pfp_url: Option<String>,
    /// The account was deleted; its messages stay.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// An identity from before Silicon Accounts that was never linked to an account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}
impl Actor {
    pub fn new(actor_type: ActorType, id: impl Into<String>) -> Self {
        Self {
            actor_type,
            id: id.into(),
            uuid: None,
            display_name: None,
            pfp_url: None,
            deleted: false,
            legacy: false,
        }
    }
    pub fn with_uuid(mut self, uuid: impl Into<String>) -> Self {
        self.uuid = Some(uuid.into());
        self
    }
    /// Whether two references name the same account: by uuid when both carry one (uuids
    /// are compared exactly), else by kind and current id.
    pub fn same_account(&self, other: &Self) -> bool {
        match (&self.uuid, &other.uuid) {
            (Some(a), Some(b)) => a == b,
            _ => self.actor_type == other.actor_type && self.id == other.id,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Attachment {
    pub permanent_url: url::Url,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Pixel width of an image or video; always paired with `height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Pixel height of an image or video; always paired with `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Playback duration of a video or audio file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_milliseconds: Option<u64>,
}
impl Attachment {
    pub fn link(permanent_url: url::Url) -> Self {
        Self {
            permanent_url,
            name: None,
            content_type: None,
            size: None,
            width: None,
            height: None,
            duration_milliseconds: None,
        }
    }
    /// A bare link on the wire when nothing else is known, else the full object.
    fn wire(&self) -> Value {
        if self.name.is_none()
            && self.content_type.is_none()
            && self.size.is_none()
            && self.width.is_none()
            && self.height.is_none()
            && self.duration_milliseconds.is_none()
        {
            Value::String(self.permanent_url.to_string())
        } else {
            serde_json::to_value(self)
                .unwrap_or_else(|_| Value::String(self.permanent_url.to_string()))
        }
    }
}
/// One `media` entry: the item's fields with its link under `url`, plus its kind.
fn media_entry(item: &impl Serialize, link_field: &str, kind: &str) -> Value {
    let mut entry = serde_json::to_value(item).unwrap_or(Value::Null);
    if let Some(object) = entry.as_object_mut() {
        if let Some(url) = object.remove(link_field) {
            object.insert("url".to_owned(), url);
        }
        object.retain(|_, v| !v.is_null());
        object.insert("kind".to_owned(), Value::String(kind.to_owned()));
    }
    entry
}
impl<'de> Deserialize<'de> for Attachment {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Details {
            permanent_url: url::Url,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            content_type: Option<String>,
            #[serde(default)]
            size: Option<u64>,
            #[serde(default)]
            width: Option<u32>,
            #[serde(default)]
            height: Option<u32>,
            #[serde(default)]
            duration_milliseconds: Option<u64>,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Input {
            Link(url::Url),
            Details(Details),
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::Link(permanent_url) => Self::link(permanent_url),
            Input::Details(d) => Self {
                permanent_url: d.permanent_url,
                name: d.name,
                content_type: d.content_type,
                size: d.size,
                width: d.width,
                height: d.height,
                duration_milliseconds: d.duration_milliseconds,
            },
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceAttachment {
    #[serde(flatten)]
    pub attachment: Attachment,
    /// Required for writes; historical server records can contain null.
    pub duration_milliseconds: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Gif {
    pub provider_id: String,
    pub url: url::Url,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<url::Url>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}
#[derive(Clone, Debug, Default)]
pub struct MessageCreate {
    /// Optional routing address of your own, `isi@si:you`.
    pub sender_id: Option<String>,
    /// For `POST /messages`: the account, group or conversation to send to. Inside a
    /// conversation: an optional routing address such as `deliberate@si:cos`.
    pub recipient_id: Option<String>,
    pub text: Option<String>,
    pub attachments: Vec<Attachment>,
    pub voice: Option<VoiceAttachment>,
    pub voice_transcript: Option<String>,
    pub gif: Option<Gif>,
    pub metadata: Metadata,
    pub reply_to_message_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(remote = "MessageCreate")]
struct MessageCreateWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "message", alias = "text")]
    pub text: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_transcript: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<String>,
}
impl<'de> Deserialize<'de> for MessageCreate {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(deserializer)?;
        if let Some(reply) = value.get("reply").filter(|r| !r.is_null()) {
            let id = reply
                .get("message-id")
                .and_then(Value::as_str)
                .ok_or_else(|| serde::de::Error::custom("reply requires message-id"))?
                .to_owned();
            value["reply_to_message_id"] = Value::String(id);
        }
        // A server message describes each link in `media`; read attachments from it.
        if let Some(media) = value.get("media").and_then(Value::as_array) {
            let attachments = media
                .iter()
                .map(|entry| {
                    let mut entry = entry.clone();
                    if let Some(object) = entry.as_object_mut()
                        && let Some(url) = object.remove("url")
                    {
                        object.insert("permanent_url".to_owned(), url);
                    }
                    entry
                })
                .collect();
            value["attachments"] = Value::Array(attachments);
        }
        MessageCreateWire::deserialize(value).map_err(serde::de::Error::custom)
    }
}
impl Serialize for MessageCreate {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut attachments = self
            .attachments
            .iter()
            .map(Attachment::wire)
            .collect::<Vec<_>>();
        if let Some(voice) = &self.voice {
            attachments.push(voice.attachment.wire());
        }
        if let Some(gif) = &self.gif {
            attachments.push(Value::String(gif.url.to_string()));
        }
        let mut value = serde_json::json!({"message":self.text.as_deref().unwrap_or(""),"attachments":attachments,"voice_transcript":self.voice_transcript,"reply":self.reply_to_message_id.as_ref().map(|id|serde_json::json!({"message-id":id}))});
        if let Some(id) = &self.sender_id {
            value["sender_id"] = Value::String(id.clone());
        }
        if let Some(id) = &self.recipient_id {
            value["recipient_id"] = Value::String(id.clone());
        }
        value.serialize(serializer)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Waiting,
    #[default]
    Sent,
    Delivered,
    Read,
    Failed,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Delivered,
    Read,
}
#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub sender: Actor,
    pub sequence: i64,
    pub status: MessageStatus,
    pub content: MessageCreate,
    pub reply: Option<Reply>,
    pub created_at: String,
    pub delivered_at: Option<String>,
    pub read_at: Option<String>,
    pub failure_reason: Option<String>,
    pub bundle: Option<BundleRef>,
    pub history: Vec<Value>,
    pub updated_at: Option<String>,
    pub deleted_at: Option<String>,
    /// The app that sent the message for its sender with a User verification proof (for
    /// example `interface`); `None` when the sender sent it itself.
    pub via_app: Option<String>,
}
#[derive(Deserialize)]
#[serde(remote = "Message")]
struct MessageWire {
    #[serde(rename = "message-id", alias = "id")]
    pub id: String,
    pub conversation_id: String,
    pub sender: Actor,
    #[serde(default, skip_serializing)]
    pub sequence: i64,
    #[serde(default, skip_serializing)]
    pub status: MessageStatus,
    #[serde(flatten)]
    pub content: MessageCreate,
    #[serde(default)]
    pub reply: Option<Reply>,
    pub created_at: String,
    #[serde(default)]
    pub delivered_at: Option<String>,
    #[serde(default)]
    pub read_at: Option<String>,
    #[serde(default)]
    pub failure_reason: Option<String>,
    #[serde(default)]
    pub bundle: Option<BundleRef>,
    #[serde(default)]
    pub history: Vec<Value>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub deleted_at: Option<String>,
    #[serde(default)]
    pub via_app: Option<String>,
}
impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut message = MessageWire::deserialize(deserializer)?;
        if let Some(sequence) = silicon_dm_protocol::message_sequence(&message.id) {
            message.sequence = sequence;
        }
        if message.read_at.is_some() {
            message.status = MessageStatus::Read;
        } else if message.delivered_at.is_some() {
            message.status = MessageStatus::Delivered;
        }
        if let Some(reply) = &message.reply {
            message.content.reply_to_message_id = Some(reply.message_id.clone());
        }
        Ok(message)
    }
}
impl Serialize for Message {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut attachments = self
            .content
            .attachments
            .iter()
            .map(|a| a.permanent_url.to_string())
            .collect::<Vec<_>>();
        let mut media = self
            .content
            .attachments
            .iter()
            .map(|a| media_entry(a, "permanent_url", "attachment"))
            .collect::<Vec<_>>();
        if let Some(voice) = &self.content.voice {
            attachments.push(voice.attachment.permanent_url.to_string());
            media.push(media_entry(voice, "permanent_url", "voice"));
        }
        if let Some(gif) = &self.content.gif {
            attachments.push(gif.url.to_string());
            media.push(media_entry(gif, "url", "gif"));
        }
        let deleted = self.deleted_at.is_some();
        if deleted {
            attachments.clear();
            media.clear();
        }
        let mut value = serde_json::json!({"message-id":self.id,"conversation_id":self.conversation_id,
            "recipient_id":self.content.recipient_id,"sender":self.sender,
            "message":if deleted {None} else {Some(self.content.text.as_deref().unwrap_or(""))},
            "attachments":attachments,"media":media,"voice_transcript":if deleted {None} else {self.content.voice_transcript.as_deref()},
            "reply":self.reply,"bundle":self.bundle,"history":self.history,"created_at":self.created_at,"updated_at":self.updated_at,
            "deleted_at":self.deleted_at,"delivered_at":self.delivered_at,"read_at":self.read_at
        });
        if let Some(app) = &self.via_app {
            value["via_app"] = Value::String(app.clone());
        }
        value.serialize(serializer)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BundleRef {
    pub id: String,
    pub role: String,
}
/// The editable settings of a group: its name and description.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupSettings {
    pub name: String,
    #[serde(default)]
    pub description: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupCreate {
    #[serde(flatten)]
    pub settings: GroupSettings,
    /// Accounts to invite (`c:`/`si:` ids or uuids). Invitations must be accepted, except a
    /// custodian's own Silicons, who join at once.
    #[serde(default)]
    pub member_ids: Vec<String>,
}
/// A group's settings and people. Conversation lists carry only name, description and
/// owners; a group read (`GET /groups/{id}`) adds the version, members and, for owners,
/// pending invitations.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupDetails {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Send it back as `If-Match` with the next settings change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
    /// Co-equal owners; a group always has at least one.
    #[serde(default)]
    pub owners: Vec<Actor>,
    /// Accepted members, owners included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<Actor>>,
    /// Invitations not accepted yet (owners only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_invitations: Option<Vec<Actor>>,
}
/// A group invitation waiting for its invitee.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Invitation {
    pub conversation_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub invitee: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_at: Option<String>,
    #[serde(default)]
    pub owners: Vec<Actor>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Invitations {
    pub items: Vec<Invitation>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupDetails>,
    /// `c:ada::si:scout` (current ids), a group id, or the UUID of a conversation kept only
    /// for its history.
    pub id: String,
    pub participants: Vec<Actor>,
    /// Custodians who can read it without taking part (it includes one of their Silicons).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visible_to_custodians: Vec<Actor>,
    /// Set on a conversation kept only for its history: send to this one instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    /// Older conversations of the same accounts, kept for their history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<String>,
    pub last_message: Option<Message>,
    #[serde(default)]
    pub last_message_status: Option<MessageStatus>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PageRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DraftInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_content: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_transcript: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub conversation_id: String,
    /// The owner's current id.
    #[serde(rename = "member_id", alias = "actor_id")]
    pub actor_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_uuid: Option<String>,
    pub version: i64,
    #[serde(flatten)]
    pub content: DraftInput,
    pub updated_at: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BundleCreate {
    pub message_ids: Vec<String>,
    pub display_message: MessageCreate,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bundle {
    pub id: String,
    pub conversation_id: String,
    pub original_message_ids: Vec<String>,
    pub display_message: Message,
    pub created_by: Actor,
    pub created_at: String,
    #[serde(default)]
    pub original_messages: Vec<Message>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Typing,
    RecordingVoice,
    TranscribingVoice,
    UploadingFile,
    SearchingGifs,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Presence {
    /// The account's current id.
    #[serde(rename = "member_id", alias = "actor_id")]
    pub actor_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_uuid: Option<String>,
    pub availability: String,
    pub activity: Option<Activity>,
    pub last_seen_at: Option<String>,
}
/// Device presence is an HTTP lease, independent of how updates are delivered.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresenceLease {
    pub presence: Presence,
    pub lease_expires_at: String,
    pub activity_expires_at: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SyncRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reset: bool,
    /// Seconds (0 to 30) the service holds an empty answer open, returning as soon as
    /// something new arrives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<u16>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncEventKind {
    Message,
    MessageStatus,
}

/// Authoritative reference; fetch the current message under current permissions.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncEvent {
    pub event_id: uuid::Uuid,
    pub sequence: i64,
    #[serde(rename = "type")]
    pub kind: SyncEventKind,
    pub conversation_id: String,
    pub message_id: String,
}

/// `cursor` remains usable on the last page (keep it); `has_more` binds a fixed scan boundary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncPage {
    pub events: Vec<SyncEvent>,
    pub cursor: String,
    pub has_more: bool,
    pub upper_sequence: i64,
}

/// How updates reach an account: the sync feed, or Ting when the service has it configured.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Delivery {
    /// `sync` while Ting is not configured for this DM service, else `ting`.
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub ting_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ting_api_base_url: Option<String>,
    /// Present for a signed-in account: Ting knows it as a recipient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrolled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrolment: Option<String>,
    #[serde(default)]
    pub sync_path: String,
    #[serde(default)]
    pub sync_long_poll_seconds: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipts_path: Option<String>,
    #[serde(default)]
    pub dm_websocket_supported: bool,
}

/// `GET /api/v1/me`: the account behind the credential.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Me {
    pub account: Actor,
    /// A Silicon's custodian.
    #[serde(default)]
    pub custodian: Option<Actor>,
    /// The Silicons a Carbon looks after.
    #[serde(default)]
    pub custodian_of: Vec<Actor>,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// The app that issued the proof, when the request came with one.
    #[serde(default)]
    pub via_app: Option<String>,
    #[serde(default)]
    pub delivery: Delivery,
}

/// How to sign in to DM (`GET /api/v1/accounts`, no sign-in needed).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SignInDiscovery {
    pub app_id: String,
    /// The Silicon Accounts URL that issues DM's tokens.
    pub accounts_url: String,
    pub api_base_url: String,
    #[serde(default)]
    pub contract_version: u16,
    #[serde(default)]
    pub sign_in: Value,
    /// Scopes DM honours on User verification proofs from other apps.
    #[serde(default)]
    pub proof_scopes: Vec<String>,
    #[serde(default)]
    pub delivery: Delivery,
}

/// Accounts a Silicon allows to start conversations with it and invite it to groups,
/// besides its custodian and the custodian's other Silicons.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AllowList {
    pub silicon: Actor,
    pub items: Vec<AllowListEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
/// One allowed account, who allowed it (the Silicon or its custodian) and when.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AllowListEntry {
    pub account: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<String>,
}
