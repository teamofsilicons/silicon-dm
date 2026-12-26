//! Sticker packs, the packs each account has added, and the sticker a message is.

use std::collections::HashMap;

use axum::http::StatusCode;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::{
    PostgresStore,
    idempotency::{IdempotencyClaim, IdempotencyResult, claim, complete, request_hash},
    rows::{parse_actor_id, parse_actor_type, parse_url},
};
use crate::{
    AppError, AppResult,
    config::endpoints::stored_links,
    domain::{
        ActorRef, IdempotencyKey, Message, MessageSticker, OrganizationId, Sticker, StickerInput,
        StickerPack, StickerPackCreate, StickerPackList, StickerPackPage, StickerPackUpdate,
        sticker::{
            MAX_ADDED_STICKER_PACKS, MAX_OWN_STICKER_PACKS, MAX_STICKER_STORE_PAGE,
            MAX_STICKERS_PER_PACK, pack_description, pack_name, sticker_input,
        },
    },
};

const CREATE_PACK_OPERATION: &str = "sticker_packs.create";

#[derive(FromRow)]
struct PackRecord {
    id: Uuid,
    owner_kind: Option<String>,
    owner_uuid: Option<String>,
    name: String,
    description: String,
    published: bool,
    credit: Option<String>,
    installed: bool,
    installs: i64,
    created_at: time::OffsetDateTime,
    updated_at: time::OffsetDateTime,
}

#[derive(FromRow)]
struct StickerRecord {
    id: Uuid,
    pack_id: Uuid,
    image_url: String,
    emoji: Option<String>,
}

#[derive(FromRow)]
struct MessageStickerRecord {
    message_id: Uuid,
    sticker_id: Uuid,
    pack_id: Uuid,
    image_url: String,
    emoji: Option<String>,
}

fn no_pack() -> AppError {
    AppError::not_found("No sticker pack has this id: it was deleted, or the id is not a pack's.")
        .with_hint("GET /api/v1/sticker-packs (dm stickers store) lists the packs in the store, GET /api/v1/stickers (dm stickers list) the ones you have.")
}

fn limit(message: String, hint: &'static str, limit: impl Into<i64>) -> AppError {
    AppError::refused(StatusCode::CONFLICT, "sticker_limit", message)
        .with_hint(hint)
        .with_details(serde_json::json!({ "limit": limit.into() }))
}

