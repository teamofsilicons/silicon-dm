//! Pinned conversations, message search, the media index and optional interface context.
#![allow(
    clippy::too_many_lines,
    reason = "the test follows one end-to-end contract scenario"
)]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::{
    BoxError,
    accounts::TestAccount,
    app::{TestApp, expect_status},
};

const ADA_BOB: &str = "c:ada::c:bob";

struct People {
    app: TestApp,
    ada: String,
}

async fn people() -> Result<People, BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    let cyd = TestAccount::carbon("Cy3", "c:cyd");
    app.accounts.add_accounts(&[&ada, &bob, &cyd]).await;
    app.accounts.live_introspection().await;
    let ada_token = app.accounts.token(&ada);
    let opened = app
        .post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "open"}),
        )
        .await?;
    expect_status(&opened, StatusCode::ACCEPTED)?;
    Ok(People {
        app,
        ada: ada_token,
    })
}

async fn send(app: &TestApp, token: &str, recipient: &str, body: Value) -> Result<Value, BoxError> {
    let mut body = body;
    body["recipient_id"] = json!(recipient);
    let response = app.post("/api/v1/messages", token, body).await?;
    expect_status(&response, StatusCode::ACCEPTED)?;
    Ok(response.1)
}

#[tokio::test]
async fn pins_search_media_and_interface_context_are_additive() -> Result<(), BoxError> {
    let People { app, ada } = people().await?;

    let message = send(
        &app,
        &ada,
        "c:bob",
        json!({
            "message": "searchable interface marker",
            "interface": "Carbon desktop",
            "interface_url": "https://desktop.example.test",
            "attachments": [{
                "permanent_url": "https://files.example.test/brief.pdf",
                "name": "brief.pdf",
                "content_type": "application/pdf",
                "size": 12
            }]
        }),
    )
    .await?;
    assert_eq!(message["interface"], "Carbon desktop");
    assert_eq!(message["interface_url"], "https://desktop.example.test");

    let audio = send(
        &app,
        &ada,
        ADA_BOB,
        json!({
            "voice": {
                "permanent_url": "https://files.example.test/note.ogg",
                "name": "note.ogg",
                "content_type": "audio/ogg",
                "size": 20,
                "duration_milliseconds": 400
            }
        }),
    )
    .await?;
    assert!(audio["voice"].is_object());

    let link = send(
        &app,
        &ada,
        ADA_BOB,
        json!({
            "attachments": [{"permanent_url": "https://example.test/article"}]
        }),
    )
    .await?;
    assert_eq!(link["attachments"][0], "https://example.test/article");
    send(
        &app,
        &ada,
        ADA_BOB,
        json!({
            "gif": {"provider_id": "g-test", "url": "https://media.example.test/ok.gif", "title": "OK"}
        }),
    )
    .await?;

    // Pinning is idempotent and supports more than one conversation for an account.
    let pin_key = [("idempotency-key", "pin-bob-1".to_owned())];
    let pinned = app
        .call(
            Method::PUT,
            &format!("/api/v1/conversations/{ADA_BOB}/pin"),
            Some(&ada),
            None,
            &pin_key,
        )
        .await?;
    expect_status(&pinned, StatusCode::OK)?;
    assert_eq!(pinned.1["pinned"], true);
    let replay = app
        .call(
            Method::PUT,
            &format!("/api/v1/conversations/{ADA_BOB}/pin"),
            Some(&ada),
            None,
            &pin_key,
        )
        .await?;
    assert_eq!(replay.1["id"], pinned.1["id"]);

    let second = send(
        &app,
        &ada,
        "c:cyd",
        json!({"message": "a second pinned chat"}),
    )
    .await?;
    let second_conversation = second["conversation_id"].as_str().unwrap_or_default();
    let second_pin_path = format!("/api/v1/conversations/{second_conversation}/pin");
    let second_pin = app
        .call(
            Method::PUT,
            &second_pin_path,
            Some(&ada),
            None,
            &[("idempotency-key", "pin-cyd-1".to_owned())],
        )
        .await?;
    expect_status(&second_pin, StatusCode::OK)?;
    let pins = app.get("/api/v1/conversations?pinned=true", &ada).await?;
    expect_status(&pins, StatusCode::OK)?;
    assert_eq!(pins.1["items"].as_array().map(Vec::len), Some(2));
    assert!(
        pins.1["items"]
            .as_array()
            .is_some_and(|items| { items.iter().all(|item| item["pinned"] == true) })
    );

    // Search is available globally and can be narrowed to the direct conversation.
    let search = app.get("/api/v1/search?q=interface%20marker", &ada).await?;
    expect_status(&search, StatusCode::OK)?;
    assert_eq!(search.1["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(search.1["items"][0]["interface"], "Carbon desktop");
    let narrowed = app
        .get(
            &format!("/api/v1/search?q=interface%20marker&conversation={ADA_BOB}"),
            &ada,
        )
        .await?;
    assert_eq!(narrowed.1["items"].as_array().map(Vec::len), Some(1));

    let files = app
        .get(
            &format!("/api/v1/conversations/{ADA_BOB}/media?kind=files"),
            &ada,
        )
        .await?;
    expect_status(&files, StatusCode::OK)?;
    assert_eq!(files.1["items"].as_array().map(Vec::len), Some(2));
    let audio = app
        .get(
            &format!("/api/v1/conversations/{ADA_BOB}/media?kind=audio"),
            &ada,
        )
        .await?;
    assert_eq!(audio.1["items"].as_array().map(Vec::len), Some(1));
    let links = app
        .get(
            &format!("/api/v1/conversations/{ADA_BOB}/media?kind=links"),
            &ada,
        )
        .await?;
    assert_eq!(links.1["items"].as_array().map(Vec::len), Some(1));

    let unpin = app
        .call(
            Method::DELETE,
            &format!("/api/v1/conversations/{ADA_BOB}/pin"),
            Some(&ada),
            None,
            &[("idempotency-key", "unpin-bob".to_owned())],
        )
        .await?;
    expect_status(&unpin, StatusCode::OK)?;
    assert_eq!(unpin.1["pinned"], false);

    let invalid = app
        .post(
            "/api/v1/messages",
            &ada,
            json!({
                "recipient_id": ADA_BOB,
                "message": "bad interface",
                "interface_url": "http://insecure.example.test"
            }),
        )
        .await?;
    assert_eq!(invalid.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", invalid.1);

    app.close().await
}
