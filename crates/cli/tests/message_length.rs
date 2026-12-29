use anyhow::Result;
use serde_json::{Value, json};
use silicon_dm_client::runtime::store::{Profile, Store, session_key};
use std::sync::{Arc, Mutex};
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{method, path, path_regex, query_param},
};

fn response(data: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"type":"response", "data":data}))
}

#[tokio::test]
async fn send_guard_precedes_queue_and_override_warns_only_after_delivery() -> Result<()> {
    for (sender, carbon, length, override_flag, data_file, state, expected_sends) in [
        ("silicon", true, 141, false, false, "completed", 0),
        ("silicon", true, 141, false, true, "completed", 0),
        ("silicon", true, 140, false, false, "completed", 1),
        ("carbon", true, 141, false, false, "completed", 1),
        ("silicon", false, 141, false, false, "completed", 1),
        ("silicon", true, 141, true, false, "completed", 1),
        ("silicon", true, 141, true, true, "failed", 1),
        ("silicon", true, 141, true, false, "pending", 1),
    ] {
        let server = MockServer::start().await;
        let directory = tempfile::tempdir()?;
        let id = "00000000-0000-0000-0000-000000000001";
        let store = Store::new(directory.path())?;
        let profile: Profile = serde_json::from_value(json!({
            "format":3, "name":"default", "base_url":server.uri(), "accounts_url":"http://127.0.0.1:9",
            "app_id":"dm", "device_id":"test", "expires_at":4102444800u64, "enabled":true,
            "account":{"uuid":"S3n","kind":sender,"id":if sender=="carbon" {"c:sender"}else{"si:sender"}},
            "tokens":{"access_token":"test-access", "refresh_token":"sar_test-refresh", "expires_in":1800}
        }))?;
        store.update(|config| {
            config.relay_port = server.address().port();
            config.profiles.insert(session_key("default"), profile);
            Ok(())
        })?;
        // Put the target on page two, including both a Silicon and a Carbon
        // in guarded cases. Explicit --to must not evade group visibility.
        Mock::given(method("GET"))
            .and(path("/api/v1/conversations"))
            .respond_with(response(json!({"items":[], "next_cursor":"page-two"})))
            .mount(&server)
            .await;
        let mut participants = vec![json!({"type":"silicon","id":"si:peer"})];
        if carbon {
            participants.push(json!({"type":"carbon","id":"c:saket"}));
        }
        Mock::given(method("GET")).and(path("/api/v1/conversations"))
            .and(query_param("cursor", "page-two"))
            .respond_with(response(json!({"items":[{"id":id,"participants":participants,"last_message":null,"created_at":"now","updated_at":"now"}]})))
            .with_priority(1).mount(&server).await;
        Mock::given(path("/status"))
            .respond_with(response(json!({"running":true,"incoming_delivery":{"code":"delivery_moved_to_ting","provider":"ting","forwarding":false},"host":{"shared":true}})))
            .mount(&server)
            .await;
        let submitted = Arc::new(Mutex::new(None::<Value>));
        let capture = submitted.clone();
        Mock::given(method("POST"))
            .and(path("/requests"))
            .respond_with(move |request: &Request| {
                let body: Value = serde_json::from_slice(&request.body).unwrap();
                *capture.lock().unwrap() = Some(body.clone());
                response(
                    json!({"acknowledged":true,"request_id":body["data"]["request_id"],"request":body}),
                )
            })
            .expect(expected_sends)
            .mount(&server)
            .await;
        let capture = submitted.clone();
        Mock::given(method("GET")).and(path_regex("^/requests/"))
            .respond_with(move |_: &Request| {
                let body = capture.lock().unwrap().clone().unwrap();
                response(json!({"request_id":body["data"]["request_id"],"state":state,"request":body,"result":{},"error":if state == "failed" { json!({"code":"denied"}) } else { Value::Null }}))
            }).mount(&server).await;
        let text = "🙂".repeat(length);
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_dm"));
        command
            .env("SILICON_DM_HOME", directory.path())
            .env(
                "SILICON_DM_RELAY_HOME",
                directory.path().join("shared-relay"),
            )
            .env_remove("SILICON_DM_TEST")
            .args([
                "--wait-seconds",
                "0",
                "messages",
                "send",
                id,
                "--to",
                "si:peer",
            ]);
        if data_file {
            let file = directory.path().join("message.json");
            std::fs::write(&file, json!({"text":text}).to_string())?;
            command.arg("--data").arg(file);
        } else {
            command.arg("--text").arg(&text);
        }
        if override_flag {
            command.arg("--dangerously-send-long-message");
        }
        let output = command.output().await?;
        let stderr = String::from_utf8(output.stderr)?;
        assert_eq!(
            output.status.success(),
            expected_sends == 1 && state != "failed",
            "{stderr}"
        );
        if expected_sends == 1 && state == "failed" {
            let failure: Value = serde_json::from_slice(&output.stdout)?;
            assert!(failure.get("acknowledgement").is_none(), "{failure}");
            assert_eq!(failure["response"]["state"], "failed");
            assert_eq!(failure["response"]["error"]["code"], "denied");
        }
        if expected_sends == 0 {
            assert!(
                stderr.contains("message too long, not delivered."),
                "{stderr}"
            );
            assert!(submitted.lock().unwrap().is_none());
        } else {
            let body = submitted.lock().unwrap();
            assert_eq!(
                body.as_ref().unwrap()["data"]["request"]["message"]["message"],
                text
            );
        }
        assert_eq!(
            stderr.contains(
                "Message sent but it was above the 140 characters safe carbon read limits"
            ),
            override_flag && state == "completed",
            "{stderr}"
        );
        server.verify().await;
    }
    Ok(())
}

