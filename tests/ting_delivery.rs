//! Ting delivery after the move to Silicon Accounts. Off by default: handoffs are kept
//! and marked discarded while clients sync. When configured, DM sends each handoff once
//! with its own App verification proof and never fabricates a receipt; requests prepared
//! before the move, and recipients that never got an account, are discarded; recipients
//! are enrolled with a proof of their own agreement whose refresh token is kept encrypted.
#![allow(
    clippy::too_many_lines,
    reason = "each test is one scenario, read top to bottom"
)]
mod support;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::http::{Method, StatusCode};
use futures::{SinkExt as _, StreamExt as _};
use secrecy::SecretString;
use serde_json::{Value, json};
use silicon_dm::{
    application::state::AppState,
    infrastructure::{
        postgres::{PostgresStore, TingDeliveryClaim},
        ting::{TingAcceptance, TingFailure, TingPublisher, TingSendAuthority, TingSocket},
    },
    worker::TingDeliveryWorker,
};
use support::{
    BoxError, TestDatabase,
    accounts::TestAccount,
    app::{TestApp, expect_status},
};
use tokio::{
    net::TcpListener,
    sync::mpsc,
    time::{Instant, sleep, timeout, timeout_at},
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, header, method, path},
};

/// Records what would have gone to Ting, answering as `outcome` says.
struct Recording {
    sent: Mutex<Vec<(String, Value)>>,
    reject_with: Option<&'static str>,
    connected: AtomicBool,
}

impl Recording {
    fn accepting() -> Arc<Self> {
        Arc::new(Self {
            sent: Mutex::new(Vec::new()),
            reject_with: None,
            connected: AtomicBool::new(true),
        })
    }

    fn rejecting(code: &'static str) -> Arc<Self> {
        Arc::new(Self {
            sent: Mutex::new(Vec::new()),
            reject_with: Some(code),
            connected: AtomicBool::new(true),
        })
    }

    fn sent(&self) -> Vec<(String, Value)> {
        self.sent.lock().map_or_default(|sent| sent.clone())
    }
}

#[async_trait]
impl TingPublisher for Recording {
    async fn publish(&self, claim: &TingDeliveryClaim) -> Result<TingAcceptance, TingFailure> {
        if self.reject_with == Some("not_connected") {
            return Err(TingFailure::NotConnected);
        }
        let body = serde_json::from_str(&claim.request_body).unwrap_or(Value::Null);
        if let Ok(mut sent) = self.sent.lock() {
            sent.push((claim.target.id.to_string(), body));
        }
        match self.reject_with {
            Some("blocked") => Err(TingFailure::Blocked),
            Some("uncertain") => Err(TingFailure::Transport),
            Some(code) => Err(TingFailure::Rejected(code.to_owned())),
            None => Ok(TingAcceptance {
                id: format!("ting-{}", claim.delivery_id),
                created_at: time::OffsetDateTime::now_utc(),
                silent: false,
            }),
        }
    }

    fn is_ready(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }
}

async fn count(app: &TestApp, sql: &str) -> Result<i64, BoxError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(app.state.store.pool())
        .await?)
}

async fn people(app: &TestApp) -> (TestAccount, TestAccount, TestAccount) {
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    let cos = TestAccount::silicon("K1E", "si:cos", &ada);
    app.accounts.add_accounts(&[&ada, &bob, &cos]).await;
    (ada, bob, cos)
}

