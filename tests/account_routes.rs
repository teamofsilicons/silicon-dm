//! The routes outside conversations and groups: GIF discovery and each Carbon's recent GIFs,
//! bug reports, client diagnostics and contract discovery; and the rule that every API
//! route needs the account's own Silicon Accounts sign-in, with another app's proof
//! accepted only where its scopes reach.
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
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path, query_param},
};

/// Every authenticated route family of contract 4, with a body where one is needed.
fn route_families() -> Vec<(Method, &'static str, Option<Value>)> {
    vec![
        (Method::GET, "/api/v1/me", None),
        (Method::GET, "/api/v1/delivery", None),
        (Method::GET, "/api/v1/sync", None),
        (Method::GET, "/api/v1/conversations", None),
        (
            Method::POST,
            "/api/v1/conversations",
            Some(json!({"participant_ids": ["c:ada"]})),
        ),
        (
            Method::POST,
            "/api/v1/messages",
            Some(json!({"recipient_id": "c:ada", "message": "hi"})),
        ),
        (Method::GET, "/api/v1/conversations/c:ada/messages", None),
        (Method::GET, "/api/v1/conversations/c:ada/draft", None),
        (Method::GET, "/api/v1/groups/g:missing", None),
        (Method::POST, "/api/v1/groups", Some(json!({"name": "Ops"}))),
        (Method::GET, "/api/v1/invitations", None),
        (Method::GET, "/api/v1/allow-list", None),
        (Method::GET, "/api/v1/presence/c:ada", None),
        (Method::DELETE, "/api/v1/presence/devices/laptop", None),
        (Method::GET, "/api/v1/gifs/trending", None),
        (Method::GET, "/api/v1/gifs/search?q=party", None),
        (Method::GET, "/api/v1/gifs/recent", None),
        (
            Method::POST,
            "/api/v1/reports",
            Some(json!({"message": "broken", "client_version": "dm 0.15.0"})),
        ),
    ]
}

#[tokio::test]
async fn every_api_route_needs_the_accounts_own_sign_in() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    app.accounts.add_account(&ada).await;
    app.accounts.invalid_proofs().await;
    let elsewhere = app.accounts.token_with(&ada, &json!({"aud": "briefcase"}));
    for (verb, route, body) in route_families() {
        // No credential at all.
        let anonymous = app
            .call(verb.clone(), route, None, body.clone(), &[])
            .await?;
        assert_eq!(
            anonymous.0,
            StatusCode::UNAUTHORIZED,
            "{verb} {route}: {}",
            anonymous.1
        );
        assert_eq!(
            anonymous.1["error"]["code"], "unauthorized",
            "{verb} {route}"
        );
        // A Silicon Accounts token issued to another app.
        let foreign = app
            .call(verb.clone(), route, Some(&elsewhere), body.clone(), &[])
            .await?;
        assert_eq!(
            foreign.1["error"]["code"], "invalid_token",
            "{verb} {route}: {}",
            foreign.1
        );
        // A proof on a route no proof scope reaches is refused before Accounts is asked.
        let proof = app
            .call(
                verb.clone(),
                route,
                None,
                body.clone(),
                &[("authorization", "Proof sap_from_somewhere".to_owned())],
            )
            .await?;
        // Routes a proof scope reaches ask Accounts (and this proof is not valid); the rest
        // refuse a proof outright.
        let expected = match (verb.as_str(), route) {
            (
                "GET",
                "/api/v1/sync"
                | "/api/v1/conversations"
                | "/api/v1/conversations/c:ada/messages"
                | "/api/v1/conversations/c:ada/draft"
                | "/api/v1/groups/g:missing",
            )
            | ("POST", "/api/v1/conversations" | "/api/v1/messages") => "invalid_proof",
            _ => "proof_not_accepted",
        };
        assert_eq!(
            proof.1["error"]["code"], expected,
            "{verb} {route}: {}",
            proof.1
        );
    }
    // Discovery and contract negotiation are the only API routes without a sign-in.
    expect_status(
        &app.call(Method::GET, "/api/v1/accounts", None, None, &[])
            .await?,
        StatusCode::OK,
    )?;
    let contracts = app
        .call(Method::GET, "/api/v1/contracts", None, None, &[])
        .await?;
    expect_status(&contracts, StatusCode::OK)?;
    assert_eq!(contracts.1["identity"]["provider"], "silicon-accounts");
    assert_eq!(contracts.1["identity"]["app_id"], "dm");
    assert_eq!(contracts.1["compatibility"][0]["http"], 4);
    for entry in contracts.1["contracts"].as_array().ok_or("contracts")? {
        assert!(entry.get("requests").is_none());
        assert!(entry.get("last_request_at").is_none());
    }
    // An explicit older contract is refused with the versions DM speaks.
    let old = app
        .call(
            Method::GET,
            "/api/v1/me",
            Some(&app.accounts.token(&ada)),
            None,
            &[("x-dm-contract-version", "3".to_owned())],
        )
        .await?;
    assert_eq!(old.0, StatusCode::NOT_ACCEPTABLE, "{}", old.1);
    assert_eq!(old.1["error"]["code"], "unsupported_contract");
    // The IAM-era routes are gone.
    for retired in [
        "/api/v1/ws",
        "/api/v1/ws/shared",
        "/api/v1/iam",
        "/api/v1/auth/me",
        "/api/v1/testing-environments",
        "/api/v1/delivery/authorization",
    ] {
        let gone = app
            .call(
                Method::GET,
                retired,
                Some(&app.accounts.token(&ada)),
                None,
                &[],
            )
            .await?;
        assert_eq!(gone.0, StatusCode::NOT_FOUND, "{retired}: {}", gone.1);
    }
    app.close().await
}

