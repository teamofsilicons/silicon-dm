//! Reactions and custom emoji: any Unicode emoji or a custom one reacts to a message and
//! reaches everyone in the conversation; each account keeps its own named custom emoji,
//! sends them as `:name:`, and saves ones it sees (a taken name gets a number).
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
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const CONVERSATION: &str = "c:ada::c:bob";

fn path(message: &str) -> String {
    format!("/api/v1/conversations/{CONVERSATION}/messages/{message}/reactions")
}

async fn react(
    app: &TestApp,
    token: &str,
    message: &str,
    data: Value,
) -> Result<(StatusCode, Value), BoxError> {
    app.call(Method::PUT, &path(message), Some(token), Some(data), &[])
        .await
}

async fn unreact(
    app: &TestApp,
    token: &str,
    message: &str,
    emoji: &str,
) -> Result<(StatusCode, Value), BoxError> {
    let emoji: String = url::form_urlencoded::byte_serialize(emoji.as_bytes()).collect();
    app.call(
        Method::DELETE,
        &format!("{}?emoji={emoji}", path(message)),
        Some(token),
        None,
        &[],
    )
    .await
}

async fn send(app: &TestApp, token: &str, text: &str) -> Result<Value, BoxError> {
    let sent = app
        .post(
            &format!("/api/v1/conversations/{CONVERSATION}/messages"),
            token,
            json!({"message": text}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    Ok(sent.1)
}

fn code(message: &Value) -> String {
    message["message-id"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// `(emoji, count, [ids])` of each reaction, in order.
fn reactions(message: &Value) -> Vec<(String, u64, Vec<String>)> {
    message["reactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reaction| {
            (
                reaction["emoji"].as_str().unwrap_or_default().to_owned(),
                reaction["count"].as_u64().unwrap_or_default(),
                reaction["accounts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|account| account["id"].as_str().unwrap_or_default().to_owned())
                    .collect(),
            )
        })
        .collect()
}

/// When each account reacted, in the order of the reaction's accounts.
fn times(reaction: &Value) -> Result<Vec<OffsetDateTime>, BoxError> {
    reaction["reacted_at"]
        .as_array()
        .ok_or("no reacted_at")?
        .iter()
        .map(|at| {
            Ok(OffsetDateTime::parse(
                at.as_str().unwrap_or_default(),
                &Rfc3339,
            )?)
        })
        .collect()
}

struct People {
    app: TestApp,
    ada: String,
    bob: String,
    cyd: String,
}

async fn people() -> Result<People, BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    let cyd = TestAccount::carbon("Cy3", "c:cyd");
    app.accounts.add_accounts(&[&ada, &bob, &cyd]).await;
    app.accounts.live_introspection().await;
    let (ada, bob, cyd) = (
        app.accounts.token(&ada),
        app.accounts.token(&bob),
        app.accounts.token(&cyd),
    );
    // Opens the conversation, so every account is known to DM.
    let opened = app
        .post(
            "/api/v1/messages",
            &ada,
            json!({"recipient_id": "c:bob", "message": "hello"}),
        )
        .await?;
    expect_status(&opened, StatusCode::ACCEPTED)?;
    app.get("/api/v1/me", &cyd).await?;
    Ok(People { app, ada, bob, cyd })
}

#[tokio::test]
async fn reactions_reach_everyone_and_count_each_account_once() -> Result<(), BoxError> {
    let People { app, ada, bob, cyd } = people().await?;
    let start = app.get("/api/v1/sync?reset=true", &ada).await?;
    let cursor = start.1["cursor"].as_str().unwrap_or_default().to_owned();
    let message = code(&send(&app, &ada, "react to me").await?);

    let first = react(&app, &bob, &message, json!({"emoji": "👍"})).await?;
    expect_status(&first, StatusCode::OK)?;
    assert_eq!(
        reactions(&first.1),
        [("👍".to_owned(), 1, vec!["c:bob".to_owned()])]
    );
    assert_eq!(
        first.1["reactions"][0]["accounts"][0]["type"], "carbon",
        "the account is a rendered reference: {}",
        first.1
    );
    // The same reaction again is still one reaction.
    let again = react(&app, &bob, &message, json!({"emoji": "👍"})).await?;
    assert_eq!(reactions(&again.1)[0].1, 1);
    // Any emoji: skin tones, flags, keycaps and joined sequences.
    for emoji in ["👍🏽", "🇮🇳", "1️⃣", "👨‍👩‍👧‍👦"] {
        let reacted = react(&app, &ada, &message, json!({"emoji": emoji})).await?;
        expect_status(&reacted, StatusCode::OK)?;
    }
    let both = react(&app, &ada, &message, json!({"emoji": "👍"})).await?;
    let listed = reactions(&both.1);
    assert_eq!(
        listed[0],
        (
            "👍".to_owned(),
            2,
            vec!["c:bob".to_owned(), "c:ada".to_owned()]
        )
    );
    assert_eq!(listed.len(), 5, "{listed:?}");

    // Ada's other devices hear of it in her sync feed, as of an edit.
    let feed = app
        .get(&format!("/api/v1/sync?cursor={cursor}"), &ada)
        .await?;
    assert!(
        feed.1["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|event| event["message_id"] == message.as_str())
            .count()
            > 1,
        "the message is delivered again: {}",
        feed.1
    );

    // Words are not emoji; a Unicode emoji has no picture.
    let (status, refused) = react(&app, &ada, &message, json!({"emoji": "ok"})).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(refused["error"]["code"], "validation_error");
    let (status, _) = react(
        &app,
        &ada,
        &message,
        json!({"emoji": "👍", "image_url": "https://example.com/a.png"}),
    )
    .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Someone not in the conversation cannot see it, let alone react.
    let (status, _) = react(&app, &cyd, &message, json!({"emoji": "👍"})).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Taking a reaction off leaves the others; taking it off twice is the same.
    let off = unreact(&app, &ada, &message, "👍").await?;
    expect_status(&off, StatusCode::OK)?;
    assert_eq!(
        reactions(&off.1)[0],
        ("👍".to_owned(), 1, vec!["c:bob".to_owned()])
    );
    let twice = unreact(&app, &ada, &message, "👍").await?;
    assert_eq!(reactions(&twice.1)[0].1, 1);
    let read = app
        .get(
            &format!("/api/v1/conversations/{CONVERSATION}/messages/{message}"),
            &bob,
        )
        .await?;
    assert_eq!(reactions(&read.1), reactions(&twice.1));

    // A deleted message shows no reactions and takes none.
    let deleted = app
        .call(
            Method::DELETE,
            &format!("/api/v1/conversations/{CONVERSATION}/messages/{message}"),
            Some(&ada),
            None,
            &[],
        )
        .await?;
    expect_status(&deleted, StatusCode::OK)?;
    assert!(deleted.1.get("reactions").is_none(), "{}", deleted.1);
    let (status, refused) = react(&app, &bob, &message, json!({"emoji": "🎉"})).await?;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    Ok(())
}

#[tokio::test]
async fn every_reaction_says_when_it_was_added() -> Result<(), BoxError> {
    let People { app, ada, bob, .. } = people().await?;
    let sent = send(&app, &ada, "when?").await?;
    let message = code(&sent);
    let sent_at = OffsetDateTime::parse(sent["created_at"].as_str().unwrap_or_default(), &Rfc3339)?;
    let first = react(&app, &bob, &message, json!({"emoji": "👍"})).await?;
    let bobs = times(&first.1["reactions"][0])?;
    assert_eq!(bobs.len(), 1, "{}", first.1);
    assert!(bobs[0] >= sent_at, "{}", first.1);

    // One time for each account, in the same order; adding the same one again moves nothing.
    react(&app, &ada, &message, json!({"emoji": "👍"})).await?;
    let again = react(&app, &bob, &message, json!({"emoji": "👍"})).await?;
    let both = times(&again.1["reactions"][0])?;
    assert_eq!(reactions(&again.1)[0].2, ["c:bob", "c:ada"]);
    assert_eq!(both.len(), 2, "{}", again.1);
    assert_eq!(both[0], bobs[0]);
    assert!(both[1] > both[0], "{}", again.1);

    let contracts = app.get("/api/v1/contracts", &ada).await?;
    assert_eq!(
        contracts.1["features"]["reaction_times"]["reaction_field"],
        "reacted_at"
    );

    // Every way to read the message says the same.
    let list = app
        .get(
            &format!("/api/v1/conversations/{CONVERSATION}/messages?limit=1"),
            &ada,
        )
        .await?;
    assert_eq!(list.1["items"][0]["reactions"], again.1["reactions"]);

    // Taken off and added again, it is a new reaction.
    unreact(&app, &bob, &message, "👍").await?;
    let back = react(&app, &bob, &message, json!({"emoji": "👍"})).await?;
    let back_at = times(&back.1["reactions"][0])?;
    assert_eq!(reactions(&back.1)[0].2, ["c:ada", "c:bob"]);
    assert_eq!(back_at[0], both[1]);
    assert!(back_at[1] > both[1], "{}", back.1);
    Ok(())
}

#[tokio::test]
async fn a_message_takes_twenty_different_reactions() -> Result<(), BoxError> {
    let People { app, ada, bob, .. } = people().await?;
    let message = code(&send(&app, &ada, "so many").await?);
    let emoji = [
        "😀", "😂", "😍", "😎", "🤔", "😴", "😡", "👍", "👎", "👏", "🙏", "🔥", "🎉", "❤️", "💯",
        "🚀", "👀", "✅", "❌", "🌟", "🍕",
    ];
    for one in &emoji[..20] {
        let reacted = react(&app, &ada, &message, json!({"emoji": one})).await?;
        expect_status(&reacted, StatusCode::OK)?;
    }
    let (status, refused) = react(&app, &bob, &message, json!({"emoji": emoji[20]})).await?;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["error"]["code"], "reaction_limit");
    assert_eq!(refused["error"]["details"]["limit"], 20);
    // Joining one it already carries is still fine.
    let joined = react(&app, &bob, &message, json!({"emoji": "🔥"})).await?;
    expect_status(&joined, StatusCode::OK)?;
    Ok(())
}

#[tokio::test]
async fn one_account_reacts_several_times_or_replaces_its_reaction() -> Result<(), BoxError> {
    let People { app, ada, bob, .. } = people().await?;
    let message = code(&send(&app, &ada, "pick one").await?);
    for one in ["👍", "🔥"] {
        expect_status(
            &react(&app, &bob, &message, json!({"emoji": one})).await?,
            StatusCode::OK,
        )?;
    }
    expect_status(
        &react(&app, &ada, &message, json!({"emoji": "👍"})).await?,
        StatusCode::OK,
    )?;
    // Replacing takes off only Bob's others; Ada keeps her 👍.
    let (status, replaced) = react(
        &app,
        &bob,
        &message,
        json!({"emoji": "❤️", "replace": true}),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    let held: Vec<(String, u64)> = reactions(&replaced)
        .into_iter()
        .map(|(emoji, count, _)| (emoji, count))
        .collect();
    assert_eq!(
        held,
        [("👍".to_owned(), 1), ("❤️".to_owned(), 1)],
        "{replaced}"
    );
    // Replacing with the one it already has keeps just that one.
    let (_, again) = react(
        &app,
        &bob,
        &message,
        json!({"emoji": "❤️", "replace": true}),
    )
    .await?;
    assert_eq!(reactions(&again).len(), 2, "{again}");
    Ok(())
}

#[tokio::test]
async fn custom_emoji_are_named_sent_reacted_and_saved_with_a_number() -> Result<(), BoxError> {
    let People { app, ada, bob, .. } = people().await?;
    let picture = "https://example.com/s2.png";

    // Ada adds one; her name is lowercased, and the same picture again is the same emoji.
    let added = app
        .post(
            "/api/v1/emojis",
            &ada,
            json!({"name": "S2", "image_url": picture}),
        )
        .await?;
    expect_status(&added, StatusCode::CREATED)?;
    assert_eq!(added.1["name"], "s2");
    let again = app
        .post(
            "/api/v1/emojis",
            &ada,
            json!({"name": "other", "image_url": picture}),
        )
        .await?;
    expect_status(&again, StatusCode::OK)?;
    assert_eq!(again.1["id"], added.1["id"]);
    // Another picture under a name she has takes the next number.
    let numbered = app
        .post(
            "/api/v1/emojis",
            &ada,
            json!({"name": "s2", "image_url": "https://example.com/other.png"}),
        )
        .await?;
    expect_status(&numbered, StatusCode::CREATED)?;
    assert_eq!(numbered.1["name"], "s21");
    let bad = app
        .post(
            "/api/v1/emojis",
            &ada,
            json!({"name": "no spaces", "image_url": picture}),
        )
        .await?;
    assert_eq!(bad.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.1);
    let insecure = app
        .post(
            "/api/v1/emojis",
            &ada,
            json!({"name": "plain", "image_url": "http://example.com/a.png"}),
        )
        .await?;
    assert_eq!(
        insecure.0,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        insecure.1
    );
    let mine = app.get("/api/v1/emojis", &ada).await?;
    expect_status(&mine, StatusCode::OK)?;
    let names: Vec<&str> = mine.1["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|emoji| emoji["name"].as_str())
        .collect();
    assert_eq!(names, ["s2", "s21"]);

    // Typing :S2: sends it: the message carries the picture its text names.
    let sent = send(&app, &ada, "look :S2: and :nobody:").await?;
    assert_eq!(
        sent["custom_emojis"],
        json!([{"name": "s2", "image_url": picture}])
    );
    let message = code(&sent);

    // She reacts with it from her collection; Bob, who does not have it, joins her reaction.
    let reacted = react(&app, &ada, &message, json!({"emoji": ":s2:"})).await?;
    expect_status(&reacted, StatusCode::OK)?;
    assert_eq!(reacted.1["reactions"][0]["image_url"], picture);
    let (status, missing) = react(&app, &bob, &message, json!({"emoji": ":s2:"})).await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    let joined = react(
        &app,
        &bob,
        &message,
        json!({"emoji": ":s2:", "image_url": picture}),
    )
    .await?;
    assert_eq!(
        reactions(&joined.1),
        [(
            ":s2:".to_owned(),
            2,
            vec!["c:ada".to_owned(), "c:bob".to_owned()]
        )]
    );

    // Bob saves it: he has no s2 yet. Saving a picture under a name he has numbers it.
    let saved = app
        .post(
            "/api/v1/emojis",
            &bob,
            json!({"name": "s2", "image_url": picture}),
        )
        .await?;
    expect_status(&saved, StatusCode::CREATED)?;
    assert_eq!(saved.1["name"], "s2");
    for (url, name) in [
        ("https://example.com/p1.png", "party"),
        ("https://example.com/p2.png", "party1"),
        ("https://example.com/p3.png", "party2"),
    ] {
        let saved = app
            .post(
                "/api/v1/emojis",
                &bob,
                json!({"name": "party", "image_url": url}),
            )
            .await?;
        expect_status(&saved, StatusCode::CREATED)?;
        assert_eq!(saved.1["name"], name);
    }

    // Removing it from Ada's collection leaves the message and the reaction as sent.
    let removed = app
        .call(Method::DELETE, "/api/v1/emojis/s2", Some(&ada), None, &[])
        .await?;
    assert_eq!(removed.0, StatusCode::NO_CONTENT, "{}", removed.1);
    let gone = app
        .call(Method::DELETE, "/api/v1/emojis/s2", Some(&ada), None, &[])
        .await?;
    assert_eq!(gone.0, StatusCode::NOT_FOUND, "{}", gone.1);
    let read = app
        .get(
            &format!("/api/v1/conversations/{CONVERSATION}/messages/{message}"),
            &bob,
        )
        .await?;
    assert_eq!(read.1["custom_emojis"][0]["image_url"], picture);
    assert_eq!(read.1["reactions"][0]["count"], 2);
    // An edit keeps the pictures it named before and adds the new ones.
    let edited = app
        .call(
            Method::PATCH,
            &format!("/api/v1/conversations/{CONVERSATION}/messages/{message}"),
            Some(&ada),
            Some(json!({"message": "now :s21:"})),
            &[],
        )
        .await?;
    expect_status(&edited, StatusCode::OK)?;
    let sent_with: Vec<&str> = edited.1["custom_emojis"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|emoji| emoji["name"].as_str())
        .collect();
    assert_eq!(sent_with, ["s2", "s21"]);
    Ok(())
}
