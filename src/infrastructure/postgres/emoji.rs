//! Reactions on messages, each account's custom emoji, and the custom emoji a message names.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use sqlx::{FromRow, Postgres, Transaction};
use url::Url;
use uuid::Uuid;

use super::{
    PostgresStore,
    revisions::{redeliver_message_in, ting_originator_in},
    rows::{parse_actor_id, parse_actor_type, parse_url},
};
use crate::{
    AppError, AppResult,
    config::endpoints::{current_link, stored_links},
    domain::{
        ActorRef, CustomEmoji, CustomEmojiInput, CustomEmojiList, Message, MessageEmoji,
        OrganizationId, ReactedAt, Reaction, ReactionInput,
        emoji::{
            MAX_CUSTOM_EMOJIS, MAX_REACTIONS_PER_MESSAGE, emoji_name, emoji_url, is_emoji, numbered,
        },
    },
};

#[derive(FromRow)]
struct ReactionRecord {
    message_id: Uuid,
    account_kind: String,
    account_uuid: String,
    emoji: String,
    image_url: Option<String>,
    created_at: time::OffsetDateTime,
}

#[derive(FromRow)]
struct MessageEmojiRecord {
    message_id: Uuid,
    name: String,
    image_url: String,
}

#[derive(FromRow)]
struct CustomEmojiRecord {
    id: Uuid,
    name: String,
    image_url: String,
    created_at: time::OffsetDateTime,
}

impl CustomEmojiRecord {
    fn emoji(self) -> AppResult<CustomEmoji> {
        Ok(CustomEmoji {
            id: self.id,
            image_url: parse_url(&self.image_url, "custom emoji picture")?,
            name: self.name,
            created_at: self.created_at,
        })
    }
}

/// What a reaction names: a Unicode emoji, or `:name:` (with no picture yet when it is to
/// come from the account's own collection).
fn reaction_key(emoji: &str) -> AppResult<(String, bool)> {
    if is_emoji(emoji) {
        return Ok((emoji.to_owned(), false));
    }
    let colons = emoji.len() > 2 && emoji.starts_with(':') && emoji.ends_with(':');
    let name = emoji_name(emoji).ok().filter(|_| colons).ok_or_else(|| {
        AppError::invalid(format!(
            "\"{}\" is not an emoji: a reaction is one Unicode emoji (👍, 🇮🇳, 👍🏽) or a custom emoji's :name:.",
            emoji.chars().take(64).collect::<String>()
        ))
        .with_hint("Send exactly one emoji, with no spaces or words; a custom emoji is its name between colons, such as :party_parrot:.")
    })?;
    Ok((format!(":{name}:"), true))
}

