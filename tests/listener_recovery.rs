//! Listener loss must never cost a waiting inbox the rest of its 30-second wait.
mod support;

use std::{net::Ipv4Addr, num::NonZeroU32, time::Duration};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};
use silicon_dm::worker::{SpeechWorker, TingDeliveryWorker};
use support::{BoxError, TestDatabase, accounts::TestAccount, app::TestApp};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    time::{Instant, sleep, timeout},
};
use tokio_util::sync::CancellationToken;

async fn health(app: &TestApp) -> Result<String, BoxError> {
    let (status, headers, _) = app.raw(Request::get("/ready").body(Body::empty())?).await?;
    assert_eq!(status, StatusCode::NO_CONTENT);
    Ok(headers
        .get("x-dm-listeners")
        .ok_or("missing listener status")?
        .to_str()?
        .to_owned())
}

async fn sync(app: &TestApp, to: &str, query: &str) -> Result<Value, BoxError> {
    let (status, page) = app.get(&format!("/api/v1/sync?{query}"), to).await?;
    assert_eq!(status, StatusCode::OK);
    Ok(page)
}

async fn send_while_waiting(app: &TestApp, waits: &[u16]) -> Result<(), BoxError> {
    let sender = TestAccount::carbon("a8K", "c:ada");
    let recipient = TestAccount::silicon("Lb1", "si:lab", &sender);
    app.accounts.add_accounts(&[&sender, &recipient]).await;
    let from = app.accounts.token(&sender);
    let to = app.accounts.token(&recipient);
    let start = sync(app, &to, "reset=true").await?;
    let cursor = start["cursor"].as_str().ok_or("missing initial cursor")?;
    let polls = futures::future::try_join_all(waits.iter().map(|wait| {
        let to = &to;
        async move {
            let page = sync(app, to, &format!("cursor={cursor}&wait={wait}")).await?;
            let events = page["events"].as_array().ok_or("missing events")?;
            assert_eq!(events.len(), 1);
            let next = page["cursor"].as_str().ok_or("missing next cursor")?;
            let again = sync(app, to, &format!("cursor={next}")).await?;
            assert_eq!(again["events"], json!([]));
            Ok::<_, BoxError>(events[0]["event_id"].clone())
        }
    }));
    let send = async {
        sleep(Duration::from_millis(300)).await;
        let (status, _) = app
            .post(
                "/api/v1/messages",
                &from,
                json!({
                    "recipient_id": "si:lab", "message": "test"
                }),
            )
            .await?;
        assert_eq!(status, StatusCode::ACCEPTED);
        Ok::<_, BoxError>(())
    };
    let (events, ()) = timeout(Duration::from_secs(4), async {
        tokio::try_join!(polls, send)
    })
    .await??;
    assert!(events.iter().all(|id| !id.is_null() && id == &events[0]));
    Ok(())
}

#[tokio::test]
async fn a_lost_session_without_eof_is_detected_and_restored() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let pool = app.state.store.pool();
    // Only the first LISTEN uses the loopback forwarder. Ordinary reads and the
    // replacement listener go directly to the disposable test database.
    let direct = pool.connect_options();
    let forwarder = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    pool.set_connect_options(
        (*direct)
            .clone()
            .hostaddr(Ipv4Addr::LOCALHOST)
            .port(forwarder.local_addr()?.port()),
    );
    let stop = CancellationToken::new();
    let mut signals = app.state.sync.subscribe();
    let hub = tokio::spawn(
        app.state
            .sync
            .clone()
            .run(app.state.store.clone(), stop.clone()),
    );
    let (mut local, _) = timeout(Duration::from_secs(5), forwarder.accept()).await??;
    pool.set_connect_options((*direct).clone());
    let mut server = TcpStream::connect((direct.get_host(), direct.get_port())).await?;
    // Let the server confirm LISTEN, then drop its half without closing the socket
    // DM is reading. No wakeup, read error or EOF is available to tell it what broke.
    tokio::select! {
        _ = copy_bidirectional(&mut local, &mut server) => return Err("listener disconnected during setup".into()),
        start = timeout(Duration::from_secs(5), signals.recv()) => assert!(start??.is_none()),
    }
    drop(server);
    assert!(health(&app).await?.contains("sync=ok"));
    send_while_waiting(&app, &[25, 30, 240]).await?;
    // The stream check already delivered the event. A separate broadcast on
    // reconnect must also make every in-flight request reread the durable feed.
    timeout(Duration::from_secs(10), async {
        while signals.recv().await?.is_some() {}
        Ok::<_, BoxError>(())
    })
    .await??;
    assert!(health(&app).await?.contains("sync=ok"));
    // A real notification for an account with no waiting HTTP request can only
    // arrive via the restored listener, never via the batch check.
    sqlx::query(r#"SELECT pg_notify('dm_delivery', '{"account":"probe"}')"#)
        .execute(pool)
        .await?;
    let signal = timeout(Duration::from_secs(2), signals.recv()).await??;
    assert_eq!(signal.as_deref(), Some("probe"));
    drop(local);
    stop.cancel();
    hub.await?;
    app.close().await
}