#[tokio::test]
async fn without_ting_handoffs_are_kept_and_marked_discarded() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, bob, _) = people(&app).await;
    let sent = app
        .post(
            "/api/v1/messages",
            &app.accounts.token(&ada),
            json!({"recipient_id": "c:bob", "message": "hi"}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    let pending = count(
        &app,
        "SELECT count(*) FROM ting_handoffs WHERE accepted_at IS NULL AND discarded_at IS NULL",
    )
    .await?;
    assert!(pending > 0);
    let discarded = TingDeliveryWorker::new(app.state.clone(), None)
        .process_once()
        .await?;
    assert_eq!(i64::try_from(discarded)?, pending);
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM ting_handoffs WHERE discard_reason = 'ting_not_configured'"
        )
        .await?,
        pending
    );
    assert_eq!(
        count(&app, "SELECT count(*) FROM ting_handoffs").await?,
        pending,
        "nothing is deleted"
    );
    let messages = app
        .get(
            "/api/v1/conversations/c:ada::c:bob/messages",
            &app.accounts.token(&bob),
        )
        .await?;
    assert!(
        messages.1["items"][0]["delivered_at"].is_null(),
        "no receipt is invented"
    );
    let delivery = app
        .get("/api/v1/delivery", &app.accounts.token(&bob))
        .await?;
    assert_eq!(delivery.1["transport"], "sync", "{}", delivery.1);
    app.close().await
}

/// How many handoffs still wait, and how many of them somebody holds or has tried.
async fn waiting(app: &TestApp) -> Result<(i64, i64), BoxError> {
    let rows = "SELECT count(*) FROM ting_handoffs WHERE accepted_at IS NULL";
    Ok((
        count(app, rows).await?,
        count(
            app,
            &format!("{rows} AND (lease_id IS NOT NULL OR attempt_count > 0)"),
        )
        .await?,
    ))
}

async fn say(app: &TestApp, from: &TestAccount, text: &str) -> Result<(), BoxError> {
    expect_status(
        &app.post(
            "/api/v1/messages",
            &app.accounts.token(from),
            json!({"recipient_id": "c:bob", "message": text}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )
}

/// The app's state as another process has it: its own name, database pool and settings.
async fn another_process(app: &TestApp, name: &str) -> Result<AppState, BoxError> {
    let mut settings = (*app.state.settings).clone();
    // Long, so that only a wake-up can bring a handoff quickly.
    settings.worker.poll_interval = Duration::from_mins(1);
    let mut state = app.state.clone();
    state.instance_id = Arc::from(name);
    state.store = PostgresStore::connect(&settings.database).await?;
    state.settings = Arc::new(settings);
    Ok(state)
}

/// DM's real socket to a Ting, with a made-up proof.
struct Through(TingSocket);

#[async_trait]
impl TingPublisher for Through {
    async fn publish(&self, claim: &TingDeliveryClaim) -> Result<TingAcceptance, TingFailure> {
        let proof_token = SecretString::from("sap_made-up".to_owned());
        self.0
            .send(&claim.request_body, TingSendAuthority { proof_token })
            .await
    }

    fn is_ready(&self) -> bool {
        self.0.is_connected()
    }
}

/// A Ting that greets and accepts everything, telling `sends` the event and key of each.
async fn ting(
    listener: TcpListener,
    sends: mpsc::UnboundedSender<(Value, String)>,
) -> Result<(), BoxError> {
    let mut socket = tokio_tungstenite::accept_async(listener.accept().await?.0).await?;
    let ready = json!({"op": "ready", "session_id": "test", "protocol": "v1"});
    socket.send(Message::Text(ready.to_string().into())).await?;
    while let Some(Ok(Message::Text(frame))) = socket.next().await {
        let frame: Value = serde_json::from_str(&frame)?;
        let body: Value = serde_json::from_str(frame["body"].as_str().ok_or("no body")?)?;
        let key = body["key"].as_str().ok_or("no key")?.to_owned();
        let accepted = json!({"op": "accepted", "request_id": frame["request_id"], "key": key,
            "id": format!("ting-{key}"), "created_at": "2026-12-26T16:00:00Z",
            "status": "accepted", "silent": false});
        socket
            .send(Message::Text(accepted.to_string().into()))
            .await?;
        sends.send((body["data"]["event"].clone(), key))?;
    }
    Ok(())
}

/// Two processes read one queue, and one of them has lost Ting. It must not hold a handoff that
/// the other can send.
#[tokio::test]
async fn a_process_cut_off_from_ting_delays_nothing() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, _, _) = people(&app).await;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let reachable = format!("http://{}", listener.local_addr()?).parse()?;
    // A port that nobody listens on.
    let closed = TcpListener::bind("127.0.0.1:0").await?;
    let unreachable = format!("http://{}", closed.local_addr()?).parse()?;
    drop(closed);
    let (sends, mut arrived) = mpsc::unbounded_channel();
    let ting = tokio::spawn(ting(listener, sends));

    let stop = CancellationToken::new();
    let mut settings = app.state.settings.ting.clone();
    settings.request_timeout = Duration::from_secs(15);
    let mut running = Vec::new();
    let mut stores = Vec::new();
    for (name, address) in [("cut-off", unreachable), ("connected", reachable)] {
        let socket = TingSocket::start(address, &settings, stop.clone());
        if name == "connected" {
            timeout(Duration::from_secs(4), async {
                while !socket.is_connected() {
                    sleep(Duration::from_millis(5)).await;
                }
            })
            .await?;
        }
        let state = another_process(&app, name).await?;
        stores.push(state.store.clone());
        let worker = TingDeliveryWorker::new(state, Some(Arc::new(Through(socket))));
        let stop = stop.clone();
        running.push(tokio::spawn(
            async move { Box::pin(worker.run(stop)).await },
        ));
    }
    // Both listen to the queue from here on.
    sleep(Duration::from_millis(500)).await;

    let mut seen = std::collections::BTreeSet::new();
    for n in 0..10 {
        say(&app, &ada, &format!("message {n}")).await?;
        // One for each side of the conversation; those about its delivery come in between.
        let late = Instant::now() + Duration::from_secs(1);
        let mut sides = 0;
        while sides < 2 {
            let (event, key) = timeout_at(late, arrived.recv())
                .await
                .map_err(|_| format!("a ting of message {n} took more than a second"))?
                .ok_or("Ting is gone")?;
            assert!(seen.insert(key), "nothing arrives twice");
            sides += usize::from(event == "message.created");
        }
    }
    timeout(Duration::from_secs(1), async {
        while waiting(&app).await?.0 > 0 {
            sleep(Duration::from_millis(20)).await;
        }
        Ok::<_, BoxError>(())
    })
    .await??;
    stop.cancel();
    for worker in running {
        worker.await??;
    }
    ting.abort();
    for store in stores {
        store.pool().close().await;
    }
    app.close().await
}

