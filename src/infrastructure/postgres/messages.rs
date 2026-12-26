//! Message, receipt, and GIF-history persistence.

use serde::Serialize;
use sqlx::{FromRow, Postgres, Transaction};
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppResult,
    application::commands::{RecordReceiptCommand, SendMessageCommand},
    domain::{
        ActorRef, ActorType, Cursor, Gif, GifPage, Message, MessageCreate, MessagePage,
        MessageStatus, OrganizationId, PageRequest, ReceiptStatus,
    },
};

use super::{
    PostgresStore,
    directory::refresh_directory_in,
    idempotency::{IdempotencyClaim, IdempotencyResult, claim, complete, request_hash},
    map_constraint_error,
    rows::{
        MESSAGE_SIZE_ESTIMATE, contains_pattern, parse_actor_id, parse_actor_type,
        parse_message_status, parse_url, pixels_from_db, pixels_to_db,
    },
};

const SEND_MESSAGE_OPERATION: &str = "messages.create";

#[derive(Serialize)]
struct MessageIdempotencyContent<'a> {
    conversation_id: Uuid,
    content_hash: &'a [u8],
    #[serde(skip_serializing_if = "Option::is_none")]
    routing_hash: Option<&'a [u8]>,
}

#[derive(FromRow)]
struct ParticipantRecord {
    actor_kind: String,
    actor_id: String,
}

#[derive(FromRow)]
struct ReceiptRecord {
    id: Uuid,
}

#[derive(FromRow)]
struct MessageSenderRecord {
    sender_kind: String,
    sender_id: String,
    status: String,
    sequence: i64,
}

#[derive(FromRow)]
struct RecentGifRecord {
    provider_id: String,
    url: String,
    preview_url: Option<String>,
    title: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
}

struct MessageAttachmentInsert<'a> {
    message_id: Uuid,
    conversation_id: Uuid,
    organization_id: &'a OrganizationId,
    position: usize,
    kind: &'a str,
    permanent_url: &'a Url,
    name: Option<&'a str>,
    content_type: Option<&'a str>,
    size: Option<u64>,
    duration_milliseconds: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
}

impl PostgresStore {
    /// Lists stable conversation history in newest-first sequence order.
    ///
    /// # Errors
    ///
    /// Returns not found for non-participants and validation errors for an
    /// incompatible cursor or limit.
    pub async fn list_messages(
        &self,
        viewer: &ActorRef,
        conversation_id: Uuid,
        page: &PageRequest,
        include_bundled_members: bool,
    ) -> AppResult<MessagePage> {
        self.require_reader(viewer, conversation_id).await?;
        let limit = page.validated_limit()?;
        let cursor = page
            .cursor
            .as_deref()
            .map(|value| Cursor::decode(value, "messages"))
            .transpose()?;
        if cursor
            .as_ref()
            .is_some_and(|value| value.sequence().is_none())
        {
            return Err(AppError::validation(
                "cursor is invalid for message pagination",
            ));
        }
        let before_sequence = cursor.as_ref().and_then(Cursor::sequence);
        // Fetch only positions (with a size estimate) before choosing a byte-bounded payload
        // page: a lookahead row must never hydrate another maximum-size message. The bound is
        // an index condition in every plan (`COALESCE`, not `$2 IS NULL OR …`): a pooled
        // statement's generic plan otherwise filtered every newer message of the conversation
        // to reach an older page.
        let rows = sqlx::query_as::<_, (Uuid, i64)>(sqlx::AssertSqlSafe(format!(
            r#"
            SELECT message.id, {MESSAGE_SIZE_ESTIMATE} AS estimate
            FROM messages AS message
            WHERE message.conversation_id = $1
              AND message.sequence < COALESCE($2::bigint, 9223372036854775807)
              AND (
                    $3
                    OR NOT EXISTS (
                        SELECT 1
                        FROM message_bundle_items AS bundle_item
                        WHERE bundle_item.message_id = message.id
                          AND bundle_item.role = 'member'
                    )
              )
            ORDER BY message.sequence DESC
            LIMIT $4
            "#
        )))
        .bind(conversation_id)
        .bind(before_sequence)
        .bind(include_bundled_members)
        .bind(i64::from(limit) + 1)
        .fetch_all(self.pool())
        .await?;
        let items = self
            .load_messages_within_budget(&rows[..rows.len().min(usize::from(limit))])
            .await?;
        let has_next = items.len() < rows.len();
        let next_cursor = if has_next {
            items
                .last()
                .map(|message| Cursor::new("messages", message.sequence).encode())
                .transpose()?
        } else {
            None
        };
        Ok(MessagePage { items, next_cursor })
    }

