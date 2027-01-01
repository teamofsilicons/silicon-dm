//! Public wire types of DM's HTTP contract 4, independent of the server implementation.
//!
//! Accounts are Silicon Accounts accounts: a Carbon (`c:handle`) or a Silicon (`si:handle`).
//! Responses name them as [`Actor`] `{type, id, uuid, display_name?, pfp_url?}` where `id` is
//! the account's current public id and `uuid` its permanent key (a Silicon adds its
//! `custodian`, named the same way). Store the uuid, show the id.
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
    /// A Silicon's custodian, when the service knows it (DM 0.17 and later): an account one
    /// level deep, which never carries a custodian of its own. `None` for Carbons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custodian: Option<Box<Actor>>,
    /// Among a group's `members`: when it joined (DM 0.24 and later, when DM knows it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_at: Option<String>,
    /// Among a group's `pending_invitations`: when it was invited (DM 0.24 and later).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_at: Option<String>,
    /// Among a group's `pending_invitations`: who invited it (DM 0.24 and later).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_by: Option<Box<Actor>>,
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
            custodian: None,
            joined_at: None,
            invited_at: None,
            invited_by: None,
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
    /// Playback length of a video or audio file.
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
    /// Whether it says more than its link, so it goes on the wire as an object.
    fn has_details(&self) -> bool {
        self.name.is_some()
            || self.content_type.is_some()
            || self.size.is_some()
            || self.width.is_some()
            || self.height.is_some()
            || self.duration_milliseconds.is_some()
    }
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
    /// Pixel size of `url`, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}
/// What a spoken message says: a script DM speaks in a voice (`message.create` `speech`).
///
/// Square-bracket cues in the script steer the delivery and are not read aloud
/// (`[warmly] It works!`, `[whispers] … [/whispers]`); the service sets the message's
/// `voice_transcript` to the words without cues ([`crate::speech::spoken_words`]). Check a
/// script with [`crate::speech::validate_script`] before sending it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpeechInput {
    /// 1 to 5000 Unicode scalar values, cues included.
    pub script: String,
    /// A voice key from [`crate::Client::voices`] (`mark`, `brittney`…); `None` speaks in the
    /// sender's current voice. Either way the voice is pinned on the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MessageCreate {
    /// Optional routing address of your own, `isi@si:you`.
    pub sender_id: Option<String>,
    /// For `POST /messages`: the account, group or conversation to send to. Inside a
    /// conversation: an optional routing address such as `deliberate@si:cos`.
    pub recipient_id: Option<String>,
    /// The text; with `speech`, an optional caption shown with the spoken message.
    pub text: Option<String>,
    pub attachments: Vec<Attachment>,
    pub voice: Option<VoiceAttachment>,
    pub voice_transcript: Option<String>,
    pub gif: Option<Gif>,
    /// A sticker, by its id (DM 0.19): it goes alone, with a reply and metadata if you like.
    pub sticker: Option<StickerRef>,
    /// Optional name of the interface through which the message was written.
    pub interface: Option<String>,
    /// Optional HTTPS address of that interface.
    pub interface_url: Option<String>,
    pub metadata: Metadata,
    pub reply_to_message_id: Option<String>,
    /// A spoken message: DM renders the script in a voice (DM 0.17 and later). On a message
    /// read back from DM this is the pinned script and voice, so re-sending the content of a
    /// spoken message keeps it spoken.
    pub speech: Option<SpeechInput>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<StickerRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_url: Option<String>,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<SpeechInput>,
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
        MessageCreateWire::deserialize(value).map_err(serde::de::Error::custom)
    }
}
impl MessageCreate {
    /// Whether the message carries anything only DM 0.17 and later services take: speech, a
    /// voice note, a GIF, an attachment's name, type or size, or metadata. Such a message is
    /// sent through the relay as an operation older relays do not know, so a relay that would
    /// strip those parts leaves it queued for a newer one instead of sending it wrong.
    pub fn needs_dm_0_17(&self) -> bool {
        self.speech.is_some()
            || self.voice.is_some()
            || self.gif.is_some()
            || !self.metadata.is_empty()
            || self.interface.is_some()
            || self.interface_url.is_some()
            || self.attachments.iter().any(Attachment::has_details)
    }
}
impl Serialize for MessageCreate {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // A plain link stays a URL string, the shape every DM service takes; an attachment
        // with its name, type, size or layout is an attachment object (DM 0.17).
        let attachments = self
            .attachments
            .iter()
            .map(|attachment| {
                if attachment.has_details() {
                    serde_json::to_value(attachment).unwrap_or(Value::Null)
                } else {
                    Value::String(attachment.permanent_url.to_string())
                }
            })
            .collect::<Vec<_>>();
        let mut value = serde_json::json!({"message":self.text.as_deref().unwrap_or(""),"attachments":attachments,"voice_transcript":self.voice_transcript,"reply":self.reply_to_message_id.as_ref().map(|id|serde_json::json!({"message-id":id}))});
        if let Some(id) = &self.sender_id {
            value["sender_id"] = Value::String(id.clone());
        }
        if let Some(id) = &self.recipient_id {
            value["recipient_id"] = Value::String(id.clone());
        }
        // The parts of DM 0.17 appear only on messages that have them, so every other message
        // keeps the exact shape earlier services accept (an earlier service refuses the
        // unknown field rather than dropping it).
        if let Some(voice) = &self.voice {
            value["voice"] = serde_json::to_value(voice).unwrap_or(Value::Null);
        }
        if let Some(gif) = &self.gif {
            value["gif"] = serde_json::to_value(gif).unwrap_or(Value::Null);
        }
        if let Some(sticker) = &self.sticker {
            value["sticker"] = serde_json::json!({"id": sticker.id});
        }
        if let Some(interface) = &self.interface {
            value["interface"] = Value::String(interface.clone());
        }
        if let Some(interface_url) = &self.interface_url {
            value["interface_url"] = Value::String(interface_url.clone());
        }
        if !self.metadata.is_empty() {
            value["metadata"] = Value::Object(self.metadata.clone());
        }
        if let Some(speech) = &self.speech {
            let mut spoken = serde_json::json!({"script": speech.script});
            if let Some(voice) = &speech.voice {
                spoken["voice"] = Value::String(voice.clone());
            }
            value["speech"] = spoken;
        }
        value.serialize(serializer)
    }
}