#[tokio::test]
async fn a_claim_of_which_nothing_was_sent_goes_back_at_once() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, _, _) = people(&app).await;
    say(&app, &ada, "hi").await?;
    let (pending, _) = waiting(&app).await?;
    assert!(pending > 1);

    // The connection ends between the claim and the send.
    let losing = Recording::rejecting("not_connected");
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(losing.clone()));
    assert_eq!(worker.process_once().await?, 0);
    assert_eq!(
        waiting(&app).await?,
        (pending, 0),
        "free again, and no attempt counted"
    );

    // Known before the claim, nothing is claimed.
    losing.connected.store(false, Ordering::Relaxed);
    assert_eq!(worker.process_once().await?, 0);
    assert_eq!(waiting(&app).await?, (pending, 0));

    let connected = Recording::accepting();
    let sent = TingDeliveryWorker::new(app.state.clone(), Some(connected))
        .process_once()
        .await?;
    // Those, and what their acceptance adds: the news that the message is delivered.
    assert!(i64::try_from(sent)? >= pending);
    assert_eq!(waiting(&app).await?.0, 0, "all of it, without a pause");
    app.close().await
}

/// An answer that never came leaves open whether Ting has the notification. The next attempt,
/// by whichever process, must be the same request, so that Ting recognizes it by its key.
#[tokio::test]
async fn an_uncertain_send_is_repeated_with_its_key() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, _, _) = people(&app).await;
    say(&app, &ada, "hi").await?;
    let uncertain = Recording::rejecting("uncertain");
    TingDeliveryWorker::new(app.state.clone(), Some(uncertain.clone()))
        .process_once()
        .await?;
    let (pending, tried) = waiting(&app).await?;
    assert_eq!(pending, tried, "each was tried and waits for its next turn");
    sqlx::query("UPDATE ting_handoffs SET next_attempt_at = clock_timestamp()")
        .execute(app.state.store.pool())
        .await?;

    let other = another_process(&app, "other").await?;
    let store = other.store.clone();
    let accepting = Recording::accepting();
    TingDeliveryWorker::new(other, Some(accepting.clone()))
        .process_once()
        .await?;
    assert_eq!(waiting(&app).await?.0, 0);
    let by_key = |sent: Vec<(String, Value)>| {
        sent.into_iter()
            .map(|(_, body)| (body["key"].to_string(), body))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let first = by_key(uncertain.sent());
    assert_eq!(i64::try_from(first.len())?, pending);
    let second = by_key(accepting.sent());
    for (key, body) in &first {
        assert_eq!(second.get(key), Some(body), "the same request again");
    }
    store.pool().close().await;
    app.close().await
}

