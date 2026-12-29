//! What copies of the service share: leases, turns and budgets in PostgreSQL, and what a copy
//! says about itself while it runs and while it stops.
mod support;

use std::time::{Duration, Instant};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use silicon_dm::{
    application::commands::CreateConversationCommand, infrastructure::postgres::PostgresStore,
};
use support::{
    BoxError,
    accounts::TestAccount,
    app::{TestApp, expect_status},
};

/// The app's own store, and one as another copy has it.
async fn two_stores(app: &TestApp) -> Result<[PostgresStore; 2], BoxError> {
    let other = PostgresStore::connect(&app.state.settings.database).await?;
    Ok([app.state.store.clone(), other])
}

#[tokio::test]
async fn a_lease_has_one_holder_until_it_is_given_back_or_ends() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let [one, two] = two_stores(&app).await?;
    let long = Duration::from_mins(1);
    let (first, second) = tokio::join!(one.take_lease("work", long), two.take_lease("work", long));
    let (first, second) = (first?, second?);
    assert!(first.is_some() != second.is_some(), "one of them has it");
    let holder = first.or(second).ok_or("nobody has the lease")?;
    assert!(two.is_leased("work").await?);

    two.release_lease("work", uuid::Uuid::now_v7()).await?;
    assert!(
        one.is_leased("work").await?,
        "only its holder gives it back"
    );
    two.release_lease("work", holder).await?;
    assert!(!one.is_leased("work").await?);

    let short = Duration::from_millis(200);
    let left = one.take_lease("work", short).await?.ok_or("free again")?;
    tokio::time::sleep(short * 2).await;
    let taken = two.take_lease("work", long).await?;
    assert!(taken.is_some(), "a copy that died loses its lease");
    one.release_lease("work", left).await?;
    assert!(
        two.is_leased("work").await?,
        "and cannot give back the next one's"
    );
    two.pool().close().await;
    app.close().await
}

#[tokio::test]
async fn timed_work_and_limits_hold_for_all_copies_together() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let stores = two_stores(&app).await?;
    let mut turns = 0;
    let mut spent = 0;
    for _ in 0..4 {
        for store in &stores {
            turns += usize::from(store.turn_is_ours("sweep", Duration::from_mins(5)).await?);
            spent += usize::from(store.spend("lookups", 5).await?);
        }
    }
    assert_eq!(turns, 1, "once in its period, however many copies ask");
    assert_eq!(spent, 5, "one budget, not one for each copy");
    // Five a minute is one in twelve seconds.
    sqlx::query("UPDATE shared_budgets SET refreshed_at = refreshed_at - interval '13 seconds'")
        .execute(app.state.store.pool())
        .await?;
    assert!(stores[1].spend("lookups", 5).await?, "it refills");
    assert!(!stores[0].spend("lookups", 5).await?);
    stores[1].pool().close().await;
    app.close().await
}

#[tokio::test]
async fn new_conversations_are_counted_where_they_are_saved() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let stores = two_stores(&app).await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let others: Vec<TestAccount> = (0..6)
        .map(|n| TestAccount::carbon(&format!("Pr{n}"), &format!("c:person{n}")))
        .collect();
    let with = |n: usize, key: &str, most_per_hour| -> Result<_, BoxError> {
        Ok(CreateConversationCommand {
            creator: ada.actor(),
            participants: vec![ada.actor(), others[n].actor()],
            idempotency_key: format!("{key}-with-{n}").parse()?,
            most_per_hour,
        })
    };
    let mut starting = Vec::new();
    for n in 0..others.len() {
        starting.push(stores[n % 2].create_conversation(with(n, "first", 2)?));
    }
    let mut started = Vec::new();
    let mut refused = Vec::new();
    for (n, outcome) in futures::future::join_all(starting)
        .await
        .into_iter()
        .enumerate()
    {
        match outcome {
            Ok(conversation) => started.push((n, conversation.id)),
            Err(error) => {
                assert_eq!(error.code(), "first_contact_limit");
                refused.push(n);
            }
        }
    }
    assert_eq!(started.len(), 2, "all at the same moment, on two copies");

    // A repeated request and a conversation that exists are not new ones.
    for (n, id) in started {
        for key in ["first", "second"] {
            let same = stores[1].create_conversation(with(n, key, 2)?).await?;
            assert_eq!(same.id, id);
        }
    }
    // What was refused left nothing behind: it works with the same key once there is room.
    stores[0]
        .create_conversation(with(refused[0], "first", 3)?)
        .await?;
    let full = stores[0].create_conversation(with(refused[1], "first", 3)?);
    assert_eq!(
        full.await.err().map(|error| error.code()),
        Some("first_contact_limit")
    );
    stores[1].pool().close().await;
    app.close().await
}

#[tokio::test]
async fn a_stopping_copy_turns_the_load_balancer_away_and_answers_who_waits() -> Result<(), BoxError>
{
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    app.accounts.add_account(&ada).await;
    let token = app.accounts.token(&ada);
    let ask = |path: &'static str| {
        let request = Request::builder().uri(path).body(Body::empty());
        async { app.raw(request?).await }
    };
    for (path, word) in [
        ("/health", "ok"),
        ("/healthz", "ok"),
        ("/readyz", r#"{"status":"ready"}"#),
    ] {
        let (status, headers, body) = ask(path).await?;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(body, word.as_bytes());
        assert!(!headers.contains_key("connection"));
    }
    let (_, page) = app.get("/api/v1/sync", &token).await?;
    let cursor = page["cursor"].as_str().ok_or("a cursor")?;
    let path = format!("/api/v1/sync?wait=240&cursor={cursor}");

    let began = Instant::now();
    let (waited, ()) = tokio::join!(app.get(&path, &token), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        app.state.lifecycle.stopping.cancel();
    });
    expect_status(&waited?, StatusCode::OK)?;
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "it does not wait on"
    );

    let (status, headers, body) = ask("/readyz").await?;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, r#"{"status":"stopping"}"#.as_bytes());
    assert_eq!(headers["connection"], "close");
    assert_eq!(ask("/healthz").await?.0, StatusCode::OK, "it still runs");
    expect_status(&app.get("/api/v1/me", &token).await?, StatusCode::OK)?;
    app.close().await
}

#[tokio::test]
async fn a_copy_without_its_database_is_not_ready() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    app.state.store.pool().close().await;
    let ready = Request::builder().uri("/readyz").body(Body::empty())?;
    let (status, _, body) = app.raw(ready).await?;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, r#"{"status":"database_unavailable"}"#.as_bytes());
    app.close().await
}
