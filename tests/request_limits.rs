//! How large a request may be. A message or a draft takes as much as the settings say, because a
//! text may have 100,000,000 characters; everything else takes 1 MiB. No request holds more than
//! 2,000 JSON values, because many small values cost far more memory than their bytes. What is
//! over a limit is refused with 413 `payload_too_large`, and what clients really send fits.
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
    bob: String,
}

async fn people(app: TestApp) -> People {
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    app.accounts.add_accounts(&[&ada, &bob]).await;
    app.accounts.live_introspection().await;
    let (ada, bob) = (app.accounts.token(&ada), app.accounts.token(&bob));
    People { app, ada, bob }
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

/// The fullest message: 100 attachments with every detail and the longest links, and `metadata`.
fn fullest_message() -> Value {
    let link = format!("https://files.example/{}", "x".repeat(8_000));
    let attachment = json!({
        "permanent_url": link, "name": "n".repeat(1_024), "content_type": "video/mp4",
        "size": 5_000_000, "width": 1920, "height": 1080, "duration_milliseconds": 12_500,
    });
    json!({
        "recipient_id": "c:bob", "message": "everything",
        "attachments": vec![attachment; 100],
        "metadata": {"list": vec![0; 1_000]},
    })
}

#[tokio::test]
async fn what_clients_send_fits() -> Result<(), BoxError> {
    let People { app, ada, bob } = people(TestApp::start().await?).await;
    // Longer than any other request may be.
    let text = format!("{}end", "word, [and] {more} \"quoted\\\" ".repeat(75_000));
    assert!(text.len() > 2 * 1024 * 1024);
    let sent = app
        .post(
            "/api/v1/messages",
            &ada,
            json!({"recipient_id": "c:bob", "message": text}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    assert_eq!(
        sent.1["message"], text,
        "punctuation in a text counts for nothing"
    );
    let message = format!(
        "/api/v1/conversations/{}/messages/{}",
        sent.1["conversation_id"].as_str().unwrap_or_default(),
        sent.1["message-id"].as_str().unwrap_or_default()
    );
    let edited = app
        .call(
            Method::PATCH,
            &message,
            Some(&ada),
            Some(json!({"message": format!("{text}, edited")})),
            &[],
        )
        .await?;
    expect_status(&edited, StatusCode::OK)?;
    let draft = app
        .call(
            Method::PUT,
            &format!(
                "/api/v1/conversations/{}/draft",
                sent.1["conversation_id"].as_str().unwrap_or_default()
            ),
            Some(&bob),
            Some(json!({"message_content": text})),
            &[("if-match", "0".to_owned())],
        )
        .await?;
    expect_status(&draft, StatusCode::OK)?;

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
