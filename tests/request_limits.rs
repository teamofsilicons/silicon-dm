//! How large a request may be. A text has at most 100,000 characters, whatever carries it, and
//! who sends a longer one is told to send a file. A request that carries a message or a draft
//! takes 3 MiB, every other one 1 MiB, and none holds more than 2,000 JSON values, because many
//! small values cost far more memory than their bytes. What clients really send fits.
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{
    BoxError, TestDatabase,
    accounts::TestAccount,
    app::{TestApp, expect_status},
};

struct People {
    app: TestApp,
    ada: String,
    cos: String,
}

async fn people(app: TestApp) -> People {
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    let cos = TestAccount::silicon("S1c", "si:cos", &ada);
    app.accounts.add_accounts(&[&ada, &bob, &cos]).await;
    app.accounts.live_introspection().await;
    let (ada, cos) = (app.accounts.token(&ada), app.accounts.token(&cos));
    People { app, ada, cos }
}

fn expect_too_large(answer: &(StatusCode, Value), names: &str) -> Result<(), BoxError> {
    expect_status(answer, StatusCode::PAYLOAD_TOO_LARGE)?;
    let error = &answer.1["error"];
    assert_eq!(error["code"], "payload_too_large");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains(names), "{message} should name {names}");
    assert!(error["hint"].is_string(), "{error} should say what to do");
    Ok(())
}

/// The fullest message: the longest text and transcript, 99 attachments with every detail and the
/// longest links and names, a voice note, and `metadata`.
fn fullest_message() -> Value {
    let link = format!("https://files.example/{}", "x".repeat(8_100));
    let attachment = json!({
        "permanent_url": link, "name": "界".repeat(1_024), "content_type": "video/mp4",
        "size": 5_000_000, "width": 1920, "height": 1080, "duration_milliseconds": 12_500,
    });
    json!({
        "recipient_id": "c:bob", "message": "🙂".repeat(100_000),
        "voice": {"permanent_url": link, "content_type": "audio/webm", "duration_milliseconds": 9_000_000},
        "voice_transcript": "🙂".repeat(100_000),
        "attachments": vec![attachment; 99],
        "metadata": {"list": vec![0; 1_000]},
    })
}

/// 100,000 characters, the most a text has: punctuation that JSON escapes, and one character of
/// four bytes that counts as one.
fn longest_text() -> String {
    let words = "word, [and] {more} \"quoted\" ".repeat(4_000);
    let mut text: String = words.chars().take(99_999).collect();
    text.push('🙂');
    text
}

const TOO_LONG: &str = "This message is too long (over 100,000 characters";

/// Every request that carries a text: a message by recipient and by conversation, an edit, a
/// bundle and a draft, each with `text`.
async fn every_way_to_write(
    app: &TestApp,
    [ada, cos]: [&str; 2],
    [conversation, message]: [&str; 2],
    text: &str,
) -> Result<Vec<(StatusCode, Value)>, BoxError> {
    let at = format!("/api/v1/conversations/{conversation}");
    let content = json!({"message": text});
    Ok(vec![
        app.post(
            "/api/v1/messages",
            ada,
            json!({"recipient_id": "si:cos", "message": text}),
        )
        .await?,
        app.post(&format!("{at}/messages"), ada, content.clone())
            .await?,
        app.call(
            Method::PATCH,
            &format!("{at}/messages/{message}"),
            Some(cos),
            Some(content.clone()),
            &[],
        )
        .await?,
        app.post(
            &format!("{at}/bundles"),
            cos,
            json!({"message_ids": [message], "display_message": content}),
        )
        .await?,
        app.call(
            Method::PUT,
            &format!("{at}/draft"),
            Some(ada),
            Some(json!({"message_content": text})),
            &[],
        )
        .await?,
    ])
}

