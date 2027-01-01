//! Holds back a Silicon's next message while the ones before it in the conversation are being
//! ignored: unread, or read and left without an answer.
//!
//! The counter belongs to a group of messages, not to the last one. It starts at the first
//! message the Silicon sent since somebody else last wrote or reacted there (or since it reset
//! the counter), and the messages that follow never move it: otherwise a message every 29
//! minutes, or one forced through, would hide that nobody is answering.
//!
//! A reaction answers what was sent before it was added, whichever of those messages it is on;
//! what was said after it waits for an answer of its own.
//!
//! What is kept here (`ignored-<profile>.json`) is the Silicon's own waiting time and where it
//! reset each conversation. It has its own file because a relay of an earlier release rewrites
//! `config.json` without the settings it does not know.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use silicon_dm_client::{
    Actor, Message, PageRequest,
    runtime::{
        LocalRuntime,
        store::{self, Profile, ProfileAccount, Store},
    },
    speech::spoken_words,
};
use std::{collections::BTreeMap, io::Write, path::PathBuf, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

const DEFAULT_AFTER_MINUTES: u32 = 30;
/// How long one look at the conversation may take before the message is queued without it.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Enough to find who wrote last without reading a page of history on every send.
const FIRST_PAGE: u16 = 20;
/// A message a Carbon is sent is at most this long, so it is quoted whole.
const QUOTED_CHARACTERS: usize = 140;
/// The most messages a refusal lists, the newest: as many as one bundle takes.
const MOST_LISTED: usize = 100;
/// With more messages waiting than this, one that says it all is worth suggesting.
const WORTH_BUNDLING_OVER: usize = 3;

/// The refusal: the messages nobody answered, what became of them, and the ways on.
#[derive(Debug)]
pub struct Ignored {
    pub message: String,
    pub hint: String,
    pub details: Value,
}
impl Ignored {
    pub const CODE: &'static str = "last_message_ignored";
}
impl std::fmt::Display for Ignored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Ignored {}

#[derive(Serialize, Deserialize)]
struct Saved {
    account_uuid: String,
    api_url: String,
    after_minutes: u32,
    /// Conversation id to the sequence of its newest message when the counter was reset: what
    /// was said up to there no longer counts.
    #[serde(default)]
    resets: BTreeMap<String, i64>,
}
impl Saved {
    fn new(profile: &Profile, account: &ProfileAccount) -> Self {
        Self {
            account_uuid: account.uuid.clone(),
            api_url: profile.base_url.clone(),
            after_minutes: DEFAULT_AFTER_MINUTES,
            resets: BTreeMap::new(),
        }
    }
}

fn path(state: &Store, profile: &Profile) -> PathBuf {
    let name = store::session_key(&profile.name)
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    state.directory().join(format!("ignored-{name}.json"))
}

fn account(profile: &Profile) -> Result<&ProfileAccount> {
    profile
        .account
        .as_ref()
        .context("the profile has no signed-in account")
}

/// What this account saved; the defaults when there is nothing, or another account's.
fn load(state: &Store, profile: &Profile) -> Result<Saved> {
    let account = account(profile)?;
    Ok(std::fs::read(path(state, profile))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .filter(|saved| saved.account_uuid == account.uuid && saved.api_url == profile.base_url)
        .unwrap_or_else(|| Saved::new(profile, account)))
}

/// Changes what is saved, one process at a time, replacing the file atomically.
fn update(state: &Store, profile: &Profile, change: impl FnOnce(&mut Saved)) -> Result<Saved> {
    let path = path(state, profile);
    let lock = store::secure_open(&path.with_extension("lock"))?;
    lock.lock()?;
    let mut saved = load(state, profile)?;
    change(&mut saved);
    let temporary = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut file = store::secure_open(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(&saved)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, &path)?;
    Ok(saved)
}

/// `dm config ignored-after [MINUTES]`: reads the waiting time, or changes it.
pub fn configure(profile: &Profile, minutes: Option<u32>) -> Result<Value> {
    let state = Store::from_environment()?;
    let saved = match minutes {
        Some(minutes) => update(&state, profile, |saved| saved.after_minutes = minutes)?,
        None => load(&state, profile)?,
    };
    Ok(json!({"profile": profile.name, "ignored_after_minutes": saved.after_minutes}))
}

/// `dm messages reset-ignore-counter`: what was said so far no longer counts as ignored, and
/// the next message sent starts the counter again.
pub async fn reset(local: &LocalRuntime, profile: &Profile, conversation: &str) -> Result<Value> {
    let page = PageRequest {
        limit: Some(1),
        cursor: None,
    };
    let newest = local
        .with_client(&profile.name, |client| {
            let page = page.clone();
            async move { client.messages(conversation, &page, false).await }
        })
        .await?
        .items
        .into_iter()
        .next();
    let state = Store::from_environment()?;
    let saved = update(&state, profile, |saved| {
        if let Some(newest) = &newest {
            saved
                .resets
                .insert(newest.conversation_id.clone(), newest.sequence);
        }
    })?;
    Ok(json!({
        "conversation_id": newest.as_ref().map_or(conversation, |newest| newest.conversation_id.as_str()),
        "ignore_counter": "reset",
        "reset_up_to": newest.as_ref().map(|newest| newest.id.as_str()),
        "ignored_after_minutes": saved.after_minutes,
        "next": format!("{} messages send {conversation} --text '…'", dm(&profile.name)),
    }))
}

/// Refuses ([`Ignored`]) when this account's messages in the conversation have waited longer
/// than its waiting time. A conversation that cannot be read does not hold the message back:
/// sending works offline, and the service decides on the message itself.
pub async fn check(local: &LocalRuntime, profile: &Profile, conversation: &str) -> Result<()> {
    let account = account(profile)?;
    let saved = load(&Store::from_environment()?, profile)?;
    let now = OffsetDateTime::now_utc();
    let mut waiting = Waiting {
        account,
        saved: &saved,
        now,
        messages: Vec::new(),
        answered: None,
    };
    let mut page = PageRequest {
        limit: Some(FIRST_PAGE),
        cursor: None,
    };
    loop {
        // The limit covers the read alone: a sign-in refresh interrupted halfway would lose
        // the new tokens.
        let read = local
            .with_client(&profile.name, |client| {
                let page = page.clone();
                async move {
                    match tokio::time::timeout(
                        CHECK_TIMEOUT,
                        client.messages(conversation, &page, false),
                    )
                    .await
                    {
                        Ok(read) => read.map(Some),
                        Err(_) => Ok(None),
                    }
                }
            })
            .await;
        let found = match read {
            Ok(Some(found)) => found,
            Ok(None) => {
                unchecked("the DM service took too long to answer");
                return Ok(());
            }
            // No conversation yet: this is the first message.
            Err(error) if not_found(&error) => return Ok(()),
            Err(error) => {
                unchecked(&format!("{error:#}"));
                return Ok(());
            }
        };
        if waiting.read(found.items) {
            break;
        }
        match found.next_cursor {
            Some(next) if page.cursor.as_ref() != Some(&next) => page.cursor = Some(next),
            _ => break,
        }
        page.limit = Some(100);
    }
    match waiting.refusal(&profile.name, conversation) {
        Some(ignored) => Err(ignored.into()),
        None => Ok(()),
    }
}

fn not_found(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<silicon_dm_client::Error>(),
        Some(silicon_dm_client::Error::Api { status: 404, .. })
    )
}