#[tokio::test]
async fn gifs_are_discovered_through_giphy_and_recent_ones_belong_to_each_carbon()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    let cos = TestAccount::silicon("K1E", "si:cos", &ada);
    app.accounts.add_accounts(&[&ada, &bob, &cos]).await;
    let found = json!({
        "data": [{"id": "party-1", "title": "Party", "images": {
            "original": {"url": "https://media.giphy.com/party.gif"},
            "fixed_width_small": {"url": "https://media.giphy.com/party-small.gif"}}}],
        "meta": {"status": 200}
    });
    Mock::given(method("GET"))
        .and(path("/giphy/trending"))
        .and(query_param("api_key", "giphy-test"))
        .and(query_param("rating", "g"))
        .respond_with(ResponseTemplate::new(200).set_body_json(found.clone()))
        .mount(&app.accounts.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/giphy/search"))
        .and(query_param("q", "party"))
        .respond_with(ResponseTemplate::new(200).set_body_json(found))
        .mount(&app.accounts.server)
        .await;
    let ada_token = app.accounts.token(&ada);
    let trending = app.get("/api/v1/gifs/trending", &ada_token).await?;
    expect_status(&trending, StatusCode::OK)?;
    assert_eq!(trending.1["items"][0]["provider_id"], "party-1");
    // Silicons may search too.
    let search = app
        .get("/api/v1/gifs/search?q=party", &app.accounts.token(&cos))
        .await?;
    expect_status(&search, StatusCode::OK)?;
    assert_eq!(
        search.1["items"][0]["preview_url"],
        "https://media.giphy.com/party-small.gif"
    );
    let bad = app.get("/api/v1/gifs/search?q=%20", &ada_token).await?;
    assert_eq!(bad.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.1);

    // c:ada sends a GIF to c:bob: it joins c:ada's recent GIFs, nobody else's.
    let sent = app
        .post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:bob", "gif": {
                "provider_id": "party-1", "url": "https://media.giphy.com/party.gif", "title": "Party"}}),
        )
        .await?;
    expect_status(&sent, StatusCode::ACCEPTED)?;
    let recent = app.get("/api/v1/gifs/recent", &ada_token).await?;
    expect_status(&recent, StatusCode::OK)?;
    assert_eq!(recent.1["items"][0]["provider_id"], "party-1");
    let others = app
        .get("/api/v1/gifs/recent", &app.accounts.token(&bob))
        .await?;
    assert_eq!(others.1["items"].as_array().map(Vec::len), Some(0));
    // A Silicon's GIFs are not remembered (recent GIFs are a Carbon convenience).
    let to_ada = app
        .post(
            "/api/v1/messages",
            &app.accounts.token(&cos),
            json!({"recipient_id": "c:ada", "gif": {
                "provider_id": "party-1", "url": "https://media.giphy.com/party.gif"}}),
        )
        .await?;
    expect_status(&to_ada, StatusCode::ACCEPTED)?;
    let silicon = app
        .get("/api/v1/gifs/recent", &app.accounts.token(&cos))
        .await?;
    assert_eq!(silicon.1["items"].as_array().map(Vec::len), Some(0));
    app.close().await
}