#[tokio::test]
async fn a_text_has_at_most_100_000_characters_wherever_it_is_written() -> Result<(), BoxError> {
    let People { app, ada, cos, .. } = people(TestApp::start().await?).await;
    let first = app
        .post(
            "/api/v1/messages",
            &cos,
            json!({"recipient_id": "c:ada", "message": "short"}),
        )
        .await?;
    expect_status(&first, StatusCode::ACCEPTED)?;
    let place = [
        first.1["conversation_id"].as_str().unwrap_or_default(),
        first.1["message-id"].as_str().unwrap_or_default(),
    ];
    let longest = longest_text();
    let over = format!("{longest}x");
    // Refused first: nothing of it is kept, so the longest text is taken everywhere after it.
    for answer in every_way_to_write(&app, [&ada, &cos], place, &over).await? {
        expect_status(&answer, StatusCode::UNPROCESSABLE_ENTITY)?;
        let error = &answer.1["error"];
        assert_eq!(error["code"], "validation_error");
        assert_eq!(
            error["message"],
            format!("{TOO_LONG}). Please send it as a file instead.")
        );
        assert!(error["hint"].is_string(), "{error}");
    }
    // Far longer, the body is over its own limit, and the answer still says what to do.
    for answer in every_way_to_write(&app, [&ada, &cos], place, &over.repeat(40)).await? {
        expect_too_large(&answer, TOO_LONG)?;
        expect_too_large(&answer, "3145728 bytes")?;
        expect_too_large(&answer, "Please send it as a file instead.")?;
    }
    for answer in every_way_to_write(&app, [&ada, &cos], place, &longest).await? {
        assert!(answer.0.is_success(), "{}", answer.1["error"]);
    }
    let read = app
        .get(
            &format!("/api/v1/conversations/{}/messages?limit=1", place[0]),
            &ada,
        )
        .await?;
    expect_status(&read, StatusCode::OK)?;
    assert_eq!(read.1["items"][0]["message"], longest, "it is kept whole");
    app.close().await
}

#[tokio::test]
async fn what_clients_send_fits() -> Result<(), BoxError> {
    let People { app, ada, .. } = people(TestApp::start().await?).await;
    let full = app
        .post("/api/v1/messages", &ada, fullest_message())
        .await?;
    expect_status(&full, StatusCode::ACCEPTED)?;
    assert_eq!(
        full.1["metadata"]["list"].as_array().map(Vec::len),
        Some(1_000)
    );

    let link = format!("https://pictures.example/{}", "x".repeat(2_000));
    let pack = app
        .post(
            "/api/v1/sticker-packs",
            &ada,
            json!({"name": "Full", "stickers": vec![json!({"image_url": link, "emoji": "👍"}); 120]}),
        )
        .await?;
    expect_status(&pack, StatusCode::CREATED)?;
    app.close().await
}

#[tokio::test]
async fn a_request_of_countless_values_is_refused() -> Result<(), BoxError> {
    let People { app, ada, .. } = people(TestApp::start().await?).await;
    let pieces = json!({"list": vec![json!({"a": 0}); 1_100]});
    let sent = app
        .post(
            "/api/v1/messages",
            &ada,
            json!({"recipient_id": "c:bob", "message": "m", "metadata": pieces}),
        )
        .await?;
    expect_too_large(&sent, "2000 JSON values")?;
    let group = app
        .post(
            "/api/v1/groups",
            &ada,
            json!({"name": "Pieces", "member_ids": vec!["c:bob"; 2_000]}),
        )
        .await?;
    expect_too_large(&group, "2000 JSON values")?;
    app.close().await
}

#[tokio::test]
async fn only_messages_and_drafts_may_be_long() -> Result<(), BoxError> {
    let People { app, ada, .. } = people(TestApp::start().await?).await;
    let long = "x".repeat(1024 * 1024);
    let group = json!({"name": "Long", "description": long});
    expect_too_large(
        &app.post("/api/v1/groups", &ada, group.clone()).await?,
        "1048576 bytes",
    )?;
    // Who is not signed in is told that first.
    expect_status(
        &app.call(Method::POST, "/api/v1/groups", None, Some(group), &[])
            .await?,
        StatusCode::UNAUTHORIZED,
    )?;
    app.close().await
}

#[tokio::test]
async fn the_setting_bounds_messages_and_everything_below_it() -> Result<(), BoxError> {
    let app = TestApp::start_configured(TestDatabase::start().await?, "", |settings| {
        settings.server.max_body_bytes = 10_000;
    })
    .await?;
    let People { app, ada, .. } = people(app).await;
    let send = |length: usize| json!({"recipient_id": "c:bob", "message": "x".repeat(length)});
    expect_status(
        &app.post("/api/v1/messages", &ada, send(9_000)).await?,
        StatusCode::ACCEPTED,
    )?;
    expect_too_large(
        &app.post("/api/v1/messages", &ada, send(10_000)).await?,
        "10000 bytes",
    )?;
    let group = json!({"name": "Long", "description": "x".repeat(10_000)});
    expect_too_large(
        &app.post("/api/v1/groups", &ada, group).await?,
        "10000 bytes",
    )?;
    app.close().await
}