impl PostgresStore {
    /// Fills in each message's reactions and the custom emoji its text names (a deleted
    /// message keeps neither).
    pub(crate) async fn apply_emoji(
        &self,
        ids: &[Uuid],
        messages: &mut [Message],
    ) -> AppResult<()> {
        let reactions = sqlx::query_as::<_, ReactionRecord>(
            "SELECT message_id, account_kind::text AS account_kind, account_uuid, emoji, image_url,
                    created_at
             FROM message_reactions WHERE message_id = ANY($1)
             ORDER BY message_id, created_at, account_uuid",
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?;
        let named = sqlx::query_as::<_, MessageEmojiRecord>(
            "SELECT message_id, name, image_url FROM message_custom_emojis
             WHERE message_id = ANY($1) ORDER BY message_id, name",
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?;
        let mut by_message: HashMap<Uuid, Vec<Reaction>> = HashMap::new();
        for record in reactions {
            let account = ActorRef {
                actor_type: parse_actor_type(&record.account_kind)?,
                id: parse_actor_id(&record.account_uuid)?,
            };
            let reacted_at = ReactedAt(record.created_at);
            let image_url = record
                .image_url
                .as_deref()
                .map(|url| parse_url(url, "reaction picture"))
                .transpose()?;
            let list = by_message.entry(record.message_id).or_default();
            match list
                .iter_mut()
                .find(|reaction| reaction.emoji == record.emoji && reaction.image_url == image_url)
            {
                Some(reaction) => {
                    reaction.count += 1;
                    reaction.accounts.push(account);
                    reaction.reacted_at.push(reacted_at);
                }
                None => list.push(Reaction {
                    emoji: record.emoji,
                    image_url,
                    count: 1,
                    accounts: vec![account],
                    reacted_at: vec![reacted_at],
                }),
            }
        }
        let mut emoji_by_message: HashMap<Uuid, Vec<MessageEmoji>> = HashMap::new();
        for record in named {
            emoji_by_message
                .entry(record.message_id)
                .or_default()
                .push(MessageEmoji {
                    image_url: parse_url(&record.image_url, "custom emoji picture")?,
                    name: record.name,
                });
        }
        for message in messages.iter_mut().filter(|m| m.deleted_at.is_none()) {
            message.reactions = by_message.remove(&message.id).unwrap_or_default();
            message.custom_emojis = emoji_by_message.remove(&message.id).unwrap_or_default();
        }
        Ok(())
    }

    /// Adds `actor`'s reaction to a message and delivers the message again to everyone in
    /// the conversation. Reacting again with the same emoji changes nothing.
    ///
    /// # Errors
    /// Not found for a conversation the actor is not in, a message it does not hold, or a
    /// custom emoji the actor does not have; `conflict` for a deleted message;
    /// `reaction_limit` past the most different reactions one message carries.
    pub async fn react(
        &self,
        actor: &ActorRef,
        conversation: Uuid,
        message: Uuid,
        input: ReactionInput,
    ) -> AppResult<Message> {
        let (emoji, custom) = reaction_key(&input.emoji)?;
        let replace = input.replace;
        let image_url: Option<Url> = match (custom, input.image_url) {
            (false, Some(_)) => {
                return Err(AppError::invalid(
                    "image_url is only for a custom emoji (:name:); a Unicode emoji has no picture.",
                ));
            }
            (false, None) => None,
            (true, Some(url)) => {
                emoji_url(&url)?;
                Some(url)
            }
            (true, None) => Some(self.own_emoji_picture(actor, &emoji).await?),
        };
        let partition = self.require_participant(actor, conversation).await?;
        let mut tx = self.pool().begin().await?;
        self.lock_message_in(&mut tx, &partition, actor, conversation, message)
            .await?;
        let deleted: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_history WHERE message_id=$1 AND deleted_at IS NOT NULL)",
        )
        .bind(message)
        .fetch_one(&mut *tx)
        .await?;
        if deleted {
            return Err(AppError::refused(
                StatusCode::CONFLICT,
                "conflict",
                "This message was deleted, so it takes no reactions.",
            )
            .with_hint("React to another message, or send a new one."));
        }
        // Replacing takes the account's other reactions off first, so the limit counts what stays.
        let replaced = if replace {
            sqlx::query(
                "DELETE FROM message_reactions WHERE message_id=$1 AND account_uuid=$2 AND emoji<>$3",
            )
            .bind(message)
            .bind(actor.id.as_str())
            .bind(&emoji)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        } else {
            0
        };
        let kinds: HashSet<(String, Option<String>)> =
            sqlx::query_as::<_, (String, Option<String>)>(
                "SELECT DISTINCT emoji, image_url FROM message_reactions WHERE message_id=$1",
            )
            .bind(message)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(emoji, picture)| (emoji, picture.map(|url| current_link(&url).into_owned())))
            .collect();
        let url = image_url
            .as_ref()
            .map(|url| current_link(url.as_str()).into_owned());
        if kinds.len() >= MAX_REACTIONS_PER_MESSAGE
            && !kinds.contains(&(emoji.clone(), url.clone()))
        {
            return Err(AppError::refused(
                StatusCode::CONFLICT,
                "reaction_limit",
                format!(
                    "This message already carries {MAX_REACTIONS_PER_MESSAGE} different reactions, the most one message takes."
                ),
            )
            .with_hint("Add yourself to one of the reactions it has (the same emoji), or reply instead.")
            .with_details(serde_json::json!({ "limit": MAX_REACTIONS_PER_MESSAGE })));
        }
        let added = sqlx::query(
            "INSERT INTO message_reactions (message_id, account_kind, account_uuid, emoji, image_url)
             VALUES ($1, $2::text::actor_kind, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(message)
        .bind(actor.actor_type.as_str())
        .bind(actor.id.as_str())
        .bind(&emoji)
        .bind(url)
        .execute(&mut *tx)
        .await
        .map_err(super::map_constraint_error)?
        .rows_affected();
        if added > 0 || replaced > 0 {
            ting_originator_in(&mut tx, &partition, actor).await?;
            redeliver_message_in(&mut tx, &partition, conversation, message).await?;
        }
        if added > 0 {
            reaction_notice_in(&mut tx, actor, message, &emoji).await?;
        }
        tx.commit().await?;
        self.load_message(message).await
    }

    /// Takes `actor`'s reaction off a message and delivers the message again. Taking off a
    /// reaction the actor does not have changes nothing.
    ///
    /// # Errors
    /// Not found for a conversation the actor is not in or a message it does not hold;
    /// validation for something that is not an emoji.
    pub async fn unreact(
        &self,
        actor: &ActorRef,
        conversation: Uuid,
        message: Uuid,
        emoji: &str,
    ) -> AppResult<Message> {
        let (emoji, _) = reaction_key(emoji)?;
        let partition = self.require_participant(actor, conversation).await?;
        let mut tx = self.pool().begin().await?;
        self.lock_message_in(&mut tx, &partition, actor, conversation, message)
            .await?;
        let removed = sqlx::query(
            "DELETE FROM message_reactions WHERE message_id=$1 AND account_uuid=$2 AND emoji=$3",
        )
        .bind(message)
        .bind(actor.id.as_str())
        .bind(&emoji)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if removed > 0 {
            ting_originator_in(&mut tx, &partition, actor).await?;
            redeliver_message_in(&mut tx, &partition, conversation, message).await?;
        }
        tx.commit().await?;
        self.load_message(message).await
    }

    /// Takes the directory, then the message row, in the order a send and an edit take them
    /// (AGENTS.md, Lock order), so concurrent reactions on one message queue behind each
    /// other and each delivery revision is used once.
    pub(crate) async fn lock_message_in(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        partition: &OrganizationId,
        actor: &ActorRef,
        conversation: Uuid,
        message: Uuid,
    ) -> AppResult<()> {
        super::directory::refresh_directory_in(tx, partition, std::slice::from_ref(actor)).await?;
        super::directory::refresh_directory_in(
            tx,
            &OrganizationId::accounts(),
            std::slice::from_ref(actor),
        )
        .await?;
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM messages WHERE id=$1 AND conversation_id=$2 AND organization_id=$3 FOR UPDATE",
        )
        .bind(message)
        .bind(conversation)
        .bind(partition.as_str())
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(AppError::NotFound)?;
        Ok(())
    }