#[tokio::test]
async fn reports_and_diagnostics_are_kept_per_account() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bob = TestAccount::carbon("Bb2", "c:bob");
    app.accounts.add_accounts(&[&ada, &bob]).await;
    let ada_token = app.accounts.token(&ada);
    let report = json!({"message": "the inbox froze", "client_version": "dm 0.15.0"});
    let key = ("idempotency-key", "report-1".to_owned());
    let first = app
        .call(
            Method::POST,
            "/api/v1/reports",
            Some(&ada_token),
            Some(report.clone()),
            std::slice::from_ref(&key),
        )
        .await?;
    expect_status(&first, StatusCode::ACCEPTED)?;
    // Without Postmark (outside production) the report is stored and marked simulated.
    assert_eq!(first.1["notification"], "simulated");
    // The same key replays the same report; other content under it is a conflict.
    let replay = app
        .call(
            Method::POST,
            "/api/v1/reports",
            Some(&ada_token),
            Some(report.clone()),
            std::slice::from_ref(&key),
        )
        .await?;
    assert_eq!(replay.1["id"], first.1["id"]);
    let conflict = app
        .call(
            Method::POST,
            "/api/v1/reports",
            Some(&ada_token),
            Some(json!({"message": "something else", "client_version": "dm 0.15.0"})),
            std::slice::from_ref(&key),
        )
        .await?;
    assert_eq!(conflict.0, StatusCode::CONFLICT, "{}", conflict.1);
    // Keys are per account: c:bob's report-1 is his own report.
    let bobs = app
        .call(
            Method::POST,
            "/api/v1/reports",
            Some(&app.accounts.token(&bob)),
            Some(report.clone()),
            std::slice::from_ref(&key),
        )
        .await?;
    expect_status(&bobs, StatusCode::ACCEPTED)?;
    assert_ne!(bobs.1["id"], first.1["id"]);
    let stored: Vec<(String, String)> = sqlx::query_as(
        "SELECT actor_id, organization_id FROM bug_reports ORDER BY created_at, actor_id",
    )
    .fetch_all(app.state.store.pool())
    .await?;
    assert_eq!(
        stored,
        vec![
            ("a8K".to_owned(), "@accounts".to_owned()),
            ("Bb2".to_owned(), "@accounts".to_owned())
        ]
    );
    // Ten reports an hour per account.
    for n in 2..=10 {
        let more = app
            .call(
                Method::POST,
                "/api/v1/reports",
                Some(&ada_token),
                Some(json!({"message": format!("report {n}"), "client_version": "dm 0.15.0"})),
                &[],
            )
            .await?;
        expect_status(&more, StatusCode::ACCEPTED)?;
    }
    let limited = app
        .call(
            Method::POST,
            "/api/v1/reports",
            Some(&ada_token),
            Some(json!({"message": "one too many", "client_version": "dm 0.15.0"})),
            &[],
        )
        .await?;
    assert_eq!(limited.0, StatusCode::TOO_MANY_REQUESTS, "{}", limited.1);
    // The refusal names the limit and when the next report fits.
    assert_eq!(limited.1["error"]["code"], "rate_limited");
    assert_eq!(limited.1["error"]["details"]["limit"], 10);
    let message = limited.1["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("10 bug reports in the last hour"),
        "{message}"
    );
    let hint = limited.1["error"]["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("minutes") && hint.contains("Retry-After"),
        "{hint}"
    );
    let wait = limited.1["error"]["details"]["retry_after_seconds"]
        .as_u64()
        .unwrap_or_default();
    assert!(
        (3000..=3600).contains(&wait),
        "the first report leaves the window in about an hour: {wait}"
    );

    // DM records no telemetry: the diagnostics route older clients post to is gone.
    let telemetry = app
        .call(
            Method::POST,
            "/api/v1/telemetry",
            Some(&ada_token),
            Some(json!({"source": "cli", "event": "command", "success": true, "duration_ms": 5})),
            &[],
        )
        .await?;
    assert_eq!(telemetry.0, StatusCode::NOT_FOUND, "{}", telemetry.1);
    app.close().await
}