fn unchecked(reason: &str) {
    eprintln!(
        "dm could not check whether your last message here was ignored ({reason}); this message is queued as usual."
    );
}

/// Reads a conversation from its newest message back to where this account began waiting.
struct Waiting<'a> {
    account: &'a ProfileAccount,
    saved: &'a Saved,
    now: OffsetDateTime,
    /// This account's messages that nobody has answered, newest first.
    messages: Vec<Message>,
    /// When somebody last reacted to one of its messages.
    answered: Option<OffsetDateTime>,
}
impl Waiting<'_> {
    /// Takes the next older messages; true once the ones before them change nothing.
    fn read(&mut self, newest_first: Vec<Message>) -> bool {
        let over = self.collect(newest_first);
        // A reaction settles every older message, so reading on would only look for a later one
        // on an older message: what is already read is enough.
        if let Some(answered) = self.answered {
            self.messages
                .retain(|message| sent_at(message).is_none_or(|sent| sent > answered));
            return true;
        }
        over
    }

    fn collect(&mut self, newest_first: Vec<Message>) -> bool {
        for message in newest_first {
            let reset = self
                .saved
                .resets
                .get(&message.conversation_id)
                .is_some_and(|reset| message.sequence <= *reset);
            if reset || !self.is_own(&message.sender) {
                return true;
            }
            // A message it deleted is not waiting for anybody.
            if message.deleted_at.is_some() {
                continue;
            }
            self.answered = self.answered.max(self.last_reaction(&message));
            let late = self.is_late(&message);
            self.messages.push(message);
            if late && self.messages.len() > MOST_LISTED {
                return true;
            }
        }
        false
    }

    /// When somebody else last reacted to the message. A service before DM 0.21 does not say:
    /// then the reaction settles the group, what was sent within the waiting time after it.
    fn last_reaction(&self, message: &Message) -> Option<OffsetDateTime> {
        message
            .reactions
            .iter()
            .flat_map(|reaction| {
                let times = reaction.reacted_at.iter().map(Some);
                reaction
                    .accounts
                    .iter()
                    .zip(times.chain(std::iter::repeat(None)))
            })
            .filter(|(account, _)| !self.is_own(account))
            .filter_map(|(_, reacted_at)| {
                reacted_at
                    .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok())
                    .or_else(|| sent_at(message).map(|sent| sent + self.patience()))
            })
            .max()
    }

    fn is_own(&self, account: &Actor) -> bool {
        account
            .uuid
            .as_ref()
            .map_or(account.id == self.account.id, |uuid| {
                *uuid == self.account.uuid
            })
    }

    fn patience(&self) -> time::Duration {
        time::Duration::minutes(i64::from(self.saved.after_minutes))
    }

    fn is_late(&self, message: &Message) -> bool {
        sent_at(message).is_some_and(|sent| sent < self.now - self.patience())
    }

    /// The refusal, when one of the messages has waited too long: every one of them with what
    /// became of it, oldest first, then the ways on.
    fn refusal(&self, profile: &str, conversation: &str) -> Option<Ignored> {
        let last = self.messages.first()?;
        if !self.messages.iter().any(|message| self.is_late(message)) {
            return None;
        }
        let mut messages: Vec<&Message> = self.messages.iter().take(MOST_LISTED).collect();
        messages.reverse();
        let conversation_id = &last.conversation_id;
        let (ignored_by, who) = match conversation_id.split_once("::") {
            Some((one, other)) => {
                let other = if one == last.sender.id { other } else { one };
                (other, other.to_owned())
            }
            // With more than one recipient, DM says read once every one of them has read it.
            None => (
                conversation_id.as_str(),
                format!("everyone in {conversation_id}"),
            ),
        };
        let mut message = String::from("Not sent");
        if self.messages.len() > MOST_LISTED {
            message.push_str(&format!(" (only your newest {MOST_LISTED} are listed)"));
        }
        for (index, run) in messages
            .chunk_by(|one, next| one.read_at.is_some() == next.read_at.is_some())
            .enumerate()
        {
            message.push_str(if index == 0 { ": your" } else { " Your" });
            message.push_str(&format!(
                " {} {} {} by {who}.",
                if run.len() == 1 {
                    "message"
                } else {
                    "messages"
                },
                self.listed(run),
                match (run.len(), run[0].read_at.is_some()) {
                    (1, true) => "was left on read",
                    (1, false) => "was not read",
                    (_, true) => "were left on read",
                    (_, false) => "were not read",
                }
            ));
        }
        let mut hint = format!(
            "If that was intended, you can reset the ignore counter using `{} messages reset-ignore-counter {conversation}`. To send this message anyway, add --dangerously-send-after-getting-ignored.",
            dm(profile)
        );
        if messages.len() > WORTH_BUNDLING_OVER {
            hint.push_str(&format!(
                " Or bundle those {} messages into one: `dm bundles create --help`.",
                messages.len()
            ));
        }
        Some(Ignored {
            message,
            hint,
            details: json!({
                "conversation_id": conversation_id,
                "ignored_by": ignored_by,
                "ignored_messages": messages
                    .iter()
                    .map(|message| json!({
                        "message_id": message.id,
                        "status": if message.read_at.is_some() {
                            "read"
                        } else if message.delivered_at.is_some() {
                            "delivered"
                        } else {
                            "sent"
                        },
                        "created_at": message.created_at,
                    }))
                    .collect::<Vec<_>>(),
                "ignored_after_minutes": self.saved.after_minutes,
            }),
        })
    }

    /// `"Good Night" (001, sent 10 hours ago) and "Anyone?" (002, sent just now)`.
    fn listed(&self, messages: &[&Message]) -> String {
        let shown: Vec<String> = messages
            .iter()
            .map(|message| {
                let sent = sent_at(message)
                    .map(|sent| format!(", sent {}", ago((self.now - sent).whole_minutes())))
                    .unwrap_or_default();
                format!("{} ({}{sent})", quoted(message), message.id)
            })
            .collect();
        match shown.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => shown.concat(),
        }
    }
}