#[tokio::test]
async fn with_ting_outbound_acceptance_advances_delivered_without_device_receipts()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, bob, _) = people(&app).await;
    let ada_token = app.accounts.token(&ada);
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "hi"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "deliberate@si:cos", "message": "think"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    let recording = Recording::accepting();
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(recording.clone()));
    let processed = worker.process_once().await?;
    assert!(
        processed >= 4,
        "both messages reach both sides: {processed}"
    );
    let sent = recording.sent();
    let to_bob = sent
        .iter()
        .find(|(target, _)| target == "Bb2")
        .map_or_default(|(_, body)| body.clone());
    assert_eq!(to_bob["type"], "dm.syncChanged");
    assert!(
        to_bob.get("session_id").is_none(),
        "durable messages reach every device"
    );
    assert_eq!(to_bob["for"], json!("Bb2"));
    assert_eq!(to_bob["key"], to_bob["data"]["delivery_id"]);
    assert_eq!(to_bob["data"]["schema_version"], 2);
    assert_eq!(to_bob["data"]["conversation_id"], "c:ada::c:bob");
    assert_eq!(to_bob["data"]["message_id"], "000");
    assert_eq!(to_bob["data"]["event"], "message.created");
    assert!(to_bob.get("org_id").is_none());
    let to_cos = sent
        .iter()
        .find(|(target, _)| target == "K1E")
        .map_or_default(|(_, body)| body.clone());
    assert_eq!(to_cos["metadata"], json!({"isi": "deliberate"}), "{to_cos}");
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM ting_handoffs WHERE accepted_at IS NULL"
        )
        .await?,
        0
    );
    assert_eq!(
        worker.process_once().await?,
        0,
        "accepted handoffs are not sent again"
    );
    let messages = app
        .get(
            "/api/v1/conversations/c:ada::c:bob/messages",
            &app.accounts.token(&bob),
        )
        .await?;
    assert!(
        messages.1["items"][0]["delivered_at"].is_string(),
        "Ting acceptance advances Delivered before a recipient acknowledgment"
    );

    assert!(messages.1["items"][0]["read_at"].is_null());
    assert_eq!(
        count(&app, "SELECT count(*) FROM message_receipts").await?,
        0
    );

    // A refused send stays pending for a later attempt, with the same bytes.
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "again"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    let failing = Recording::rejecting("ting_unavailable");
    TingDeliveryWorker::new(app.state.clone(), Some(failing.clone()))
        .process_once()
        .await?;
    assert_eq!(
        count(&app, "SELECT count(*) FROM ting_handoffs WHERE accepted_at IS NULL AND discarded_at IS NULL AND attempt_count = 1 AND next_attempt_at > clock_timestamp()").await?,
        i64::try_from(failing.sent().len())?
    );
    let original: Vec<(uuid::Uuid, String)> = sqlx::query_as(
        "SELECT delivery_id, request_body FROM ting_handoffs WHERE accepted_at IS NULL ORDER BY delivery_id",
    )
    .fetch_all(app.state.store.pool())
    .await?;
    sqlx::query(
        "UPDATE ting_handoffs SET next_attempt_at = clock_timestamp() WHERE accepted_at IS NULL",
    )
    .execute(app.state.store.pool())
    .await?;
    let retried = Recording::accepting();
    let retried_count = TingDeliveryWorker::new(app.state.clone(), Some(retried.clone()))
        .process_once()
        .await?;
    assert_eq!(
        retried_count,
        original.len() + 1,
        "the original handoffs and the sender's Delivered notification are published"
    );
    let persisted: Vec<(uuid::Uuid, String)> = sqlx::query_as(
        "SELECT delivery_id, request_body FROM ting_handoffs WHERE delivery_id = ANY($1) ORDER BY delivery_id",
    )
    .bind(original.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .fetch_all(app.state.store.pool())
    .await?;
    assert_eq!(
        persisted, original,
        "retry preserves the exact body and idempotency key"
    );
    app.close().await
}