/// `%` and `_` in a search are the characters themselves, not wildcards.
fn contains_pattern(query: &str) -> String {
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

impl PostgresStore {
    /// The packs `ids` name, in that order, as `account` sees them. A pack that no longer
    /// exists is left out.
    async fn sticker_packs_by_id(
        &self,
        account: &ActorRef,
        ids: &[Uuid],
    ) -> AppResult<Vec<StickerPack>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let records = sqlx::query_as::<_, PackRecord>(
            "SELECT p.id, p.owner_kind::text AS owner_kind, p.owner_uuid, p.name, p.description,
                    p.published, p.credit, p.created_at, p.updated_at,
                    EXISTS(SELECT 1 FROM sticker_pack_installs i WHERE i.pack_id=p.id AND i.account_uuid=$2) AS installed,
                    (SELECT count(*) FROM sticker_pack_installs i WHERE i.pack_id=p.id) AS installs
             FROM sticker_packs p WHERE p.id = ANY($1)",
        )
        .bind(ids)
        .bind(account.id.as_str())
        .fetch_all(self.pool())
        .await?;
        let stickers = sqlx::query_as::<_, StickerRecord>(
            "SELECT id, pack_id, image_url, emoji FROM stickers WHERE pack_id = ANY($1)
             ORDER BY pack_id, position, id",
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?;
        let mut by_pack: HashMap<Uuid, Vec<Sticker>> = HashMap::new();
        for record in stickers {
            by_pack.entry(record.pack_id).or_default().push(Sticker {
                id: record.id,
                image_url: parse_url(&record.image_url, "sticker picture")?,
                emoji: record.emoji,
            });
        }
        let mut packs: HashMap<Uuid, StickerPack> = HashMap::new();
        for record in records {
            let owner = match (&record.owner_kind, &record.owner_uuid) {
                (Some(kind), Some(uuid)) => Some(ActorRef {
                    actor_type: parse_actor_type(kind)?,
                    id: parse_actor_id(uuid)?,
                }),
                _ => None,
            };
            packs.insert(
                record.id,
                StickerPack {
                    id: record.id,
                    name: record.name,
                    description: record.description,
                    published: record.published,
                    editable: record.owner_uuid.as_deref() == Some(account.id.as_str()),
                    owner,
                    credit: record.credit,
                    installed: record.installed,
                    installs: record.installs,
                    link: None,
                    stickers: by_pack.remove(&record.id).unwrap_or_default(),
                    created_at: record.created_at,
                    updated_at: record.updated_at,
                },
            );
        }
        Ok(ids.iter().filter_map(|id| packs.remove(id)).collect())
    }

    /// One pack, as `account` sees it: published or not, a pack is read by whoever has its id.
    ///
    /// # Errors
    /// Not found when no pack has the id.
    pub async fn sticker_pack(&self, account: &ActorRef, id: Uuid) -> AppResult<StickerPack> {
        self.sticker_packs_by_id(account, &[id])
            .await?
            .pop()
            .ok_or_else(no_pack)
    }

    /// The packs `account` has added, newest first. An account's first read gives it DM's
    /// starter packs; one it removes afterwards stays removed.
    ///
    /// # Errors
    /// Storage failures.
    pub async fn sticker_packs_of(&self, account: &ActorRef) -> AppResult<StickerPackList> {
        let mut tx = self.pool().begin().await?;
        let fresh = sqlx::query(
            "INSERT INTO sticker_collections (account_uuid) VALUES ($1) ON CONFLICT DO NOTHING",
        )
        .bind(account.id.as_str())
        .execute(&mut *tx)
        .await
        .map_err(super::map_constraint_error)?
        .rows_affected()
            == 1;
        if fresh {
            // One instant for all of them, so they sort by their place in the store; and the
            // oldest there is, so a pack the account made or added before it first asked for
            // its stickers still comes before the starters.
            sqlx::query(
                "INSERT INTO sticker_pack_installs (account_uuid, pack_id, installed_at)
                 SELECT $1, id, 'epoch'::timestamptz FROM sticker_packs WHERE starter
                 ON CONFLICT DO NOTHING",
            )
            .bind(account.id.as_str())
            .execute(&mut *tx)
            .await
            .map_err(super::map_constraint_error)?;
        }
        tx.commit().await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT i.pack_id FROM sticker_pack_installs i JOIN sticker_packs p ON p.id=i.pack_id
             WHERE i.account_uuid=$1 ORDER BY i.installed_at DESC, p.position NULLS LAST, p.id",
        )
        .bind(account.id.as_str())
        .fetch_all(self.pool())
        .await?;
        Ok(StickerPackList {
            items: self.sticker_packs_by_id(account, &ids).await?,
        })
    }

    /// One page of the store: the published packs whose name or description contains
    /// `query`, DM's own first and then the most added; or, with `mine`, the packs `account`
    /// made, published or not, newest first.
    ///
    /// # Errors
    /// Validation for a page size out of range.
    pub async fn sticker_store(
        &self,
        account: &ActorRef,
        query: Option<&str>,
        mine: bool,
        limit: i64,
        offset: i64,
    ) -> AppResult<StickerPackPage> {
        if !(1..=MAX_STICKER_STORE_PAGE).contains(&limit) || offset < 0 {
            return Err(AppError::invalid(format!(
                "limit is 1 to {MAX_STICKER_STORE_PAGE} and offset is 0 or more."
            ))
            .with_hint(
                "Ask for the next page with offset = offset + limit until offset reaches total.",
            ));
        }
        let pattern = query
            .map(str::trim)
            .filter(|query| !query.is_empty())
            .map(contains_pattern);
        let owner = mine.then(|| account.id.as_str());
        // One WHERE for the count and the page: the store's published packs, or the asker's own.
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM sticker_packs p
             WHERE (CASE WHEN $1::text IS NULL THEN p.published ELSE p.owner_uuid = $1 END)
               AND ($2::text IS NULL OR p.name ILIKE $2 ESCAPE '\\' OR p.description ILIKE $2 ESCAPE '\\')",
        )
        .bind(owner)
        .bind(pattern.as_deref())
        .fetch_one(self.pool())
        .await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM sticker_packs p
             WHERE (CASE WHEN $1::text IS NULL THEN p.published ELSE p.owner_uuid = $1 END)
               AND ($2::text IS NULL OR p.name ILIKE $2 ESCAPE '\\' OR p.description ILIKE $2 ESCAPE '\\')
             ORDER BY CASE WHEN $1::text IS NULL THEN p.position END NULLS LAST,
                      CASE WHEN $1::text IS NULL THEN (SELECT count(*) FROM sticker_pack_installs i WHERE i.pack_id=p.id) END DESC NULLS LAST,
                      p.created_at DESC, p.id
             LIMIT $3 OFFSET $4",
        )
        .bind(owner)
        .bind(pattern.as_deref())
        .bind(limit)
        .bind(offset)
        .fetch_all(self.pool())
        .await?;
        Ok(StickerPackPage {
            items: self.sticker_packs_by_id(account, &ids).await?,
            total,
            limit,
            offset,
        })
    }

    /// Makes a pack of `account`'s own and adds it to its stickers. The same key and body
    /// answer the pack made the first time.
    ///
    /// # Errors
    /// Validation for a bad name, description or sticker, or no sticker at all;
    /// `sticker_limit` past the most stickers a pack holds or the most packs an account makes;
    /// conflict for the key reused with another body.
    pub async fn create_sticker_pack(
        &self,
        account: &ActorRef,
        key: &IdempotencyKey,
        input: &StickerPackCreate,
    ) -> AppResult<StickerPack> {
        let name = pack_name(&input.name)?;
        let description = pack_description(input.description.as_deref().unwrap_or_default())?;
        if input.stickers.is_empty() {
            return Err(AppError::invalid("A sticker pack has at least one sticker.")
                .with_hint("Give stickers: [{image_url, emoji?}], one or more. A pack of one sticker is fine."));
        }
        if input.stickers.len() > MAX_STICKERS_PER_PACK {
            return Err(too_many_stickers());
        }
        input.stickers.iter().try_for_each(sticker_input)?;
        let pictures: Vec<(&str, Option<&str>)> = input
            .stickers
            .iter()
            .map(|sticker| (sticker.image_url.as_str(), sticker.emoji.as_deref()))
            .collect();
        let hash = request_hash(&(&name, &description, input.published, &pictures))?;
        let mut tx = self.pool().begin().await?;
        let accounts = OrganizationId::accounts();
        super::directory::refresh_directory_in(&mut tx, &accounts, std::slice::from_ref(account))
            .await?;
        let id = match claim(
            &mut tx,
            &accounts,
            account,
            CREATE_PACK_OPERATION,
            key,
            &hash,
        )
        .await?
        {
            IdempotencyClaim::Replay(id) => id,
            IdempotencyClaim::Acquired => {
                let owned: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM sticker_packs WHERE owner_uuid=$1")
                        .bind(account.id.as_str())
                        .fetch_one(&mut *tx)
                        .await?;
                if owned >= MAX_OWN_STICKER_PACKS {
                    return Err(limit(
                        format!(
                            "You already made {MAX_OWN_STICKER_PACKS} sticker packs, the most one account makes."
                        ),
                        "Delete a pack you no longer use (DELETE /api/v1/sticker-packs/{pack_id}, dm stickers delete PACK), or add the stickers to one you have.",
                        MAX_OWN_STICKER_PACKS,
                    ));
                }
                let id = Uuid::now_v7();
                sqlx::query(
                    "INSERT INTO sticker_packs (id, owner_kind, owner_uuid, name, description, published)
                     VALUES ($1, $2::text::actor_kind, $3, $4, $5, $6)",
                )
                .bind(id)
                .bind(account.actor_type.as_str())
                .bind(account.id.as_str())
                .bind(&name)
                .bind(&description)
                .bind(input.published)
                .execute(&mut *tx)
                .await
                .map_err(super::map_constraint_error)?;
                for (position, sticker) in input.stickers.iter().enumerate() {
                    insert_sticker_in(
                        &mut tx,
                        id,
                        i32::try_from(position).unwrap_or(i32::MAX),
                        sticker,
                    )
                    .await?;
                }
                sqlx::query(
                    "INSERT INTO sticker_pack_installs (account_uuid, pack_id) VALUES ($1, $2)",
                )
                .bind(account.id.as_str())
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(super::map_constraint_error)?;
                complete(
                    &mut tx,
                    &accounts,
                    account,
                    CREATE_PACK_OPERATION,
                    key,
                    IdempotencyResult {
                        resource_type: "sticker_pack",
                        resource_id: id,
                        response_status: 201,
                    },
                )
                .await?;
                id
            }
        };
        tx.commit().await.map_err(super::map_constraint_error)?;
        self.sticker_pack(account, id).await
    }

    /// Changes a pack's name, description or listing. Only the account that made it may.
    ///
    /// # Errors
    /// Not found for no such pack; forbidden for a pack that is not `account`'s; validation.
    pub async fn update_sticker_pack(
        &self,
        account: &ActorRef,
        id: Uuid,
        input: &StickerPackUpdate,
    ) -> AppResult<StickerPack> {
        let name = input.name.as_deref().map(pack_name).transpose()?;
        let description = input
            .description
            .as_deref()
            .map(pack_description)
            .transpose()?;
        let mut tx = self.pool().begin().await?;
        own_pack_in(&mut tx, account, id).await?;
        sqlx::query(
            "UPDATE sticker_packs SET name=COALESCE($2, name), description=COALESCE($3, description),
                    published=COALESCE($4, published), updated_at=clock_timestamp()
             WHERE id=$1",
        )
        .bind(id)
        .bind(name)
        .bind(description)
        .bind(input.published)
        .execute(&mut *tx)
        .await
        .map_err(super::map_constraint_error)?;
        tx.commit().await?;
        self.sticker_pack(account, id).await
    }

    /// Deletes a pack of `account`'s own: it leaves the store and everyone's stickers.
    /// Messages already sent keep their sticker.
    ///
    /// # Errors
    /// Not found for no such pack; forbidden for a pack that is not `account`'s.
    pub async fn delete_sticker_pack(&self, account: &ActorRef, id: Uuid) -> AppResult<()> {
        let mut tx = self.pool().begin().await?;
        own_pack_in(&mut tx, account, id).await?;
        sqlx::query("DELETE FROM sticker_packs WHERE id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Adds a sticker at the end of a pack of `account`'s own. A picture the pack already
    /// has is not added twice.
    ///
    /// # Errors
    /// Not found, forbidden, validation, or `sticker_limit` for a full pack.
    pub async fn add_sticker(
        &self,
        account: &ActorRef,
        pack: Uuid,
        input: &StickerInput,
    ) -> AppResult<StickerPack> {
        sticker_input(input)?;
        let mut tx = self.pool().begin().await?;
        own_pack_in(&mut tx, account, pack).await?;
        let (count, last, known): (i64, Option<i32>, bool) = sqlx::query_as(
            "SELECT count(*), max(position), COALESCE(bool_or(image_url=ANY($2)), false)
             FROM stickers WHERE pack_id=$1",
        )
        .bind(pack)
        .bind(stored_links(input.image_url.as_str()))
        .fetch_one(&mut *tx)
        .await?;
        if !known {
            if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_STICKERS_PER_PACK {
                return Err(too_many_stickers());
            }
            insert_sticker_in(
                &mut tx,
                pack,
                last.map_or(0, |last| last.saturating_add(1)),
                input,
            )
            .await?;
            touch_pack_in(&mut tx, pack).await?;
        }
        tx.commit().await?;
        self.sticker_pack(account, pack).await
    }

    /// Takes a sticker out of a pack of `account`'s own. Messages already sent keep it.
    ///
    /// # Errors
    /// Not found for no such pack or sticker; forbidden; conflict for the pack's last sticker.
    pub async fn remove_sticker(
        &self,
        account: &ActorRef,
        pack: Uuid,
        sticker: Uuid,
    ) -> AppResult<StickerPack> {
        let mut tx = self.pool().begin().await?;
        own_pack_in(&mut tx, account, pack).await?;
        let (count, present): (i64, bool) = sqlx::query_as(
            "SELECT count(*), COALESCE(bool_or(id=$2), false) FROM stickers WHERE pack_id=$1",
        )
        .bind(pack)
        .bind(sticker)
        .fetch_one(&mut *tx)
        .await?;
        if !present {
            return Err(AppError::not_found("This pack has no sticker with this id.")
                .with_hint("GET /api/v1/sticker-packs/{pack_id} (dm stickers show PACK) lists the pack's stickers with their ids."));
        }
        if count == 1 {
            return Err(AppError::refused(
                StatusCode::CONFLICT,
                "conflict",
                "This is the pack's only sticker, and a pack keeps at least one.",
            )
            .with_hint("Delete the pack instead (DELETE /api/v1/sticker-packs/{pack_id}, dm stickers delete PACK), or add another sticker first."));
        }
        sqlx::query("DELETE FROM stickers WHERE id=$1 AND pack_id=$2")
            .bind(sticker)
            .bind(pack)
            .execute(&mut *tx)
            .await?;
        touch_pack_in(&mut tx, pack).await?;
        tx.commit().await?;
        self.sticker_pack(account, pack).await
    }

    /// Adds a pack to `account`'s stickers. Adding one it has changes nothing.
    ///
    /// # Errors
    /// Not found for no such pack; `sticker_limit` past the most packs an account adds.
    pub async fn install_sticker_pack(
        &self,
        account: &ActorRef,
        id: Uuid,
    ) -> AppResult<StickerPack> {
        let (exists, added): (bool, i64) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM sticker_packs WHERE id=$1),
                    (SELECT count(*) FROM sticker_pack_installs WHERE account_uuid=$2 AND pack_id<>$1)",
        )
        .bind(id)
        .bind(account.id.as_str())
        .fetch_one(self.pool())
        .await?;
        if !exists {
            return Err(no_pack());
        }
        if added >= MAX_ADDED_STICKER_PACKS {
            return Err(limit(
                format!(
                    "You already have {MAX_ADDED_STICKER_PACKS} sticker packs, the most one account adds."
                ),
                "Remove a pack you no longer use (DELETE /api/v1/stickers/{pack_id}, dm stickers remove PACK), then add this one.",
                MAX_ADDED_STICKER_PACKS,
            ));
        }
        // The pack may be deleted between the check and the insert: its foreign key answers.
        sqlx::query(
            "INSERT INTO sticker_pack_installs (account_uuid, pack_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(account.id.as_str())
        .bind(id)
        .execute(self.pool())
        .await
        .map_err(|_| no_pack())?;
        self.sticker_pack(account, id).await
    }

    /// Takes a pack out of `account`'s stickers. Removing one it does not have changes nothing.
    ///
    /// # Errors
    /// Storage failures.
    pub async fn uninstall_sticker_pack(&self, account: &ActorRef, id: Uuid) -> AppResult<()> {
        sqlx::query("DELETE FROM sticker_pack_installs WHERE account_uuid=$1 AND pack_id=$2")
            .bind(account.id.as_str())
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// Fills in the sticker each message is (a deleted message keeps none).
    pub(crate) async fn apply_stickers(
        &self,
        ids: &[Uuid],
        messages: &mut [Message],
    ) -> AppResult<()> {
        let records = sqlx::query_as::<_, MessageStickerRecord>(
            "SELECT message_id, sticker_id, pack_id, image_url, emoji FROM message_stickers
             WHERE message_id = ANY($1)",
        )
        .bind(ids)
        .fetch_all(self.pool())
        .await?;
        if records.is_empty() {
            return Ok(());
        }
        let mut by_message: HashMap<Uuid, MessageStickerRecord> = records
            .into_iter()
            .map(|record| (record.message_id, record))
            .collect();
        for message in messages.iter_mut().filter(|m| m.deleted_at.is_none()) {
            if let Some(record) = by_message.remove(&message.id) {
                message.sticker = Some(MessageSticker {
                    id: record.sticker_id,
                    pack_id: record.pack_id,
                    image_url: parse_url(&record.image_url, "sticker picture")?,
                    emoji: record.emoji,
                });
            }
        }
        Ok(())
    }

    /// Whether a message is a sticker (a sticker is never edited).
    pub(crate) async fn is_sticker_in(
        tx: &mut Transaction<'_, Postgres>,
        message: Uuid,
    ) -> AppResult<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM message_stickers WHERE message_id=$1)")
                .bind(message)
                .fetch_one(&mut **tx)
                .await?,
        )
    }
}

