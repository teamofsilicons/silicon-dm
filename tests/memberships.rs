//! Another app asks which conversations an account is in (`POST /memberships/check`), so what
//! it shares with a conversation opens for whoever joined later and no longer for whoever left;
//! and the group facts beside it: who is a member, since when, by whose invitation, the last
//! member leaving, and everyone's presence in one read.
#![allow(
    clippy::too_many_lines,
    reason = "each test is one scenario, read top to bottom"
)]
mod support;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};
use support::{
    BoxError,
    accounts::{TestAccount, webhook},
    app::{TestApp, data_of, expect_status},
};

const ISSUERS: &str = "dm.memberships.check=briefcase,dm.messages.read=interface";

/// c:ada looks after si:scout; c:bob and c:cyra are Carbons of their own.
struct People {
    ada: TestAccount,
    bob: TestAccount,
    cyra: TestAccount,
    scout: TestAccount,
}

async fn people(app: &TestApp) -> People {
    let ada = TestAccount::carbon("Ma1", "c:ada");
    let bob = TestAccount::carbon("Mb2", "c:bob");
    let cyra = TestAccount::carbon("Mc3", "c:cyra");
    let scout = TestAccount::silicon("Ms4", "si:scout", &ada);
    app.accounts
        .add_accounts(&[&ada, &bob, &cyra, &scout])
        .await;
    app.accounts.live_introspection().await;
    for account in [&ada, &bob, &cyra, &scout] {
        app.accounts
            .app_proof(
                &proof_about(account),
                "briefcase",
                &["dm.memberships.check", &format!("account:{}", account.uuid)],
            )
            .await;
    }
    People {
        ada,
        bob,
        cyra,
        scout,
    }
}

/// Briefcase's proof to ask about `account`.
fn proof_about(account: &TestAccount) -> String {
    format!("sap_about_{}", account.uuid)
}

/// What DM answers a question carried by `authorization`.
async fn ask(
    app: &TestApp,
    authorization: &str,
    account_uuid: &str,
    conversations: &[&str],
) -> Result<(StatusCode, Value), BoxError> {
    // No Idempotency-Key: a question changes nothing.
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/memberships/check")
        .header("authorization", authorization)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "type": "memberships.check",
                "data": {"account_uuid": account_uuid, "conversations": conversations},
            })
            .to_string(),
        ))?;
    let (status, _, bytes) = app.raw(request).await?;
    let envelope: Value = serde_json::from_slice(&bytes)?;
    if status == StatusCode::OK {
        assert_eq!(envelope["type"], "memberships", "{envelope}");
    }
    Ok((status, data_of(&bytes)))
}

/// Whether Briefcase hears that `account` is in `conversation`.
async fn is_in(app: &TestApp, account: &TestAccount, conversation: &str) -> Result<bool, BoxError> {
    let answer = ask(
        app,
        &format!("Proof {}", proof_about(account)),
        &account.uuid,
        &[conversation],
    )
    .await?;
    expect_status(&answer, StatusCode::OK)?;
    assert_eq!(answer.1["account_uuid"], account.uuid);
    let item = &answer.1["items"][0];
    assert_eq!(item["asked"], conversation);
    match item["member"].as_bool() {
        Some(true) => Ok(true),
        Some(false) => {
            // Nothing else is said of a conversation the account is not in.
            assert_eq!(*item, json!({"asked": conversation, "member": false}));
            Ok(false)
        }
        None => Err(format!("no answer in {}", answer.1).into()),
    }
}