#[tokio::test]
async fn requests_prepared_before_the_move_and_recipients_without_accounts_are_discarded()
-> Result<(), BoxError> {
    let app = TestApp::start_on(TestDatabase::upgraded_from_0038().await?, "").await?;
    // One legacy handoff was already prepared by the IAM-era worker.
    sqlx::query(
        "UPDATE ting_handoffs SET request_body = '{\"type\":\"dm.sync.changed\",\"org_id\":\"tos\",\"for\":\"si:cos\",\"key\":\"k\",\"data\":{}}'
         WHERE delivery_id = '01a122d0-eaa2-7083-954d-760c61e79cd9'",
    )
    .execute(app.state.store.pool())
    .await?;
    let recording = Recording::accepting();
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(recording.clone()));
    while worker.process_once().await? > 0 {}
    assert!(
        recording.sent().is_empty(),
        "nothing legacy is sent: {:?}",
        recording.sent()
    );
    assert_eq!(
        count(&app, "SELECT count(*) FROM ting_handoffs WHERE discard_reason = 'prepared_before_accounts_cutover'").await?,
        1
    );
    assert!(
        count(
            &app,
            "SELECT count(*) FROM ting_handoffs WHERE discard_reason = 'recipient_without_account'"
        )
        .await?
            > 0
    );
    app.close().await
}