    /// The picture of `:name:` in `actor`'s own collection.
    async fn own_emoji_picture(&self, actor: &ActorRef, emoji: &str) -> AppResult<Url> {
        let name = emoji.trim_matches(':');
        let url: Option<String> = sqlx::query_scalar(
            "SELECT image_url FROM custom_emojis WHERE account_uuid=$1 AND name=$2",
        )
        .bind(actor.id.as_str())
        .bind(name)
        .fetch_optional(self.pool())
        .await?;
        let url = url.ok_or_else(|| {
            AppError::not_found(format!("You have no custom emoji :{name}:."))
                .with_hint("GET /api/v1/emojis (dm emojis list) lists yours; add one with POST /api/v1/emojis (dm emojis add NAME URL), or react with the picture of the reaction you saw (image_url).")
        })?;
        parse_url(&url, "custom emoji picture")
    }

    /// An account's custom emoji, oldest first.
    ///
    /// # Errors
    /// Storage failures.
    pub async fn custom_emojis(&self, account: &ActorRef) -> AppResult<CustomEmojiList> {
        let records = sqlx::query_as::<_, CustomEmojiRecord>(
            "SELECT id, name, image_url, created_at FROM custom_emojis WHERE account_uuid=$1 ORDER BY created_at, name",
        )
        .bind(account.id.as_str())
        .fetch_all(self.pool())
        .await?;
        Ok(CustomEmojiList {
            items: records
                .into_iter()
                .map(CustomEmojiRecord::emoji)
                .collect::<AppResult<_>>()?,
        })
    }

