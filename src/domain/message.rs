//! Message content, state, and validation.

use serde::{Deserialize, Deserializer, Serialize};
use sqlx::Type;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::{
    ActorRef, BundleRef, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, MAX_TEXT_CHARACTERS,
    MAX_VOICE_DURATION_MILLISECONDS, Speech, speech::MAX_SCRIPT_CHARACTERS,
};

/// Durable metadata for a generic attachment.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Attachment {
    /// Stable HTTPS resource URL.
    pub permanent_url: Url,
    /// Original display filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Declared media type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// Declared byte size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Pixel width of an image or video; always paired with `height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Pixel height of an image or video; always paired with `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Playback duration of a video or audio file in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_milliseconds: Option<u64>,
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
            Input::Link(permanent_url) => Self {
                permanent_url,
                name: None,
                content_type: None,
                size: None,
                width: None,
                height: None,
                duration_milliseconds: None,
            },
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

/// Durable metadata for a voice attachment.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct VoiceAttachment {
    /// Stable HTTPS resource URL.
    pub permanent_url: Url,
    /// Original display filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Declared media type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// Declared byte size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Client-supplied total duration in milliseconds.
    ///
    /// New writes require this value. `None` is retained only so historical
    /// pre-v2 voice rows with unavailable provider metadata remain readable.
    #[serde(deserialize_with = "deserialize_required_voice_duration")]
    pub duration_milliseconds: Option<u64>,
}

fn deserialize_required_voice_duration<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<u64>::deserialize(deserializer)
}

/// Provider-independent GIF metadata stored with a message.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Gif {
    /// Stable provider identifier.
    pub provider_id: String,
    /// Provider delivery URL.
    pub url: Url,
    /// Optional smaller preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<Url>,
    /// Optional human-readable title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Pixel width of `url`; always paired with `height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Pixel height of `url`; always paired with `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// Content accepted when creating a message or bundle display message.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct MessageCreate {
    /// Arbitrary caller-owned metadata, preserved on every round trip.
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
    /// Message being replied to in the same conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<Uuid>,
    /// Explicit sender when a connection represents more than one actor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<super::ActorId>,
    /// Optional recipient address, including an ISI prefix for a silicon participant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_id: Option<super::ActorId>,
    /// Optional text content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "message", alias = "text")]
    pub text: Option<String>,
    /// Zero or more stable HTTPS attachments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Optional stable HTTPS voice attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    /// Optional client-provided voice transcript.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_transcript: Option<String>,
    /// Optional GIF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    /// Optional speech: a script DM renders in a voice. Its words become `voice_transcript`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<Speech>,
    /// Optional sticker, named by its id: a message of its own, with nothing else but a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<super::StickerRef>,
    /// Optional name of the interface through which the Carbon or Silicon wrote this message.
    /// Empty values are accepted and mean that no interface context was supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    /// Optional HTTPS address of that interface, so a Silicon can understand its context.
    /// Empty values are accepted and mean that no interface address was supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_url: Option<String>,
}

/// Durable aggregate message state.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "message_status", rename_all = "snake_case")]
pub enum MessageStatus {
    /// Client-side state; normally not persisted by DM.
    Waiting,
    /// Durably accepted by DM.
    Sent,
    /// Ting accepted the outbound event for every recipient, or each recipient acknowledged delivery.
    Delivered,
    /// Every recipient actor has read the message on one device.
    Read,
    /// Delivery will no longer be retried.
    Failed,
}

/// Receipt states clients may report.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "receipt_status", rename_all = "snake_case")]
pub enum ReceiptStatus {
    /// The client durably received the message.
    Delivered,
    /// The actor viewed the message. This also implies delivery.
    Read,
}