/// How a spoken message sounds, as DM renders it on every message (`speech`, or null).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Speech {
    /// The voice key pinned on the message (`mark`); a later voice change does not alter it.
    pub voice: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_name: Option<String>,
    /// The script, cues included.
    pub script: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// `pending` (DM is rendering it), `ready` or `failed` (playback still renders on demand).
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub duration_milliseconds: Option<u64>,
    /// 64 loudness values from 0 to 100, for drawing a waveform; `None` until rendered.
    #[serde(default)]
    pub peaks: Option<Vec<u8>>,
}

/// A voice note on a message as DM renders it (`voice`, or null).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VoiceNote {
    pub url: String,
    /// The same link as `url`, under the name a voice note is sent with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permanent_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_milliseconds: Option<u64>,
}

/// What DM knows about one of a message's `attachments` (same order as the URLs).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentDetails {
    /// `attachment`, `voice` (the voice note) or `gif`; `None` from a service that does not
    /// say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Pixel width of an image, video or GIF; always paired with `height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Pixel height of an image, video or GIF; always paired with `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Playback length of a video, audio file or voice note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_milliseconds: Option<u64>,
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
    /// Whether this message is pinned in its conversation.
    pub pinned: bool,
    /// When the conversation pinned this message.
    pub pinned_at: Option<String>,
    /// Name, type and size of each of `content.attachments`, in the same order, when the
    /// service knows them (DM 0.17 and later; empty from earlier services).
    pub attachment_details: Vec<AttachmentDetails>,
    /// The voice note (its URL is also in `content.attachments`).
    pub voice: Option<VoiceNote>,
    /// The GIF (its URL is also in `content.attachments`).
    pub gif: Option<Gif>,
    /// The sticker this message is (DM 0.19), as it was when sent; its picture is also the
    /// one link in `content.attachments`. Its `pack_id` names the pack to read or add.
    pub sticker: Option<MessageSticker>,
    /// How a spoken message sounds; `None` for other messages and on tombstones. Its audio is
    /// [`crate::Client::message_speech`].
    pub speech: Option<Speech>,
    /// The routing address the sender gave (`release-notes@si:sol`), or `None` when the
    /// message was not routed (or the service is older than DM 0.17). Unlike
    /// `content.recipient_id`, which names the group in a group, it is always the route.
    pub routed_to: Option<String>,
    /// The emoji participants reacted with, first reaction first (DM 0.18; none on a
    /// tombstone).
    pub reactions: Vec<Reaction>,
    /// The sender's custom emoji the text names as `:name:`, with their pictures (DM 0.18).
    pub custom_emojis: Vec<MessageEmoji>,
}
/// One emoji on a message and who reacted with it (DM 0.18).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reaction {
    /// One Unicode emoji, or `:name:` for a custom one.
    pub emoji: String,
    /// A custom emoji's picture; `None` for a Unicode emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    pub count: u64,
    /// Who reacted with it, first first.
    #[serde(default)]
    pub accounts: Vec<Actor>,
    /// When each of `accounts` reacted, in the same order (DM 0.23 and later; empty from
    /// earlier services).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reacted_at: Vec<String>,
}
/// A custom emoji a message's text names (`:name:`), as its sender had it then (DM 0.18).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageEmoji {
    pub name: String,
    pub image_url: String,
}
/// A custom emoji in an account's own collection (DM 0.18).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomEmoji {
    pub id: String,
    /// Typed between colons to send it (`party_parrot` → `:party_parrot:`).
    pub name: String,
    pub image_url: String,
    pub created_at: String,
}
/// An account's custom emoji, oldest first.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomEmojiList {
    pub items: Vec<CustomEmoji>,
}
/// One sticker of a pack (DM 0.19): a picture sent as a message of its own, by its id.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sticker {
    pub id: String,
    pub image_url: String,
    /// The one Unicode emoji it stands for, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}
