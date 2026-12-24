//! Cross-device draft synchronization.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    ActorId, Attachment, Gif, MAX_TEXT_CHARACTERS, VoiceAttachment,
    message::{validate_attachments, validate_gif},
};

/// Mutable draft content owned by one actor in one conversation.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct DraftInput {
    /// Arbitrary caller-owned metadata, preserved on every round trip.
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
    /// Message being replied to in the same conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<Uuid>,
    /// Draft text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_content: Option<String>,
    /// Stable HTTPS attachments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Stable HTTPS voice attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    /// Optional client-provided voice transcript.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_transcript: Option<String>,
    /// Optional GIF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
}

/// Versioned synchronized draft.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Draft {
    /// Arbitrary caller-owned metadata, preserved on every round trip.
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
    /// Message being replied to in the same conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<Uuid>,
    /// Parent conversation.
    pub conversation_id: Uuid,
    /// Private owner.
    #[serde(rename = "member_id", alias = "actor_id")]
    pub actor_id: ActorId,
    /// Monotonically increasing version.
    pub version: i64,
    /// Draft text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_content: Option<String>,
    /// Stable HTTPS attachments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Stable HTTPS voice attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceAttachment>,
    /// Optional client-provided voice transcript.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_transcript: Option<String>,
    /// Optional GIF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    /// Last successful write time.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl DraftInput {
    /// Checks documented content limits.
    ///
    /// Empty drafts are accepted because a local-first editor may synchronize
    /// an intentionally cleared composition before deleting it.
    ///
    /// # Errors
    ///
    /// Returns a stable validation message.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self
            .message_content
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_TEXT_CHARACTERS)
        {
            return Err("draft text exceeds 100,000,000 characters");
        }
        if self.voice.is_none() && self.voice_transcript.is_some() {
            return Err("voice_transcript requires a voice attachment");
        }
        if self
            .voice_transcript
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_TEXT_CHARACTERS)
        {
            return Err("voice transcript exceeds 100,000,000 characters");
        }
        validate_attachments(&self.attachments, self.voice.as_ref())?;
        validate_gif(self.gif.as_ref())
    }

    /// Returns the same canonical content digest used by message creation.
    #[must_use]
    pub fn content_digest(&self) -> blake3::Hash {
        super::message::content_digest(
            self.message_content.as_deref(),
            &self.attachments,
            self.voice.as_ref(),
            self.voice_transcript.as_deref(),
            self.gif.as_ref(),
            &self.metadata,
            self.reply_to_message_id,
            None,
            None,
            None,
            None,
        )
    }
}