/// Over 100,000 characters nothing is queued, whoever sends it and whatever carries it, and the
/// words name the commands that send a file instead. 100,000 characters go.
#[tokio::test]
async fn a_text_over_the_limit_goes_as_a_file() -> Result<()> {
    const COMMANDS: [(&[&str], &str); 4] = [
        (
            &[
                "messages",
                "send",
                "c:ada",
                "--dangerously-send-long-message",
            ],
            r#"{"message":TEXT}"#,
        ),
        (&["messages", "edit", "c:ada", "000"], r#"{"message":TEXT}"#),
        (
            &["bundles", "create", "c:ada"],
            r#"{"message_ids":["000"],"display_message":{"message":TEXT}}"#,
        ),
        (
            &["drafts", "put", "c:ada", "--version", "0"],
            r#"{"message_content":TEXT}"#,
        ),
    ];
    let server = MockServer::start().await;
    let directory = tempfile::tempdir()?;
    let store = Store::new(directory.path())?;
    let profile: Profile = serde_json::from_value(json!({
        "format":3, "name":"default", "base_url":server.uri(), "accounts_url":"http://127.0.0.1:9",
        "app_id":"dm", "device_id":"test", "expires_at":4102444800u64, "enabled":true,
        "account":{"uuid":"S3n","kind":"silicon","id":"si:sender"},
        "tokens":{"access_token":"test-access", "refresh_token":"sar_test-refresh", "expires_in":1800}
    }))?;
    store.update(|config| {
        config.relay_port = server.address().port();
        config.profiles.insert(session_key("default"), profile);
        Ok(())
    })?;
    Mock::given(path("/status"))
        .respond_with(response(json!({"running":true,"incoming_delivery":{"code":"delivery_moved_to_ting","provider":"ting","forwarding":false},"host":{"shared":true}})))
        .mount(&server)
        .await;
    let submitted = Arc::new(Mutex::new(Vec::<Value>::new()));
    let capture = submitted.clone();
    Mock::given(method("POST"))
        .and(path("/requests"))
        .respond_with(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            capture.lock().unwrap().push(body.clone());
            response(
                json!({"acknowledged":true,"request_id":body["data"]["request_id"],"request":body}),
            )
        })
        .mount(&server)
        .await;
    let capture = submitted.clone();
    Mock::given(method("GET"))
        .and(path_regex("^/requests/"))
        .respond_with(move |_: &Request| {
            let body = capture.lock().unwrap().last().cloned().unwrap();
            response(json!({"request_id":body["data"]["request_id"],"state":"completed","request":body,"result":{},"error":null}))
        })
        .mount(&server)
        .await;
    for (index, (arguments, data)) in COMMANDS.into_iter().enumerate() {
        for (length, taken) in [(100_001, false), (100_000, true)] {
            let file = directory.path().join("data.json");
            let text = json!("🙂".repeat(length)).to_string();
            std::fs::write(&file, data.replace("TEXT", &text))?;
            let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_dm"))
                .env("SILICON_DM_HOME", directory.path())
                .env(
                    "SILICON_DM_RELAY_HOME",
                    directory.path().join("shared-relay"),
                )
                .env_remove("SILICON_DM_TEST")
                .args(["--wait-seconds", "0"])
                .args(arguments)
                .arg("--data")
                .arg(&file)
                .output()
                .await?;
            let stderr = String::from_utf8(output.stderr)?;
            assert_eq!(output.status.success(), taken, "{arguments:?}: {stderr}");
            let queued = submitted.lock().unwrap().len();
            assert_eq!(queued, index + usize::from(taken), "{arguments:?}");
            if !taken {
                let error: Value = serde_json::from_str(&stderr)?;
                let error = &error["error"];
                assert_eq!(error["code"], "text_too_long");
                assert_eq!(
                    error["message"],
                    "This message is too long (over 100,000 characters). Please send it as a file instead."
                );
                let hint = error["hint"].as_str().unwrap_or_default();
                for part in ["100001 characters", "briefcase put", "--attachment LINK"] {
                    assert!(hint.contains(part), "{hint}");
                }
            }
        }
    }
    Ok(())
}
