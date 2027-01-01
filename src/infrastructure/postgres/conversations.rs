//! Conversations: one canonical direct conversation per exact set of accounts, groups,
//! listing, and who may use a conversation (participant, custodian, invitee).

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sha2::{Digest as _, Sha256};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppError, AppResult,
    application::commands::CreateConversationCommand,
    domain::{
        ActorId, ActorRef, ActorType, Conversation, ConversationAccess, ConversationChange,
        ConversationPage, Cursor, IdempotencyKey, MAX_CONVERSATION_PARTICIPANTS, Membership,
        Message, OrganizationId, PageRequest,
    },
};

use super::{
    PostgresStore,
    directory::refresh_directory_in,
    idempotency::{IdempotencyClaim, IdempotencyResult, claim, complete, request_hash},
    map_constraint_error,
    rows::{parse_actor_id, parse_actor_type},
};

const CREATE_CONVERSATION_OPERATION: &str = "conversations.create";

#[derive(Debug, FromRow)]
struct ConversationRecord {
    id: Uuid,
    last_message_id: Option<Uuid>,
    superseded_by: Option<Uuid>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct ParticipantRecord {
    conversation_id: Uuid,
    actor_kind: String,
    actor_id: String,
}

#[derive(Serialize)]
struct ConversationIdempotencyContent<'a> {
    participants: &'a [ActorRef],
}

#[derive(Serialize)]
struct PinIdempotencyContent {
    conversation_id: Uuid,
    pinned: bool,
}

const CONVERSATION_COLUMNS: &str = r"
    conversation.id,
    (
        SELECT message.id
        FROM messages AS message
        LEFT JOIN message_bundle_items AS bundle_item
          ON bundle_item.message_id = message.id
        WHERE message.conversation_id = conversation.id
          AND (bundle_item.role IS NULL OR bundle_item.role = 'display')
        ORDER BY message.sequence DESC
        LIMIT 1
    ) AS last_message_id,
    conversation.superseded_by,
    conversation.created_at,
    conversation.updated_at";

impl PostgresStore {
    /// Creates or resolves the canonical direct conversation of an exact participant set,
    /// whatever storage partition it lives in. Retries with the same key replay.
    ///
    /// # Errors
    /// Rejects fewer than two or more than 100 participants, a creator who is not one of
    /// them, key reuse with different content, a new conversation past the creator's hourly
    /// limit (429 `first_contact_limit`), or a durable invariant failure.
    pub async fn create_conversation(
        &self,
        mut command: CreateConversationCommand,
    ) -> AppResult<Conversation> {
        canonicalize_participants(&mut command.participants);
        if command.participants.len() < 2 {
            return Err(AppError::validation(
                "a conversation requires at least two unique participants",
            ));
        }
        if command.participants.len() > MAX_CONVERSATION_PARTICIPANTS {
            return Err(AppError::validation(
                "a conversation may contain at most 100 unique participants",
            ));
        }
        if !command.participants.contains(&command.creator) {
            return Err(AppError::Forbidden);
        }
        let idempotency_hash = request_hash(&ConversationIdempotencyContent {
            participants: &command.participants,
        })?;
        let mut transaction = self.pool().begin().await?;
        let partition = OrganizationId::accounts();
        refresh_directory_in(&mut transaction, &partition, &command.participants).await?;
        let claim = claim(
            &mut transaction,
            &partition,
            &command.creator,
            CREATE_CONVERSATION_OPERATION,
            &command.idempotency_key,
            &idempotency_hash,
        )
        .await?;
        let conversation_id = match claim {
            IdempotencyClaim::Replay(resource_id) => resource_id,
            IdempotencyClaim::Acquired => {
                keep_to_first_contacts(&mut transaction, &command).await?;
                let id = canonical_or_insert_in(
                    &mut transaction,
                    &command.creator,
                    &command.participants,
                )
                .await?;
                complete(
                    &mut transaction,
                    &partition,
                    &command.creator,
                    CREATE_CONVERSATION_OPERATION,
                    &command.idempotency_key,
                    IdempotencyResult {
                        resource_type: "conversation",
                        resource_id: id,
                        response_status: 201,
                    },
                )
                .await?;
                id
            }
        };
        transaction.commit().await.map_err(map_constraint_error)?;
        self.get_conversation(&command.creator, conversation_id)
            .await
    }