    /// Lists messages in one conversation that contain the requested media kind. The
    /// messages remain full message objects so older interfaces can use their existing
    /// attachment, voice and GIF readers.
    ///
    /// # Errors
    /// Returns not found for an inaccessible conversation and validation errors for a bad
    /// media kind or cursor.
    // Keep the media predicates together so the four views share one stable query and cursor.
    #[allow(clippy::too_many_lines)]
    pub async fn list_media_messages(
        &self,
        viewer: &ActorRef,
        conversation_id: Uuid,
        page: &PageRequest,
        kind: Option<&str>,
    ) -> AppResult<MessagePage> {
        self.require_reader(viewer, conversation_id).await?;
        let kind = kind.unwrap_or("all").trim().to_ascii_lowercase();
        if !matches!(kind.as_str(), "all" | "files" | "audio" | "links") {
            return Err(AppError::validation(
                "kind must be one of all, files, audio or links",
            ));
        }
        let limit = page.validated_limit()?;
        let cursor = page
            .cursor
            .as_deref()
            .map(|value| Cursor::decode(value, "media"))
            .transpose()?;
        if cursor
            .as_ref()
            .is_some_and(|value| value.activity_position().is_none())
        {
            return Err(AppError::validation(
                "cursor is invalid for media pagination",
            ));
        }
        let before = cursor.as_ref().and_then(Cursor::activity_position);
        let rows: Vec<(Uuid, time::OffsetDateTime)> = sqlx::query_as(
            r#"
            SELECT message.id, message.created_at
            FROM messages AS message
            WHERE message.conversation_id = $1
              AND NOT EXISTS (
                    SELECT 1 FROM message_history history
                    WHERE history.message_id = message.id AND history.deleted_at IS NOT NULL
              )
              AND (message.created_at, message.id) < (
                    COALESCE($2::timestamptz, 'infinity'::timestamptz),
                    COALESCE($3::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
              )
              AND CASE $4
                    WHEN 'all' THEN (
                        EXISTS (SELECT 1 FROM message_attachments a WHERE a.message_id = message.id)
                        OR EXISTS (SELECT 1 FROM message_gifs g WHERE g.message_id = message.id)
                        OR message.speech IS NOT NULL
                        OR EXISTS (SELECT 1 FROM message_stickers s WHERE s.message_id = message.id)
                    )
                    WHEN 'audio' THEN (
                        message.speech IS NOT NULL
                        OR EXISTS (SELECT 1 FROM message_attachments a
                                   WHERE a.message_id = message.id
                                     AND (a.attachment_kind = 'voice' OR a.content_type LIKE 'audio/%'))
                    )
                    WHEN 'links' THEN EXISTS (
                        SELECT 1 FROM message_attachments a
                        WHERE a.message_id = message.id
                          AND a.attachment_kind = 'attachment'
                          AND NOT EXISTS (SELECT 1 FROM message_gifs g WHERE g.message_id = message.id)
                          AND NOT EXISTS (SELECT 1 FROM message_stickers s WHERE s.message_id = message.id)
                          AND a.name IS NULL
                          AND a.content_type IS NULL
                          AND a.declared_size_bytes IS NULL
                          AND a.duration_milliseconds IS NULL
                          AND a.width IS NULL
                          AND a.height IS NULL
                    )
                    ELSE (
                        EXISTS (SELECT 1 FROM message_gifs g WHERE g.message_id = message.id)
                        OR EXISTS (SELECT 1 FROM message_stickers s WHERE s.message_id = message.id)
                        OR EXISTS (
                            SELECT 1 FROM message_attachments a
                            WHERE a.message_id = message.id
                              AND a.attachment_kind = 'attachment'
                              AND COALESCE(a.content_type, '') NOT LIKE 'audio/%'
                              AND (a.name IS NOT NULL OR a.content_type IS NOT NULL
                                   OR a.declared_size_bytes IS NOT NULL OR a.duration_milliseconds IS NOT NULL
                                   OR a.width IS NOT NULL OR a.height IS NOT NULL)
                        )
                    )
                  END
            ORDER BY message.created_at DESC, message.id DESC
            LIMIT $5
            "#,
        )
        .bind(conversation_id)
        .bind(before.map(|(time, _)| time))
        .bind(before.map(|(_, id)| id))
        .bind(kind)
        .bind(i64::from(limit) + 1)
        .fetch_all(self.pool())
        .await?;
        let ids: Vec<Uuid> = rows
            .iter()
            .take(usize::from(limit))
            .map(|(id, _)| *id)
            .collect();
        let estimates = self.message_size_estimates(&ids).await?;
        let items = self.load_messages_within_budget(&estimates).await?;
        let has_next = items.len() < rows.len();
        let next_cursor = if has_next {
            items
                .last()
                .map(|message| Cursor::activity("media", message.created_at, message.id).encode())
                .transpose()?
        } else {
            None
        };
        Ok(MessagePage { items, next_cursor })
    }

    /// Searches current message text, voice transcripts and attachment metadata for the
    /// account's readable conversations.
    ///
    /// # Errors
    /// Returns validation errors for an incompatible cursor and database failures.
    pub async fn search_messages(
        &self,
        viewer: &ActorRef,
        conversation_id: Option<Uuid>,
        query: &str,
        page: &PageRequest,
    ) -> AppResult<MessagePage> {
        let limit = page.validated_limit()?;
        let cursor = page
            .cursor
            .as_deref()
            .map(|value| Cursor::decode(value, "search"))
            .transpose()?;
        if cursor
            .as_ref()
            .is_some_and(|value| value.activity_position().is_none())
        {
            return Err(AppError::validation(
                "cursor is invalid for search pagination",
            ));
        }
        let before = cursor.as_ref().and_then(Cursor::activity_position);
        let pattern = contains_pattern(query);
        let rows: Vec<(Uuid, time::OffsetDateTime)> = sqlx::query_as(
            r#"
            SELECT message.id, message.created_at
            FROM messages AS message
            JOIN effective_conversation_participants participant
              ON participant.conversation_id = message.conversation_id
             AND participant.actor_kind = $1::text::actor_kind
             AND participant.actor_id = $2
            WHERE ($3::uuid IS NULL OR message.conversation_id = $3)
              AND NOT EXISTS (
                    SELECT 1 FROM message_history history
                    WHERE history.message_id = message.id AND history.deleted_at IS NOT NULL
              )
              AND (message.created_at, message.id) < (
                    COALESCE($4::timestamptz, 'infinity'::timestamptz),
                    COALESCE($5::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
              )
              AND (
                    COALESCE(message.text_content, '') ILIKE $6 ESCAPE '\'
                    OR EXISTS (SELECT 1 FROM message_history history
                               WHERE history.message_id = message.id
                                 AND COALESCE(history.content->>'message', '') ILIKE $6 ESCAPE '\')
                    OR COALESCE(message.voice_transcript, '') ILIKE $6 ESCAPE '\'
                    OR EXISTS (SELECT 1 FROM message_history history
                               WHERE history.message_id = message.id
                                 AND COALESCE(history.content->>'voice_transcript', '') ILIKE $6 ESCAPE '\')
                    OR EXISTS (SELECT 1 FROM message_attachments attachment
                               WHERE attachment.message_id = message.id
                                 AND (attachment.permanent_url ILIKE $6 ESCAPE '\'
                                      OR COALESCE(attachment.name, '') ILIKE $6 ESCAPE '\'))
                    OR EXISTS (SELECT 1 FROM message_gifs gif
                               WHERE gif.message_id = message.id
                                 AND (gif.url ILIKE $6 ESCAPE '\'
                                      OR COALESCE(gif.title, '') ILIKE $6 ESCAPE '\'))
              )
            ORDER BY message.created_at DESC, message.id DESC
            LIMIT $7
            "#,
        )
        .bind(viewer.actor_type.as_str())
        .bind(viewer.id.as_str())
        .bind(conversation_id)
        .bind(before.map(|(time, _)| time))
        .bind(before.map(|(_, id)| id))
        .bind(pattern)
        .bind(i64::from(limit) + 1)
        .fetch_all(self.pool())
        .await?;
        let ids: Vec<Uuid> = rows
            .iter()
            .take(usize::from(limit))
            .map(|(id, _)| *id)
            .collect();
        let estimates = self.message_size_estimates(&ids).await?;
        let items = self.load_messages_within_budget(&estimates).await?;
        let has_next = items.len() < rows.len();
        let next_cursor = if has_next {
            items
                .last()
                .map(|message| Cursor::activity("search", message.created_at, message.id).encode())
                .transpose()?
        } else {
            None
        };
        Ok(MessagePage { items, next_cursor })
    }

    /// Durably accepts a message, assigns its sequence, and enqueues all
    /// recipient deliveries in one transaction.
    ///
    /// # Errors
    ///
    /// Rejects invalid content, sender mismatch, non-participant access, and
    /// conflicting idempotency reuse.
    #[allow(
        clippy::too_many_lines,
        reason = "message acceptance, outbox creation, history update, draft clear, and idempotency form one transaction"
    )]
    pub async fn send_message(&self, command: SendMessageCommand) -> AppResult<Message> {
        let initiator = command.sender.clone();
        command
            .content
            .validate()
            .map_err(crate::domain::invalid_content)?;
        if command
            .content
            .sender_id
            .as_ref()
            .is_some_and(|sender_id| !sender_id.addresses(&command.sender))
        {
            return Err(AppError::Forbidden);
        }
        let content_hash = command.content.content_digest();
        let legacy_content_hash = command.content.legacy_content_digest();
        let routing_hash = command.content.routing_digest();
        let hash = request_hash(&MessageIdempotencyContent {
            conversation_id: command.conversation_id,
            content_hash: content_hash.as_bytes(),
            routing_hash: routing_hash.as_ref().map(|hash| hash.as_bytes().as_slice()),
        })?;
        let mut transaction = self.pool().begin().await?;
        let partition =
            require_participant_in(&mut transaction, &command.sender, command.conversation_id)
                .await?;
        refresh_directory_in(
            &mut transaction,
            &partition,
            std::slice::from_ref(&initiator),
        )
        .await?;
        // Transaction-local state cannot leak to another request on this pooled
        // connection, and commits or rolls back with the source delivery event.
        sqlx::query("SELECT set_config('dm.ting_originator',$1,true)")
            .bind(
                serde_json::json!({
                    "organization_id": partition.as_str(),
                    "actor_kind": initiator.actor_type.as_str(),
                    "actor_id": initiator.id.as_str(),
                })
                .to_string(),
            )
            .execute(&mut *transaction)
            .await?;
        let accounts = OrganizationId::accounts();
        refresh_directory_in(
            &mut transaction,
            &accounts,
            std::slice::from_ref(&command.sender),
        )
        .await?;
        let claim = claim(
            &mut transaction,
            &accounts,
            &command.sender,
            SEND_MESSAGE_OPERATION,
            &command.idempotency_key,
            &hash,
        )
        .await?;
        let message_id = match claim {
            IdempotencyClaim::Replay(resource_id) => resource_id,
            IdempotencyClaim::Acquired => {
                let message_id = insert_message_in(
                    &mut transaction,
                    &partition,
                    command.conversation_id,
                    &command.sender,
                    &command.content,
                    &content_hash,
                    command.via_app.as_deref(),
                )
                .await?;
                if let Some(job) = &command.speech {
                    // Rendering is queued with the message, so a crash never loses it; the
                    // sender's speech limits are charged here (a replay is never charged).
                    if let Err(limit) = super::speech::queue_speech_render_in(
                        &mut transaction,
                        message_id,
                        &command.sender,
                        job,
                    )
                    .await?
                    {
                        return Err(super::speech::limit_error(
                            limit,
                            limit_allowance(limit, job),
                        ));
                    }
                }
                enqueue_message_deliveries_in(
                    &mut transaction,
                    &partition,
                    command.conversation_id,
                    message_id,
                    &command.sender,
                )
                .await?;
                update_recent_gif_in(
                    &mut transaction,
                    &partition,
                    &command.sender,
                    message_id,
                    command.content.gif.as_ref(),
                )
                .await?;
                let matching_draft = sqlx::query(
                    r#"
                    UPDATE drafts
                    SET version = version + 1,
                        content_hash_version = 3
                    WHERE conversation_id = $1
                      AND actor_kind = $2::text::actor_kind
                      AND actor_id = $3
                      AND (
                            (content_hash_version IN (2, 3) AND content_hash = $4)
                            OR (content_hash_version = 1 AND content_hash = $5)
                      )
                    "#,
                )
                .bind(command.conversation_id)
                .bind(command.sender.actor_type.as_str())
                .bind(command.sender.id.as_str())
                .bind(content_hash.as_bytes().as_slice())
                .bind(
                    if command.content.metadata.is_empty()
                        && command.content.reply_to_message_id.is_none()
                    {
                        Some(legacy_content_hash.as_bytes().as_slice())
                    } else {
                        None
                    },
                )
                .execute(&mut *transaction)
                .await
                .map_err(map_constraint_error)?;
                if matching_draft.rows_affected() == 1 {
                    sqlx::query(
                        r#"
                        DELETE FROM draft_attachments
                        WHERE conversation_id = $1
                          AND actor_kind = $2::text::actor_kind
                          AND actor_id = $3
                        "#,
                    )
                    .bind(command.conversation_id)
                    .bind(command.sender.actor_type.as_str())
                    .bind(command.sender.id.as_str())
                    .execute(&mut *transaction)
                    .await
                    .map_err(map_constraint_error)?;
                    sqlx::query(
                        r#"
                        DELETE FROM draft_gifs
                        WHERE conversation_id = $1
                          AND actor_kind = $2::text::actor_kind
                          AND actor_id = $3
                        "#,
                    )
                    .bind(command.conversation_id)
                    .bind(command.sender.actor_type.as_str())
                    .bind(command.sender.id.as_str())
                    .execute(&mut *transaction)
                    .await
                    .map_err(map_constraint_error)?;
                    sqlx::query(
                        r#"
                        DELETE FROM drafts
                        WHERE conversation_id = $1
                          AND actor_kind = $2::text::actor_kind
                          AND actor_id = $3
                        "#,
                    )
                    .bind(command.conversation_id)
                    .bind(command.sender.actor_type.as_str())
                    .bind(command.sender.id.as_str())
                    .execute(&mut *transaction)
                    .await
                    .map_err(map_constraint_error)?;
                }
                complete(
                    &mut transaction,
                    &accounts,
                    &command.sender,
                    SEND_MESSAGE_OPERATION,
                    &command.idempotency_key,
                    IdempotencyResult {
                        resource_type: "message",
                        resource_id: message_id,
                        response_status: 202,
                    },
                )
                .await?;
                message_id
            }
        };
        transaction.commit().await.map_err(map_constraint_error)?;
        drop(command);
        self.load_message(message_id).await
    }

    /// Records an idempotent monotonic device receipt and durably notifies the
    /// original sender of a newly reached state.
    ///
    /// # Errors
    ///
    /// Rejects malformed device IDs, sender self-receipts, non-participant
    /// access, missing messages, and durable invariant violations.
    #[allow(
        clippy::too_many_lines,
        reason = "device receipt normalization and aggregate-status outbox transition must be inspected atomically"
    )]
    pub async fn record_receipt(&self, command: RecordReceiptCommand) -> AppResult<Message> {
        let message_id = command.message_id;
        self.record_receipt_without_payload(command).await?;
        self.load_message(message_id).await
    }

    /// Records a receipt when the caller only needs the acknowledged position.
    ///
    /// # Errors
    /// Returns the same validation and storage failures as `record_receipt`.
    #[allow(
        clippy::too_many_lines,
        reason = "receipt persistence and aggregate-status transition are atomic"
    )]
    pub async fn record_receipt_without_payload(
        &self,
        command: RecordReceiptCommand,
    ) -> AppResult<()> {
        validate_device_id(&command.device_id)?;
        let mut transaction = self.pool().begin().await?;
        let partition = require_participant_in(
            &mut transaction,
            &command.recipient,
            command.conversation_id,
        )
        .await?;
        let message = sqlx::query_as::<_, MessageSenderRecord>(
            r#"
            SELECT
                sender_kind::text AS sender_kind,
                sender_id,
                status::text AS status,
                sequence
            FROM messages
            WHERE id = $1 AND conversation_id = $2 AND organization_id = $3
            FOR UPDATE
            "#,
        )
        .bind(command.message_id)
        .bind(command.conversation_id)
        .bind(partition.as_str())
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(AppError::NotFound)?;
        let previous_aggregate_status = parse_message_status(&message.status)?;
        let sender = ActorRef {
            actor_type: parse_actor_type(&message.sender_kind)?,
            id: parse_actor_id(&message.sender_id)?,
        };
        if sender == command.recipient {
            return Err(AppError::invalid(
                "a message sender cannot acknowledge their own message: receipts are how its recipients say they have it",
            )
            .with_hint("Skip your own messages (their sender is you); your message's status (message_status events) says how its recipients have it. POST …/receipts with receipts.read and up_to marks only others' messages."));
        }
        let existing = sqlx::query_as::<_, ReceiptRecord>(
            r#"
            SELECT id
            FROM message_receipts
            WHERE message_id = $1
              AND recipient_kind = $2::text::actor_kind
              AND recipient_id = $3
              AND device_id = $4
            FOR UPDATE
            "#,
        )
        .bind(command.message_id)
        .bind(command.recipient.actor_type.as_str())
        .bind(command.recipient.id.as_str())
        .bind(&command.device_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let requested_status = receipt_status_name(command.status);
        let receipt_id = existing
            .as_ref()
            .map_or_else(Uuid::now_v7, |record| record.id);
        // A read the account had not made on any device yet changes its unread count: its
        // other devices hear of it (a read event).
        let newly_read = command.status == ReceiptStatus::Read
            && !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM message_receipts WHERE message_id = $1
                     AND recipient_kind = $2::text::actor_kind AND recipient_id = $3
                     AND status = 'read')",
            )
            .bind(command.message_id)
            .bind(command.recipient.actor_type.as_str())
            .bind(command.recipient.id.as_str())
            .fetch_one(&mut *transaction)
            .await?;
        sqlx::query(
            r#"
            INSERT INTO message_receipts (
                id,
                message_id,
                conversation_id,
                organization_id,
                recipient_kind,
                recipient_id,
                device_id,
                status,
                read_at
            )
            VALUES (
                $1, $2, $3, $4, $5::text::actor_kind, $6, $7,
                $8::text::receipt_status,
                CASE WHEN $8 = 'read' THEN clock_timestamp() ELSE NULL END
            )
            ON CONFLICT (message_id, recipient_kind, recipient_id, device_id) DO UPDATE
            SET status = CASE
                    WHEN message_receipts.status = 'read' THEN 'read'
                    ELSE EXCLUDED.status
                END,
                read_at = CASE
                    WHEN message_receipts.status = 'read' THEN message_receipts.read_at
                    WHEN EXCLUDED.status = 'read' THEN GREATEST(
                        message_receipts.delivered_at,
                        clock_timestamp()
                    )
                    ELSE NULL
                END
            "#,
        )
        .bind(receipt_id)
        .bind(command.message_id)
        .bind(command.conversation_id)
        .bind(partition.as_str())
        .bind(command.recipient.actor_type.as_str())
        .bind(command.recipient.id.as_str())
        .bind(&command.device_id)
        .bind(requested_status)
        .execute(&mut *transaction)
        .await
        .map_err(map_constraint_error)?;

        let aggregate_status = sqlx::query_scalar::<_, String>(
            r#"
            SELECT status::text
            FROM messages
            WHERE id = $1
            "#,
        )
        .bind(command.message_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(map_constraint_error)
        .and_then(|status| parse_message_status(&status))?;
        let announce = aggregate_status != previous_aggregate_status
            && matches!(
                aggregate_status,
                MessageStatus::Delivered | MessageStatus::Read
            );
        // The read position before any stream, as every writer that moves it takes them.
        if command.status == ReceiptStatus::Read {
            super::read_states::advance_read_state_in(
                &mut transaction,
                command.conversation_id,
                &command.recipient,
                Some(message.sequence),
            )
            .await?;
        }
        // The sender's stream (its message's new status) and the reader's (the read event)
        // are locked together, in the order every writer takes streams in.
        let mut streams: Vec<(&str, &str)> = Vec::new();
        if announce {
            streams.push((sender.actor_type.as_str(), sender.id.as_str()));
        }
        if newly_read {
            streams.push((
                command.recipient.actor_type.as_str(),
                command.recipient.id.as_str(),
            ));
        }
        super::read_states::lock_streams_in(&mut transaction, &streams).await?;
        if announce {
            enqueue_message_status_delivery_in(
                &mut transaction,
                &partition,
                command.conversation_id,
                command.message_id,
                receipt_id,
                aggregate_status,
                &sender,
            )
            .await?;
        }
        if newly_read {
            super::read_states::record_read_event_in(
                &mut transaction,
                command.conversation_id,
                &command.recipient,
            )
            .await?;
        }
        transaction.commit().await.map_err(map_constraint_error)
    }

    /// Returns a Carbon's durable 20-item GIF MRU; Silicons have no history.
    ///
    /// # Errors
    ///
    /// Propagates database failures and reports malformed durable GIF data as
    /// an internal error.
    pub async fn recent_gifs(&self, actor: &ActorRef) -> AppResult<GifPage> {
        if actor.actor_type == ActorType::Silicon {
            return Ok(GifPage { items: Vec::new() });
        }
        // A Carbon's GIFs may live in several storage partitions (each conversation's);
        // the newest use of each GIF wins.
        let records = sqlx::query_as::<_, RecentGifRecord>(
            r#"
            SELECT provider_id, url, preview_url, title, width, height FROM (
                SELECT DISTINCT ON (provider_id) provider_id, url, preview_url, title, width, height, last_used_at
                FROM recent_gifs
                WHERE carbon_id = $1
                ORDER BY provider_id, last_used_at DESC
            ) newest
            ORDER BY last_used_at DESC, provider_id DESC
            LIMIT 20
            "#,
        )
        .bind(actor.id.as_str())
        .fetch_all(self.pool())
        .await?;
        let items = records
            .into_iter()
            .map(|record| {
                Ok(Gif {
                    provider_id: record.provider_id,
                    url: parse_url(&record.url, "recent GIF URL")?,
                    preview_url: record
                        .preview_url
                        .as_deref()
                        .map(|url| parse_url(url, "recent GIF preview URL"))
                        .transpose()?,
                    title: record.title,
                    width: pixels_from_db(record.width, "recent GIF width")?,
                    height: pixels_from_db(record.height, "recent GIF height")?,
                })
            })
            .collect::<AppResult<Vec<_>>>()?;
        Ok(GifPage { items })
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "the helper inserts one sealed message aggregate and all content children in a single transaction"
)]
pub(crate) async fn insert_message_in(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: &OrganizationId,
    conversation_id: Uuid,
    sender: &ActorRef,
    content: &MessageCreate,
    content_hash: &blake3::Hash,
    via_app: Option<&str>,
) -> AppResult<Uuid> {
    if let Some(recipient) = &content.recipient_id {
        let participants = participant_records_in(transaction, conversation_id).await?;
        let valid = participants.iter().any(|p| {
            let Ok(id) = parse_actor_id(&p.actor_id) else {
                return false;
            };
            let Ok(actor_type) = parse_actor_type(&p.actor_kind) else {
                return false;
            };
            recipient.addresses(&ActorRef { actor_type, id })
        });
        if !valid {
            return Err(AppError::validation(
                "recipient_id must address a participant in this conversation; ISI requires a silicon",
            ));
        }
    }
    let sender_address = content
        .sender_id
        .as_ref()
        .filter(|id| id.address_parts().is_ok_and(|(_, isi)| isi.is_some()));
    let message_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO messages (
            id,
            conversation_id,
            organization_id,
            sender_kind,
            sender_id,
            sequence,
            status,
            text_content,
            voice_transcript,
            content_hash_version,
            content_hash,
            metadata,
            reply_to_message_id,
            sender_address,
            recipient_address,
            via_app,
            interface,
            interface_url,
            speech
        )
        VALUES (
            $1, $2, $3, $4::text::actor_kind, $5, 1, 'sent', $6, $7,
            3, $8, $9, $10, $11, $12, $13, $14, $15, $16
        )
        "#,
    )
    .bind(message_id)
    .bind(conversation_id)
    .bind(organization_id.as_str())
    .bind(sender.actor_type.as_str())
    .bind(sender.id.as_str())
    .bind(&content.text)
    .bind(&content.voice_transcript)
    .bind(content_hash.as_bytes().as_slice())
    .bind(sqlx::types::Json(&content.metadata))
    .bind(content.reply_to_message_id)
    .bind(sender_address.map(crate::domain::ActorId::as_str))
    .bind(
        content
            .recipient_id
            .as_ref()
            .map(crate::domain::ActorId::as_str),
    )
    .bind(via_app)
    .bind(&content.interface)
    .bind(&content.interface_url)
    .bind(content.speech.as_ref().map(sqlx::types::Json))
    .execute(&mut **transaction)
    .await
    .map_err(map_constraint_error)?;

    for (position, attachment) in content.attachments.iter().enumerate() {
        insert_attachment_in(
            transaction,
            MessageAttachmentInsert {
                message_id,
                conversation_id,
                organization_id,
                position,
                kind: "attachment",
                permanent_url: &attachment.permanent_url,
                name: attachment.name.as_deref(),
                content_type: attachment.content_type.as_deref(),
                size: attachment.size,
                duration_milliseconds: attachment.duration_milliseconds,
                width: attachment.width,
                height: attachment.height,
            },
        )
        .await?;
    }
    if let Some(voice) = &content.voice {
        insert_attachment_in(
            transaction,
            MessageAttachmentInsert {
                message_id,
                conversation_id,
                organization_id,
                position: 100,
                kind: "voice",
                permanent_url: &voice.permanent_url,
                name: voice.name.as_deref(),
                content_type: voice.content_type.as_deref(),
                size: voice.size,
                duration_milliseconds: voice.duration_milliseconds,
                width: None,
                height: None,
            },
        )
        .await?;
    }
    if let Some(gif) = &content.gif {
        sqlx::query(
            r#"
            INSERT INTO message_gifs (
                message_id,
                conversation_id,
                organization_id,
                provider_id,
                url,
                preview_url,
                title,
                width,
                height
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(message_id)
        .bind(conversation_id)
        .bind(organization_id.as_str())
        .bind(&gif.provider_id)
        .bind(gif.url.as_str())
        .bind(gif.preview_url.as_ref().map(url::Url::as_str))
        .bind(&gif.title)
        .bind(pixels_to_db(gif.width)?)
        .bind(pixels_to_db(gif.height)?)
        .execute(&mut **transaction)
        .await
        .map_err(map_constraint_error)?;
    }
    super::emoji::record_message_emoji_in(transaction, message_id, sender, content.text.as_deref())
        .await?;
    if let Some(sticker) = &content.sticker {
        super::stickers::record_message_sticker_in(transaction, message_id, sticker.id).await?;
    }
    sqlx::query(
        r#"
        UPDATE conversations
        SET updated_at = transaction_timestamp()
        WHERE id = $1 AND organization_id = $2
        "#,
    )
    .bind(conversation_id)
    .bind(organization_id.as_str())
    .execute(&mut **transaction)
    .await?;
    Ok(message_id)
}

pub(crate) async fn enqueue_message_deliveries_in(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: &OrganizationId,
    conversation_id: Uuid,
    message_id: Uuid,
    _sender: &ActorRef,
) -> AppResult<()> {
    let participants = participant_records_in(transaction, conversation_id).await?;
    // Each of these first-revision rows also records its account (the sender aside) in
    // message_recipients (the trigger of migration 0049): the message's aggregate status counts
    // their receipts, however the group changes later and however long the outbox keeps these
    // deliveries.
    for participant in participants {
        let target = ActorRef {
            actor_type: parse_actor_type(&participant.actor_kind)?,
            id: parse_actor_id(&participant.actor_id)?,
        };
        sqlx::query(
            r#"
            INSERT INTO actor_deliveries (
                id,
                organization_id,
                target_kind,
                target_id,
                sequence,
                delivery_kind,
                conversation_id,
                message_id
            )
            VALUES ($1, $2, $3::text::actor_kind, $4, 1, 'message', $5, $6)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(organization_id.as_str())
        .bind(target.actor_type.as_str())
        .bind(target.id.as_str())
        .bind(conversation_id)
        .bind(message_id)
        .execute(&mut **transaction)
        .await
        .map_err(map_constraint_error)?;
        notify_actor_in(transaction, &target).await?;
    }
    Ok(())
}

async fn insert_attachment_in(
    transaction: &mut Transaction<'_, Postgres>,
    input: MessageAttachmentInsert<'_>,
) -> AppResult<()> {
    let position = i16::try_from(input.position)
        .map_err(|_| AppError::validation("attachment position exceeds supported range"))?;
    let size = input
        .size
        .map(i64::try_from)
        .transpose()
        .map_err(|_| AppError::validation("attachment size exceeds supported range"))?;
    let duration = input
        .duration_milliseconds
        .map(i64::try_from)
        .transpose()
        .map_err(|_| AppError::validation("voice duration exceeds supported range"))?;
    sqlx::query(
        r#"
        INSERT INTO message_attachments (
            message_id,
            conversation_id,
            organization_id,
            position,
            attachment_kind,
            permanent_url,
            name,
            content_type,
            declared_size_bytes,
            duration_milliseconds,
            width,
            height
        )
        VALUES ($1, $2, $3, $4, $5::text::attachment_kind, $6, $7, $8, $9, $10, $11, $12)
        "#,
    )
    .bind(input.message_id)
    .bind(input.conversation_id)
    .bind(input.organization_id.as_str())
    .bind(position)
    .bind(input.kind)
    .bind(input.permanent_url.as_str())
    .bind(input.name)
    .bind(input.content_type)
    .bind(size)
    .bind(duration)
    .bind(pixels_to_db(input.width)?)
    .bind(pixels_to_db(input.height)?)
    .execute(&mut **transaction)
    .await
    .map_err(map_constraint_error)?;
    Ok(())
}

async fn update_recent_gif_in(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: &OrganizationId,
    sender: &ActorRef,
    message_id: Uuid,
    gif: Option<&Gif>,
) -> AppResult<()> {
    let Some(gif) = gif else {
        return Ok(());
    };
    if sender.actor_type != ActorType::Carbon {
        return Ok(());
    }
    sqlx::query(
        r#"
        INSERT INTO recent_gifs (
            organization_id,
            carbon_id,
            provider_id,
            url,
            preview_url,
            title,
            last_message_id,
            width,
            height
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        ON CONFLICT (organization_id, carbon_id, provider_id) DO UPDATE
        SET url = EXCLUDED.url,
            preview_url = EXCLUDED.preview_url,
            title = EXCLUDED.title,
            width = EXCLUDED.width,
            height = EXCLUDED.height,
            last_message_id = EXCLUDED.last_message_id,
            last_used_at = transaction_timestamp()
        "#,
    )
    .bind(organization_id.as_str())
    .bind(sender.id.as_str())
    .bind(&gif.provider_id)
    .bind(gif.url.as_str())
    .bind(gif.preview_url.as_ref().map(url::Url::as_str))
    .bind(&gif.title)
    .bind(message_id)
    .bind(pixels_to_db(gif.width)?)
    .bind(pixels_to_db(gif.height)?)
    .execute(&mut **transaction)
    .await
    .map_err(map_constraint_error)?;
    Ok(())
}

async fn enqueue_message_status_delivery_in(
    transaction: &mut Transaction<'_, Postgres>,
    organization_id: &OrganizationId,
    conversation_id: Uuid,
    message_id: Uuid,
    causal_receipt_id: Uuid,
    status: MessageStatus,
    sender: &ActorRef,
) -> AppResult<()> {
    let result = sqlx::query(
        r#"
        INSERT INTO actor_deliveries (
            id,
            organization_id,
            target_kind,
            target_id,
            delivery_kind,
            conversation_id,
            message_id,
            receipt_id,
            aggregate_status
        )
        VALUES (
            $1, $2, $3::text::actor_kind, $4, 'message_status', $5, $6,
            $7, $8::text::message_status
        )
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(organization_id.as_str())
    .bind(sender.actor_type.as_str())
    .bind(sender.id.as_str())
    .bind(conversation_id)
    .bind(message_id)
    .bind(causal_receipt_id)
    .bind(message_status_name(status))
    .execute(&mut **transaction)
    .await
    .map_err(map_constraint_error)?;
    if result.rows_affected() == 1 {
        notify_actor_in(transaction, sender).await?;
    }
    Ok(())
}

/// Wakes the account's long-polling sync requests and the Ting worker after commit.
pub(crate) async fn notify_actor_in(
    transaction: &mut Transaction<'_, Postgres>,
    actor: &ActorRef,
) -> AppResult<()> {
    notify_account_in(transaction, actor.id.as_str()).await
}

/// [`notify_actor_in`] for an account named by its storage key.
pub(crate) async fn notify_account_in(
    transaction: &mut Transaction<'_, Postgres>,
    account: &str,
) -> AppResult<()> {
    let payload = serde_json::json!({ "account": account }).to_string();
    sqlx::query("SELECT pg_notify('dm_delivery', $1)")
        .bind(payload)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

async fn participant_records_in(
    transaction: &mut Transaction<'_, Postgres>,
    conversation_id: Uuid,
) -> AppResult<Vec<ParticipantRecord>> {
    sqlx::query_as::<_, ParticipantRecord>(
        r#"
        SELECT actor_kind::text AS actor_kind, actor_id
        FROM effective_conversation_participants
        WHERE conversation_id = $1
        ORDER BY actor_kind, actor_id
        "#,
    )
    .bind(conversation_id)
    .fetch_all(&mut **transaction)
    .await
    .map_err(AppError::database)
}

/// Requires an effective participant and returns the conversation's storage partition.
pub(crate) async fn require_participant_in(
    transaction: &mut Transaction<'_, Postgres>,
    actor: &ActorRef,
    conversation_id: Uuid,
) -> AppResult<OrganizationId> {
    let partition: Option<String> = sqlx::query_scalar(
        r#"
        SELECT organization_id
        FROM effective_conversation_participants
        WHERE conversation_id = $1
          AND actor_kind = $2::text::actor_kind
          AND actor_id = $3
        "#,
    )
    .bind(conversation_id)
    .bind(actor.actor_type.as_str())
    .bind(actor.id.as_str())
    .fetch_optional(&mut **transaction)
    .await?;
    partition
        .ok_or(AppError::NotFound)?
        .parse()
        .map_err(|error| super::rows::data_error("conversation partition", error))
}

fn validate_device_id(device_id: &str) -> AppResult<()> {
    if device_id.is_empty() || device_id.len() > 255 || device_id.chars().any(char::is_control) {
        return Err(AppError::validation(
            "device_id must contain 1 to 255 non-control characters",
        ));
    }
    Ok(())
}

/// The limit a refused speech charge ran into, for its error message.
pub(crate) fn limit_allowance(
    limit: super::speech::LimitExceeded,
    job: &super::speech::SpeechRenderJob,
) -> u64 {
    match limit {
        super::speech::LimitExceeded::RendersPerMinute => u64::from(job.charge.renders_per_minute),
        super::speech::LimitExceeded::DailyCharacters => job.charge.daily_characters,
        super::speech::LimitExceeded::TranscriptionsPerMinute => 0,
    }
}

pub(crate) const fn receipt_status_name(status: ReceiptStatus) -> &'static str {
    match status {
        ReceiptStatus::Delivered => "delivered",
        ReceiptStatus::Read => "read",
    }
}

const fn message_status_name(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Waiting => "waiting",
        MessageStatus::Sent => "sent",
        MessageStatus::Delivered => "delivered",
        MessageStatus::Read => "read",
        MessageStatus::Failed => "failed",
    }
}