fn sent_at(message: &Message) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(&message.created_at, &Rfc3339).ok()
}

/// The `dm` to run again for this profile: what it saved is per profile.
fn dm(profile: &str) -> String {
    if profile == "default" {
        "dm".into()
    } else {
        format!("dm --profile {profile}")
    }
}

/// What the message said, in quotation marks, or what it was, in brackets, when it had no words.
fn quoted(message: &Message) -> String {
    let content = &message.content;
    let words = [
        content.text.clone(),
        content
            .speech
            .as_ref()
            .map(|speech| spoken_words(&speech.script)),
        content.voice_transcript.clone(),
    ]
    .into_iter()
    .flatten()
    .map(|words| words.split_whitespace().collect::<Vec<_>>().join(" "))
    .find(|words| !words.is_empty());
    if let Some(words) = words {
        let mut shown: String = words.chars().take(QUOTED_CHARACTERS).collect();
        if words.chars().count() > QUOTED_CHARACTERS {
            shown.push('…');
        }
        return format!("\"{shown}\"");
    }
    if message.sticker.is_some() {
        "[sticker]"
    } else if message.gif.is_some() {
        "[GIF]"
    } else if message.voice.is_some() {
        "[voice note]"
    } else {
        "[attachment]"
    }
    .into()
}