/// Public durable message representation.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Message {
    /// Previous content snapshots, oldest first. Deletion does not add an entry.
    #[serde(default)]
    pub history: Vec<serde_json::Value>,
    /// Most recent content edit time; receipts and deletion do not change it.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub updated_at: Option<OffsetDateTime>,
    /// A deleted message is a content-free tombstone.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub deleted_at: Option<OffsetDateTime>,
    /// Arbitrary caller-owned metadata, preserved on every round trip.
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
    /// Message being replied to in the same conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<Uuid>,
    /// Stable message identifier.
    pub id: Uuid,
    /// Parent conversation.
    pub conversation_id: Uuid,
    /// Typed sender.
    pub sender: ActorRef,
    /// Optional qualified sender address; sender.id always identifies the account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<super::ActorId>,
    /// Optional intended recipient address. Conversation visibility is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_id: Option<super::ActorId>,
    /// Stable sequence within the conversation.
    pub sequence: i64,
    /// Aggregate message state.
    pub status: MessageStatus,
    /// Text content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "message", alias = "text")]
    pub text: Option<String>,
    /// Stable attachment references.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Stable voice reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    /// Optional client-provided voice transcript.
    #[serde(default)]
    pub voice_transcript: Option<String>,
    /// GIF content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    /// Speech content, with the voice DM pinned when it accepted the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<Speech>,
    /// The sticker this message is, as it was when sent; none on a deleted message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<super::MessageSticker>,
    /// Bundle membership, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<BundleRef>,
    /// Creation timestamp assigned by DM.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// First time aggregate delivery was reached.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub delivered_at: Option<OffsetDateTime>,
    /// First time aggregate read was reached.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub read_at: Option<OffsetDateTime>,
    /// Stable operator-facing failure category, never a secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    /// The app that sent the message for its sender with a User verification proof (for
    /// example `interface`); absent when the sender sent it itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_app: Option<String>,
    /// Whether this message is currently pinned in its conversation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// When this message was pinned, if it is pinned in its conversation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub pinned_at: Option<OffsetDateTime>,
    /// Emoji the participants reacted with, oldest first; none on a deleted message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<super::Reaction>,
    /// The sender's custom emoji the text names as `:name:`, as they were when sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_emojis: Vec<super::MessageEmoji>,
    /// Optional name of the interface through which the sender wrote this message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    /// Optional HTTPS address of that interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_url: Option<String>,
}

/// Cursor-paginated messages.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MessagePage {
    /// Current page.
    pub items: Vec<Message>,
    /// Opaque cursor for the next page.
    pub next_cursor: Option<String>,
}

/// A GIF result page.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct GifPage {
    /// Provider results.
    pub items: Vec<Gif>,
}

impl MessageCreate {
    /// Hashes ISI routing separately from draft content, preserving legacy hashes when absent.
    #[must_use]
    pub fn routing_digest(&self) -> Option<blake3::Hash> {
        let sender = self
            .sender_id
            .as_ref()
            .filter(|id| id.address_parts().is_ok_and(|(_, isi)| isi.is_some()));
        if sender.is_none() && self.recipient_id.is_none() {
            return None;
        }
        Some(blake3::hash(
            serde_json::to_string(&(sender, &self.recipient_id))
                .unwrap_or_default()
                .as_bytes(),
        ))
    }

