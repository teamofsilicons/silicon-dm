//! Internal database row mappings and domain hydration.

use std::{collections::HashMap, str::FromStr as _};

use sqlx::FromRow;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppResult,
    config::endpoints::current_link,
    domain::{
        ActorId, ActorRef, ActorType, Attachment, BundleRef, BundleRole, Gif,
        MAX_VOICE_DURATION_MILLISECONDS, Message, MessageCreate, MessageStatus, Speech,
        VoiceAttachment,
    },
};

use super::PostgresStore;

/// Byte budget for a materialized history/replay page. A single larger
/// message is always allowed, so every valid message remains retrievable.
pub(crate) const MESSAGE_PAGE_BYTE_BUDGET: usize = 16 * 1024 * 1024;

/// A wait the database gave in seconds; what is past is due now.
pub(super) fn wait_of(seconds: f64) -> std::time::Duration {
    std::time::Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(std::time::Duration::MAX)
}

/// An `ILIKE … ESCAPE '\'` pattern for text that contains `query`, whose `%`, `_` and `\` are
/// the characters themselves.
pub(super) fn contains_pattern(query: &str) -> String {
    let mut pattern = String::with_capacity(query.len() + 2);
    pattern.push('%');
    for character in query.chars() {
        if matches!(character, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

/// Counts the full wire payload without allocating a second JSON buffer.
pub(crate) fn message_payload_bytes(message: &Message) -> AppResult<usize> {
    struct ByteCounter(usize);
    impl std::io::Write for ByteCounter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = ByteCounter(0);
    serde_json::to_writer(&mut counter, message).map_err(AppError::internal)?;
    Ok(counter.0)
}

#[derive(Debug, FromRow)]
pub(crate) struct MessageRecord {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub sender_kind: String,
    pub sender_id: String,
    pub sender_address: Option<String>,
    pub recipient_address: Option<String>,
    pub sequence: i64,
    pub status: String,
    pub text_content: Option<String>,
    pub metadata: sqlx::types::Json<serde_json::Map<String, serde_json::Value>>,
    pub reply_to_message_id: Option<Uuid>,
    pub voice_transcript: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub delivered_at: Option<OffsetDateTime>,
    pub read_at: Option<OffsetDateTime>,
    pub via_app: Option<String>,
    pub interface: Option<String>,
    pub interface_url: Option<String>,
    pub speech: Option<sqlx::types::Json<Speech>>,
}

#[derive(Debug, FromRow)]
struct MessageRevisionRecord {
    message_id: Uuid,
    history: sqlx::types::Json<Vec<serde_json::Value>>,
    updated_at: Option<OffsetDateTime>,
    content: Option<sqlx::types::Json<MessageCreate>>,
    deleted_at: Option<OffsetDateTime>,
}

#[derive(Debug, FromRow)]
struct AttachmentRecord {
    message_id: Uuid,
    attachment_kind: String,
    permanent_url: String,
    name: Option<String>,
    content_type: Option<String>,
    declared_size_bytes: Option<i64>,
    duration_milliseconds: Option<i64>,
    width: Option<i32>,
    height: Option<i32>,
}

#[derive(Debug, FromRow)]
struct GifRecord {
    message_id: Uuid,
    provider_id: String,
    url: String,
    preview_url: Option<String>,
    title: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
}

#[derive(Debug, FromRow)]
struct BundleReferenceRecord {
    message_id: Uuid,
    bundle_id: Uuid,
    role: String,
}

#[derive(Debug, FromRow)]
struct MessagePinRecord {
    message_id: Uuid,
    pinned_at: OffsetDateTime,
}

/// What a message's JSON adds to the sizes [`MESSAGE_SIZE_ESTIMATE`] counts: its other fields.
const ESTIMATE_OVERHEAD_BYTES: usize = 4096;

/// SQL for the bytes that everything of any length in a message's answer takes (`message` is
/// the row): its text, transcript, `metadata`, links (an answer names each twice) and history,
/// and the message it replies to, which the answer quotes. A page is chosen by it, so what it
/// leaves out is read without a limit.
pub(crate) const MESSAGE_SIZE_ESTIMATE: &str =
    "(COALESCE(octet_length(message.text_content), 0)::bigint
    + COALESCE(octet_length(message.voice_transcript), 0)::bigint
    + octet_length(message.metadata::text)::bigint
    + COALESCE((SELECT sum(2 * octet_length(attachment.permanent_url)
                           + COALESCE(octet_length(attachment.name), 0))
                FROM message_attachments AS attachment
                WHERE attachment.message_id = message.id), 0)
    + COALESCE((SELECT octet_length(history.history::text)::bigint
                       + COALESCE(octet_length(history.content::text), 0)::bigint
                FROM message_history AS history
                WHERE history.message_id = message.id), 0)
    + COALESCE((SELECT COALESCE(octet_length(quoted.text_content), 0)::bigint
                       + COALESCE(octet_length(quoted.voice_transcript), 0)::bigint
                       + COALESCE((SELECT sum(octet_length(attachment.permanent_url))
                                   FROM message_attachments AS attachment
                                   WHERE attachment.message_id = quoted.id), 0)
                FROM messages AS quoted
                WHERE quoted.id = message.reply_to_message_id), 0))";

impl PostgresStore {
    /// Size estimates for messages, in the order given (missing ones are left out).
    pub(crate) async fn message_size_estimates(&self, ids: &[Uuid]) -> AppResult<Vec<(Uuid, i64)>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let estimates: HashMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(
            sqlx::AssertSqlSafe(format!(
                "SELECT message.id, {MESSAGE_SIZE_ESTIMATE} FROM messages AS message WHERE message.id = ANY($1)"
            )),
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?
        .into_iter()
        .collect();
        Ok(ids
            .iter()
            .filter_map(|id| estimates.get(id).map(|estimate| (*id, *estimate)))
            .collect())
    }

    /// Loads messages in order while they stay within [`MESSAGE_PAGE_BYTE_BUDGET`] (the first
    /// always comes, so every message stays retrievable). The size estimates choose them, so a
    /// message past the budget is never read, and a page is one batch: five queries, not five
    /// per message.
    pub(crate) async fn load_messages_within_budget(
        &self,
        candidates: &[(Uuid, i64)],
    ) -> AppResult<Vec<Message>> {
        let mut planned: usize = 0;
        let mut ids = Vec::with_capacity(candidates.len());
        for (id, estimate) in candidates {
            planned = planned
                .saturating_add(usize::try_from(*estimate).unwrap_or(usize::MAX))
                .saturating_add(ESTIMATE_OVERHEAD_BYTES);
            if !ids.is_empty() && planned > MESSAGE_PAGE_BYTE_BUDGET {
                break;
            }
            ids.push(*id);
        }
        let mut items = self.load_messages(&ids).await?;
        // What JSON escapes takes more bytes than the estimate says.
        let mut payload_bytes: usize = 0;
        let mut fitting = 0;
        for message in &items {
            payload_bytes = payload_bytes.saturating_add(message_payload_bytes(message)?);
            if fitting > 0 && payload_bytes > MESSAGE_PAGE_BYTE_BUDGET {
                break;
            }
            fitting += 1;
        }
        items.truncate(fitting);
        Ok(items)
    }

    pub(crate) async fn load_message(&self, message_id: Uuid) -> AppResult<Message> {
        let messages = self.load_messages(&[message_id]).await?;
        messages.into_iter().next().ok_or(AppError::NotFound)
    }

    pub(crate) async fn load_messages(&self, message_ids: &[Uuid]) -> AppResult<Vec<Message>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let records = sqlx::query_as::<_, MessageRecord>(
            r#"
            SELECT
                id,
                conversation_id,
                sender_kind::text AS sender_kind,
                sender_id,
                sender_address,
                recipient_address,
                sequence,
                status::text AS status,
                text_content,
                metadata,
                reply_to_message_id,
                voice_transcript,
                failure_reason,
                created_at,
                delivered_at,
                read_at,
                via_app,
                interface,
                interface_url,
                speech
            FROM messages
            WHERE id = ANY($1)
            "#,
        )
        .bind(message_ids)
        .fetch_all(self.pool())
        .await?;
        self.hydrate_messages(records, message_ids).await
    }

    pub(crate) async fn hydrate_messages(
        &self,
        records: Vec<MessageRecord>,
        order: &[Uuid],
    ) -> AppResult<Vec<Message>> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        let attachments = sqlx::query_as::<_, AttachmentRecord>(
            r#"
            SELECT
                message_id,
                attachment_kind::text AS attachment_kind,
                permanent_url,
                name,
                content_type,
                declared_size_bytes,
                duration_milliseconds,
                width,
                height
            FROM message_attachments
            WHERE message_id = ANY($1)
            ORDER BY message_id, position
            "#,
        )
        .bind(&ids)
        .fetch_all(self.pool())
        .await?;
        let gifs = sqlx::query_as::<_, GifRecord>(
            r#"
            SELECT message_id, provider_id, url, preview_url, title, width, height
            FROM message_gifs
            WHERE message_id = ANY($1)
            "#,
        )
        .bind(&ids)
        .fetch_all(self.pool())
        .await?;
        let bundle_references = sqlx::query_as::<_, BundleReferenceRecord>(
            r#"
            SELECT message_id, bundle_id, role::text AS role
            FROM message_bundle_items
            WHERE message_id = ANY($1)
            "#,
        )
        .bind(&ids)
        .fetch_all(self.pool())
        .await?;

        let mut attachments_by_message: HashMap<Uuid, Vec<AttachmentRecord>> = HashMap::new();
        for attachment in attachments {
            attachments_by_message
                .entry(attachment.message_id)
                .or_default()
                .push(attachment);
        }
        let gifs_by_message = gifs
            .into_iter()
            .map(|gif| (gif.message_id, gif))
            .collect::<HashMap<_, _>>();
        let bundles_by_message = bundle_references
            .into_iter()
            .map(|bundle| (bundle.message_id, bundle))
            .collect::<HashMap<_, _>>();
        let mut records_by_id = records
            .into_iter()
            .map(|record| (record.id, record))
            .collect::<HashMap<_, _>>();
        let mut messages = Vec::with_capacity(records_by_id.len());

        for message_id in order {
            let Some(record) = records_by_id.remove(message_id) else {
                continue;
            };
            let attachment_records = attachments_by_message
                .remove(message_id)
                .unwrap_or_default();
            let gif = gifs_by_message.get(message_id).map(map_gif).transpose()?;
            let bundle = bundles_by_message
                .get(message_id)
                .map(map_bundle_reference)
                .transpose()?;
            messages.push(map_message(record, attachment_records, gif, bundle)?);
        }
        self.apply_latest_revisions(&ids, &mut messages).await?;
        self.apply_emoji(&ids, &mut messages).await?;
        self.apply_stickers(&ids, &mut messages).await?;
        self.apply_message_pins(&ids, &mut messages).await?;
        Ok(messages)
    }

    async fn apply_message_pins(&self, ids: &[Uuid], messages: &mut [Message]) -> AppResult<()> {
        let pins = sqlx::query_as::<_, MessagePinRecord>(
            "SELECT message_id, pinned_at FROM message_pins WHERE message_id = ANY($1)",
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?;
        let pins = pins
            .into_iter()
            .map(|pin| (pin.message_id, pin.pinned_at))
            .collect::<HashMap<_, _>>();
        for message in messages {
            if message.deleted_at.is_some() {
                message.pinned = false;
                message.pinned_at = None;
            } else if let Some(pinned_at) = pins.get(&message.id) {
                message.pinned = true;
                message.pinned_at = Some(*pinned_at);
            }
        }
        Ok(())
    }

    async fn apply_latest_revisions(
        &self,
        ids: &[Uuid],
        messages: &mut [Message],
    ) -> AppResult<()> {
        let revisions = sqlx::query_as::<_, MessageRevisionRecord>(
            "SELECT message_id, history, updated_at, content, deleted_at FROM message_history WHERE message_id = ANY($1)"
        ).bind(ids).fetch_all(self.pool()).await?;
        let mut revisions = revisions
            .into_iter()
            .map(|row| (row.message_id, row))
            .collect::<HashMap<_, _>>();
        for message in messages {
            if let Some(revision) = revisions.remove(&message.id) {
                let original = serde_json::to_value(&*message).map_err(AppError::internal)?;
                // Pin state belongs to the conversation, not to editable message content. Keep
                // it out of history snapshots so an unpin cannot look like a content edit.
                let mut original = original;
                if let Some(object) = original.as_object_mut() {
                    object.remove("pinned");
                    object.remove("pinned_at");
                }
                message.history = revision
                    .history
                    .0
                    .into_iter()
                    .map(|mut entry| {
                        if entry["content"].is_null() {
                            entry["content"] = original.clone();
                        }
                        entry
                    })
                    .collect();
                message.updated_at = revision.updated_at;
                message.deleted_at = revision.deleted_at;
                let content = if revision.deleted_at.is_some() {
                    MessageCreate::default()
                } else if let Some(content) = revision.content {
                    content.0
                } else {
                    continue;
                };
                message.text = content.text;
                message.attachments = content.attachments;
                message.voice = content.voice;
                message.voice_transcript = content.voice_transcript;
                message.gif = content.gif;
                message.speech = content.speech;
                message.interface = content.interface;
                message.interface_url = content.interface_url;
                message.metadata = content.metadata;
                message.reply_to_message_id = content.reply_to_message_id;
            }
        }
        Ok(())
    }
}

fn map_message(
    record: MessageRecord,
    attachment_records: Vec<AttachmentRecord>,
    gif: Option<Gif>,
    bundle: Option<BundleRef>,
) -> AppResult<Message> {
    let mut attachments = Vec::new();
    let mut voice = None;
    for record in attachment_records {
        match record.attachment_kind.as_str() {
            "attachment" => attachments.push(map_attachment(record)?),
            "voice" => voice = Some(map_voice_attachment(record)?),
            value => return Err(data_error("attachment kind", value)),
        }
    }
    Ok(Message {
        history: Vec::new(),
        updated_at: None,
        deleted_at: None,
        id: record.id,
        conversation_id: record.conversation_id,
        sender: ActorRef {
            actor_type: parse_actor_type(&record.sender_kind)?,
            id: parse_actor_id(&record.sender_id)?,
        },
        sender_id: record
            .sender_address
            .as_deref()
            .map(parse_actor_id)
            .transpose()?,
        recipient_id: record
            .recipient_address
            .as_deref()
            .map(parse_actor_id)
            .transpose()?,
        sequence: record.sequence,
        status: parse_message_status(&record.status)?,
        text: record.text_content,
        metadata: record.metadata.0,
        reply_to_message_id: record.reply_to_message_id,
        attachments,
        voice,
        voice_transcript: record.voice_transcript,
        gif,
        speech: record.speech.map(|speech| speech.0),
        sticker: None,
        bundle,
        created_at: record.created_at,
        delivered_at: record.delivered_at,
        read_at: record.read_at,
        failure_reason: record.failure_reason,
        via_app: record.via_app,
        pinned: false,
        pinned_at: None,
        interface: record.interface,
        interface_url: record.interface_url,
        reactions: Vec::new(),
        custom_emojis: Vec::new(),
    })
}

fn map_attachment(record: AttachmentRecord) -> AppResult<Attachment> {
    let duration_milliseconds = record
        .duration_milliseconds
        .map(u64::try_from)
        .transpose()
        .map_err(|error| data_error("attachment duration", error))?;
    let size = record
        .declared_size_bytes
        .map(u64::try_from)
        .transpose()
        .map_err(|error| data_error("attachment size", error))?;
    Ok(Attachment {
        permanent_url: parse_url(&record.permanent_url, "attachment permanent URL")?,
        name: record.name,
        content_type: record.content_type,
        size,
        width: pixels_from_db(record.width, "attachment width")?,
        height: pixels_from_db(record.height, "attachment height")?,
        duration_milliseconds,
    })
}

fn map_voice_attachment(record: AttachmentRecord) -> AppResult<VoiceAttachment> {
    let size = record
        .declared_size_bytes
        .map(u64::try_from)
        .transpose()
        .map_err(|error| data_error("voice attachment size", error))?;
    let duration_milliseconds = record
        .duration_milliseconds
        .map(u64::try_from)
        .transpose()
        .map_err(|error| data_error("voice duration", error))?;
    if duration_milliseconds
        .is_some_and(|duration| !(1..=MAX_VOICE_DURATION_MILLISECONDS).contains(&duration))
    {
        return Err(data_error(
            "voice duration",
            "duration is outside the supported range",
        ));
    }
    Ok(VoiceAttachment {
        permanent_url: parse_url(&record.permanent_url, "voice attachment permanent URL")?,
        name: record.name,
        content_type: record.content_type,
        size,
        duration_milliseconds,
    })
}

fn map_gif(record: &GifRecord) -> AppResult<Gif> {
    Ok(Gif {
        provider_id: record.provider_id.clone(),
        url: parse_url(&record.url, "GIF URL")?,
        preview_url: record
            .preview_url
            .as_deref()
            .map(|value| parse_url(value, "GIF preview URL"))
            .transpose()?,
        title: record.title.clone(),
        width: pixels_from_db(record.width, "GIF width")?,
        height: pixels_from_db(record.height, "GIF height")?,
    })
}

fn map_bundle_reference(record: &BundleReferenceRecord) -> AppResult<BundleRef> {
    let role = match record.role.as_str() {
        "display" => BundleRole::Display,
        "member" => BundleRole::Member,
        value => return Err(data_error("bundle role", value)),
    };
    Ok(BundleRef {
        id: record.bundle_id,
        role,
    })
}

pub(crate) fn parse_actor_type(value: &str) -> AppResult<ActorType> {
    ActorType::from_str(value).map_err(|error| data_error("actor kind", error))
}

pub(crate) fn parse_actor_id(value: &str) -> AppResult<ActorId> {
    ActorId::from_str(value).map_err(|error| data_error("actor ID", error))
}

pub(crate) fn parse_message_status(value: &str) -> AppResult<MessageStatus> {
    match value {
        "waiting" => Ok(MessageStatus::Waiting),
        "sent" => Ok(MessageStatus::Sent),
        "delivered" => Ok(MessageStatus::Delivered),
        "read" => Ok(MessageStatus::Read),
        "failed" => Ok(MessageStatus::Failed),
        value => Err(data_error("message status", value)),
    }
}

/// Reads a stored pixel count; the schema only allows positive values.
pub(crate) fn pixels_from_db(value: Option<i32>, field: &'static str) -> AppResult<Option<u32>> {
    value
        .map(u32::try_from)
        .transpose()
        .map_err(|error| data_error(field, error))
}

/// Converts a validated pixel count for storage.
pub(crate) fn pixels_to_db(value: Option<u32>) -> AppResult<Option<i32>> {
    value
        .map(i32::try_from)
        .transpose()
        .map_err(|_| AppError::validation("media width or height exceeds supported range"))
}

/// A stored link, with the address its file answers on now.
pub(crate) fn parse_url(value: &str, field: &'static str) -> AppResult<Url> {
    Url::parse(&current_link(value)).map_err(|error| data_error(field, error))
}

pub(crate) fn data_error(field: &'static str, error: impl std::fmt::Display) -> AppError {
    AppError::internal(anyhow::anyhow!(
        "invalid {field} loaded from DM database: {error}"
    ))
}
