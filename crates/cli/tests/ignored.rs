//! Messages after getting ignored: the real `dm` binary and its relay against the stand-in DM
//! service, which says who wrote last in the conversation, when, and whether it was read.
mod support;

use axum::http::StatusCode;
use serde_json::{Value, json};
use support::{Home, Run, Stub};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

const FLAG: &str = "--dangerously-send-after-getting-ignored";

async fn signed_in(stub: &Stub, slt: &str) -> Home {
    let home = Home::new(stub);
    let login = home.run(&["--json", "login", "--slt", slt]).await;
    assert_eq!(login.code, Some(0), "{}", login.stderr);
    home
}

fn ago(minutes: i64) -> String {
    (OffsetDateTime::now_utc() - Duration::minutes(minutes))
        .format(&Rfc3339)
        .expect("a time")
}

/// Adds the newest message of the conversation, sent `minutes` ago.
fn say(stub: &Stub, conversation: &str, sender: &str, text: &str, minutes: i64, read: bool) {
    stub.with(|state| {
        let history = state.history.get_or_insert_default();
        let code = format!("{:03}", history.len());
        history.insert(
            0,
            json!({"message-id":code,"conversation_id":conversation,
                "sender":{"type":"silicon","id":"si:dm-cli-silicon","uuid":sender},
                "message":text,"attachments":[],"created_at":ago(minutes),
                "delivered_at":read.then(|| ago(minutes)),"read_at":read.then(|| ago(minutes))}),
        );
    });
}

async fn send(home: &Home, to: &str, more: &[&str]) -> Run {
    let mut args = vec!["--json", "messages", "send", to, "--text", "Next", "--wait"];
    args.extend(more);
    home.run(&args).await
}

fn sent(stub: &Stub) -> usize {
    stub.with(|state| state.sent.len())
}

fn held_back(run: &Run) -> Value {
    assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
    assert_eq!(run.stdout, "");
    let error = run.error()["error"].clone();
    assert_eq!(error["code"], "last_message_ignored", "{error}");
    error
}

const DIRECT: &str = "c:ada::si:dm-cli-silicon";

#[tokio::test]
async fn an_ignored_silicon_is_held_back_until_it_resets_or_insists() {
    let stub = Stub::start().await;
    let home = signed_in(&stub, "slt_ok").await;

    // The first message of a conversation, and one soon after, are sent.
    let first = send(&home, "c:ada", &[]).await;
    assert_eq!(first.code, Some(0), "{}", first.stderr);
    assert_eq!(first.stderr, "");
    say(&stub, DIRECT, "Ada", "Good Night", 601, true);
    say(&stub, DIRECT, "S1l", "Good Night", 29, false);
    assert_eq!(send(&home, "c:ada", &[]).await.code, Some(0));
    assert_eq!(sent(&stub), 2);

    stub.with(|state| state.history = None);
    say(&stub, DIRECT, "Ada", "Good Night", 601, true);
    say(&stub, DIRECT, "S1l", "Good Night", 600, false);
    let error = held_back(&send(&home, "c:ada", &[]).await);
    assert_eq!(
        error["message"],
        "Not sent: your message \"Good Night\" (001, sent 10 hours ago) was not read by c:ada."
    );
    assert_eq!(
        error["hint"],
        "If that was intended, you can reset the ignore counter using `dm messages reset-ignore-counter c:ada`. To send this message anyway, add --dangerously-send-after-getting-ignored."
    );
    let details = &error["details"];
    assert_eq!(details["conversation_id"], DIRECT);
    assert_eq!(details["ignored_by"], "c:ada");
    assert_eq!(details["ignored_after_minutes"], 30);
    assert_eq!(details["ignored_messages"][0]["message_id"], "001");
    assert_eq!(details["ignored_messages"][0]["status"], "sent");

    // Read and not answered is being ignored too.
    stub.with(|state| state.history.as_mut().expect("history")[0]["read_at"] = json!(ago(599)));
    let error = held_back(&send(&home, "c:ada", &[]).await);
    assert_eq!(
        error["message"],
        "Not sent: your message \"Good Night\" (001, sent 10 hours ago) was left on read by c:ada."
    );
    assert_eq!(error["details"]["ignored_messages"][0]["status"], "read");
    assert_eq!(sent(&stub), 2, "nothing was queued");

    // Insisting sends this one message; it does not begin a new count.
    assert_eq!(send(&home, "c:ada", &[FLAG]).await.code, Some(0));
    assert_eq!(sent(&stub), 3);
    say(&stub, DIRECT, "S1l", "Are you there?", 0, false);
    let error = held_back(&send(&home, "c:ada", &[]).await);
    assert_eq!(
        error["message"],
        "Not sent: your message \"Good Night\" (001, sent 10 hours ago) was left on read by c:ada. Your message \"Are you there?\" (002, sent just now) was not read by c:ada."
    );

    // A reset does: what was said so far is settled, and the next message starts the time.
    let reset = home
        .run(&["--json", "messages", "reset-ignore-counter", "c:ada"])
        .await;
    assert_eq!(reset.code, Some(0), "{}", reset.stderr);
    let reset = reset.json();
    assert_eq!(reset["conversation_id"], DIRECT);
    assert_eq!(reset["reset_up_to"], "002");
    assert_eq!(send(&home, DIRECT, &[]).await.code, Some(0));
    say(&stub, DIRECT, "S1l", "Good Morning Sir", 29, false);
    say(&stub, DIRECT, "S1l", "Here's the plan for today", 28, false);
    assert_eq!(send(&home, "c:ada", &[]).await.code, Some(0));
    assert_eq!(sent(&stub), 5);
    stub.with(|state| state.history.as_mut().expect("history")[1]["created_at"] = json!(ago(31)));
    held_back(&send(&home, "c:ada", &[]).await);

    // So does an answer.
    say(&stub, DIRECT, "Ada", "Looks good", 0, true);
    assert_eq!(send(&home, "c:ada", &[]).await.code, Some(0));
    assert_eq!(sent(&stub), 6);
}