    /// Checks content-shape and documented resource limits.
    ///
    /// # Errors
    ///
    /// Returns a stable user-facing validation message.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self
            .interface
            .as_deref()
            .is_some_and(|value| value.chars().count() > 200 || value.chars().any(char::is_control))
        {
            return Err("interface must contain at most 200 non-control characters");
        }
        if let Some(value) = self
            .interface_url
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            if value.len() > 2048 || value.chars().any(char::is_control) {
                return Err("interface_url must contain at most 2,048 non-control characters");
            }
            let url = Url::parse(value).map_err(|_| "interface_url must be a valid HTTPS URL")?;
            if url.scheme() != "https"
                || url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("interface_url must be a credential-free HTTPS URL");
            }
        }
        for address in [&self.sender_id, &self.recipient_id].into_iter().flatten() {
            address.address_parts()?;
        }
        if self.sticker.is_some() {
            // A sticker stands alone, as it does in every messenger: nothing to lay out
            // around it, and an older client shows it as the one picture it is.
            // Empty text is no text: clients that always send `"message": ""` (as with a
            // GIF) send a sticker the same way.
            if self.text.as_ref().is_some_and(|text| !text.is_empty())
                || !self.attachments.is_empty()
                || self.voice.is_some()
                || self.voice_transcript.is_some()
                || self.gif.is_some()
                || self.speech.is_some()
            {
                return Err(STICKER_ALONE);
            }
            return Ok(());
        }
        if self.text.as_ref().is_some_and(String::is_empty)
            && self.attachments.is_empty()
            && self.voice.is_none()
            && self.gif.is_none()
            && self.speech.is_none()
        {
            return Err("message text must contain at least one character");
        }
        let has_content = self.text.is_some()
            || !self.attachments.is_empty()
            || self.voice.is_some()
            || self.gif.is_some()
            || self.speech.is_some();
        if !has_content {
            return Err("a message must contain text, an attachment, voice, speech, or a GIF");
        }
        if let Some(speech) = &self.speech {
            if self.voice.is_some() {
                return Err(
                    "a message carries one recording: a voice note (voice) or speech, not both",
                );
            }
            if speech.script.trim().is_empty() {
                return Err("speech.script must contain at least one character");
            }
            if speech.script.chars().count() > MAX_SCRIPT_CHARACTERS {
                return Err("speech.script exceeds 5,000 characters");
            }
        }
        if self
            .text
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_TEXT_CHARACTERS)
        {
            return Err(TEXT_TOO_LONG);
        }
        if self.voice.is_none()
            && self.attachments.is_empty()
            && self.speech.is_none()
            && self.voice_transcript.is_some()
        {
            return Err("voice_transcript requires a voice attachment or speech");
        }
        if self
            .voice_transcript
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_TEXT_CHARACTERS)
        {
            return Err(TRANSCRIPT_TOO_LONG);
        }
        validate_attachments(&self.attachments, self.voice.as_ref())?;
        validate_gif(self.gif.as_ref())
    }

    /// Stable pre-envelope representation used by the durable edit retry journal.
    pub(crate) fn idempotency_content(&self) -> impl Serialize + '_ {
        #[derive(Serialize)]
        struct Content<'a> {
            metadata: &'a serde_json::Map<String, serde_json::Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            reply_to_message_id: Option<Uuid>,
            #[serde(skip_serializing_if = "Option::is_none")]
            sender_id: Option<&'a super::ActorId>,
            #[serde(skip_serializing_if = "Option::is_none")]
            recipient_id: Option<&'a super::ActorId>,
            #[serde(skip_serializing_if = "Option::is_none")]
            text: Option<&'a str>,
            #[serde(skip_serializing_if = "<[Attachment]>::is_empty")]
            attachments: &'a [Attachment],
            #[serde(skip_serializing_if = "Option::is_none")]
            voice: Option<&'a VoiceAttachment>,
            #[serde(skip_serializing_if = "Option::is_none")]
            voice_transcript: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            gif: Option<&'a Gif>,
            #[serde(skip_serializing_if = "Option::is_none")]
            speech: Option<SpeechRequest<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            interface: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            interface_url: Option<&'a str>,
        }
        Content {
            metadata: &self.metadata,
            reply_to_message_id: self.reply_to_message_id,
            sender_id: self.sender_id.as_ref(),
            recipient_id: self.recipient_id.as_ref(),
            text: self.text.as_deref(),
            attachments: &self.attachments,
            voice: self.voice.as_ref(),
            voice_transcript: self.voice_transcript.as_deref(),
            gif: self.gif.as_ref(),
            speech: self.speech.as_ref().map(SpeechRequest::of),
            interface: self.interface.as_deref(),
            interface_url: self.interface_url.as_deref(),
        }
    }

    /// Returns a canonical content digest used for safe draft clearing.
    ///
    /// `sender_id` is excluded because it is routing metadata, not draft
    /// content. Serialization failure is impossible for these in-memory domain
    /// values; a stable sentinel still avoids a panic if the shape changes.
    #[must_use]
    pub fn content_digest(&self) -> blake3::Hash {
        content_digest(
            self.text.as_deref(),
            &self.attachments,
            self.voice.as_ref(),
            self.voice_transcript.as_deref(),
            self.gif.as_ref(),
            &self.metadata,
            self.reply_to_message_id,
            self.speech.as_ref(),
            self.sticker.as_ref().map(|sticker| sticker.id),
            self.interface.as_deref(),
            self.interface_url.as_deref(),
        )
    }

    /// Returns the v1 digest used by drafts written before voice duration and
    /// client-owned transcripts became part of canonical content.
    #[must_use]
    pub(crate) fn legacy_content_digest(&self) -> blake3::Hash {
        legacy_content_digest(
            self.text.as_deref(),
            &self.attachments,
            self.voice.as_ref(),
            self.gif.as_ref(),
        )
    }
}