async fn wait_for(app: &TestApp, sql: &str, expected: i64) -> Result<(), BoxError> {
    for _ in 0..100 {
        if count(app, sql).await? == expected {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let enrolments: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT actor_id, last_error FROM ting_automatic_enrollments")
            .fetch_all(app.state.store.pool())
            .await?;
    Err(format!("timed out waiting for `{sql}` = {expected}; enrolments: {enrolments:?}").into())
}

#[tokio::test]
async fn recipients_are_enrolled_with_their_own_proof_and_reenrolled_from_the_stored_one()
-> Result<(), BoxError> {
    let ting = MockServer::start().await;
    for (proof, subscription) in [("sap_user", "sub_1"), ("sap_user_2", "sub_2")] {
        Mock::given(method("POST"))
            .and(path("/v1/subscriptions"))
            .and(header("authorization", format!("Bearer {proof}").as_str()))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({"id": subscription})))
            .mount(&ting)
            .await;
    }
    let app = TestApp::start_with_ting(ting.uri().parse()?).await?;
    let (ada, _, _) = people(&app).await;
    app.accounts.issue_proofs().await;
    let expires = (time::OffsetDateTime::now_utc() + time::Duration::minutes(10))
        .format(&time::format_description::well_known::Rfc3339)?;
    Mock::given(method("POST"))
        .and(path("/v1/proofs/refresh"))
        .and(body_partial_json(json!({"proof_refresh_token": "sapr_refresh"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "proof_id": "prf_2", "kind": "user_verification", "proof_token": "sap_user_2",
            "expires_at": expires, "proof_refresh_token": "sapr_refresh_2", "refresh_expires_at": expires,
        })))
        .mount(&app.accounts.server)
        .await;

    let discovery = app
        .get("/api/v1/delivery", &app.accounts.token(&ada))
        .await?;
    assert!(
        discovery.1["enrolment"]
            .as_str()
            .unwrap_or_default()
            .contains("subscriptions.register")
    );
    // Ada's first request enrols her in the background.
    expect_status(
        &app.get("/api/v1/me", &app.accounts.token(&ada)).await?,
        StatusCode::OK,
    )?;
    wait_for(&app, "SELECT count(*) FROM ting_automatic_enrollments WHERE actor_id = 'a8K' AND subscription_id = 'sub_1'", 1).await?;
    let issuance = app
        .accounts
        .server
        .received_requests()
        .await
        .unwrap_or_default();
    assert!(
        issuance.iter().any(|request| {
            request.url.path() == "/v1/proofs/user-verification"
                && serde_json::from_slice::<Value>(&request.body).is_ok_and(|body| {
                    body["receiving_app"] == "ting"
                        && body["scopes"] == json!(["subscriptions.register"])
                })
        }),
        "enrolment uses Ting's exact User verification scope"
    );
    let subscriptions = ting.received_requests().await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&subscriptions[0].body)?;
    assert_eq!(body, json!({"app_id": "dm", "for": "a8K"}));
    let (nonce, sealed): (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT nonce, ciphertext FROM ting_proof_grants WHERE actor_id = 'a8K'")
            .fetch_one(app.state.store.pool())
            .await?;
    assert_eq!(nonce.len(), 12);
    assert!(
        !sealed.windows(12).any(|window| window == b"sapr_refresh"),
        "stored encrypted"
    );

    // Ting forgot her: the worker re-enrols from the stored proof, without a live session.
    expect_status(
        &app.post(
            "/api/v1/messages",
            &app.accounts.token(&ada),
            json!({"recipient_id": "c:bob", "message": "hi"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    TingDeliveryWorker::new(
        app.state.clone(),
        Some(Recording::rejecting("recipient_not_registered")),
    )
    .process_once()
    .await?;
    wait_for(
        &app,
        "SELECT count(*) FROM ting_proof_grants WHERE actor_id = 'a8K' AND proof_id = 'prf_2'",
        1,
    )
    .await?;
    for _ in 0..100 {
        if ting.received_requests().await.unwrap_or_default().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let requests = ting.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| request
            .headers
            .get("authorization")
            .is_some_and(|value| value == "Bearer sap_user_2")),
        "re-subscribed with the refreshed proof"
    );
    app.close().await
}

/// The worker runs inside dm-api: a pass that fails on the database (here the handoffs table
/// is away for a moment, as in a failover) must neither stop delivery for good nor end the
/// process. It used to return the error, which ended the API process.
#[tokio::test]
async fn a_pass_that_fails_on_the_database_does_not_stop_delivery() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, _, _) = people(&app).await;
    let ada_token = app.accounts.token(&ada);
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "through a hiccup"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    sqlx::query("ALTER TABLE dm.ting_handoffs RENAME TO ting_handoffs_away")
        .execute(app.state.store.pool())
        .await?;
    let recording = Recording::accepting();
    let worker = Arc::new(TingDeliveryWorker::new(
        app.state.clone(),
        Some(recording.clone()),
    ));
    let cancellation = tokio_util::sync::CancellationToken::new();
    let running = tokio::spawn({
        let (worker, cancellation) = (worker.clone(), cancellation.clone());
        async move { Box::pin(worker.run(cancellation)).await }
    });
    // Several 50 ms passes fail meanwhile.
    tokio::time::sleep(Duration::from_millis(400)).await;
    if running.is_finished() {
        return Err(format!("a failed pass stopped the worker: {:?}", running.await).into());
    }
    sqlx::query("ALTER TABLE dm.ting_handoffs_away RENAME TO ting_handoffs")
        .execute(app.state.store.pool())
        .await?;
    let delivered = async {
        while !recording
            .sent()
            .iter()
            .any(|(_, body)| body["data"]["event"] == "message.created")
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), delivered)
        .await
        .map_err(|_| "the handoff was never sent once the database was back")?;
    cancellation.cancel();
    running.await??;
    app.close().await
}