/// A new group of `token`'s.
async fn group(app: &TestApp, token: &str, name: &str) -> Result<String, BoxError> {
    let created = app
        .post("/api/v1/groups", token, json!({"name": name}))
        .await?;
    expect_status(&created, StatusCode::CREATED)?;
    created.1["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("no id in {}", created.1).into())
}

/// The permanent UUID of a conversation `account` is in, as the asking app learns it.
async fn uuid_of(
    app: &TestApp,
    account: &TestAccount,
    conversation: &str,
) -> Result<String, BoxError> {
    let answer = ask(
        app,
        &format!("Proof {}", proof_about(account)),
        &account.uuid,
        &[conversation],
    )
    .await?;
    answer.1["items"][0]["conversation_uuid"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("no uuid in {}", answer.1).into())
}

async fn invite(app: &TestApp, token: &str, group: &str, who: &str) -> Result<Value, BoxError> {
    let invited = app
        .post(
            &format!("/api/v1/groups/{group}/members"),
            token,
            json!({"member_ids": [who]}),
        )
        .await?;
    expect_status(&invited, StatusCode::OK)?;
    Ok(invited.1)
}

async fn answer(app: &TestApp, token: &str, group: &str, what: &str) -> Result<(), BoxError> {
    let answered = app
        .post(
            &format!("/api/v1/groups/{group}/{what}"),
            token,
            Value::Null,
        )
        .await?;
    if answered.0.is_success() {
        Ok(())
    } else {
        Err(format!("{what}: {} {}", answered.0, answered.1).into())
    }
}

/// The group's members and the conversation's participants as `token` reads them: always the
/// same accounts, and so the same number.
async fn who(app: &TestApp, token: &str, group: &str) -> Result<Vec<String>, BoxError> {
    let ids = |list: &Value| -> Vec<String> {
        let mut ids: Vec<String> = list.as_array().map_or_default(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str().map(str::to_owned))
                .collect()
        });
        ids.sort_unstable();
        ids
    };
    let details = app.get(&format!("/api/v1/groups/{group}"), token).await?;
    expect_status(&details, StatusCode::OK)?;
    let members = ids(&details.1["group"]["members"]);
    assert_eq!(members, ids(&details.1["participants"]), "{}", details.1);
    let single = app
        .get(&format!("/api/v1/conversations/{group}"), token)
        .await?;
    expect_status(&single, StatusCode::OK)?;
    assert_eq!(members, ids(&single.1["participants"]), "{}", single.1);
    let list = app.get("/api/v1/conversations", token).await?;
    expect_status(&list, StatusCode::OK)?;
    let listed = list.1["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"] == group))
        .ok_or("the group is not listed")?;
    assert_eq!(members, ids(&listed["participants"]), "{listed}");
    Ok(members)
}