/// What a request asked to say: the script and the requested voice, never the voice DM
/// pinned. Retrying a send after the sender's voice changed is still the same request.
#[derive(Serialize)]
struct SpeechRequest<'a> {
    script: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<&'a str>,
}

impl<'a> SpeechRequest<'a> {
    fn of(speech: &'a Speech) -> Self {
        Self {
            script: &speech.script,
            voice: speech.voice.as_deref(),
        }
    }
}

/// Hashes canonical user-visible content without cloning potentially large
/// message or draft fields.
#[allow(
    clippy::too_many_arguments,
    reason = "one argument per canonical content field, borrowed"
)]
pub(crate) fn content_digest(
    text: Option<&str>,
    attachments: &[Attachment],
    voice: Option<&VoiceAttachment>,
    voice_transcript: Option<&str>,
    gif: Option<&Gif>,
    metadata: &serde_json::Map<String, serde_json::Value>,
    reply_to_message_id: Option<Uuid>,
    speech: Option<&Speech>,
    sticker: Option<Uuid>,
    interface: Option<&str>,
    interface_url: Option<&str>,
) -> blake3::Hash {
    #[derive(Serialize)]
    struct Canonical<'a> {
        text: Option<&'a str>,
        attachments: Vec<DigestAttachment<'a>>,
        voice: Option<&'a VoiceAttachment>,
        #[serde(skip_serializing_if = "Option::is_none")]
        voice_transcript: Option<&'a str>,
        gif: Option<DigestGif<'a>>,
        #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
        metadata: &'a serde_json::Map<String, serde_json::Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reply_to_message_id: Option<Uuid>,
        #[serde(skip_serializing_if = "Option::is_none")]
        speech: Option<SpeechRequest<'a>>,
        // Left out when absent, so every message without a sticker hashes as it always did.
        #[serde(skip_serializing_if = "Option::is_none")]
        sticker: Option<Uuid>,
        #[serde(skip_serializing_if = "Option::is_none")]
        interface: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        interface_url: Option<&'a str>,
    }

    let canonical = Canonical {
        text,
        attachments: attachments.iter().map(DigestAttachment::from).collect(),
        voice,
        voice_transcript,
        gif: gif.map(DigestGif::from),
        metadata,
        reply_to_message_id,
        speech: speech.map(SpeechRequest::of),
        sticker,
        interface,
        interface_url,
    };
    let mut hasher = blake3::Hasher::new();
    if serde_json::to_writer(&mut hasher, &canonical).is_err() {
        return blake3::hash(b"invalid-content");
    }
    hasher.finalize()
}

fn legacy_content_digest(
    text: Option<&str>,
    attachments: &[Attachment],
    voice: Option<&VoiceAttachment>,
    gif: Option<&Gif>,
) -> blake3::Hash {
    #[derive(Serialize)]
    struct LegacyVoiceAttachment<'a> {
        permanent_url: &'a Url,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        content_type: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<u64>,
    }

    #[derive(Serialize)]
    struct Canonical<'a> {
        text: Option<&'a str>,
        attachments: Vec<DigestAttachment<'a>>,
        voice: Option<LegacyVoiceAttachment<'a>>,
        gif: Option<DigestGif<'a>>,
    }

    let canonical = Canonical {
        text,
        attachments: attachments.iter().map(DigestAttachment::from).collect(),
        voice: voice.map(|voice| LegacyVoiceAttachment {
            permanent_url: &voice.permanent_url,
            name: voice.name.as_deref(),
            content_type: voice.content_type.as_deref(),
            size: voice.size,
        }),
        gif: gif.map(DigestGif::from),
    };
    let mut hasher = blake3::Hasher::new();
    if serde_json::to_writer(&mut hasher, &canonical).is_err() {
        return blake3::hash(b"invalid-content");
    }
    hasher.finalize()
}