#[tokio::test]
async fn a_deadline_rechecks_the_feed_even_without_a_running_hub() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    assert!(health(&app).await?.contains("sync=degraded"));
    let (status, contracts) = app
        .call(Method::GET, "/api/v1/contracts", None, None, &[])
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        contracts["delivery"]["listener_status_header"],
        "x-dm-listeners"
    );
    let start = Instant::now();
    send_while_waiting(&app, &[1]).await?;
    assert!(start.elapsed() >= Duration::from_secs(1));
    app.close().await
}

#[tokio::test]
async fn polling_alone_wakes_waiting_devices_with_a_one_connection_limit() -> Result<(), BoxError> {
    let app = TestApp::start_configured(TestDatabase::start().await?, "", |settings| {
        settings.database.max_connections = NonZeroU32::MIN;
    })
    .await?;
    let stop = CancellationToken::new();
    let hub = tokio::spawn(
        app.state
            .sync
            .clone()
            .run(app.state.store.clone(), stop.clone()),
    );
    assert_eq!(health(&app).await?, "polling");
    send_while_waiting(&app, &[25, 30, 240]).await?;
    stop.cancel();
    hub.await?;
    app.close().await
}

async fn sessions(app: &TestApp) -> Result<Vec<i32>, BoxError> {
    Ok(sqlx::query_scalar(
        "SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND usename=current_user
         AND application_name IN ('dm_delivery','dm_speech') ORDER BY pid",
    )
    .fetch_all(app.state.store.pool())
    .await?)
}

async fn wait_for_sessions(app: &TestApp, previous: &[i32]) -> Result<Vec<i32>, BoxError> {
    timeout(Duration::from_secs(8), async {
        loop {
            let current = sessions(app).await?;
            if current.len() == 3
                && current.iter().all(|pid| !previous.contains(pid))
                && health(app).await? == "sync=ok, ting=ok, speech=ok"
            {
                return Ok(current);
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await?
}

#[tokio::test]
async fn quiet_listeners_survive_probes_and_all_recover_after_explicit_close()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let stop = CancellationToken::new();
    let hub = tokio::spawn(
        app.state
            .sync
            .clone()
            .run(app.state.store.clone(), stop.clone()),
    );
    let ting = TingDeliveryWorker::new(app.state.clone(), None);
    let speech = SpeechWorker::new(app.state.clone());
    let cancellation = stop.clone();
    let workers = tokio::spawn(async move {
        tokio::try_join!(ting.run(cancellation.clone()), speech.run(cancellation))
    });
    let first = wait_for_sessions(&app, &[]).await?;
    sleep(Duration::from_secs(6)).await;
    assert_eq!(sessions(&app).await?, first, "idle sessions must not churn");
    let checked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
         AND pid=ANY($1) AND query LIKE '%pg_listening_channels%'",
    )
    .bind(&first)
    .fetch_one(app.state.store.pool())
    .await?;
    assert_eq!(checked, 3, "probe every listener on its own session");
    sqlx::query(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname=current_database()
         AND usename=current_user AND pid=ANY($1) AND application_name IN ('dm_delivery','dm_speech')",
    ).bind(&first).execute(app.state.store.pool()).await?;
    wait_for_sessions(&app, &first).await?;
    stop.cancel();
    timeout(Duration::from_secs(2), hub).await??;
    timeout(Duration::from_secs(2), workers).await???;
    app.close().await
}
#[tokio::test]
async fn a_wait_ends_with_the_sign_in_it_started_with() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let sender = TestAccount::carbon("a8K", "c:ada");
    let recipient = TestAccount::carbon("B0b", "c:bob");
    app.accounts.add_accounts(&[&sender, &recipient]).await;
    let token = app.accounts.token(&recipient);
    let start = sync(&app, &token, "reset=true").await?;
    let cursor = start["cursor"].as_str().ok_or("cursor")?;
    let path = format!("/api/v1/sync?cursor={cursor}&wait=30");
    let send = async {
        sleep(Duration::from_millis(250)).await;
        app.accounts
            .introspection_of(&token, false, "B0b", None)
            .await;
        let (status, _) = app
            .post(
                "/api/v1/messages",
                &app.accounts.token(&sender),
                json!({"recipient_id":"c:bob","message":"test"}),
            )
            .await?;
        assert_eq!(status, StatusCode::ACCEPTED);
        app.state.sync.publish("B0b");
        Ok::<_, BoxError>(())
    };
    let ((status, body), ()) = timeout(Duration::from_secs(5), async {
        tokio::try_join!(app.get(&path, &token), send)
    })
    .await??;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.get("events").is_none());
    app.close().await
}