#[tokio::test]
async fn whoever_joins_later_is_in_and_whoever_leaves_is_out() -> Result<(), BoxError> {
    let app = TestApp::start_with(ISSUERS).await?;
    let p = people(&app).await;
    let (ada, bob, cyra, scout) = (
        app.accounts.token(&p.ada),
        app.accounts.token(&p.bob),
        app.accounts.token(&p.cyra),
        app.accounts.token(&p.scout),
    );
    let group = group(&app, &ada, "Launch week").await?;
    let uuid = uuid_of(&app, &p.ada, &group).await?;
    assert!(is_in(&app, &p.ada, &uuid).await?);
    assert!(!is_in(&app, &p.bob, &uuid).await?, "never asked in");
    assert_eq!(who(&app, &ada, &group).await?, ["c:ada"]);

    // An invitation alone opens nothing; accepting it does, by every name of the group.
    invite(&app, &ada, &group, "c:bob").await?;
    assert!(!is_in(&app, &p.bob, &uuid).await?, "only invited");
    assert_eq!(
        who(&app, &ada, &group).await?,
        ["c:ada"],
        "an invitee is not counted"
    );
    answer(&app, &bob, &group, "accept").await?;
    assert!(is_in(&app, &p.bob, &uuid).await?);
    assert!(is_in(&app, &p.bob, &group).await?);
    assert_eq!(who(&app, &bob, &group).await?, ["c:ada", "c:bob"]);

    // A Silicon that joins late is in too; its custodian is not in for it.
    invite(&app, &bob, &group, "si:scout").await?;
    if !is_in(&app, &p.scout, &uuid).await? {
        answer(&app, &scout, &group, "accept").await?;
    }
    assert!(is_in(&app, &p.scout, &uuid).await?);
    assert_eq!(
        who(&app, &scout, &group).await?,
        ["c:ada", "c:bob", "si:scout"]
    );

    // Who left, or was taken out, is out at once; coming back brings it back.
    answer(&app, &bob, &group, "leave").await?;
    assert!(!is_in(&app, &p.bob, &uuid).await?);
    let removed = app
        .call(
            Method::DELETE,
            &format!("/api/v1/groups/{group}/members"),
            Some(&ada),
            Some(json!({"member_ids": ["si:scout"]})),
            &[],
        )
        .await?;
    expect_status(&removed, StatusCode::OK)?;
    assert!(!is_in(&app, &p.scout, &uuid).await?);
    assert_eq!(who(&app, &ada, &group).await?, ["c:ada"]);
    invite(&app, &ada, &group, "c:bob").await?;
    answer(&app, &bob, &group, "accept").await?;
    assert!(is_in(&app, &p.bob, &uuid).await?);
    invite(&app, &ada, &group, "c:cyra").await?;
    answer(&app, &cyra, &group, "accept").await?;
    assert_eq!(who(&app, &ada, &group).await?, ["c:ada", "c:bob", "c:cyra"]);

    // A deleted account is in nothing, and is counted nowhere.
    let (headers, body) = webhook(
        "account.deleted",
        &json!({"uuid": p.cyra.uuid, "membership_id": format!("dm:{}", p.cyra.uuid)}),
        &time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc3339)?,
    );
    assert_eq!(app.deliver(&headers, &body).await?, StatusCode::NO_CONTENT);
    assert!(!is_in(&app, &p.cyra, &uuid).await?);
    assert_eq!(who(&app, &ada, &group).await?, ["c:ada", "c:bob"]);
    app.close().await
}

