//! Reactions on messages, and each account's own custom emoji.

use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;

use super::{
    extract::{ApiJson, ApiPath, ApiQuery, Authenticated, OptionalIdempotency},
    handlers::MessagePath,
};
use crate::{
    AppResult,
    application::state::AppState,
    domain::{CustomEmoji, CustomEmojiInput, CustomEmojiList, Message, ReactionInput},
};

/// `PUT …/messages/{message}/reactions`: adds your reaction (`reaction.add`) and answers the
/// message. Idempotent by itself: the same reaction twice is one reaction.
pub(super) async fn react(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<MessagePath>,
    OptionalIdempotency(_key): OptionalIdempotency,
    ApiJson(input): ApiJson<ReactionInput>,
) -> AppResult<Json<Message>> {
    state
        .store
        .react(&context.actor, path.conversation_id, path.message_id, input)
        .await
        .map(Json)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReactionQuery {
    /// The emoji to take off: a Unicode emoji, or `:name:`.
    emoji: String,
}

/// `DELETE …/messages/{message}/reactions?emoji=…`: takes your reaction off and answers the
/// message. Idempotent by itself.
pub(super) async fn unreact(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<MessagePath>,
    ApiQuery(query): ApiQuery<ReactionQuery>,
    OptionalIdempotency(_key): OptionalIdempotency,
) -> AppResult<Json<Message>> {
    state
        .store
        .unreact(
            &context.actor,
            path.conversation_id,
            path.message_id,
            &query.emoji,
        )
        .await
        .map(Json)
}

/// `GET /api/v1/emojis`: your custom emoji, oldest first.
pub(super) async fn list(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
) -> AppResult<Json<CustomEmojiList>> {
    state.store.custom_emojis(&context.actor).await.map(Json)
}

/// `POST /api/v1/emojis` (`emoji.add`): adds a custom emoji under the first free name for
/// the one asked: 201 when it is new, 200 when the collection already had that picture.
pub(super) async fn add(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    OptionalIdempotency(_key): OptionalIdempotency,
    ApiJson(input): ApiJson<CustomEmojiInput>,
) -> AppResult<(StatusCode, Json<CustomEmoji>)> {
    let (emoji, created) = state.store.add_custom_emoji(&context.actor, &input).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(emoji)))
}

#[derive(Debug, Deserialize)]
pub(super) struct EmojiPath {
    name: String,
}

/// `DELETE /api/v1/emojis/{name}`: takes a custom emoji out of your collection (204).
pub(super) async fn remove(
    State(state): State<AppState>,
    Authenticated(context): Authenticated,
    ApiPath(path): ApiPath<EmojiPath>,
) -> AppResult<StatusCode> {
    state
        .store
        .remove_custom_emoji(&context.actor, &path.name)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