    /// Adds a custom emoji to `account`'s collection under the first free name for the one
    /// asked (`party`, else `party1`, `party2`…). A picture the collection already has is
    /// answered as it is, so adding (or saving one seen in a message) twice adds it once.
    /// Returns the emoji and whether it is new.
    ///
    /// # Errors
    /// Validation for a bad name or picture; `emoji_limit` for a full collection.
    pub async fn add_custom_emoji(
        &self,
        account: &ActorRef,
        input: &CustomEmojiInput,
    ) -> AppResult<(CustomEmoji, bool)> {
        let name = emoji_name(&input.name)?;
        emoji_url(&input.image_url)?;
        let mut tx = self.pool().begin().await?;
        // One collection changes at a time, so two adds never pick the same free name.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('dm.custom_emojis:' || $1, 0))")
            .bind(account.id.as_str())
            .execute(&mut *tx)
            .await?;
        if let Some(existing) = sqlx::query_as::<_, CustomEmojiRecord>(
            "SELECT id, name, image_url, created_at FROM custom_emojis WHERE account_uuid=$1 AND image_url=ANY($2) ORDER BY created_at LIMIT 1",
        )
        .bind(account.id.as_str())
        .bind(stored_links(input.image_url.as_str()))
        .fetch_optional(&mut *tx)
        .await?
        {
            tx.commit().await?;
            return Ok((existing.emoji()?, false));
        }
        let taken: HashSet<String> =
            sqlx::query_scalar("SELECT name FROM custom_emojis WHERE account_uuid=$1")
                .bind(account.id.as_str())
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        if i64::try_from(taken.len()).unwrap_or(i64::MAX) >= MAX_CUSTOM_EMOJIS {
            return Err(AppError::refused(
                StatusCode::CONFLICT,
                "emoji_limit",
                format!("Your collection already has {MAX_CUSTOM_EMOJIS} custom emoji, the most one account keeps."),
            )
            .with_hint("Remove one you no longer use (DELETE /api/v1/emojis/{name}, dm emojis remove NAME), then add this one.")
            .with_details(serde_json::json!({ "limit": MAX_CUSTOM_EMOJIS })));
        }
        let record = sqlx::query_as::<_, CustomEmojiRecord>(
            "INSERT INTO custom_emojis (id, account_uuid, name, image_url) VALUES ($1, $2, $3, $4)
             RETURNING id, name, image_url, created_at",
        )
        .bind(Uuid::now_v7())
        .bind(account.id.as_str())
        .bind(numbered(&name, &taken))
        .bind(input.image_url.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(super::map_constraint_error)?;
        tx.commit().await?;
        Ok((record.emoji()?, true))
    }

    /// Takes a custom emoji out of `account`'s collection. Messages and reactions that
    /// already show it keep their picture.
    ///
    /// # Errors
    /// Not found when the collection has no emoji of that name.
    pub async fn remove_custom_emoji(&self, account: &ActorRef, name: &str) -> AppResult<()> {
        let name = emoji_name(name)?;
        let removed = sqlx::query("DELETE FROM custom_emojis WHERE account_uuid=$1 AND name=$2")
            .bind(account.id.as_str())
            .bind(&name)
            .execute(self.pool())
            .await?
            .rows_affected();
        if removed == 0 {
            return Err(
                AppError::not_found(format!("You have no custom emoji :{name}:."))
                    .with_hint("GET /api/v1/emojis (dm emojis list) lists the names you have."),
            );
        }
        Ok(())
    }
}

/// Keeps, with a message, the sender's custom emoji its text names as `:name:` (case does
/// not matter), as they are now. An edit adds the ones its new text names and keeps the
/// earlier ones, which its history still shows.
pub(crate) async fn record_message_emoji_in(
    tx: &mut Transaction<'_, Postgres>,
    message: Uuid,
    sender: &ActorRef,
    text: Option<&str>,
) -> AppResult<()> {
    let Some(text) = text.filter(|text| text.matches(':').nth(1).is_some()) else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO message_custom_emojis (message_id, name, image_url)
         SELECT $1, e.name, e.image_url FROM custom_emojis e
         WHERE e.account_uuid = $2
           AND e.name IN (SELECT lower(m[1]) FROM regexp_matches($3, ':([A-Za-z0-9_]{2,32}):', 'g') AS m)
         ON CONFLICT (message_id, name) DO NOTHING",
    )
    .bind(message)
    .bind(sender.id.as_str())
    .bind(text)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The author's own notice of a reaction ("Bo reacted 👍 to your message"): a copy of the
/// `message.updated` reference just queued for them, with the emoji. None for reacting to your own.
async fn reaction_notice_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &ActorRef,
    message: Uuid,
    emoji: &str,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO ting_handoffs(delivery_id,organization_id,target_kind,target_id,conversation_id,
            public_conversation_id,message_sequence,delivery_sequence,event,routing_address,created_at,
            originator_kind,originator_id,reaction)
         SELECT $1,h.organization_id,h.target_kind,h.target_id,h.conversation_id,h.public_conversation_id,
            h.message_sequence,h.delivery_sequence,'reaction.added',h.routing_address,h.created_at,
            h.originator_kind,h.originator_id,$4
         FROM messages m JOIN ting_handoffs h ON h.organization_id=m.organization_id
            AND h.conversation_id=m.conversation_id AND h.message_sequence=m.sequence
            AND h.target_kind=m.sender_kind AND h.target_id=m.sender_id
         WHERE m.id=$2 AND h.event='message.updated' AND h.originator_id=$3 AND m.sender_id<>$3
         ORDER BY h.delivery_sequence DESC LIMIT 1",
    )
    .bind(Uuid::now_v7())
    .bind(message)
    .bind(actor.id.as_str())
    .bind(emoji)
    .execute(&mut **tx)
    .await
    .map_err(super::map_constraint_error)?;
    Ok(())
}