    /// Idempotently creates the canonical direct conversation of two accounts (DM does this
    /// by itself only for a Silicon and its custodian).
    ///
    /// # Errors
    /// Durable invariant or database failures.
    pub async fn ensure_direct_conversation(&self, a: &ActorRef, b: &ActorRef) -> AppResult<Uuid> {
        let mut participants = vec![a.clone(), b.clone()];
        canonicalize_participants(&mut participants);
        if participants.len() != 2 {
            return Err(AppError::validation(
                "a conversation needs two different accounts",
            ));
        }
        let mut transaction = self.pool().begin().await?;
        refresh_directory_in(&mut transaction, &OrganizationId::accounts(), &participants).await?;
        let id = canonical_or_insert_in(&mut transaction, a, &participants).await?;
        transaction.commit().await.map_err(map_constraint_error)?;
        Ok(id)
    }

    /// The canonical direct conversation of this exact participant set, if there is one.
    ///
    /// # Errors
    /// Database failures.
    pub async fn canonical_direct_conversation(
        &self,
        participants: &[ActorRef],
    ) -> AppResult<Option<Uuid>> {
        let mut participants = participants.to_vec();
        canonicalize_participants(&mut participants);
        Ok(sqlx::query_scalar(
            "SELECT id FROM conversations
             WHERE participant_set_hash = $1 AND NOT is_group AND superseded_by IS NULL",
        )
        .bind(participant_set_hash(&participants).as_slice())
        .fetch_optional(self.pool())
        .await?)
    }

    /// Whether this account started `limit` direct conversations in the last hour, and if so
    /// how many seconds remain until the `limit`-th newest leaves that hour (then one more
    /// fits).
    ///
    /// # Errors
    /// Database failures.
    pub async fn first_contact_wait(&self, actor: &ActorRef, limit: i64) -> AppResult<Option<f64>> {
        let mut connection = self.pool().acquire().await?;
        first_contact_wait_in(&mut connection, actor, limit).await
    }

    /// How `caller` may use a conversation: a participant (group: accepted member), the
    /// custodian of a Silicon in it, a pending group invitee (or the custodian of a pending
    /// Silicon invitee) — or not at all (`None`).
    ///
    /// # Errors
    /// Database failures.
    pub async fn conversation_access(
        &self,
        caller: &ActorRef,
        conversation_id: Uuid,
    ) -> AppResult<Option<ConversationAccess>> {
        let row: Option<(bool, bool, bool)> = sqlx::query_as(
            "SELECT
                EXISTS (SELECT 1 FROM effective_conversation_participants p
                        WHERE p.conversation_id = c.id AND p.actor_kind = $2::text::actor_kind
                          AND p.actor_id = $3),
                EXISTS (SELECT 1 FROM effective_conversation_participants p
                        JOIN accounts a ON a.uuid = p.actor_id
                        WHERE p.conversation_id = c.id AND p.actor_kind = 'silicon'
                          AND a.custodian_uuid = $3 AND $2 = 'carbon'),
                EXISTS (SELECT 1 FROM group_invitations i
                        WHERE i.conversation_id = c.id AND i.status = 'pending'
                          AND ((i.actor_kind = $2::text::actor_kind AND i.actor_id = $3)
                            OR ($2 = 'carbon' AND i.actor_kind = 'silicon' AND EXISTS (
                                SELECT 1 FROM accounts a WHERE a.uuid = i.actor_id AND a.custodian_uuid = $3))))
             FROM conversations c WHERE c.id = $1",
        )
        .bind(conversation_id)
        .bind(caller.actor_type.as_str())
        .bind(caller.id.as_str())
        .fetch_optional(self.pool())
        .await?;
        Ok(match row {
            Some((true, _, _)) => Some(ConversationAccess::Participant),
            Some((false, true, _)) => Some(ConversationAccess::Custodian),
            Some((false, false, true)) => Some(ConversationAccess::Invitee),
            _ => None,
        })
    }