#[tokio::test]
async fn groups_count_too_and_any_member_answers() {
    let stub = Stub::start().await;
    let home = signed_in(&stub, "slt_ok").await;
    // The message that decides is on the second page of the group's messages. All are listed.
    say(&stub, "g:launch", "S1l", "Launch at nine?", 31, false);
    for _ in 0..25 {
        say(&stub, "g:launch", "S1l", "Anyone?", 3, false);
    }
    let error = held_back(&send(&home, "g:launch", &[]).await);
    let message = error["message"].as_str().expect("a message");
    assert!(
        message.starts_with("Not sent: your messages \"Launch at nine?\" (000, sent 31 minutes ago), \"Anyone?\" (001,")
            && message.ends_with(" and \"Anyone?\" (025, sent 3 minutes ago) were not read by everyone in g:launch."),
        "{message}"
    );
    assert_eq!(error["details"]["ignored_by"], "g:launch");
    assert!(
        error["hint"].as_str().is_some_and(|hint| hint
            .ends_with("Or bundle those 26 messages into one: `dm bundles create --help`.")),
        "{error}"
    );
    assert_eq!(stub.with(|state| state.history_reads.len()), 2);
    say(&stub, "g:launch", "Another Silicon", "Yes", 40, false);
    assert_eq!(send(&home, "g:launch", &[]).await.code, Some(0));
    assert_eq!(sent(&stub), 1);
}

#[tokio::test]
async fn a_reaction_is_an_answer() {
    let stub = Stub::start().await;
    let home = signed_in(&stub, "slt_ok").await;
    say(&stub, DIRECT, "S1l", "Deployed", 600, true);
    say(&stub, DIRECT, "S1l", "All tests pass", 599, true);
    let react = |uuid: &str, minutes: i64| {
        stub.with(|state| {
            state.history.as_mut().expect("history")[1]["reactions"] = json!([{"emoji":"👍",
                "count":1,"accounts":[{"type":"carbon","id":"c:ada","uuid":uuid}],
                "reacted_at":[ago(minutes)]}]);
        });
    };
    react("S1l", 590);
    held_back(&send(&home, "c:ada", &[]).await);
    react("Ada", 590);
    assert_eq!(send(&home, "c:ada", &[]).await.code, Some(0));
    assert_eq!(sent(&stub), 1);

    // It answered what was there by then, not the question asked right after it.
    say(&stub, DIRECT, "S1l", "Can you approve it?", 589, false);
    let error = held_back(&send(&home, "c:ada", &[]).await);
    assert_eq!(
        error["message"],
        "Not sent: your message \"Can you approve it?\" (002, sent 9 hours ago) was not read by c:ada."
    );
}

#[tokio::test]
async fn the_waiting_time_is_the_silicons_to_choose() {
    let stub = Stub::start().await;
    let home = signed_in(&stub, "slt_ok").await;
    say(&stub, DIRECT, "S1l", "Hello", 60, false);
    let shown = home.run(&["--json", "config", "ignored-after"]).await;
    assert_eq!(shown.json()["ignored_after_minutes"], 30);
    held_back(&send(&home, "c:ada", &[]).await);
    let set = home.run(&["--json", "config", "ignored-after", "90"]).await;
    assert_eq!(set.json()["ignored_after_minutes"], 90);
    assert_eq!(send(&home, "c:ada", &[]).await.code, Some(0));
    let shown = home.run(&["--json", "config", "ignored-after"]).await;
    assert_eq!(shown.json()["ignored_after_minutes"], 90);
    let refused = home.run(&["--json", "config", "ignored-after", "0"]).await;
    assert_eq!(refused.code, Some(2), "{}", refused.stdout);
}

#[tokio::test]
async fn carbons_are_not_checked_and_an_unreadable_conversation_holds_nothing_back() {
    let stub = Stub::start().await;
    let carbon = signed_in(&stub, "slt_carbon").await;
    say(&stub, DIRECT, "Ca7", "Hello", 600, false);
    assert_eq!(send(&carbon, "c:ada", &[]).await.code, Some(0));
    assert_eq!(stub.with(|state| state.history_reads.len()), 0);

    let silicon = signed_in(&stub, "slt_ok").await;
    stub.with(|state| state.history_failure = Some(StatusCode::SERVICE_UNAVAILABLE));
    let run = send(&silicon, "c:ada", &[]).await;
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(
        run.stderr
            .contains("could not check whether your last message here was ignored"),
        "{}",
        run.stderr
    );
    assert_eq!(sent(&stub), 2);
}
