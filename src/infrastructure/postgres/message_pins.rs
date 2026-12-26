//! Conversation-wide message pins.

use serde::Serialize;
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    PostgresStore,
    idempotency::{IdempotencyClaim, IdempotencyResult, claim, complete, request_hash},
    map_constraint_error,
    revisions::{redeliver_message_in, ting_originator_in},
};
use crate::{
    AppError, AppResult,
    domain::{ActorRef, Cursor, IdempotencyKey, Message, MessagePage, OrganizationId, PageRequest},
};

const PIN_MESSAGE_OPERATION: &str = "messages.pin";
const UNPIN_MESSAGE_OPERATION: &str = "messages.unpin";

#[derive(Serialize)]
struct MessagePinIdempotencyContent {
    conversation_id: Uuid,
    message_id: Uuid,
}

#[derive(Debug, FromRow)]
struct PinnedMessageRecord {
    message_id: Uuid,
    pinned_at: OffsetDateTime,
}

impl PostgresStore {
    /// Lists the messages currently pinned in a readable conversation, newest pin first.
    ///
    /// # Errors
    /// Returns not found when the viewer cannot read the conversation, and validation errors
    /// for an invalid page size or cursor.
    pub async fn list_pinned_messages(
        &self,
        viewer: &ActorRef,
        conversation_id: Uuid,
        page: &PageRequest,
    ) -> AppResult<MessagePage> {
        self.require_reader(viewer, conversation_id).await?;
        let limit = page.validated_limit()?;
        let cursor = page
            .cursor
            .as_deref()
            .map(|value| Cursor::decode(value, "pinned_messages"))
            .transpose()?;
        if cursor
            .as_ref()
            .is_some_and(|value| value.activity_position().is_none())
        {
            return Err(AppError::validation(
                "cursor is invalid for pinned-message pagination",
            ));
        }
        let before = cursor.as_ref().and_then(Cursor::activity_position);
        let rows = sqlx::query_as::<_, PinnedMessageRecord>(
            r#"
            SELECT pin.message_id, pin.pinned_at
            FROM message_pins pin
            JOIN messages message ON message.id = pin.message_id
            WHERE pin.conversation_id = $1
              AND NOT EXISTS (
                    SELECT 1 FROM message_history history
                    WHERE history.message_id = message.id AND history.deleted_at IS NOT NULL
              )
              AND (pin.pinned_at, pin.message_id) < (
                    COALESCE($2::timestamptz, 'infinity'::timestamptz),
                    COALESCE($3::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid)
              )
            ORDER BY pin.pinned_at DESC, pin.message_id DESC
            LIMIT $4
            "#,
        )
        .bind(conversation_id)
        .bind(before.map(|(at, _)| at))
        .bind(before.map(|(_, id)| id))
        .bind(i64::from(limit) + 1)
        .fetch_all(self.pool())
        .await?;
        let ids = rows
            .iter()
            .take(usize::from(limit))
            .map(|row| row.message_id)
            .collect::<Vec<_>>();
        let estimates = self.message_size_estimates(&ids).await?;
        let items = self.load_messages_within_budget(&estimates).await?;
        let next_cursor = if items.len() < rows.len() {
            items
                .last()
                .and_then(|message| rows.iter().find(|row| row.message_id == message.id))
                .map(|row| {
                    Cursor::activity("pinned_messages", row.pinned_at, row.message_id).encode()
                })
                .transpose()?
        } else {
            None
        };
        Ok(MessagePage { items, next_cursor })
    }

    /// Pins or unpins one message for every participant in its conversation. Every account
    /// in the conversation may do this, and the same idempotency key safely retries it.
    ///
    /// # Errors
    /// Returns not found when the actor or message is outside the conversation, a conflict for
    /// a deleted message or an idempotency mismatch, and storage errors for failed delivery.
    pub async fn set_message_pin(
        &self,
        actor: &ActorRef,
        conversation: Uuid,
        message: Uuid,
        pinned: bool,
        key: &IdempotencyKey,
    ) -> AppResult<Message> {
        let partition = self.require_participant(actor, conversation).await?;
        let operation = if pinned {
            PIN_MESSAGE_OPERATION
        } else {
            UNPIN_MESSAGE_OPERATION
        };
        let hash = request_hash(&MessagePinIdempotencyContent {
            conversation_id: conversation,
            message_id: message,
        })?;
        let mut tx = self.pool().begin().await?;
        self.lock_message_in(&mut tx, &partition, actor, conversation, message)
            .await?;
        if pinned {
            let deleted: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM message_history WHERE message_id=$1 AND deleted_at IS NOT NULL)",
            )
            .bind(message)
            .fetch_one(&mut *tx)
            .await?;
            if deleted {
                return Err(AppError::refused(
                    http::StatusCode::CONFLICT,
                    "conflict",
                    "This message was deleted, so it cannot be pinned.",
                )
                .with_hint("Pin another message, or send a new one."));
            }
        }
        match claim(
            &mut tx,
            &OrganizationId::accounts(),
            actor,
            operation,
            key,
            &hash,
        )
        .await?
        {
            IdempotencyClaim::Replay(_) => {
                tx.commit().await?;
                return self.load_message(message).await;
            }
            IdempotencyClaim::Acquired => {}
        }
        let changed = if pinned {
            sqlx::query(
                "INSERT INTO message_pins (message_id, conversation_id) VALUES ($1, $2) ON CONFLICT (message_id) DO NOTHING",
            )
            .bind(message)
            .bind(conversation)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        } else {
            sqlx::query("DELETE FROM message_pins WHERE message_id=$1 AND conversation_id=$2")
                .bind(message)
                .bind(conversation)
                .execute(&mut *tx)
                .await?
                .rows_affected()
        };
        if changed > 0 {
            ting_originator_in(&mut tx, &partition, actor).await?;
            redeliver_message_in(&mut tx, &partition, conversation, message).await?;
        }
        complete(
            &mut tx,
            &OrganizationId::accounts(),
            actor,
            operation,
            key,
            IdempotencyResult {
                resource_type: "message",
                resource_id: message,
                response_status: 200,
            },
        )
        .await?;
        tx.commit().await.map_err(map_constraint_error)?;
        self.load_message(message).await
    }
}