    /// Which of `conversations` the account is in now: a participant of a direct
    /// conversation, an accepted member of a group. Never one it is only invited to, one it
    /// left or was taken out of, or one it reads as a Silicon's custodian. A deleted account
    /// is in none.
    ///
    /// # Errors
    /// Database failures.
    pub async fn memberships(
        &self,
        account_uuid: &str,
        conversations: &[Uuid],
    ) -> AppResult<HashMap<Uuid, Membership>> {
        let rows: Vec<(Uuid, bool, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.is_group, g.name
             FROM conversations c
             LEFT JOIN groups g ON g.conversation_id = c.id
             WHERE c.id = ANY($2) AND EXISTS (
                 SELECT 1 FROM effective_conversation_participants p
                 WHERE p.conversation_id = c.id AND p.actor_id = $1)",
        )
        .bind(account_uuid)
        .bind(conversations)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, is_group, name)| (id, Membership { is_group, name }))
            .collect())
    }

    /// Requires `viewer` to be able to read the conversation: a participant, or the
    /// custodian of a Silicon in it.
    ///
    /// # Errors
    /// Not found for anyone else; database failures.
    pub async fn require_reader(&self, viewer: &ActorRef, conversation_id: Uuid) -> AppResult<()> {
        match self.conversation_access(viewer, conversation_id).await? {
            Some(ConversationAccess::Participant | ConversationAccess::Custodian) => Ok(()),
            _ => Err(AppError::NotFound),
        }
    }

    /// The storage partition of a conversation.
    ///
    /// # Errors
    /// Not found, or database failures.
    pub async fn partition_of(&self, conversation_id: Uuid) -> AppResult<OrganizationId> {
        let partition: String =
            sqlx::query_scalar("SELECT organization_id FROM conversations WHERE id = $1")
                .bind(conversation_id)
                .fetch_optional(self.pool())
                .await?
                .ok_or(AppError::NotFound)?;
        partition
            .parse()
            .map_err(|error| super::rows::data_error("conversation partition", error))
    }

    /// Refuses a write into a conversation that was superseded by a canonical one, or a
    /// direct conversation whose other account was deleted (its history stays readable).
    ///
    /// # Errors
    /// `conversation_superseded` (409) naming the conversation to use instead;
    /// `recipient_deleted` (409).
    pub async fn require_current(&self, conversation_id: Uuid) -> AppResult<()> {
        // A direct conversation closes when it has nobody left to talk to: in a two-party one
        // that is the other account being deleted; a conversation of several goes on while two
        // of its accounts remain (deleted accounts are no longer delivered to).
        let (total, live): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE a.status IS DISTINCT FROM 'deleted')
             FROM conversations c
             JOIN conversation_participants p ON p.conversation_id = c.id
             LEFT JOIN accounts a ON a.uuid = p.actor_id
             WHERE c.id = $1 AND NOT c.is_group",
        )
        .bind(conversation_id)
        .fetch_one(self.pool())
        .await?;
        if live < total && live < 2 {
            return Err(AppError::refused(
                http::StatusCode::CONFLICT,
                "recipient_deleted",
                if total > 2 {
                    "Every other account in this conversation was deleted. Its history stays readable; it takes no new messages."
                } else {
                    "The other account in this conversation was deleted. Its history stays readable; it takes no new messages."
                },
            ));
        }
        let superseded: Option<String> = sqlx::query_scalar(
            "SELECT address.public_id FROM conversations c
             JOIN conversation_addresses address ON address.id = c.superseded_by
             WHERE c.id = $1 AND c.superseded_by IS NOT NULL",
        )
        .bind(conversation_id)
        .fetch_optional(self.pool())
        .await?;
        match superseded {
            Some(canonical) => Err(AppError::refused(
                http::StatusCode::CONFLICT,
                "conversation_superseded",
                format!(
                    "This conversation is kept for its history; the same accounts now talk in {canonical}. Send there."
                ),
            )),
            None => Ok(()),
        }
    }
}