#[tokio::test]
async fn new_messages_go_to_ting_before_a_burst_of_receipts() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, bob, _) = people(&app).await;
    let ada_token = app.accounts.token(&ada);
    let bob_token = app.accounts.token(&bob);
    let mut last = String::new();
    for index in 0..5 {
        let sent = app
            .post(
                "/api/v1/messages",
                &ada_token,
                json!({"recipient_id": "c:bob", "message": format!("n{index}")}),
            )
            .await?;
        last = sent.1["message-id"].as_str().unwrap_or_default().to_owned();
    }
    // Everything so far goes out first.
    let recording = Recording::accepting();
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(recording.clone()));
    while worker.process_once().await? > 0 {}
    // Bob reads all five at once (five status handoffs to Ada), then Ada writes again.
    let (status, _, _) = app
        .post_envelope(
            "/api/v1/conversations/c:ada::c:bob/receipts",
            &bob_token,
            &json!({"type": "receipts.read", "data": {"up_to": last}}),
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "the next one"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    let burst = Recording::accepting();
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(burst.clone()));
    while worker.process_once().await? > 0 {}
    let events: Vec<String> = burst
        .sent()
        .iter()
        .map(|(_, body)| {
            body["data"]["event"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    let first_receipt = events
        .iter()
        .position(|event| event == "message.read")
        .ok_or("no receipt was sent")?;
    assert!(
        events[..first_receipt]
            .iter()
            .any(|event| event == "message.created"),
        "the new message goes before the receipts that were queued first: {events:?}"
    );
    assert!(
        events[first_receipt..]
            .iter()
            .all(|event| event != "message.created"),
        "{events:?}"
    );
    app.close().await
}

#[tokio::test]
async fn recipient_block_stops_retries_without_recording_acceptance_or_delivery()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, _bob, _) = people(&app).await;
    let sent = app
        .post(
            "/api/v1/messages",
            &app.accounts.token(&ada),
            json!({"recipient_id":"c:bob","message":"blocked notification remains durable in DM"}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    let recorder = Recording::rejecting("blocked");
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(recorder));
    assert!(worker.process_once().await? > 0);
    assert_eq!(worker.process_once().await?, 0);
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM ting_handoffs WHERE accepted_at IS NOT NULL"
        )
        .await?,
        0
    );
    assert!(
        count(
            &app,
            "SELECT count(*) FROM ting_handoffs WHERE discard_reason='ting_recipient_blocked'"
        )
        .await?
            > 0
    );
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM messages WHERE delivered_at IS NOT NULL OR read_at IS NOT NULL"
        )
        .await?,
        0
    );
    app.close().await
}

