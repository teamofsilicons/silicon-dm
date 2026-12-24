//! Stickers: every account starts with DM's starter packs, adds packs from the store, makes
//! and shares its own, and sends a sticker as a message of its own; whoever receives one
//! reads its pack and adds it.
#![allow(
    clippy::too_many_lines,
    reason = "each test is one scenario, read top to bottom"
)]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{
    BoxError,
    accounts::TestAccount,
    app::{TestApp, expect_status},
};

const MESSAGES: &str = "/api/v1/conversations/c:ada::c:bob/messages";

struct People {
    app: TestApp,
    ada: String,
    bob: String,
}

async fn people() -> Result<People, BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    app.accounts.add_accounts(&[&ada, &bob]).await;
    app.accounts.live_introspection().await;
    let (ada, bob) = (app.accounts.token(&ada), app.accounts.token(&bob));
    // Opens the conversation, so both accounts are known to DM.
    let opened = app
        .post(
            "/api/v1/messages",
            &ada,
            json!({"recipient_id": "c:bob", "message": "hello"}),
        )
        .await?;
    expect_status(&opened, StatusCode::ACCEPTED)?;
    Ok(People { app, ada, bob })
}

fn ids(packs: &Value) -> Vec<String> {
    packs["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|pack| pack["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

async fn make_pack(app: &TestApp, token: &str, data: Value) -> Result<Value, BoxError> {
    let made = app.post("/api/v1/sticker-packs", token, data).await?;
    expect_status(&made, StatusCode::CREATED)?;
    Ok(made.1)
}

#[tokio::test]
async fn an_account_starts_with_the_starter_packs_and_what_it_removes_stays_removed()
-> Result<(), BoxError> {
    let People { app, ada, bob } = people().await?;
    let first = app.get("/api/v1/stickers", &ada).await?;
    expect_status(&first, StatusCode::OK)?;
    let starters = ids(&first.1);
    assert_eq!(starters.len(), 5, "five starter packs: {}", first.1);
    for pack in first.1["items"].as_array().into_iter().flatten() {
        assert!(pack["owner"].is_null(), "DM's own pack: {pack}");
        assert_eq!(pack["installed"], true);
        assert_eq!(pack["editable"], false);
        assert_eq!(pack["published"], true);
        assert!(pack["credit"].is_string(), "its art is credited: {pack}");
        assert!(
            pack["stickers"].as_array().is_some_and(|s| !s.is_empty()),
            "a pack has stickers: {pack}"
        );
    }

    // Removed is removed: the starter packs are given once.
    let removed = app
        .call(
            Method::DELETE,
            &format!("/api/v1/stickers/{}", starters[0]),
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&removed, StatusCode::NO_CONTENT)?;
    let after = ids(&app.get("/api/v1/stickers", &ada).await?.1);
    assert_eq!(after, starters[1..]);
    // Bob's stickers are his own.
    assert_eq!(ids(&app.get("/api/v1/stickers", &bob).await?.1), starters);

    // Added again, it is the newest and so the first.
    let added = app
        .call(
            Method::PUT,
            &format!("/api/v1/stickers/{}", starters[0]),
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&added, StatusCode::OK)?;
    assert_eq!(added.1["installed"], true);
    assert_eq!(
        ids(&app.get("/api/v1/stickers", &ada).await?.1)[0],
        starters[0]
    );

    // The store lists DM's packs, pages through them and searches their names.
    let store = app.get("/api/v1/sticker-packs?limit=10", &ada).await?;
    expect_status(&store, StatusCode::OK)?;
    assert_eq!(store.1["items"].as_array().map(Vec::len), Some(10));
    assert!(
        store.1["total"].as_i64().unwrap_or_default() >= 50,
        "{}",
        store.1["total"]
    );
    assert_eq!(
        ids(&store.1)[..5],
        starters[..],
        "the starter packs lead the store"
    );
    let name = store.1["items"][7]["name"].as_str().unwrap_or_default();
    let query: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    let found = app
        .get(&format!("/api/v1/sticker-packs?q={query}"), &ada)
        .await?;
    assert!(ids(&found.1).contains(&ids(&store.1)[7]), "{}", found.1);
    let none = app
        .get("/api/v1/sticker-packs?q=100%25_no_such", &ada)
        .await?;
    assert_eq!(none.1["total"], 0);
    let bad = app.get("/api/v1/sticker-packs?limit=0", &ada).await?;
    expect_status(&bad, StatusCode::UNPROCESSABLE_ENTITY)?;
    app.close().await
}

#[tokio::test]
async fn a_pack_is_made_sent_from_and_added_by_whoever_receives_its_sticker() -> Result<(), BoxError>
{
    let People { app, ada, bob } = people().await?;
    let body = json!({
        "name": "  Office cats ",
        "description": "Cats at work.",
        "stickers": [
            {"image_url": "https://files.example/cat-1.webp", "emoji": "🐱"},
            {"image_url": "https://files.example/cat-2.webp"},
        ],
    });
    let key = [("idempotency-key", "sticker-pack-1".to_owned())];
    let made = app
        .call(
            Method::POST,
            "/api/v1/sticker-packs",
            Some(&ada),
            Some(body.clone()),
            &key,
        )
        .await?;
    expect_status(&made, StatusCode::CREATED)?;
    let pack = made.1;
    let pack_id = pack["id"].as_str().unwrap_or_default().to_owned();
    assert_eq!(pack["name"], "Office cats");
    assert_eq!(pack["published"], false);
    assert_eq!(pack["installed"], true);
    assert_eq!(pack["editable"], true);
    assert_eq!(
        pack["owner"]["id"], "c:ada",
        "the owner is rendered: {pack}"
    );
    assert!(
        pack["link"]
            .as_str()
            .is_some_and(|link| link.ends_with(&format!("/stickers/{pack_id}"))),
        "{pack}"
    );
    assert_eq!(pack["stickers"][0]["emoji"], "🐱");
    assert!(pack["stickers"][1]["emoji"].is_null());
    // The same key and body answer the same pack; another body under the key is refused.
    let again = app
        .call(
            Method::POST,
            "/api/v1/sticker-packs",
            Some(&ada),
            Some(body),
            &key,
        )
        .await?;
    assert_eq!(again.1["id"], pack["id"]);
    let other = app
        .call(
            Method::POST,
            "/api/v1/sticker-packs",
            Some(&ada),
            Some(json!({"name": "Other", "stickers": [{"image_url": "https://files.example/x.webp"}]})),
            &key,
        )
        .await?;
    expect_status(&other, StatusCode::CONFLICT)?;

    // It is hers (mine=true) and first among her stickers, but not in the store.
    let mine = app.get("/api/v1/sticker-packs?mine=true", &ada).await?;
    assert_eq!(ids(&mine.1), std::slice::from_ref(&pack_id));
    assert_eq!(ids(&app.get("/api/v1/stickers", &ada).await?.1)[0], pack_id);
    let listed = app.get("/api/v1/sticker-packs?q=office", &bob).await?;
    assert_eq!(listed.1["total"], 0, "an unpublished pack is not listed");

    // A sticker is a message of its own, and an older client's one picture.
    let sticker = pack["stickers"][0].clone();
    let sent = app
        .post(MESSAGES, &ada, json!({"sticker": sticker}))
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    let code = sent.1["message-id"].as_str().unwrap_or_default().to_owned();
    let got = app.get(&format!("{MESSAGES}/{code}"), &bob).await?;
    expect_status(&got, StatusCode::OK)?;
    assert_eq!(
        got.1["sticker"],
        json!({"id": sticker["id"], "pack_id": pack_id, "image_url": "https://files.example/cat-1.webp", "emoji": "🐱"})
    );
    assert_eq!(
        got.1["attachments"],
        json!(["https://files.example/cat-1.webp"])
    );
    assert_eq!(got.1["attachment_details"][0]["kind"], "sticker");
    assert_eq!(got.1["message"], "");

    // Bob reads the pack the sticker came from and adds it; it is still not his to change.
    let seen = app
        .get(&format!("/api/v1/sticker-packs/{pack_id}"), &bob)
        .await?;
    expect_status(&seen, StatusCode::OK)?;
    assert_eq!(seen.1["installed"], false);
    assert_eq!(seen.1["editable"], false);
    assert_eq!(seen.1["stickers"].as_array().map(Vec::len), Some(2));
    let added = app
        .call(
            Method::PUT,
            &format!("/api/v1/stickers/{pack_id}"),
            Some(&bob),
            None,
            &[],
        )
        .await?;
    expect_status(&added, StatusCode::OK)?;
    assert_eq!(added.1["installs"], 2);
    assert_eq!(ids(&app.get("/api/v1/stickers", &bob).await?.1)[0], pack_id);
    let renamed = app
        .call(
            Method::PATCH,
            &format!("/api/v1/sticker-packs/{pack_id}"),
            Some(&bob),
            Some(json!({"name": "Mine now"})),
            &[],
        )
        .await?;
    expect_status(&renamed, StatusCode::FORBIDDEN)?;
    assert!(renamed.1["error"]["hint"].is_string(), "{}", renamed.1);

    // A sticker carries nothing else, names a real sticker, and is never edited.
    let with_words = app
        .post(
            MESSAGES,
            &ada,
            json!({"message": "look", "sticker": {"id": sticker["id"]}}),
        )
        .await?;
    expect_status(&with_words, StatusCode::UNPROCESSABLE_ENTITY)?;
    let unknown = app
        .post(
            MESSAGES,
            &ada,
            json!({"sticker": {"id": "00000000-0000-7000-8000-000000000000"}}),
        )
        .await?;
    expect_status(&unknown, StatusCode::NOT_FOUND)?;
    assert!(unknown.1["error"]["hint"].is_string(), "{}", unknown.1);
    let edited = app
        .call(
            Method::PATCH,
            &format!("{MESSAGES}/{code}"),
            Some(&ada),
            Some(json!({"message": "words instead"})),
            &[],
        )
        .await?;
    expect_status(&edited, StatusCode::CONFLICT)?;

    // Published, the store lists it; its owner adds and removes stickers, down to one.
    let published = app
        .call(
            Method::PATCH,
            &format!("/api/v1/sticker-packs/{pack_id}"),
            Some(&ada),
            Some(json!({"published": true, "description": ""})),
            &[],
        )
        .await?;
    expect_status(&published, StatusCode::OK)?;
    assert_eq!(published.1["published"], true);
    assert_eq!(published.1["name"], "Office cats");
    assert_eq!(published.1["description"], "");
    let listed = app.get("/api/v1/sticker-packs?q=OFFICE", &bob).await?;
    assert_eq!(ids(&listed.1), std::slice::from_ref(&pack_id));
    let more = app
        .post(
            &format!("/api/v1/sticker-packs/{pack_id}/stickers"),
            &ada,
            json!({"image_url": "https://files.example/cat-3.webp", "emoji": "😹"}),
        )
        .await?;
    expect_status(&more, StatusCode::OK)?;
    assert_eq!(more.1["stickers"].as_array().map(Vec::len), Some(3));
    assert_eq!(more.1["stickers"][2]["emoji"], "😹");
    // The same picture again is not added twice.
    let same = app
        .post(
            &format!("/api/v1/sticker-packs/{pack_id}/stickers"),
            &ada,
            json!({"image_url": "https://files.example/cat-3.webp"}),
        )
        .await?;
    assert_eq!(same.1["stickers"].as_array().map(Vec::len), Some(3));
    let not_his = app
        .post(
            &format!("/api/v1/sticker-packs/{pack_id}/stickers"),
            &bob,
            json!({"image_url": "https://files.example/dog.webp"}),
        )
        .await?;
    expect_status(&not_his, StatusCode::FORBIDDEN)?;
    for (index, expected) in [
        (2, StatusCode::OK),
        (1, StatusCode::OK),
        (0, StatusCode::CONFLICT),
    ] {
        let id = more.1["stickers"][index]["id"].as_str().unwrap_or_default();
        let removed = app
            .call(
                Method::DELETE,
                &format!("/api/v1/sticker-packs/{pack_id}/stickers/{id}"),
                Some(&ada),
                None,
                &[],
            )
            .await?;
        expect_status(&removed, expected)?;
    }

    // Deleted, the pack leaves everyone's stickers; the message keeps its sticker.
    let deleted = app
        .call(
            Method::DELETE,
            &format!("/api/v1/sticker-packs/{pack_id}"),
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&deleted, StatusCode::NO_CONTENT)?;
    assert!(!ids(&app.get("/api/v1/stickers", &bob).await?.1).contains(&pack_id));
    let gone = app
        .get(&format!("/api/v1/sticker-packs/{pack_id}"), &bob)
        .await?;
    expect_status(&gone, StatusCode::NOT_FOUND)?;
    let kept = app.get(&format!("{MESSAGES}/{code}"), &bob).await?;
    assert_eq!(kept.1["sticker"]["id"], sticker["id"]);

    // A deleted sticker message is a tombstone like any other.
    let tombstone = app
        .call(
            Method::DELETE,
            &format!("{MESSAGES}/{code}"),
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&tombstone, StatusCode::OK)?;
    assert!(tombstone.1["sticker"].is_null(), "{}", tombstone.1);
    assert_eq!(tombstone.1["attachments"], json!([]));
    app.close().await
}

#[tokio::test]
async fn packs_and_stickers_are_checked_and_bounded() -> Result<(), BoxError> {
    let People { app, ada, .. } = people().await?;
    let sticker = |n: usize| json!({"image_url": format!("https://files.example/{n}.webp")});
    for (data, status, code) in [
        (
            json!({"name": "Empty", "stickers": []}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
        ),
        (
            json!({"name": " ", "stickers": [sticker(1)]}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
        ),
        (
            json!({"name": "Plain http", "stickers": [{"image_url": "http://files.example/1.webp"}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
        ),
        (
            json!({"name": "Words", "stickers": [{"image_url": "https://files.example/1.webp", "emoji": "cat"}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_error",
        ),
        (
            json!({"name": "Too many", "stickers": (0..121).map(sticker).collect::<Vec<_>>()}),
            StatusCode::CONFLICT,
            "sticker_limit",
        ),
    ] {
        let refused = app.post("/api/v1/sticker-packs", &ada, data).await?;
        expect_status(&refused, status)?;
        assert_eq!(refused.1["error"]["code"], code, "{}", refused.1);
        assert!(refused.1["error"]["hint"].is_string(), "{}", refused.1);
    }

    // A full pack takes no more; a pack of one sticker is a pack.
    let full = make_pack(
        &app,
        &ada,
        json!({"name": "Full", "stickers": (0..120).map(sticker).collect::<Vec<_>>()}),
    )
    .await?;
    let over = app
        .post(
            &format!(
                "/api/v1/sticker-packs/{}/stickers",
                full["id"].as_str().unwrap_or_default()
            ),
            &ada,
            sticker(999),
        )
        .await?;
    expect_status(&over, StatusCode::CONFLICT)?;
    assert_eq!(over.1["error"]["code"], "sticker_limit");
    assert_eq!(over.1["error"]["details"]["limit"], 120);
    let one = make_pack(&app, &ada, json!({"name": "One", "stickers": [sticker(1)]})).await?;
    assert_eq!(one["stickers"].as_array().map(Vec::len), Some(1));

    let missing = app
        .call(
            Method::PUT,
            "/api/v1/stickers/00000000-0000-7000-8000-000000000000",
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&missing, StatusCode::NOT_FOUND)?;
    app.close().await
}