async fn first_contact_wait_in(
    connection: &mut sqlx::PgConnection,
    actor: &ActorRef,
    limit: i64,
) -> AppResult<Option<f64>> {
    Ok(sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM created_at + interval '1 hour' - clock_timestamp())::float8
         FROM conversations
         WHERE created_by_kind = $1::text::actor_kind AND created_by_id = $2
           AND NOT is_group AND created_at > clock_timestamp() - interval '1 hour'
         ORDER BY created_at DESC OFFSET $3 LIMIT 1",
    )
    .bind(actor.actor_type.as_str())
    .bind(actor.id.as_str())
    .bind(limit - 1)
    .fetch_optional(connection)
    .await?)
}

/// Refuses a conversation that does not exist yet once its creator started this hour's most.
/// The creator's lock lasts until the new conversation is saved, so requests at the same
/// moment, in whichever process, count one another.
async fn keep_to_first_contacts(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    command: &CreateConversationCommand,
) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 56))")
        .bind(command.creator.id.as_str())
        .execute(&mut **transaction)
        .await?;
    let hash = participant_set_hash(&command.participants);
    if canonical_in(transaction, &hash).await?.is_some() {
        return Ok(());
    }
    match first_contact_wait_in(transaction, &command.creator, command.most_per_hour).await? {
        Some(wait) => Err(first_contact_limit(command.most_per_hour, wait)),
        None => Ok(()),
    }
}

/// 429 for an account that started its hour's new conversations, saying when one fits.
pub(crate) fn first_contact_limit(limit: i64, wait_seconds: f64) -> AppError {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 1..=3600 first"
    )]
    let seconds = wait_seconds.ceil().clamp(1.0, 3600.0) as u64;
    let when = if seconds < 90 {
        format!("{seconds} seconds")
    } else {
        format!("{} minutes", seconds.div_ceil(60))
    };
    AppError::refused(
        http::StatusCode::TOO_MANY_REQUESTS,
        "first_contact_limit",
        format!(
            "You started {limit} new conversations in the last hour, the most DM allows. Existing conversations keep working; start new ones later."
        ),
    )
    .with_hint(format!(
        "The next new conversation fits in {when} (Retry-After). Messages to conversations you already have are not limited."
    ))
    .with_retry_after(seconds)
    .with_details(serde_json::json!({
        "limit": limit,
        "window_seconds": 3600,
        "retry_after_seconds": seconds,
    }))
}

/// The canonical conversation of a participant set, if there is one.
async fn canonical_in(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    participant_set_hash: &[u8; 32],
) -> AppResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM conversations
         WHERE participant_set_hash = $1 AND NOT is_group AND superseded_by IS NULL",
    )
    .bind(participant_set_hash.as_slice())
    .fetch_optional(&mut **transaction)
    .await?)
}

/// Finds the canonical conversation of the set, or creates it in the @accounts partition.
pub(crate) async fn canonical_or_insert_in(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    creator: &ActorRef,
    participants: &[ActorRef],
) -> AppResult<Uuid> {
    let hash = participant_set_hash(participants);
    if let Some(id) = canonical_in(transaction, &hash).await? {
        return Ok(id);
    }
    let candidate = Uuid::now_v7();
    let inserted = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO conversations (id, organization_id, participant_set_hash, created_by_kind, created_by_id)
         VALUES ($1, '@accounts', $2, $3::text::actor_kind, $4)
         ON CONFLICT (participant_set_hash) WHERE NOT is_group AND superseded_by IS NULL DO NOTHING
         RETURNING id",
    )
    .bind(candidate)
    .bind(hash.as_slice())
    .bind(creator.actor_type.as_str())
    .bind(creator.id.as_str())
    .fetch_optional(&mut **transaction)
    .await
    .map_err(map_constraint_error)?;
    let Some(id) = inserted else {
        // A concurrent creator won; its row is visible once it commits.
        return canonical_in(transaction, &hash)
            .await?
            .ok_or_else(|| AppError::conflict("the conversation is being created; retry"));
    };
    for participant in participants {
        sqlx::query(
            "INSERT INTO conversation_participants (conversation_id, organization_id, actor_kind, actor_id)
             VALUES ($1, '@accounts', $2::text::actor_kind, $3)",
        )
        .bind(id)
        .bind(participant.actor_type.as_str())
        .bind(participant.id.as_str())
        .execute(&mut **transaction)
        .await
        .map_err(map_constraint_error)?;
    }
    // Everyone in it (the creator too, for its other devices) sees the new conversation.
    super::conversation_events::record_in(
        transaction,
        id,
        &super::conversation_events::each(participants, ConversationChange::Created, &[]),
    )
    .await?;
    Ok(id)
}