#[tokio::test]
async fn one_question_covers_many_conversations_and_tells_nothing_of_the_others()
-> Result<(), BoxError> {
    let app = TestApp::start_with(ISSUERS).await?;
    let p = people(&app).await;
    let (ada, bob, scout) = (
        app.accounts.token(&p.ada),
        app.accounts.token(&p.bob),
        app.accounts.token(&p.scout),
    );
    let ours = group(&app, &ada, "Ours").await?;
    let ours_uuid = uuid_of(&app, &p.ada, &ours).await?;
    let theirs = group(&app, &bob, "Theirs").await?;
    let theirs_uuid = uuid_of(&app, &p.bob, &theirs).await?;
    // c:bob and si:scout talk; c:ada, si:scout's custodian, may read along.
    let sent = app
        .post(
            "/api/v1/messages",
            &scout,
            json!({"recipient_id": "c:bob", "message": "hello"}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    let read_along = app
        .get("/api/v1/conversations/c:bob::si:scout/messages", &ada)
        .await?;
    expect_status(&read_along, StatusCode::OK)?;

    let nowhere = uuid::Uuid::new_v4().to_string();
    let asked = [
        theirs_uuid.as_str(),
        ours_uuid.as_str(),
        nowhere.as_str(),
        theirs.as_str(),
        "g:no-such-group",
        "c:bob::si:scout",
        ours.as_str(),
    ];
    let answered = ask(
        &app,
        &format!("Proof {}", proof_about(&p.ada)),
        &p.ada.uuid,
        &asked,
    )
    .await?;
    expect_status(&answered, StatusCode::OK)?;
    let outside = |name: &str| json!({"asked": name, "member": false});
    let inside = |name: &str| {
        json!({
            "asked": name, "member": true, "conversation_id": ours,
            "conversation_uuid": ours_uuid, "is_group": true, "name": "Ours",
        })
    };
    // In the order asked. A group of others, one that does not exist, and a conversation
    // c:ada only reads as a custodian all look the same.
    assert_eq!(
        answered.1["items"],
        json!([
            outside(&theirs_uuid),
            inside(&ours_uuid),
            outside(&nowhere),
            outside(&theirs),
            outside("g:no-such-group"),
            outside("c:bob::si:scout"),
            inside(&ours),
        ])
    );
    // Both accounts of a direct conversation are in it.
    for account in [&p.bob, &p.scout] {
        let direct = ask(
            &app,
            &format!("Proof {}", proof_about(account)),
            &account.uuid,
            &["c:bob::si:scout"],
        )
        .await?;
        expect_status(&direct, StatusCode::OK)?;
        let item = &direct.1["items"][0];
        assert_eq!(item["member"], true, "{item}");
        assert_eq!(item["conversation_id"], "c:bob::si:scout");
        assert_eq!(item["is_group"], false);
        assert_eq!(item["name"], Value::Null);
    }

    // The limits are said in words.
    let too_many = vec!["g:ours"; 101];
    for (conversations, what) in [(&too_many[..], "101"), (&[][..], "0")] {
        let refused = ask(
            &app,
            &format!("Proof {}", proof_about(&p.ada)),
            &p.ada.uuid,
            conversations,
        )
        .await?;
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", refused.1);
        assert_eq!(refused.1["error"]["code"], "validation_error");
        assert!(
            refused.1["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains(what)),
            "{}",
            refused.1
        );
    }
    let by_id = ask(
        &app,
        &format!("Proof {}", proof_about(&p.ada)),
        "c:ada",
        &["g:ours"],
    )
    .await?;
    assert_eq!(by_id.1["error"]["code"], "validation_error", "{}", by_id.1);
    app.close().await
}

#[tokio::test]
async fn only_an_app_allowed_to_ask_about_that_account_is_answered() -> Result<(), BoxError> {
    let app = TestApp::start_with(ISSUERS).await?;
    let p = people(&app).await;
    let ada = app.accounts.token(&p.ada);
    let group = group(&app, &ada, "Private").await?;
    let about_ada = format!("account:{}", p.ada.uuid);
    app.accounts
        .app_proof(
            "sap_other_app",
            "interface",
            &["dm.memberships.check", &about_ada],
        )
        .await;
    app.accounts
        .app_proof("sap_no_scope", "briefcase", &[&about_ada])
        .await;
    app.accounts
        .app_proof("sap_no_account", "briefcase", &["dm.memberships.check"])
        .await;
    app.accounts
        .proof(
            "sap_for_ada",
            &p.ada,
            "briefcase",
            &["dm.memberships.check", &about_ada],
        )
        .await;
    app.accounts.invalid_proofs().await;

    for (authorization, status, code) in [
        // An account's own sign-in, and an app acting for an account, cannot ask.
        (
            format!("Bearer {ada}"),
            StatusCode::FORBIDDEN,
            "app_proof_required",
        ),
        (
            "Proof sap_for_ada".into(),
            StatusCode::FORBIDDEN,
            "app_proof_required",
        ),
        (
            "Proof sap_other_app".into(),
            StatusCode::FORBIDDEN,
            "proof_issuer_not_allowed",
        ),
        (
            "Proof sap_no_scope".into(),
            StatusCode::FORBIDDEN,
            "proof_scope_missing",
        ),
        (
            "Proof sap_no_account".into(),
            StatusCode::FORBIDDEN,
            "proof_scope_missing",
        ),
        // A proof about c:bob answers nothing about c:ada.
        (
            format!("Proof {}", proof_about(&p.bob)),
            StatusCode::FORBIDDEN,
            "proof_scope_missing",
        ),
        (
            "Proof sap_forged".into(),
            StatusCode::UNAUTHORIZED,
            "invalid_proof",
        ),
    ] {
        let refused = ask(&app, &authorization, &p.ada.uuid, &[&group]).await?;
        assert_eq!(refused.0, status, "{authorization}: {}", refused.1);
        assert_eq!(refused.1["error"]["code"], code, "{authorization}");
    }
    // And the proof that asks here opens no other route.
    let elsewhere = app
        .call(
            Method::GET,
            "/api/v1/conversations",
            None,
            None,
            &[("authorization", format!("Proof {}", proof_about(&p.ada)))],
        )
        .await?;
    assert_eq!(elsewhere.0, StatusCode::FORBIDDEN, "{}", elsewhere.1);
    assert_eq!(elsewhere.1["error"]["code"], "proof_not_accepted");
    app.close().await
}

#[tokio::test]
async fn nobody_may_ask_until_the_operator_allows_it() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let p = people(&app).await;
    let ada = app.accounts.token(&p.ada);
    let group = group(&app, &ada, "Quiet").await?;
    let refused = ask(
        &app,
        &format!("Proof {}", proof_about(&p.ada)),
        &p.ada.uuid,
        &[&group],
    )
    .await?;
    assert_eq!(refused.0, StatusCode::FORBIDDEN, "{}", refused.1);
    assert_eq!(refused.1["error"]["code"], "proof_issuer_not_allowed");
    // What the service announces is enough to ask rightly.
    let contracts = app.get("/api/v1/contracts", &ada).await?;
    let feature = &contracts.1["features"]["memberships"];
    assert_eq!(feature["path"], "/api/v1/memberships/check");
    assert_eq!(feature["max_conversations"], 100);
    assert_eq!(
        contracts.1["identity"]["app_proof_scopes"],
        json!(["dm.memberships.check"])
    );
    app.close().await
}

#[tokio::test]
async fn a_group_says_since_when_and_by_whom() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let p = people(&app).await;
    let (ada, bob) = (app.accounts.token(&p.ada), app.accounts.token(&p.bob));
    let group = group(&app, &ada, "Times").await?;
    let change = invite(&app, &ada, &group, "c:bob").await?;
    let invitee = &change["pending_invitations"][0];
    assert_eq!(invitee["id"], "c:bob", "{change}");
    assert!(invitee["invited_at"].is_string(), "{invitee}");
    assert_eq!(invitee["invited_by"]["id"], "c:ada", "{invitee}");
    assert_eq!(invitee["invited_by"]["uuid"], p.ada.uuid, "{invitee}");
    assert!(invitee["joined_at"].is_null(), "{invitee}");

    answer(&app, &bob, &group, "accept").await?;
    let details = app.get(&format!("/api/v1/groups/{group}"), &bob).await?;
    expect_status(&details, StatusCode::OK)?;
    let members = details.1["group"]["members"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(members.len(), 2, "{}", details.1);
    for member in &members {
        assert!(member["joined_at"].is_string(), "{member}");
        assert!(
            member["uuid"].is_string(),
            "still a whole account: {member}"
        );
        assert!(member["invited_by"].is_null(), "{member}");
    }
    let contracts = app.get("/api/v1/contracts", &ada).await?;
    assert_eq!(
        contracts.1["features"]["groups"]["membership_times"]["members"],
        json!(["joined_at"])
    );
    app.close().await
}

#[tokio::test]
async fn the_only_member_left_may_leave_and_closes_the_door() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let p = people(&app).await;
    let (ada, bob, cyra) = (
        app.accounts.token(&p.ada),
        app.accounts.token(&p.bob),
        app.accounts.token(&p.cyra),
    );
    let group = group(&app, &ada, "Over").await?;
    invite(&app, &ada, &group, "c:bob").await?;
    answer(&app, &bob, &group, "accept").await?;
    invite(&app, &ada, &group, "c:cyra").await?;

    // With someone else in the group, the last owner still hands it on first.
    let refused = app
        .post(&format!("/api/v1/groups/{group}/leave"), &ada, Value::Null)
        .await?;
    assert_eq!(refused.0, StatusCode::CONFLICT, "{}", refused.1);
    assert_eq!(refused.1["error"]["code"], "last_owner");
    answer(&app, &bob, &group, "leave").await?;

    // Alone, it may go. The invitation still waiting goes with it: nobody joins a group that
    // no one is in.
    answer(&app, &ada, &group, "leave").await?;
    let gone = app.get(&format!("/api/v1/groups/{group}"), &ada).await?;
    assert_eq!(gone.0, StatusCode::NOT_FOUND, "{}", gone.1);
    let waiting = app.get("/api/v1/invitations", &cyra).await?;
    expect_status(&waiting, StatusCode::OK)?;
    assert_eq!(waiting.1["items"], json!([]), "{}", waiting.1);
    let late = app
        .post(
            &format!("/api/v1/groups/{group}/accept"),
            &cyra,
            Value::Null,
        )
        .await?;
    assert_eq!(late.0, StatusCode::NOT_FOUND, "{}", late.1);
    let feed = app
        .get("/api/v1/sync?include=conversations&limit=100", &cyra)
        .await?;
    expect_status(&feed, StatusCode::OK)?;
    assert!(
        feed.1.to_string().contains("invitation_cancelled"),
        "c:cyra's clients are told: {}",
        feed.1
    );
    app.close().await
}

#[tokio::test]
async fn everyones_presence_in_one_read() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let p = people(&app).await;
    let (ada, bob, cyra, scout) = (
        app.accounts.token(&p.ada),
        app.accounts.token(&p.bob),
        app.accounts.token(&p.cyra),
        app.accounts.token(&p.scout),
    );
    let here = group(&app, &bob, "Here").await?;
    let elsewhere = group(&app, &bob, "Elsewhere").await?;
    invite(&app, &bob, &here, "si:scout").await?;
    answer(&app, &scout, &here, "accept").await?;
    invite(&app, &bob, &here, "c:cyra").await?;
    let renew = |token: String, device: &'static str, about: String| {
        let app = &app;
        async move {
            let renewed = app
                .call(
                    Method::PUT,
                    &format!("/api/v1/presence/devices/{device}"),
                    Some(&token),
                    Some(json!({"activity": "typing", "conversation_id": about})),
                    &[],
                )
                .await?;
            expect_status(&renewed, StatusCode::OK)
        }
    };
    renew(bob.clone(), "bob-laptop", here.clone()).await?;

    let path = format!("/api/v1/conversations/{here}/presence");
    let seen = app.get(&path, &scout).await?;
    expect_status(&seen, StatusCode::OK)?;
    let items = seen.1["items"].as_array().cloned().unwrap_or_default();
    let of = |id: &str| items.iter().find(|item| item["member_id"] == id).cloned();
    assert_eq!(items.len(), 2, "the caller, not the invitee: {}", seen.1);
    let bob_seen = of("c:bob").ok_or("c:bob is missing")?;
    assert_eq!(bob_seen["member_uuid"], p.bob.uuid);
    assert_eq!(bob_seen["availability"], "online");
    assert_eq!(bob_seen["activity"], "typing");
    let scout_seen = of("si:scout").ok_or("si:scout is missing")?;
    assert_eq!(scout_seen["availability"], "offline");
    assert_eq!(scout_seen["activity"], Value::Null);
    // The same as asking about one of them.
    let one = app
        .get(
            &format!("/api/v1/presence/c:bob?conversation={here}"),
            &scout,
        )
        .await?;
    assert_eq!(one.1["last_seen_at"], bob_seen["last_seen_at"]);

    // si:scout's custodian reads the group along and sees who is there, not what they do.
    let custodian = app.get(&path, &ada).await?;
    expect_status(&custodian, StatusCode::OK)?;
    assert!(
        custodian.1["items"]
            .as_array()
            .is_some_and(|items| items.iter().all(|item| item["activity"].is_null())
                && items.iter().any(|item| item["availability"] == "online")),
        "{}",
        custodian.1
    );
    // Typing elsewhere is not said here.
    renew(bob.clone(), "bob-laptop", elsewhere).await?;
    let quiet = app.get(&path, &scout).await?;
    assert!(
        quiet.1["items"]
            .as_array()
            .is_some_and(|items| items.iter().all(|item| item["activity"].is_null())),
        "{}",
        quiet.1
    );
    // An invitee and a stranger are told nothing.
    let invitee = app.get(&path, &cyra).await?;
    assert!(invitee.0.is_client_error(), "{}", invitee.1);
    app.close().await
}