/// The sticker a message is, as it was when sent (its pack may have changed or gone since).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MessageSticker {
    pub id: String,
    /// The pack it came from: [`crate::Client::sticker_pack`] reads it,
    /// [`crate::Client::add_sticker_pack`] adds it to yours.
    pub pack_id: String,
    pub image_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}
/// The sticker to send: its id. A sticker read from a pack or a message deserializes into
/// one (only the id is kept).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StickerRef {
    pub id: String,
}
/// A picture to make a sticker of: an `https` link, and the emoji it stands for.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StickerInput {
    pub image_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}
/// A sticker pack as you see it: one of DM's own (no `owner`), or one an account made.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StickerPack {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Listed in the store. Any pack is read and added by its id.
    pub published: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Actor>,
    /// On DM's own packs: who drew the art, and its licence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
    /// It is among your stickers.
    pub installed: bool,
    /// You made it, and so may change and delete it.
    pub editable: bool,
    #[serde(default)]
    pub installs: u64,
    /// Its page on the website: share it so others can add the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub stickers: Vec<Sticker>,
    pub created_at: String,
    pub updated_at: String,
}
/// The packs an account has added, newest first.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StickerPackList {
    pub items: Vec<StickerPack>,
}
/// One page of the sticker store, or of the packs you made.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StickerPackPage {
    pub items: Vec<StickerPack>,
    pub total: u64,
    pub limit: u64,
    pub offset: u64,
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
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pinned_at: Option<String>,
    // Read from the rendered message in `Message::deserialize`: their shapes differ from the
    // write shapes the flattened content uses (a rendered voice note has `url`).
    #[serde(skip)]
    pub attachment_details: Vec<AttachmentDetails>,
    #[serde(skip)]
    pub voice: Option<VoiceNote>,
    #[serde(skip)]
    pub gif: Option<Gif>,
    #[serde(skip)]
    pub sticker: Option<MessageSticker>,
    #[serde(skip)]
    pub speech: Option<Speech>,
    #[serde(default)]
    pub routed_to: Option<String>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub custom_emojis: Vec<MessageEmoji>,
}
/// A rendered field read leniently: a shape this release does not know leaves it empty instead
/// of making the whole message unreadable.
fn rendered<T: serde::de::DeserializeOwned>(value: Option<Value>) -> Option<T> {
    value
        .filter(|value| !value.is_null())
        .and_then(|value| serde_json::from_value(value).ok())
}
impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(deserializer)?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| serde::de::Error::custom("a message is a JSON object"))?;
        let (details, voice, gif, speech, sticker) = (
            object.remove("attachment_details"),
            object.remove("voice"),
            object.remove("gif"),
            object.remove("speech"),
            object.remove("sticker"),
        );
        let mut message = MessageWire::deserialize(value).map_err(serde::de::Error::custom)?;
        message.attachment_details = rendered(details).unwrap_or_default();
        message.voice = rendered(voice);
        message.gif = rendered(gif);
        message.sticker = rendered(sticker);
        message.speech = rendered::<Speech>(speech);
        if let Some(speech) = &message.speech {
            message.content.speech = Some(SpeechInput {
                script: speech.script.clone(),
                voice: Some(speech.voice.clone()),
            });
        }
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
        if let Some(voice) = &self.content.voice {
            attachments.push(voice.attachment.permanent_url.to_string());
        }
        if let Some(gif) = &self.content.gif {
            attachments.push(gif.url.to_string());
        }
        let deleted = self.deleted_at.is_some();
        if deleted {
            attachments.clear();
        }
        let mut value = serde_json::json!({"message-id":self.id,"conversation_id":self.conversation_id,
            "recipient_id":self.content.recipient_id,"sender":self.sender,
            "message":if deleted {None} else {Some(self.content.text.as_deref().unwrap_or(""))},
            "attachments":attachments,"voice_transcript":if deleted {None} else {self.content.voice_transcript.as_deref()},
            "reply":self.reply,"bundle":self.bundle,"history":self.history,"created_at":self.created_at,"updated_at":self.updated_at,
            "deleted_at":self.deleted_at,"delivered_at":self.delivered_at,"read_at":self.read_at
        });
        if let Some(app) = &self.via_app {
            value["via_app"] = Value::String(app.clone());
        }
        if self.pinned {
            value["pinned"] = Value::Bool(true);
            if let Some(at) = &self.pinned_at {
                value["pinned_at"] = Value::String(at.clone());
            }
        }
        if let Some(interface) = &self.content.interface {
            value["interface"] = Value::String(interface.clone());
        }
        if let Some(interface_url) = &self.content.interface_url {
            value["interface_url"] = Value::String(interface_url.clone());
        }
        // The fields DM 0.17 adds; a tombstone hides them like the rest of its content.
        let shown = |field: Value| if deleted { Value::Null } else { field };
        value["attachment_details"] = if deleted {
            Value::Array(Vec::new())
        } else {
            serde_json::to_value(&self.attachment_details).unwrap_or_default()
        };
        value["voice"] = shown(serde_json::to_value(&self.voice).unwrap_or_default());
        value["gif"] = shown(serde_json::to_value(&self.gif).unwrap_or_default());
        value["sticker"] = shown(serde_json::to_value(&self.sticker).unwrap_or_default());
        value["speech"] = shown(serde_json::to_value(&self.speech).unwrap_or_default());
        value["routed_to"] = serde_json::to_value(&self.routed_to).unwrap_or_default();
        value["metadata"] = Value::Object(self.content.metadata.clone());
        // DM 0.18, shown only when there are any, as the service does.
        if !deleted && !self.reactions.is_empty() {
            value["reactions"] = serde_json::to_value(&self.reactions).unwrap_or_default();
        }
        if !deleted && !self.custom_emojis.is_empty() {
            value["custom_emojis"] = serde_json::to_value(&self.custom_emojis).unwrap_or_default();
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
    /// Co-equal owners; a group always has at least one while anyone is in it.
    #[serde(default)]
    pub owners: Vec<Actor>,
    /// Accepted members, owners included, each with when it joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<Actor>>,
    /// Invitations not accepted yet (owners only), each with when and by whom.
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
/// An invitation to a direct chat, addressed to an account or a verified email.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatInvitation {
    pub id: uuid::Uuid,
    pub inviter: Actor,
    pub partner: Actor,
    pub recipient: Option<Actor>,
    pub email: Option<String>,
    pub status: String,
    pub conversation_id: Option<String>,
    pub created_at: String,
    pub expires_at: String,
    pub mail_status: String,
    pub url: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatInvitations {
    pub items: Vec<ChatInvitation>,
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
    /// Messages from others that the listed account has not read (the caller, or the Silicon
    /// a custodian lists with `for`). `None` from services before DM 0.17.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_count: Option<u64>,
    /// The newest message the listed account has read (a message code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_read_message_id: Option<String>,
    /// The version of the listed account's draft here (what [`crate::Client::draft`] answers
    /// as `version`), or `None` when it has none (or the service is older than DM 0.17).
    /// Always written out (`null` for none), so `dm conversations show` says it either way.
    #[serde(default)]
    pub draft_version: Option<i64>,
    /// Whether the listed account pinned this conversation in its inbox.
    #[serde(default)]
    pub pinned: bool,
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
    /// Conversation lists only, on the first page (DM 0.17): what is unread across the listed
    /// account's conversations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<UnreadTotal>,
}

/// Unread messages across an account's conversations (its 1,000 most recently active ones):
/// `conversations` with something unread, and the unread `messages` in them, at most 1,000
/// (show "999+").
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnreadTotal {
    pub conversations: i64,
    pub messages: i64,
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
/// The presence of everyone in a conversation ([`crate::Client::conversation_presence`]).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConversationPresence {
    #[serde(default)]
    pub items: Vec<Presence>,
}
/// Which of the conversations an app asked about an account is in now
/// ([`crate::Client::check_memberships`]).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memberships {
    /// The account asked about.
    pub account_uuid: String,
    /// One answer per conversation asked about, in the order of the question.
    pub items: Vec<MembershipAnswer>,
}
/// Whether an account is in one conversation. A conversation it is not in and one that does
/// not exist look the same: `member` is false and nothing else is said.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MembershipAnswer {
    /// The conversation as the question named it.
    pub asked: String,
    pub member: bool,
    /// The conversation's address now (`g:product-design`, `c:ada::si:scout`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    /// The conversation's permanent UUID: keep this one, a direct address follows its accounts' ids.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_uuid: Option<String>,
    /// A group, whose members come and go; otherwise its accounts never change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_group: Option<bool>,
    /// The group's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