/// An attachment as content hashes see it: layout metadata (dimensions and duration) is
/// left out, so declaring or backfilling it never changes a message's content identity.
#[derive(Serialize)]
struct DigestAttachment<'a> {
    permanent_url: &'a Url,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
}

impl<'a> From<&'a Attachment> for DigestAttachment<'a> {
    fn from(attachment: &'a Attachment) -> Self {
        Self {
            permanent_url: &attachment.permanent_url,
            name: attachment.name.as_deref(),
            content_type: attachment.content_type.as_deref(),
            size: attachment.size,
        }
    }
}

/// A GIF as content hashes see it, without its dimensions.
#[derive(Serialize)]
struct DigestGif<'a> {
    provider_id: &'a str,
    url: &'a Url,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_url: Option<&'a Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
}

impl<'a> From<&'a Gif> for DigestGif<'a> {
    fn from(gif: &'a Gif) -> Self {
        Self {
            provider_id: &gif.provider_id,
            url: &gif.url,
            preview_url: gif.preview_url.as_ref(),
            title: gif.title.as_deref(),
        }
    }
}

/// Checks that width and height come together and are positive and that a duration is
/// within the playback limit.
fn validate_media_layout(
    width: Option<u32>,
    height: Option<u32>,
    duration_milliseconds: Option<u64>,
) -> Result<(), &'static str> {
    match (width, height) {
        (None, None) => {}
        (Some(width), Some(height))
            if (1..=i32::MAX as u32).contains(&width)
                && (1..=i32::MAX as u32).contains(&height) => {}
        _ => return Err("media width and height must be given together as positive pixel counts"),
    }
    if duration_milliseconds
        .is_some_and(|duration| !(1..=MAX_VOICE_DURATION_MILLISECONDS).contains(&duration))
    {
        return Err("media duration must contain 1 millisecond to 48 hours");
    }
    Ok(())
}

/// Validates attachment count and declared size.
pub(crate) fn validate_attachments(
    attachments: &[Attachment],
    voice: Option<&VoiceAttachment>,
) -> Result<(), &'static str> {
    if attachments.len() + usize::from(voice.is_some()) > MAX_ATTACHMENTS {
        return Err("a message or draft may contain at most 100 attachment items including voice");
    }
    for attachment in attachments {
        validate_attachment_metadata(
            &attachment.permanent_url,
            attachment.name.as_deref(),
            attachment.content_type.as_deref(),
            attachment.size,
        )?;
        validate_media_layout(
            attachment.width,
            attachment.height,
            attachment.duration_milliseconds,
        )?;
    }
    if let Some(voice) = voice {
        validate_attachment_metadata(
            &voice.permanent_url,
            voice.name.as_deref(),
            voice.content_type.as_deref(),
            voice.size,
        )?;
        if !voice
            .duration_milliseconds
            .is_some_and(|duration| (1..=MAX_VOICE_DURATION_MILLISECONDS).contains(&duration))
        {
            return Err("voice duration must contain 1 millisecond to 48 hours");
        }
    }
    Ok(())
}

fn validate_attachment_metadata(
    permanent_url: &Url,
    name: Option<&str>,
    content_type: Option<&str>,
    size: Option<u64>,
) -> Result<(), &'static str> {
    if size.is_some_and(|size| size > MAX_ATTACHMENT_BYTES) {
        return Err(
            "an attachment's declared size may not exceed 5 TiB (5,497,558,138,880 bytes, the largest file Silicon Briefcase stores)",
        );
    }
    if permanent_url.scheme() != "https"
        || permanent_url.host_str().is_none()
        || !permanent_url.username().is_empty()
        || permanent_url.password().is_some()
        || permanent_url.as_str().len() > 8_192
    {
        return Err(
            "attachments require a credential-free HTTPS permanent URL of at most 8,192 bytes",
        );
    }
    if name.is_some_and(|name| name.is_empty() || name.chars().count() > 1_024) {
        return Err("attachment name must contain 1 to 1,024 characters");
    }
    if content_type.is_some_and(|value| value.is_empty() || value.len() > 255) {
        return Err("attachment content_type must contain 1 to 255 bytes");
    }
    Ok(())
}

