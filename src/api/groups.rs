//! Groups over HTTP. Owners are co-equal (edit settings, invite, remove, promote, cancel
//! invitations); invitations must be accepted; members leave; the last owner cannot.
//! A Silicon's custodian manages the groups its Silicon owns and may take its Silicon out
//! of any group, but never accepts, sends or speaks as it.
use super::extract::{
    ApiJson, ApiPath, ApiQuery, Authenticated, ConversationAccess, Idempotency, IfMatch,
};
use crate::{
    AppError, AppResult,
    application::{auth::AuthContext, state::AppState},
    domain::{
        Account, ActorId, ActorRef, Allowed, Conversation, GroupCreate, GroupDetails, GroupSettings,
    },
    infrastructure::postgres::groups::{Invitation, Invitee, kept_to_owners},
};
use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct GroupPath {
    group_id: Uuid,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Members {
    member_ids: Vec<ActorId>,
}
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ForQuery {
    #[serde(rename = "for")]
    for_account: Option<String>,
}

const MAX_MEMBERS_PER_REQUEST: usize = 100;

pub(super) async fn get(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    access: ConversationAccess,
    ApiPath(path): ApiPath<GroupPath>,
) -> AppResult<Json<Conversation>> {
    if access == ConversationAccess::Invitee {
        return Err(invitation_pending());
    }
    Ok(Json(
        state
            .store
            .get_conversation(&auth.actor, path.group_id)
            .await?,
    ))
}

pub(super) async fn create(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    Idempotency(key): Idempotency,
    ApiJson(mut input): ApiJson<GroupCreate>,
) -> AppResult<(StatusCode, Json<Conversation>)> {
    auth.require_own_session("Creating a group")?;
    resolve_permissions(&state, &mut input.settings).await?;
    let invitees = invitees(&state, &auth, &input.member_ids).await?;
    let conversation = state
        .store
        .create_group(&auth.actor, input.settings, invitees, &key)
        .await?;
    Ok((StatusCode::CREATED, Json(conversation)))
}

pub(super) async fn update(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
    IfMatch(version): IfMatch,
    Idempotency(key): Idempotency,
    ApiJson(mut settings): ApiJson<GroupSettings>,
) -> AppResult<Json<GroupDetails>> {
    // Owners change anything; members what the group's permissions let everyone change
    // (the store judges that against the current settings, inside its transaction).
    auth.require_own_session("Changing a group")?;
    let manager = state
        .store
        .manages_group(&auth.actor, path.group_id)
        .await?;
    if !manager && !is_member(&state, &auth, path.group_id).await? {
        return Err(not_manager());
    }
    resolve_permissions(&state, &mut settings).await?;
    let version = version.ok_or_else(|| {
        AppError::invalid(
            "Changing a group needs an If-Match header with the version you read, so a change someone made since is not overwritten.",
        )
        .with_hint("Read the group (GET /api/v1/groups/{group}, dm groups show), then send If-Match: its version.")
    })?;
    let group = state
        .store
        .update_group(&auth.actor, path.group_id, settings, version, &key, manager)
        .await?;
    Ok(Json(group))
}

/// `POST /groups/{group}/members`: owners invite accounts; so do members when the group
/// lets everyone invite, and the members its owners chose when it does not.
pub(super) async fn invite(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
    Idempotency(key): Idempotency,
    ApiJson(input): ApiJson<Members>,
) -> AppResult<Json<GroupDetails>> {
    auth.require_own_session("Inviting to a group")?;
    if !state
        .store
        .manages_group(&auth.actor, path.group_id)
        .await?
    {
        if !is_member(&state, &auth, path.group_id).await? {
            return Err(not_manager());
        }
        let permissions = state.store.group_permissions(path.group_id).await?;
        if permissions.invite == Allowed::Owners
            && !permissions.invite_members.contains(&auth.actor)
        {
            return Err(kept_to_owners("invite"));
        }
    }
    if input.member_ids.is_empty() {
        return Err(member_count());
    }
    let invitees = invitees(&state, &auth, &input.member_ids).await?;
    let group = state
        .store
        .invite_to_group(&auth.actor, path.group_id, invitees, &key)
        .await?;
    Ok(Json(group))
}

/// `DELETE /groups/{group}/members`: owners remove members or cancel invitations; a
/// custodian may take its own Silicons out.
pub(super) async fn remove(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
    Idempotency(key): Idempotency,
    ApiJson(input): ApiJson<Members>,
) -> AppResult<Json<GroupDetails>> {
    let members = resolve(&state, &input.member_ids).await?;
    if !state
        .store
        .manages_group(&auth.actor, path.group_id)
        .await?
        && !members
            .iter()
            .all(|member| member.custodian.as_deref() == Some(auth.actor.id.as_str()))
    {
        return Err(not_manager());
    }
    let refs: Vec<ActorRef> = members.iter().map(Account::actor).collect();
    let group = state
        .store
        .remove_from_group(&auth.actor, path.group_id, &refs, &key)
        .await?;
    Ok(Json(group))
}

/// `POST /groups/{group}/owners` / `DELETE …/owners`: promote members, demote owners.
pub(super) async fn add_owners(
    state: State<AppState>,
    auth: Authenticated,
    path: ApiPath<GroupPath>,
    key: Idempotency,
    input: ApiJson<Members>,
) -> AppResult<Json<GroupDetails>> {
    owners(state, auth, path, key, input, true).await
}

pub(super) async fn remove_owners(
    state: State<AppState>,
    auth: Authenticated,
    path: ApiPath<GroupPath>,
    key: Idempotency,
    input: ApiJson<Members>,
) -> AppResult<Json<GroupDetails>> {
    owners(state, auth, path, key, input, false).await
}

async fn owners(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
    Idempotency(key): Idempotency,
    ApiJson(input): ApiJson<Members>,
    promote: bool,
) -> AppResult<Json<GroupDetails>> {
    require_manager(&state, &auth, path.group_id).await?;
    let members = resolve(&state, &input.member_ids).await?;
    let refs: Vec<ActorRef> = members.iter().map(Account::actor).collect();
    state
        .store
        .set_group_owners(&auth.actor, path.group_id, &refs, promote, &key)
        .await
        .map(Json)
}

/// `POST /groups/{group}/accept`: the invitee joins (and sees the full history).
pub(super) async fn accept(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
) -> AppResult<Json<Conversation>> {
    auth.require_own_session("Accepting an invitation")?;
    state
        .store
        .respond_to_invitation(&auth.actor, path.group_id, true)
        .await?;
    Ok(Json(
        state
            .store
            .get_conversation(&auth.actor, path.group_id)
            .await?,
    ))
}

/// `POST /groups/{group}/decline[?for=si:x]`: the invitee (or its custodian) declines.
pub(super) async fn decline(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
    ApiQuery(query): ApiQuery<ForQuery>,
) -> AppResult<StatusCode> {
    let invitee = match &query.for_account {
        Some(silicon) => super::handlers::looked_after(&state, &auth, silicon).await?,
        None => auth.actor.clone(),
    };
    state
        .store
        .respond_to_invitation(&invitee, path.group_id, false)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /groups/{group}/leave`: a member leaves (the last owner cannot).
pub(super) async fn leave(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiPath(path): ApiPath<GroupPath>,
) -> AppResult<StatusCode> {
    auth.require_own_session("Leaving a group")?;
    state.store.leave_group(&auth.actor, path.group_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/invitations[?for=si:x]`: pending group invitations.
pub(super) async fn invitations(
    State(state): State<AppState>,
    Authenticated(auth): Authenticated,
    ApiQuery(query): ApiQuery<ForQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let invitee = match &query.for_account {
        Some(silicon) => super::handlers::looked_after(&state, &auth, silicon).await?,
        None => auth.actor.clone(),
    };
    let items: Vec<Invitation> = state.store.invitations_for(&invitee).await?;
    Ok(Json(serde_json::json!({ "items": items })))
}

async fn require_manager(state: &AppState, auth: &AuthContext, id: Uuid) -> AppResult<()> {
    auth.require_own_session("Managing a group")?;
    if state.store.manages_group(&auth.actor, id).await? {
        Ok(())
    } else {
        Err(not_manager())
    }
}

async fn is_member(state: &AppState, auth: &AuthContext, id: Uuid) -> AppResult<bool> {
    Ok(state.store.conversation_access(&auth.actor, id).await?
        == Some(ConversationAccess::Participant))
}

/// The members named in `permissions.invite_members` arrive as account references with
/// public ids; DM stores their storage keys, like every other account it records.
async fn resolve_permissions(state: &AppState, settings: &mut GroupSettings) -> AppResult<()> {
    if let Some(permissions) = settings.permissions.as_mut()
        && !permissions.invite_members.is_empty()
    {
        let ids: Vec<ActorId> = permissions
            .invite_members
            .iter()
            .map(|member| member.id.clone())
            .collect();
        let mut members: Vec<ActorRef> = resolve(state, &ids)
            .await?
            .iter()
            .map(Account::actor)
            .collect();
        // One order, so the same choice is the same settings (and the same idempotent request).
        members.sort_by(|a, b| a.id.cmp(&b.id));
        members.dedup();
        permissions.invite_members = members;
    }
    Ok(())
}

/// 403 for an invitee reaching into a group it has not joined yet: what it can do instead.
pub(super) fn invitation_pending() -> AppError {
    AppError::refused(
        StatusCode::FORBIDDEN,
        "invitation_pending",
        "You are invited to this group but have not accepted yet, so its messages, drafts and members are not yours to read or write.",
    )
    .with_hint("GET /api/v1/invitations (dm groups invitations) shows the invitation; POST /api/v1/groups/{group}/accept (dm groups accept GROUP) joins, with the whole history.")
}

fn not_manager() -> AppError {
    AppError::forbidden(
        "not_group_owner",
        "Only the group's owners (and the custodian of a Silicon owner) manage it. Ask an owner to make you an owner.",
    )
}

fn member_count() -> AppError {
    AppError::validation("member_ids must name 1 to 100 accounts per request")
}

async fn resolve(state: &AppState, ids: &[ActorId]) -> AppResult<Vec<Account>> {
    if ids.is_empty() || ids.len() > MAX_MEMBERS_PER_REQUEST {
        return Err(member_count());
    }
    state.directory().resolve_all(ids).await
}

/// Resolves invitees. Anyone may invite any account, Carbon or Silicon; each invitation
/// waits for the invitee's own answer, so joining a group stays the invitee's choice. The
/// exception is a custodian inviting its own Silicons, who join at once: putting them there
/// is the custodian's call.
async fn invitees(
    state: &AppState,
    auth: &AuthContext,
    ids: &[ActorId],
) -> AppResult<Vec<Invitee>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut invitees = Vec::new();
    for account in resolve(state, ids).await? {
        if account.deleted {
            return Err(AppError::account_deleted(account.display_id()));
        }
        let accepted = account.custodian.as_deref() == Some(auth.actor.id.as_str());
        invitees.push(Invitee {
            actor: account.actor(),
            accepted,
        });
    }
    Ok(invitees)
}