#[tokio::test]
async fn active_contracts_are_read_only_and_retirement_is_observed() -> Result<(), BoxError> {
    let mut app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    app.accounts.add_account(&ada).await;
    let token = app.accounts.token(&ada);
    let every = std::time::Duration::from_secs(2);
    app.state.contract_usage = std::sync::Arc::new(silicon_dm::api::ContractUsage::every(every));
    app.router = silicon_dm::api::build_router(app.state.clone());
    let pool = app.state.store.pool().clone();
    let counted = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT requests FROM dm.contract_versions WHERE family = 'http' AND version = 4",
        )
        .fetch_one(&pool)
    };
    let before = counted().await?;
    for _ in 0..5 {
        expect_status(&app.get("/api/v1/me", &token).await?, StatusCode::OK)?;
    }
    assert_eq!(counted().await?, before);
    tokio::time::sleep(every).await;
    expect_status(&app.get("/api/v1/me", &token).await?, StatusCode::OK)?;
    assert_eq!(counted().await?, before);

    // A contract retired meanwhile is refused from the next check on.
    sqlx::query(
        "UPDATE dm.contract_versions SET status = 'sunset', deprecated_at = clock_timestamp()
         WHERE family = 'http' AND version = 4",
    )
    .execute(&pool)
    .await?;
    tokio::time::sleep(every).await;
    for _ in 0..2 {
        let refused = app.get("/api/v1/me", &token).await?;
        expect_status(&refused, StatusCode::GONE)?;
        assert_eq!(refused.1["error"]["code"], "contract_sunset");
    }
    app.close().await
}

#[tokio::test]
async fn an_old_photo_link_is_handed_out_as_it_is_now_and_stays_saved_as_it_was()
-> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    let bo = TestAccount::carbon("b9L", "c:ben");
    app.accounts.add_accounts(&[&ada, &bo]).await;
    let (ada_token, bo_token) = (app.accounts.token(&ada), app.accounts.token(&bo));
    for token in [&ada_token, &bo_token] {
        assert_eq!(app.get("/api/v1/me", token).await?.0, StatusCode::OK);
    }
    let photo = "/v1/photos/0190c3a2-7c1d-7e55-8a44-1f0f6f6f0a11";
    let old = format!("https://accounts.teamofsilicons.com{photo}");
    let saved = "SELECT pfp_url FROM accounts WHERE uuid = 'a8K'";
    sqlx::query("UPDATE accounts SET pfp_url = $1 WHERE uuid = 'a8K'")
        .bind(&old)
        .execute(app.state.store.pool())
        .await?;

    let new = format!("https://backend.accounts.teamofsilicons.com{photo}");
    let (_, me) = app.get("/api/v1/me", &ada_token).await?;
    assert_eq!(me["account"]["pfp_url"], new, "{me}");
    let (status, sent) = app
        .post(
            "/api/v1/messages",
            &ada_token,
            json!({"recipient_id": "c:ben", "message": "hi"}),
        )
        .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{sent}");
    let (_, list) = app.get("/api/v1/conversations", &bo_token).await?;
    assert!(list.to_string().contains(&new), "{list}");
    assert!(!list.to_string().contains(&old), "{list}");
    let kept: String = sqlx::query_scalar(saved)
        .fetch_one(app.state.store.pool())
        .await?;
    assert_eq!(kept, old);
    app.close().await
}
#[tokio::test]
async fn both_api_bases_share_the_contract_and_idempotency_namespace() -> Result<(), BoxError> {
    let app = TestApp::start().await?;
    let ada = TestAccount::carbon("a8K", "c:ada");
    app.accounts.add_account(&ada).await;
    let token = app.accounts.token(&ada);
    let mut responses = Vec::new();
    for base in ["/v1", "/api/v1"] {
        let result = app
            .call(
                Method::POST,
                &format!("{base}/groups"),
                Some(&token),
                Some(json!({"name":"Shared"})),
                &[("idempotency-key", "shared-alias-key".into())],
            )
            .await?;
        expect_status(&result, StatusCode::CREATED)?;
        responses.push(result.1);
        let invalid = app.get(&format!("{base}/sync?wait=241"), &token).await?;
        expect_status(&invalid, StatusCode::UNPROCESSABLE_ENTITY)?;
        let refused = app
            .call(
                Method::GET,
                &format!("{base}/me"),
                Some(&token),
                None,
                &[("x-dm-contract-version", "3".into())],
            )
            .await?;
        expect_status(&refused, StatusCode::NOT_ACCEPTABLE)?;
    }
    assert_eq!(responses[0], responses[1]);
    app.close().await
}