/// The rule a sticker sent with other content breaks.
pub(crate) const STICKER_ALONE: &str =
    "a sticker is a message of its own: send it without text, attachments, voice, speech or a GIF";

/// Said to who sends or saves a longer text. The website and the `dm` command say the same words
/// before they send, so older ones show them too.
pub(crate) const TEXT_TOO_LONG: &str =
    "This message is too long (over 100,000 characters). Please send it as a file instead.";

/// The same for the words of a voice note.
pub(crate) const TRANSCRIPT_TOO_LONG: &str = "This voice_transcript is too long (over 100,000 characters). Please send it as a file instead.";

/// A message-shape rule a request broke (one of [`MessageCreate::validate`]'s messages), as a
/// 422 `validation_error` that also says what to send instead.
#[must_use]
pub fn invalid_content(rule: &'static str) -> crate::AppError {
    let hint = match rule {
        "message text must contain at least one character" => {
            "Write some text, or leave message out when the message carries an attachment, a voice note, speech or a GIF."
        }
        "a message must contain text, an attachment, voice, speech, or a GIF" => {
            "Add message (text), attachments, voice, speech or gif; dm messages send --help (or the MessageCreate schema in openapi.yaml) shows each."
        }
        "a message carries one recording: a voice note (voice) or speech, not both" => {
            "Send the voice note and the spoken message as two messages."
        }
        STICKER_ALONE => {
            "Send the sticker as {\"sticker\": {\"id\": …}} alone (reply_to_message_id and metadata may go with it), and the words as a message after it."
        }
        "speech.script must contain at least one character" => {
            "Write the words to say in speech.script, with cues such as [warmly] before them (dm docs expressive)."
        }
        "speech.script exceeds 5,000 characters" => {
            "Split the script into several spoken messages."
        }
        TEXT_TOO_LONG => {
            "Put the text in a file and attach the file: with + on the website, with dm messages send --attachment LINK in the dm command."
        }
        TRANSCRIPT_TOO_LONG => {
            "The recording may go without voice_transcript, or with its first 100,000 characters."
        }
        "a bundle must contain between 1 and 100 messages"
        | "bundle message_ids must be unique" => {
            "Name 1 to 100 different codes of your own messages in message_ids."
        }
        "voice_transcript requires a voice attachment or speech"
        | "voice_transcript requires a voice attachment" => {
            "Send the transcript with the voice note it transcribes (voice), or put the words in message."
        }
        "voice duration must contain 1 millisecond to 48 hours" => {
            "Send voice.duration_milliseconds: the recording's length in whole milliseconds, 1 to 172800000 (48 hours)."
        }
        "attachments require a credential-free HTTPS permanent URL of at most 8,192 bytes" => {
            "Upload the file somewhere that serves it over https without a password in the link (the DM website uploads to Silicon Briefcase), then send that link."
        }
        "attachment name must contain 1 to 1,024 characters"
        | "attachment content_type must contain 1 to 255 bytes" => {
            "Leave the field out, or send a shorter one."
        }
        "GIF provider_id must contain 1 to 255 bytes"
        | "GIF URL must be HTTPS and at most 8,192 bytes"
        | "GIF preview URL must be HTTPS and at most 8,192 bytes"
        | "GIF title may not exceed 1,000 characters" => {
            "Send a GIF exactly as GET /api/v1/gifs/search (dm gifs search) gives it."
        }
        "silicon address must be ISI@si:handle with a non-empty ISI"
        | "actor ID must be c:handle or si:handle" => {
            "Name accounts by their id (c:ada, si:scout) or address a Silicon's intent as ISI@si:handle (release-notes@si:sol)."
        }
        _ if rule.starts_with("an attachment's declared size") => {
            "Send the file's real size in bytes, or leave size out."
        }
        _ => {
            "Check the message against the MessageCreate schema in openapi.yaml (dm docs openapi)."
        }
    };
    crate::AppError::invalid(rule).with_hint(hint)
}

