//! Another app asks which conversations an account is in.
//!
//! An app that lets its people share something with a conversation (Silicon Briefcase: a file)
//! keeps the share itself, and asks DM here, each time it matters, whether the account in front
//! of it is in that conversation now. So whoever joins a group later gets what was shared with
//! it, whoever left no longer does, and nobody has to be at their computer for either. DM says
//! only who is where: what was shared, and whether it still is, stays the other app's to know.
use std::collections::HashMap;

use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::request::Parts,
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    access::resolve_address,
    extract::{ApiJson, Scheme, presented_credential},
};
use crate::{
    AppError, AppResult,
    application::{ports::AppCaller, state::AppState},
    config::MEMBERSHIPS_CHECK,
    domain::is_account_uuid,
};

/// The most conversations one question may name.
pub(super) const MAX_CONVERSATIONS: usize = 100;

/// Another app that may ask, by its App verification proof.
pub(super) struct AskingApp(AppCaller);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Question {
    account_uuid: String,
    conversations: Vec<String>,
}

impl FromRequestParts<AppState> for AskingApp {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let (Scheme::Proof, proof) = presented_credential(&parts.headers)? else {
            return Err(AppError::forbidden(
                "app_proof_required",
                "This route answers another app that asks for itself, with an App verification proof. An account's own sign-in cannot ask it.",
            )
            .with_hint("Your own conversations are in GET /api/v1/conversations (dm conversations list)."));
        };
        state
            .identity
            .authenticate_app(&proof, MEMBERSHIPS_CHECK)
            .await
            .map(Self)
    }
}

/// `POST /api/v1/memberships/check`: which of these conversations the account is in now.
///
/// The answer keeps the order of the question. A conversation the account is not in and one
/// that does not exist look the same, so the asking app cannot find out which ones exist.
pub(super) async fn check(
    State(state): State<AppState>,
    AskingApp(app): AskingApp,
    ApiJson(question): ApiJson<Question>,
) -> AppResult<Json<Value>> {
    let account = question.account_uuid;
    if !is_account_uuid(&account) {
        return Err(AppError::invalid(
            "account_uuid must be the account's permanent Silicon Accounts uuid: an id such as c:ada can change hands.",
        )
        .with_details(json!({"field": "account_uuid"})));
    }
    // The proof names the account it asks about, so one that leaks answers for nobody else.
    if !app.scopes.contains(&format!("account:{account}")) {
        return Err(AppError::forbidden(
            "proof_scope_missing",
            format!(
                "The proof from {} does not name the account asked about: it needs the scope account: followed by that account's uuid.",
                app.app_id
            ),
        ));
    }
    let asked = question.conversations;
    if asked.is_empty() || asked.len() > MAX_CONVERSATIONS {
        return Err(AppError::invalid(format!(
            "conversations must name 1 to {MAX_CONVERSATIONS} conversations; this one names {}.",
            asked.len()
        ))
        .with_hint("Ask about the rest in another request.")
        .with_details(json!({"field": "conversations", "limit": MAX_CONVERSATIONS})));
    }
    let mut ids: HashMap<&str, Uuid> = HashMap::new();
    for name in &asked {
        match resolve_address(&state, name).await {
            Ok(id) => {
                ids.insert(name, id);
            }
            Err(AppError::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    let wanted: Vec<Uuid> = ids.values().copied().collect();
    let inside = state.store.memberships(&account, &wanted).await?;
    let items: Vec<Value> = asked
        .iter()
        .map(|name| {
            let found = ids
                .get(name.as_str())
                .and_then(|id| inside.get(id).map(|membership| (id, membership)));
            match found {
                // `conversation_id` is rendered as the conversation's address.
                Some((id, membership)) => json!({
                    "asked": name,
                    "member": true,
                    "conversation_id": id,
                    "conversation_uuid": id,
                    "is_group": membership.is_group,
                    "name": membership.name,
                }),
                None => json!({"asked": name, "member": false}),
            }
        })
        .collect();
    Ok(Json(json!({"account_uuid": account, "items": items})))
}