fn too_many_stickers() -> AppError {
    limit(
        format!("A sticker pack holds at most {MAX_STICKERS_PER_PACK} stickers."),
        "Put the rest in a second pack (POST /api/v1/sticker-packs, dm stickers create).",
        i64::try_from(MAX_STICKERS_PER_PACK).unwrap_or(i64::MAX),
    )
}

/// Locks a pack for a change by the account that made it.
async fn own_pack_in(
    tx: &mut Transaction<'_, Postgres>,
    account: &ActorRef,
    id: Uuid,
) -> AppResult<()> {
    let owner: Option<Option<String>> =
        sqlx::query_scalar("SELECT owner_uuid FROM sticker_packs WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    match owner {
        None => Err(no_pack()),
        Some(owner) if owner.as_deref() == Some(account.id.as_str()) => Ok(()),
        Some(_) => Err(AppError::forbidden(
            "forbidden",
            "Only the account that made a sticker pack changes it, and this pack is not yours.",
        )
        .with_hint("Make a pack of your own with the stickers you want (POST /api/v1/sticker-packs, dm stickers create).")),
    }
}

async fn insert_sticker_in(
    tx: &mut Transaction<'_, Postgres>,
    pack: Uuid,
    position: i32,
    input: &StickerInput,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO stickers (id, pack_id, position, image_url, emoji) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(pack)
    .bind(position)
    .bind(input.image_url.as_str())
    .bind(input.emoji.as_deref())
    .execute(&mut **tx)
    .await
    .map_err(super::map_constraint_error)?;
    Ok(())
}

async fn touch_pack_in(tx: &mut Transaction<'_, Postgres>, pack: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE sticker_packs SET updated_at=clock_timestamp() WHERE id=$1")
        .bind(pack)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Keeps, with a new message, the sticker it names as that sticker is now.
///
/// # Errors
/// Not found when no sticker has the id.
pub(crate) async fn record_message_sticker_in(
    tx: &mut Transaction<'_, Postgres>,
    message: Uuid,
    sticker: Uuid,
) -> AppResult<()> {
    let kept = sqlx::query(
        "INSERT INTO message_stickers (message_id, sticker_id, pack_id, image_url, emoji)
         SELECT $1, id, pack_id, image_url, emoji FROM stickers WHERE id=$2",
    )
    .bind(message)
    .bind(sticker)
    .execute(&mut **tx)
    .await
    .map_err(super::map_constraint_error)?
    .rows_affected();
    if kept == 0 {
        return Err(AppError::not_found(
            "No sticker has this id: it was taken out of its pack, or the id is not a sticker's.",
        )
        .with_hint("Send the id of a sticker as GET /api/v1/stickers (dm stickers list) or GET /api/v1/sticker-packs/{pack_id} gives it."));
    }
    Ok(())
}