impl PostgresStore {
    /// Lists the conversations of `subject` (the caller, or a Silicon the caller is
    /// custodian of) in newest-activity order. Superseded conversations are left out;
    /// the canonical one names them in `supersedes`.
    ///
    /// # Errors
    /// Rejects an invalid cursor or page length; propagates database failures.
    pub async fn list_conversations(
        &self,
        viewer: &ActorRef,
        subject: &ActorRef,
        page: &PageRequest,
        groups_only: bool,
        pinned_only: bool,
    ) -> AppResult<ConversationPage> {
        let limit = page.validated_limit()?;
        let cursor = page
            .cursor
            .as_deref()
            .map(|value| Cursor::decode(value, "conversations"))
            .transpose()?;
        if cursor
            .as_ref()
            .is_some_and(|value| value.activity_position().is_none())
        {
            return Err(AppError::validation(
                "cursor is invalid for conversation pagination",
            ));
        }
        let (cursor_time, cursor_id) = cursor
            .as_ref()
            .and_then(Cursor::activity_position)
            .map_or((None, None), |(time, id)| (Some(time), Some(id)));
        let records = sqlx::query_as::<_, ConversationRecord>(sqlx::AssertSqlSafe(format!(
            r"
            SELECT {CONVERSATION_COLUMNS}
            FROM conversations AS conversation
            JOIN effective_conversation_participants AS participant
              ON participant.conversation_id = conversation.id
             AND participant.organization_id = conversation.organization_id
            WHERE participant.actor_kind = $1::text::actor_kind
              AND participant.actor_id = $2
              AND conversation.superseded_by IS NULL
              AND (NOT $6 OR conversation.is_group)
              AND (NOT $7 OR EXISTS (
                    SELECT 1 FROM conversation_pins pin
                    WHERE pin.conversation_id = conversation.id
                      AND pin.actor_kind = $8::text::actor_kind
                      AND pin.actor_id = $9
              ))
              AND (conversation.updated_at, conversation.id)
                  < (COALESCE($3::timestamptz, 'infinity'::timestamptz),
                     COALESCE($4::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
            ORDER BY conversation.updated_at DESC, conversation.id DESC
            LIMIT $5
            "
        )))
        .bind(subject.actor_type.as_str())
        .bind(subject.id.as_str())
        .bind(cursor_time)
        .bind(cursor_id)
        .bind(i64::from(limit) + 1)
        .bind(groups_only)
        .bind(pinned_only)
        .bind(subject.actor_type.as_str())
        .bind(subject.id.as_str())
        .fetch_all(self.pool())
        .await?;
        self.conversation_page(viewer, subject, records, limit)
            .await
    }

    /// One conversation, for a participant or the custodian of a Silicon in it.
    ///
    /// # Errors
    /// Not found when the viewer may not read it; database failures.
    pub async fn get_conversation(
        &self,
        viewer: &ActorRef,
        conversation_id: Uuid,
    ) -> AppResult<Conversation> {
        self.get_conversation_for(viewer, viewer, conversation_id)
            .await
    }

    /// One conversation as `viewer` may see it, with the unread facts of `subject` (the
    /// viewer, or a Silicon it looks after).
    ///
    /// # Errors
    /// Not found when the viewer may not read it; database failures.
    pub async fn get_conversation_for(
        &self,
        viewer: &ActorRef,
        subject: &ActorRef,
        conversation_id: Uuid,
    ) -> AppResult<Conversation> {
        match self.conversation_access(viewer, conversation_id).await? {
            Some(ConversationAccess::Participant | ConversationAccess::Custodian) => {}
            _ => return Err(AppError::NotFound),
        }
        let record = sqlx::query_as::<_, ConversationRecord>(sqlx::AssertSqlSafe(format!(
            "SELECT {CONVERSATION_COLUMNS} FROM conversations AS conversation WHERE conversation.id = $1"
        )))
        .bind(conversation_id)
        .fetch_optional(self.pool())
        .await?
        .ok_or(AppError::NotFound)?;
        let page = self
            .conversation_page(viewer, subject, vec![record], 1)
            .await?;
        page.items.into_iter().next().ok_or(AppError::NotFound)
    }

    /// Pins or unpins a conversation for one account. Pinning is independent for every
    /// account and may be repeated safely.
    ///
    /// # Errors
    /// Returns not found when the account cannot read the conversation, or a database failure.
    pub async fn set_conversation_pin(
        &self,
        actor: &ActorRef,
        conversation_id: Uuid,
        pinned: bool,
        key: &IdempotencyKey,
    ) -> AppResult<()> {
        self.require_reader(actor, conversation_id).await?;
        let mut transaction = self.pool().begin().await?;
        let operation = if pinned {
            "conversations.pin"
        } else {
            "conversations.unpin"
        };
        let hash = request_hash(&PinIdempotencyContent {
            conversation_id,
            pinned,
        })?;
        if matches!(
            claim(
                &mut transaction,
                &OrganizationId::accounts(),
                actor,
                operation,
                key,
                &hash,
            )
            .await?,
            IdempotencyClaim::Acquired
        ) {
            if pinned {
                sqlx::query(
                    "INSERT INTO conversation_pins (actor_kind, actor_id, conversation_id)
                     VALUES ($1::text::actor_kind, $2, $3)
                     ON CONFLICT DO NOTHING",
                )
                .bind(actor.actor_type.as_str())
                .bind(actor.id.as_str())
                .bind(conversation_id)
                .execute(&mut *transaction)
                .await?;
            } else {
                sqlx::query(
                    "DELETE FROM conversation_pins
                     WHERE actor_kind = $1::text::actor_kind AND actor_id = $2 AND conversation_id = $3",
                )
                .bind(actor.actor_type.as_str())
                .bind(actor.id.as_str())
                .bind(conversation_id)
                .execute(&mut *transaction)
                .await?;
            }
            complete(
                &mut transaction,
                &OrganizationId::accounts(),
                actor,
                operation,
                key,
                IdempotencyResult {
                    resource_type: "conversation",
                    resource_id: conversation_id,
                    response_status: 200,
                },
            )
            .await?;
        }
        transaction.commit().await.map_err(map_constraint_error)?;
        Ok(())
    }

    /// Requires `actor` to be an effective participant and returns the conversation's
    /// storage partition.
    ///
    /// # Errors
    /// Not found for anyone else (existence is not disclosed); database failures.
    pub async fn require_participant(
        &self,
        actor: &ActorRef,
        conversation_id: Uuid,
    ) -> AppResult<OrganizationId> {
        let partition: Option<String> = sqlx::query_scalar(
            "SELECT organization_id FROM effective_conversation_participants
             WHERE conversation_id = $1 AND actor_kind = $2::text::actor_kind AND actor_id = $3",
        )
        .bind(conversation_id)
        .bind(actor.actor_type.as_str())
        .bind(actor.id.as_str())
        .fetch_optional(self.pool())
        .await?;
        partition
            .ok_or(AppError::NotFound)?
            .parse()
            .map_err(|error| super::rows::data_error("conversation partition", error))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one page: participants, custodians, supersession and messages"
    )]
    async fn conversation_page(
        &self,
        viewer: &ActorRef,
        subject: &ActorRef,
        mut records: Vec<ConversationRecord>,
        limit: u16,
    ) -> AppResult<ConversationPage> {
        let total_records = records.len();
        if total_records > usize::from(limit) {
            records.truncate(usize::from(limit));
        }
        let conversation_ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        let mut participants: HashMap<Uuid, Vec<ActorRef>> = HashMap::new();
        let mut custodians: HashMap<Uuid, Vec<ActorRef>> = HashMap::new();
        let mut supersedes: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        if !conversation_ids.is_empty() {
            // Direct conversations keep showing a deleted account (rendered `deleted`);
            // groups show their current members.
            for record in sqlx::query_as::<_, ParticipantRecord>(
                "SELECT DISTINCT p.conversation_id, p.actor_kind::text AS actor_kind, p.actor_id
                 FROM conversation_participants p
                 JOIN conversations c ON c.id = p.conversation_id
                 WHERE p.conversation_id = ANY($1)
                   AND (NOT c.is_group OR EXISTS (SELECT 1 FROM effective_conversation_participants e
                        WHERE e.conversation_id = p.conversation_id AND e.actor_kind = p.actor_kind
                          AND e.actor_id = p.actor_id))
                 ORDER BY 1, 2, 3",
            )
            .bind(&conversation_ids)
            .fetch_all(self.pool())
            .await?
            {
                participants
                    .entry(record.conversation_id)
                    .or_default()
                    .push(map_participant(&record)?);
            }
            // Custodians who can read a conversation without taking part in it.
            for (conversation_id, custodian) in sqlx::query_as::<_, (Uuid, String)>(
                "SELECT DISTINCT p.conversation_id, a.custodian_uuid
                 FROM effective_conversation_participants p
                 JOIN accounts a ON a.uuid = p.actor_id
                 WHERE p.conversation_id = ANY($1) AND p.actor_kind = 'silicon'
                   AND a.custodian_uuid IS NOT NULL
                   AND NOT EXISTS (SELECT 1 FROM effective_conversation_participants other
                       WHERE other.conversation_id = p.conversation_id
                         AND other.actor_kind = 'carbon' AND other.actor_id = a.custodian_uuid)
                 ORDER BY 1, 2",
            )
            .bind(&conversation_ids)
            .fetch_all(self.pool())
            .await?
            {
                custodians
                    .entry(conversation_id)
                    .or_default()
                    .push(ActorRef {
                        actor_type: ActorType::Carbon,
                        id: ActorId::from_storage_key(custodian),
                    });
            }
            for (canonical, old) in sqlx::query_as::<_, (Uuid, Uuid)>(
                "SELECT superseded_by, id FROM conversations WHERE superseded_by = ANY($1) ORDER BY id",
            )
            .bind(&conversation_ids)
            .fetch_all(self.pool())
            .await?
            {
                supersedes.entry(canonical).or_default().push(old);
            }
        }
        let mut unread = self.unread_summaries(subject, &conversation_ids).await?;
        let mut drafts = self.draft_versions(subject, &conversation_ids).await?;
        let mut groups = self.groups_details(viewer, &conversation_ids).await?;
        let pinned: HashSet<Uuid> = if conversation_ids.is_empty() {
            HashSet::new()
        } else {
            sqlx::query_scalar(
                "SELECT conversation_id FROM conversation_pins
                 WHERE actor_kind = $1::text::actor_kind AND actor_id = $2 AND conversation_id = ANY($3)",
            )
            .bind(subject.actor_type.as_str())
            .bind(subject.id.as_str())
            .bind(&conversation_ids)
            .fetch_all(self.pool())
            .await?
            .into_iter()
            .collect()
        };
        // Every row's last message in a batch (within the page's byte budget), not one by one.
        let last_ids: Vec<Uuid> = records
            .iter()
            .filter_map(|record| record.last_message_id)
            .collect();
        let estimates = self.message_size_estimates(&last_ids).await?;
        let mut last_messages: HashMap<Uuid, Message> = self
            .load_messages_within_budget(&estimates)
            .await?
            .into_iter()
            .map(|message| (message.id, message))
            .collect();
        let mut items = Vec::with_capacity(records.len());
        let mut payload_bytes: usize = 0;
        for record in &records {
            let last_message = match record.last_message_id {
                // A last message the budget left out ends the page here.
                Some(id) => match last_messages.remove(&id) {
                    Some(message) => Some(message),
                    None => break,
                },
                None => None,
            };
            let message_bytes = last_message
                .as_ref()
                .map(super::rows::message_payload_bytes)
                .transpose()?
                .unwrap_or(0);
            if !items.is_empty()
                && payload_bytes.saturating_add(message_bytes)
                    > super::rows::MESSAGE_PAGE_BYTE_BUDGET
            {
                break;
            }
            payload_bytes = payload_bytes.saturating_add(message_bytes);
            let summary = unread.remove(&record.id).unwrap_or_default();
            items.push(Conversation {
                id: record.id,
                participants: participants.remove(&record.id).unwrap_or_default(),
                visible_to_custodians: custodians.remove(&record.id).unwrap_or_default(),
                superseded_by: record.superseded_by,
                supersedes: supersedes.remove(&record.id).unwrap_or_default(),
                group: groups.remove(&record.id),
                last_message,
                unread_count: summary.unread_count,
                last_read_message_id: summary
                    .last_read_sequence
                    .and_then(silicon_dm_protocol::message_code),
                draft_version: drafts.remove(&record.id),
                pinned: pinned.contains(&record.id),
                created_at: record.created_at,
                updated_at: record.updated_at,
            });
            if payload_bytes >= super::rows::MESSAGE_PAGE_BYTE_BUDGET {
                break;
            }
        }
        let has_next = items.len() < total_records;
        let next_cursor = if has_next {
            items
                .last()
                .map(|item| Cursor::activity("conversations", item.updated_at, item.id))
                .map(|cursor| cursor.encode())
                .transpose()?
        } else {
            None
        };
        Ok(ConversationPage {
            items,
            next_cursor,
            unread: None,
        })
    }
}

/// Sorts participants by (kind, storage key) and drops duplicates.
pub(crate) fn canonicalize_participants(participants: &mut Vec<ActorRef>) {
    participants.sort_by(|left, right| {
        (left.actor_type.as_str(), left.id.as_str())
            .cmp(&(right.actor_type.as_str(), right.id.as_str()))
    });
    participants.dedup();
}

/// SHA-256 over the length-framed, sorted (kind, storage key) pairs; the same bytes the
/// 0036 migration and `dm-migrate link-identities` compute in SQL.
pub(crate) fn participant_set_hash(participants: &[ActorRef]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for participant in participants {
        let kind = participant.actor_type.as_str().as_bytes();
        let id = participant.id.as_str().as_bytes();
        let kind_length = u64::try_from(kind.len()).unwrap_or(u64::MAX);
        let id_length = u64::try_from(id.len()).unwrap_or(u64::MAX);
        hasher.update(kind_length.to_be_bytes());
        hasher.update(kind);
        hasher.update(id_length.to_be_bytes());
        hasher.update(id);
    }
    hasher.finalize().into()
}

fn map_participant(record: &ParticipantRecord) -> AppResult<ActorRef> {
    Ok(ActorRef {
        actor_type: parse_actor_type(&record.actor_kind)?,
        id: parse_actor_id(&record.actor_id)?,
    })
}

#[cfg(test)]
mod tests {
    use crate::domain::{ActorRef, ActorType};

