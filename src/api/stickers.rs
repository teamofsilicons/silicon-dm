//! Sticker packs: the ones an account has added, the store, and the packs accounts make.

use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use uuid::Uuid;

use super::extract::{ApiJson, ApiPath, ApiQuery, Authenticated, Idempotency, OptionalIdempotency};
use crate::{
    AppResult,
    application::state::AppState,
    domain::{
        StickerInput, StickerPack, StickerPackCreate, StickerPackList, StickerPackPage,
        StickerPackUpdate,
    },
};

/// Gives a pack its page on the website, the link to share it by.
fn linked(state: &AppState, mut pack: StickerPack) -> StickerPack {
    pack.link = state
        .settings
        .web_url
        .join(&format!("/stickers/{}", pack.id))
        .ok();
    pack
}

fn all_linked(state: &AppState, packs: Vec<StickerPack>) -> Vec<StickerPack> {
    packs.into_iter().map(|pack| linked(state, pack)).collect()
}

#[derive(Debug, Deserialize)]
pub(super) struct PackPath {
    pack_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub(super) struct StickerPath {
    pack_id: Uuid,
    sticker_id: Uuid,
}

/// `GET /api/v1/stickers`: the packs you have added, newest first, each with its stickers.
pub(super) async fn installed(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
) -> AppResult<Json<StickerPackList>> {
    let list = state.store.sticker_packs_of(&context.actor).await?;
    Ok(Json(StickerPackList {
        items: all_linked(&state, list.items),
    }))
}

/// `PUT /api/v1/stickers/{pack_id}`: adds a pack to your stickers and answers it.
pub(super) async fn install(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
    OptionalIdempotency(_key): OptionalIdempotency,
) -> AppResult<Json<StickerPack>> {
    let pack = state
        .store
        .install_sticker_pack(&context.actor, path.pack_id)
        .await?;
    Ok(Json(linked(&state, pack)))
}

/// `DELETE /api/v1/stickers/{pack_id}`: takes a pack out of your stickers (204).
pub(super) async fn uninstall(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
) -> AppResult<StatusCode> {
    state
        .store
        .uninstall_sticker_pack(&context.actor, path.pack_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn default_limit() -> i64 {
    20
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoreQuery {
    /// Words the pack's name or description contains.
    #[serde(default)]
    q: Option<String>,
    /// The packs you made, published or not, instead of the store.
    #[serde(default)]
    mine: bool,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

/// `GET /api/v1/sticker-packs`: the store, or with `mine=true` the packs you made.
pub(super) async fn store(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiQuery(query): ApiQuery<StoreQuery>,
) -> AppResult<Json<StickerPackPage>> {
    let page = state
        .store
        .sticker_store(
            &context.actor,
            query.q.as_deref(),
            query.mine,
            query.limit,
            query.offset,
        )
        .await?;
    Ok(Json(StickerPackPage {
        items: all_linked(&state, page.items),
        ..page
    }))
}

/// `GET /api/v1/sticker-packs/{pack_id}`: one pack with its stickers.
pub(super) async fn get(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
) -> AppResult<Json<StickerPack>> {
    let pack = state
        .store
        .sticker_pack(&context.actor, path.pack_id)
        .await?;
    Ok(Json(linked(&state, pack)))
}

/// `POST /api/v1/sticker-packs` (`sticker_pack.create`): makes a pack of your own (201).
pub(super) async fn create(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    Idempotency(key): Idempotency,
    ApiJson(input): ApiJson<StickerPackCreate>,
) -> AppResult<(StatusCode, Json<StickerPack>)> {
    let pack = state
        .store
        .create_sticker_pack(&context.actor, &key, &input)
        .await?;
    Ok((StatusCode::CREATED, Json(linked(&state, pack))))
}

/// `PATCH /api/v1/sticker-packs/{pack_id}` (`sticker_pack.update`): renames, describes,
/// publishes or unpublishes your pack.
pub(super) async fn update(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
    OptionalIdempotency(_key): OptionalIdempotency,
    ApiJson(input): ApiJson<StickerPackUpdate>,
) -> AppResult<Json<StickerPack>> {
    let pack = state
        .store
        .update_sticker_pack(&context.actor, path.pack_id, &input)
        .await?;
    Ok(Json(linked(&state, pack)))
}

/// `DELETE /api/v1/sticker-packs/{pack_id}`: deletes your pack (204).
pub(super) async fn delete(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
) -> AppResult<StatusCode> {
    state
        .store
        .delete_sticker_pack(&context.actor, path.pack_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/sticker-packs/{pack_id}/stickers` (`sticker.add`): adds a sticker to your
/// pack and answers the pack.
pub(super) async fn add_sticker(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<PackPath>,
    OptionalIdempotency(_key): OptionalIdempotency,
    ApiJson(input): ApiJson<StickerInput>,
) -> AppResult<Json<StickerPack>> {
    let pack = state
        .store
        .add_sticker(&context.actor, path.pack_id, &input)
        .await?;
    Ok(Json(linked(&state, pack)))
}

/// `DELETE /api/v1/sticker-packs/{pack_id}/stickers/{sticker_id}`: takes a sticker out of
/// your pack and answers the pack.
pub(super) async fn remove_sticker(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<StickerPath>,
) -> AppResult<Json<StickerPack>> {
    let pack = state
        .store
        .remove_sticker(&context.actor, path.pack_id, path.sticker_id)
        .await?;
    Ok(Json(linked(&state, pack)))
}