/// Device presence is an HTTP lease, independent of how updates are delivered.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresenceLease {
    pub presence: Presence,
    pub lease_expires_at: String,
    pub activity_expires_at: Option<String>,
    /// The conversation this device's activity is about (its address), or `None` (DM 0.17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SyncRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reset: bool,
    /// Seconds (0 to 240) the service holds an empty answer open, returning as soon as
    /// something new arrives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<u16>,
    /// Extra kinds of events, comma-separated: [`SYNC_INCLUDE_CONVERSATIONS`] adds
    /// conversation events (DM 0.17). Without it the feed carries message events only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}

/// `include` value for conversation events: conversations that appeared for, changed for or
/// left the account ([`SyncEventKind::Conversation`]).
pub const SYNC_INCLUDE_CONVERSATIONS: &str = "conversations";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncEventKind {
    Message,
    MessageStatus,
    /// A conversation that appeared for, changed for or left the account (only with
    /// `include=conversations`); `change` says what happened.
    Conversation,
}

/// Authoritative reference; fetch the current message (or conversation) under current
/// permissions.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncEvent {
    pub event_id: uuid::Uuid,
    pub sequence: i64,
    #[serde(rename = "type")]
    pub kind: SyncEventKind,
    pub conversation_id: String,
    /// The message's code; empty for a conversation event, which has none (and is written
    /// out without it, as the service sends it, so nobody fetches a message "").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message_id: String,
    /// What happened to the conversation (conversation events only): `created`, `invited`,
    /// `added`, `invitation_accepted`, `invitation_declined`, `invitation_cancelled`, `left`,
    /// `removed`, `renamed`, `description_changed`, `picture_changed`, `permissions_changed`,
    /// `members_changed`, `owners_changed` or
    /// `read` (you read messages there, on any of your devices).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    /// A `read` event's unread count afterwards (at most 1,000), so another device can update
    /// its badge without reading the conversation (DM 0.17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_count: Option<i64>,
    /// A `read` event's newest read message (its code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_read_message_id: Option<String>,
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
    /// Type emitted for newly prepared message references; old history may use an earlier name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ting_notification_type: Option<String>,
    /// Receiver lifetime/routing policy, not evidence of an active connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ting_receiver_sessions: Option<TingReceiverSessions>,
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