/// Minutes as a reader would say them: `just now`, `45 minutes ago`, `11 hours ago`.
fn ago(minutes: i64) -> String {
    let (count, unit) = match minutes {
        ..1 => return "just now".into(),
        1..120 => (minutes, "minute"),
        120..2880 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2027-01-25T08:00:00Z";

    fn message(code: &str, from: &str, sent: &str, more: Value) -> Message {
        let mut value = json!({"message-id":code,"conversation_id":"c:ada::si:scout",
            "sender":{"type":"silicon","id":"si:scout","uuid":from},"message":"hi",
            "created_at":format!("2027-01-25T{sent}:00Z")});
        for (key, field) in more.as_object().expect("fields") {
            value[key] = field.clone();
        }
        serde_json::from_value(value).expect("a message")
    }
    fn own(code: &str, sent: &str) -> Message {
        message(code, "S1l", sent, json!({}))
    }
    /// A message with a 👍 from each account, at its time.
    fn reacted(code: &str, sent: &str, by: &[(&str, &str)]) -> Message {
        let accounts: Vec<Value> = by
            .iter()
            .map(|(uuid, _)| json!({"type":"carbon","id":"c:ada","uuid":uuid}))
            .collect();
        let times: Vec<String> = by
            .iter()
            .map(|(_, at)| format!("2027-01-25T{at}:00Z"))
            .collect();
        let reactions =
            json!([{"emoji":"👍","count":by.len(),"accounts":accounts,"reacted_at":times}]);
        message(code, "S1l", sent, json!({ "reactions": reactions }))
    }
    /// The same from a service that does not say when.
    fn reacted_untimed(code: &str, sent: &str) -> Message {
        let mut message = reacted(code, sent, &[("Ada", "00:00")]);
        message.reactions[0].reacted_at.clear();
        message
    }

    /// The refusal for messages listed newest first, with the counter reset up to `reset`.
    fn refused(reset: Option<i64>, messages: Vec<Message>) -> Option<Ignored> {
        let account: ProfileAccount =
            serde_json::from_value(json!({"uuid":"S1l","kind":"silicon","id":"si:old-name"}))
                .expect("an account");
        let saved = Saved {
            account_uuid: account.uuid.clone(),
            api_url: String::new(),
            after_minutes: DEFAULT_AFTER_MINUTES,
            resets: reset
                .map(|sequence| ("c:ada::si:scout".to_owned(), sequence))
                .into_iter()
                .collect(),
        };
        let mut waiting = Waiting {
            account: &account,
            saved: &saved,
            now: OffsetDateTime::parse(NOW, &Rfc3339).expect("a time"),
            messages: Vec::new(),
            answered: None,
        };
        waiting.read(messages);
        waiting.refusal("default", "c:ada")
    }
    /// The codes the refusal lists, oldest first; none when the next message is sent.
    fn ignored(reset: Option<i64>, messages: Vec<Message>) -> Vec<String> {
        refused(reset, messages).map_or_else(Vec::new, |refusal| {
            refusal.details["ignored_messages"]
                .as_array()
                .expect("messages")
                .iter()
                .map(|message| message["message_id"].as_str().expect("a code").to_owned())
                .collect()
        })
    }

    #[test]
    fn the_time_counts_from_the_first_message_of_the_group() {
        // Never half an hour between two messages, and still nobody answered for 50 minutes.
        assert_eq!(
            ignored(
                None,
                vec![
                    own("002", "07:59"),
                    own("001", "07:35"),
                    own("000", "07:10")
                ]
            ),
            ["000", "001", "002"]
        );
        // A group that began 30 minutes ago or less goes on.
        assert!(ignored(None, vec![own("001", "07:59"), own("000", "07:30")]).is_empty());
    }

    #[test]
    fn an_answer_or_a_reset_begins_a_new_group() {
        let good_night = || own("001", "01:00");
        assert_eq!(ignored(None, vec![good_night()]), ["001"]);
        assert!(ignored(Some(2), vec![good_night()]).is_empty());
        // The message after the reset is the one that counts from then on.
        assert!(ignored(Some(2), vec![own("002", "07:45"), good_night()]).is_empty());
        assert_eq!(
            ignored(Some(2), vec![own("002", "07:15"), good_night()]),
            ["002"]
        );
        let answer = message("002", "Ada", "07:49", json!({}));
        assert!(ignored(None, vec![own("003", "07:50"), answer, good_night()]).is_empty());
    }

    #[test]
    fn a_reaction_answers_what_was_sent_before_it() {
        let later = || own("001", "06:05");
        let after = |by| ignored(None, vec![later(), reacted("000", "06:00", by)]);
        // On any message of the group, once all of it was sent.
        assert!(after(&[("Ada", "06:10")]).is_empty());
        // What was said after the reaction waits for an answer of its own.
        assert_eq!(after(&[("Ada", "06:03")]), ["001"]);
        // The last one decides, whoever it is from; its own is not an answer.
        assert!(after(&[("Ada", "06:03"), ("Bo", "06:10")]).is_empty());
        assert_eq!(after(&[("Ada", "06:03"), ("S1l", "06:10")]), ["001"]);
        assert_eq!(after(&[("S1l", "06:10")]), ["000", "001"]);
        // One on an older message counts when it came later.
        assert!(
            ignored(
                None,
                vec![
                    own("002", "06:20"),
                    reacted("001", "06:10", &[("Ada", "06:11")]),
                    reacted("000", "06:00", &[("Ada", "06:30")]),
                ]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_reaction_without_a_time_answers_the_group_it_is_in() {
        let on_first = |later| ignored(None, vec![later, reacted_untimed("000", "06:00")]);
        assert!(on_first(own("001", "06:30")).is_empty());
        assert_eq!(on_first(own("001", "06:31")), ["001"]);
    }

    #[test]
    fn a_message_it_deleted_is_not_waiting_for_an_answer() {
        let deleted = json!({"message":null,"deleted_at":"2027-01-25T06:01:00Z"});
        let deleted = message("001", "S1l", "06:00", deleted);
        let answer = message("000", "Ada", "05:00", json!({}));
        assert!(ignored(None, vec![deleted, answer]).is_empty());
    }

    #[test]
    fn the_refusal_says_what_became_of_every_message() {
        let read = || json!({"message":"Ready?","read_at":"2027-01-25T06:01:00Z"});
        let said = |messages| refused(None, messages).expect("a refusal");
        assert_eq!(
            said(vec![message("000", "S1l", "06:00", read())]).message,
            "Not sent: your message \"Ready?\" (000, sent 2 hours ago) was left on read by c:ada."
        );
        let three = vec![
            own("002", "08:00"),
            own("001", "07:59"),
            message("000", "S1l", "06:00", read()),
        ];
        let refusal = said(three.clone());
        assert_eq!(
            refusal.message,
            "Not sent: your message \"Ready?\" (000, sent 2 hours ago) was left on read by c:ada. Your messages \"hi\" (001, sent 1 minute ago) and \"hi\" (002, sent just now) were not read by c:ada."
        );
        // Bundling is worth suggesting for more than three.
        assert!(!refusal.hint.contains("bundle"), "{}", refusal.hint);
        let mut four = three;
        four.insert(0, own("003", "08:00"));
        assert!(
            said(four)
                .hint
                .contains("bundle those 4 messages into one: `dm bundles create --help`")
        );
        // A long silence lists its newest messages, and says so.
        for (count, start) in [
            (100, "Not sent: your messages \"hi\""),
            (
                150,
                "Not sent (only your newest 100 are listed): your messages \"hi\"",
            ),
        ] {
            // Only the oldest has waited too long.
            let mut messages: Vec<Message> = (1..count).map(|_| own("001", "07:50")).collect();
            messages.push(own("000", "06:00"));
            let many = said(messages);
            assert!(many.message.starts_with(start), "{}", many.message);
            assert_eq!(
                many.details["ignored_messages"].as_array().map(Vec::len),
                Some(100)
            );
        }
    }

    #[test]
    fn a_message_is_quoted_or_named_by_what_it_was() {
        let shown = |more| quoted(&message("000", "S1l", "06:00", more));
        assert_eq!(shown(json!({"message":"Good\nNight"})), "\"Good Night\"");
        assert_eq!(
            shown(json!({"message":"界".repeat(141)})),
            format!("\"{}…\"", "界".repeat(140))
        );
        assert_eq!(
            shown(
                json!({"message":"","speech":{"voice":"mark","voice_name":"Mark",
                "script":"[warmly] All done.","model":"m","status":"ready"}})
            ),
            "\"All done.\""
        );
        assert_eq!(
            shown(
                json!({"message":"","attachments":["https://files.example/a.webp"],
                "sticker":{"id":"s","pack_id":"p","image_url":"https://files.example/a.webp"}})
            ),
            "[sticker]"
        );
        assert_eq!(
            shown(json!({"message":"","attachments":["https://files.example/a.pdf"]})),
            "[attachment]"
        );
        for (minutes, words) in [
            (0, "just now"),
            (1, "1 minute ago"),
            (119, "119 minutes ago"),
            (120, "2 hours ago"),
            (2880, "2 days ago"),
        ] {
            assert_eq!(ago(minutes), words);
        }
    }
}