#[tokio::test]
async fn prepared_legacy_handoffs_keep_their_original_bytes_after_upgrade() -> Result<(), BoxError>
{
    let app = TestApp::start().await?;
    let (ada, _, _) = people(&app).await;
    expect_status(
        &app.post(
            "/api/v1/messages",
            &app.accounts.token(&ada),
            json!({"recipient_id":"c:bob","message":"immutable retry"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    // Seed the old producer's first preparation while the immutable body is null.
    sqlx::query("UPDATE ting_handoffs SET request_body=json_build_object('type','dm.sync.changed','for',target_id,'key',delivery_id,'metadata',json_build_object(),'data',json_build_object('schema_version',2,'event',event,'conversation_id',public_conversation_id,'message_id','000','delivery_id',delivery_id,'delivery_sequence',delivery_sequence))::text WHERE request_body IS NULL").execute(app.state.store.pool()).await?;
    TingDeliveryWorker::new(app.state.clone(), Some(Recording::rejecting("unavailable")))
        .process_once()
        .await?;
    sqlx::query(
        "UPDATE ting_handoffs SET next_attempt_at=clock_timestamp() WHERE request_body IS NOT NULL",
    )
    .execute(app.state.store.pool())
    .await?;
    let before:Vec<(uuid::Uuid,String)>=sqlx::query_as("SELECT delivery_id,request_body FROM ting_handoffs WHERE request_body IS NOT NULL ORDER BY delivery_id").fetch_all(app.state.store.pool()).await?;
    let recorder = Recording::accepting();
    TingDeliveryWorker::new(app.state.clone(), Some(recorder.clone()))
        .process_once()
        .await?;
    let after:Vec<(uuid::Uuid,String)>=sqlx::query_as("SELECT delivery_id,request_body FROM ting_handoffs WHERE delivery_id=ANY($1) ORDER BY delivery_id").bind(before.iter().map(|row|row.0).collect::<Vec<_>>()).fetch_all(app.state.store.pool()).await?;
    assert_ne!(before.len(), 0);
    assert_eq!(before, after);
    assert!(
        recorder
            .sent()
            .iter()
            .any(|(_, body)| body["type"] == "dm.sync.changed")
    );
    app.close().await
}

#[tokio::test]
async fn a_reaction_by_someone_else_reaches_the_author_as_a_notice_of_its_own()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let (ada, bob, _) = people(&app).await;
    let (ada_token, bob_token) = (app.accounts.token(&ada), app.accounts.token(&bob));
    expect_status(
        &app.post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "message": "ship it"}),
        )
        .await?,
        StatusCode::ACCEPTED,
    )?;
    let reactions = "/api/v1/conversations/c:ada::c:bob/messages/000/reactions";
    // Bob's 👍 (twice), Ada's 🔥 on her own message, then Bob takes his off.
    for (token, emoji) in [(&bob_token, "👍"), (&bob_token, "👍"), (&ada_token, "🔥")] {
        let reacted = app
            .call(
                Method::PUT,
                reactions,
                Some(token),
                Some(json!({"emoji": emoji})),
                &[],
            )
            .await?;
        expect_status(&reacted, StatusCode::OK)?;
    }
    let off = app
        .call(
            Method::DELETE,
            &format!("{reactions}?emoji=%F0%9F%91%8D"),
            Some(&bob_token),
            None,
            &[],
        )
        .await?;
    expect_status(&off, StatusCode::OK)?;

    let recording = Recording::accepting();
    let worker = TingDeliveryWorker::new(app.state.clone(), Some(recording.clone()));
    for _ in 0..20 {
        if worker.process_once().await? == 0 {
            break;
        }
    }
    let sent = recording.sent();
    let notices: Vec<_> = sent
        .iter()
        .filter(|(_, body)| body["type"] == "dm.reactionAdded")
        .collect();
    assert_eq!(
        notices.len(),
        1,
        "only Bob's first 👍 tells Ada; repeating it, her own 🔥 and taking it off do not: {notices:?}"
    );
    let (target, notice) = notices[0];
    assert_eq!(target, "a8K");
    assert_eq!(notice["for"], "a8K");
    assert_eq!(notice["key"], notice["data"]["delivery_id"]);
    assert_eq!(notice["data"]["schema_version"], 2);
    assert_eq!(notice["data"]["event"], "reaction.added");
    assert_eq!(notice["data"]["conversation_id"], "c:ada::c:bob");
    assert_eq!(notice["data"]["message_id"], "000");
    assert_eq!(notice["data"]["emoji"], "👍");
    assert_eq!(notice["data"]["reactor"], "c:bob");
    assert_eq!(notice["data"]["text"], "bob reacted 👍 to your message");
    assert_eq!(
        notice["data"]["url"],
        "http://127.0.0.1:4120/c/c:ada::c:bob#000"
    );
    assert!(
        sent.iter().any(|(target, body)| target == "a8K"
            && body["type"] == "dm.syncChanged"
            && body["data"]["event"] == "message.updated"
            && body["key"] != notice["key"]),
        "Ada still gets the message.updated reference, under its own key"
    );
    app.close().await
}