pub(crate) fn validate_gif(gif: Option<&Gif>) -> Result<(), &'static str> {
    let Some(gif) = gif else {
        return Ok(());
    };
    if gif.provider_id.trim().is_empty() || gif.provider_id.len() > 255 {
        return Err("GIF provider_id must contain 1 to 255 bytes");
    }
    if gif.url.scheme() != "https" || gif.url.as_str().len() > 8_192 {
        return Err("GIF URL must be HTTPS and at most 8,192 bytes");
    }
    if gif
        .preview_url
        .as_ref()
        .is_some_and(|url| url.scheme() != "https" || url.as_str().len() > 8_192)
    {
        return Err("GIF preview URL must be HTTPS and at most 8,192 bytes");
    }
    if gif
        .title
        .as_ref()
        .is_some_and(|title| title.chars().count() > 1_000)
    {
        return Err("GIF title may not exceed 1,000 characters");
    }
    validate_media_layout(gif.width, gif.height, None)
}

#[cfg(test)]
mod tests {
    use super::{Attachment, MessageCreate, VoiceAttachment};

    #[test]
    fn sender_alone_is_not_message_content() {
        let message = MessageCreate::default();
        assert_eq!(
            message.validate(),
            Err("a message must contain text, an attachment, voice, speech, or a GIF")
        );
    }

    #[test]
    fn a_text_or_transcript_has_at_most_100_000_characters() -> Result<(), url::ParseError> {
        // One character of four bytes counts as one.
        let longest = "🙂".repeat(100_000);
        let over = format!("{longest}x");
        let voice = VoiceAttachment {
            permanent_url: "https://files.example/note.webm".parse()?,
            name: None,
            content_type: None,
            size: None,
            duration_milliseconds: Some(4_200),
        };
        let message = |text: &str, transcript: &str| MessageCreate {
            text: Some(text.to_owned()),
            voice: Some(voice.clone()),
            voice_transcript: Some(transcript.to_owned()),
            ..MessageCreate::default()
        };
        assert_eq!(message(&longest, &longest).validate(), Ok(()));
        assert_eq!(message(&over, "x").validate(), Err(super::TEXT_TOO_LONG));
        assert_eq!(
            message("x", &over).validate(),
            Err(super::TRANSCRIPT_TOO_LONG)
        );
        Ok(())
    }

    #[test]
    fn a_sticker_is_content_alone_and_part_of_the_digest() {
        let sticker = |id: u128| MessageCreate {
            sticker: Some(crate::domain::StickerRef {
                id: uuid::Uuid::from_u128(id),
            }),
            ..MessageCreate::default()
        };
        assert_eq!(sticker(1).validate(), Ok(()));
        let with_words = MessageCreate {
            text: Some("hello".to_owned()),
            ..sticker(1)
        };
        assert_eq!(with_words.validate(), Err(super::STICKER_ALONE));
        assert_eq!(sticker(1).content_digest(), sticker(1).content_digest());
        assert_ne!(sticker(1).content_digest(), sticker(2).content_digest());
        assert_ne!(
            sticker(1).content_digest(),
            MessageCreate::default().content_digest()
        );
    }

    #[test]
    fn empty_text_is_not_message_content() {
        let message = MessageCreate {
            text: Some(String::new()),
            ..MessageCreate::default()
        };
        assert_eq!(
            message.validate(),
            Err("message text must contain at least one character")
        );
    }

    #[test]
    fn attachment_size_limit_is_inclusive() {
        let permanent_url = "https://briefcase.example/entries/42"
            .parse()
            .map_err(|error| format!("test URL must parse: {error}"));
        let attachment = permanent_url.map(|permanent_url| Attachment {
            permanent_url,
            name: None,
            content_type: None,
            size: Some(super::MAX_ATTACHMENT_BYTES),
            width: None,
            height: None,
            duration_milliseconds: None,
        });
        assert!(attachment.is_ok_and(|attachment| {
            MessageCreate {
                attachments: vec![attachment],
                ..MessageCreate::default()
            }
            .validate()
            .is_ok()
        }));
    }