    use super::{canonicalize_participants, participant_set_hash};

    #[test]
    fn participant_hash_is_order_independent() -> Result<(), Box<dyn std::error::Error>> {
        let carbon = ActorRef {
            actor_type: ActorType::Carbon,
            id: "zQo".parse()?,
        };
        let silicon = ActorRef {
            actor_type: ActorType::Silicon,
            id: "K1E".parse()?,
        };
        let mut first = vec![carbon.clone(), silicon.clone()];
        let mut second = vec![silicon, carbon];
        canonicalize_participants(&mut first);
        canonicalize_participants(&mut second);
        assert_eq!(participant_set_hash(&first), participant_set_hash(&second));
        Ok(())
    }

    #[test]
    fn duplicate_participants_are_removed() -> Result<(), Box<dyn std::error::Error>> {
        let actor = ActorRef {
            actor_type: ActorType::Carbon,
            id: "zQo".parse()?,
        };
        let mut participants = vec![actor.clone(), actor];
        canonicalize_participants(&mut participants);
        assert_eq!(participants.len(), 1);
        Ok(())
    }

    #[test]
    fn uuids_differing_only_in_case_are_different_accounts()
    -> Result<(), Box<dyn std::error::Error>> {
        let lower = ActorRef {
            actor_type: ActorType::Carbon,
            id: "a8K".parse()?,
        };
        let upper = ActorRef {
            actor_type: ActorType::Carbon,
            id: "A8k".parse()?,
        };
        let mut participants = vec![lower.clone(), upper.clone(), lower];
        canonicalize_participants(&mut participants);
        assert_eq!(participants.len(), 2);
        assert_ne!(
            participant_set_hash(&participants[..1]),
            participant_set_hash(&participants[1..])
        );
        Ok(())
    }
}