/// Ting receiver sessions are live connection addresses; messages still target accounts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TingReceiverSessions {
    pub protocol: String,
    pub address_lifetime: String,
    pub message_target: String,
    pub recovery: String,
}

/// `GET /v1/me`: the account behind the credential.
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
    /// Whether this service speaks and transcribes (DM 0.17 and later).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<SpeechDiscovery>,
}

/// What a DM service says about speech (`speech` on `GET /v1/accounts` and `/me`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpeechDiscovery {
    /// False when the service has no speech provider configured: speech and transcription
    /// answer 503 `speech_not_configured`.
    #[serde(default)]
    pub enabled: bool,
    /// The text-to-speech model (`eleven_v4`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The transcription model (`nova-3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stt_model: Option<String>,
    /// `/v1/voices`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voices_path: Option<String>,
}

/// One voice DM speaks with (`GET /v1/voices`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Voice {
    /// The public identifier used by the API, the CLI and the website (`mark`).
    pub key: String,
    /// `Mark`.
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The ElevenLabs voice id, listed for transparency; DM is always addressed by `key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_id: Option<String>,
}

/// The voices of a DM service (`GET /v1/voices`, no sign-in needed).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceCatalog {
    /// The text-to-speech model every voice speaks with (`eleven_v4`).
    #[serde(default)]
    pub model: String,
    /// False when the service has no speech provider configured (it lists its voices anyway).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub items: Vec<Voice>,
    /// How an account's voice is chosen when nobody chose one.
    #[serde(default)]
    pub default_rule: String,
}
impl VoiceCatalog {
    /// The voice with this key, ignoring case.
    pub fn get(&self, key: &str) -> Option<&Voice> {
        self.items
            .iter()
            .find(|voice| voice.key.eq_ignore_ascii_case(key.trim()))
    }
    /// Every key, in catalog order.
    pub fn keys(&self) -> Vec<&str> {
        self.items.iter().map(|voice| voice.key.as_str()).collect()
    }
}

/// An account's voice (`GET|PUT|DELETE /v1/voices/{account}`). Every account has one: a
/// stored choice, else a default derived from its uuid.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountVoice {
    pub account: Actor,
    /// `key`, `name` and `description`.
    pub voice: Voice,
    /// Whether the voice was chosen (true) or is the account's default (false).
    #[serde(default)]
    pub chosen: bool,
    /// Who chose it: the account itself or, for a Silicon, its custodian.
    #[serde(default)]
    pub chosen_by: Option<Actor>,
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Whether the signed-in account may change it (itself, or the custodian of a Silicon).
    #[serde(default)]
    pub can_change: bool,
}

/// Speech audio from DM: a WAV file (24 kHz mono 16-bit PCM) and what DM said about it.
#[derive(Clone, Debug)]
pub struct SpeechAudio {
    pub wav: Vec<u8>,
    /// `audio/wav`.
    pub content_type: String,
    /// The voice key it was spoken in (`x-dm-voice`).
    pub voice: Option<String>,
    /// From `x-dm-duration-ms`, else the WAV header.
    pub duration_milliseconds: Option<u64>,
    /// `hit` when DM served it from its speech cache, `miss` when it rendered it now.
    pub cache: Option<String>,
    pub etag: Option<String>,
}

/// Speech to text (`POST /v1/speech/transcriptions`). An empty transcript means no speech
/// was recognised.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transcription {
    pub transcript: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub duration_milliseconds: Option<u64>,
    #[serde(default)]
    pub confidence: Option<f64>,
}

/// The answer to marking messages up to a code read or delivered.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptsUpdate {
    /// Messages whose receipt changed (0 when they already were).
    pub updated: u64,
    /// What is still unread in the conversation.
    #[serde(default)]
    pub unread_count: Option<u64>,
    #[serde(default)]
    pub last_read_message_id: Option<String>,
}

/// How to sign in to DM (`GET /v1/accounts`, no sign-in needed).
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
    /// Speech and transcription, on DM 0.17 and later (`None` before).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<SpeechDiscovery>,
}

/// A Silicon's allow-list, kept for older clients: since DM 0.17.1 anyone may start a
/// conversation with any Silicon and invite it to groups, so the list limits nothing.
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