    #[test]
    fn content_digest_ignores_sender_routing_metadata() {
        let first = MessageCreate {
            text: Some("hello".to_owned()),
            ..MessageCreate::default()
        };
        let mut second = first.clone();
        second.sender_id = "someone".parse().ok();
        assert_eq!(first.content_digest(), second.content_digest());
    }

    #[test]
    fn absent_transcript_preserves_the_existing_canonical_digest_shape() {
        let message = MessageCreate {
            text: Some("hello".to_owned()),
            ..MessageCreate::default()
        };
        assert_eq!(
            message.content_digest(),
            blake3::hash(br#"{"text":"hello","attachments":[],"voice":null,"gif":null}"#)
        );
    }

    #[test]
    fn credentialed_attachment_urls_are_rejected() {
        let attachment = "https://user:secret@example.com/file"
            .parse()
            .map(|permanent_url| Attachment {
                permanent_url,
                name: None,
                content_type: None,
                size: None,
                width: None,
                height: None,
                duration_milliseconds: None,
            });
        assert!(attachment.is_ok_and(|attachment| {
            MessageCreate {
                attachments: vec![attachment],
                ..MessageCreate::default()
            }
            .validate()
            .is_err()
        }));
    }

    #[test]
    fn media_layout_is_validated_and_left_out_of_the_content_digest()
    -> Result<(), serde_json::Error> {
        let plain = MessageCreate {
            attachments: vec![serde_json::from_value(serde_json::json!(
                "https://media.example/cat.png"
            ))?],
            ..MessageCreate::default()
        };
        let mut sized = plain.clone();
        sized.attachments[0].width = Some(640);
        sized.attachments[0].height = Some(480);
        sized.attachments[0].duration_milliseconds = Some(1_500);
        assert!(sized.validate().is_ok());
        assert_eq!(plain.content_digest(), sized.content_digest());
        assert_eq!(plain.legacy_content_digest(), sized.legacy_content_digest());

        let mut half = plain.clone();
        half.attachments[0].width = Some(640);
        assert!(half.validate().is_err());
        let mut zero = sized.clone();
        zero.attachments[0].height = Some(0);
        assert!(zero.validate().is_err());
        let mut long = sized;
        long.attachments[0].duration_milliseconds =
            Some(super::MAX_VOICE_DURATION_MILLISECONDS + 1);
        assert!(long.validate().is_err());
        Ok(())
    }

    #[test]
    fn voice_duration_is_required_to_be_within_the_product_limit() {
        for duration_milliseconds in [0, super::MAX_VOICE_DURATION_MILLISECONDS + 1] {
            let voice = "https://media.example/voice.ogg"
                .parse()
                .map(|permanent_url| VoiceAttachment {
                    permanent_url,
                    name: None,
                    content_type: Some("audio/ogg".to_owned()),
                    size: None,
                    duration_milliseconds: Some(duration_milliseconds),
                });
            assert!(voice.is_ok_and(|voice| {
                MessageCreate {
                    voice: Some(voice),
                    ..MessageCreate::default()
                }
                .validate()
                .is_err()
            }));
        }
    }

    #[test]
    fn voice_duration_and_transcript_affect_the_content_digest() {
        let first = "https://media.example/voice.ogg"
            .parse()
            .map(|permanent_url| MessageCreate {
                voice: Some(VoiceAttachment {
                    permanent_url,
                    name: None,
                    content_type: Some("audio/ogg".to_owned()),
                    size: None,
                    duration_milliseconds: Some(1_000),
                }),
                voice_transcript: Some("hello".to_owned()),
                ..MessageCreate::default()
            });
        assert!(first.is_ok_and(|first| {
            let mut changed_duration = first.clone();
            if let Some(voice) = &mut changed_duration.voice {
                voice.duration_milliseconds = voice.duration_milliseconds.map(|value| value + 1);
            }
            let mut changed_transcript = first.clone();
            changed_transcript.voice_transcript = Some("goodbye".to_owned());
            first.content_digest() != changed_duration.content_digest()
                && first.content_digest() != changed_transcript.content_digest()
        }));
    }
}
