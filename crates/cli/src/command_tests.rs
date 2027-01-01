//! Argument grammar: documented forms parse, retired ones do not, and every help page says
//! what the command is for without account-grouping or retired-service words.
use super::*;
use clap::CommandFactory;

#[test]
fn documented_forms_parse() -> Result<()> {
    for args in [
        vec!["dm", "login"],
        vec!["dm", "login", "--open", "--label", "build box"],
        vec!["dm", "login", "slt_positional"],
        vec!["dm", "login", "--slt", "slt_flag"],
        vec!["dm", "login", "--slt-stdin"],
        vec!["dm", "login", "--token-file", "-"],
        vec![
            "dm",
            "login",
            "--dm-backend-url",
            "http://127.0.0.1:4121",
            "--accounts-backend-url",
            "http://127.0.0.1:9839",
        ],
        vec!["dm", "login", "status", "--json"],
        vec!["dm", "login", "status", "--offline"],
        vec!["dm", "logout"],
        vec!["dm", "accounts", "--json"],
        vec!["dm", "iam", "--json"],
        vec!["dm", "whoami"],
        vec!["dm", "conversations", "list", "--for", "si:scout"],
        vec!["dm", "conversations", "create", "--participant", "c:ada"],
        vec![
            "dm", "groups", "create", "--name", "Design", "--member", "si:scout",
        ],
        vec![
            "dm", "groups", "owners", "add", "g:design", "--member", "c:ada",
        ],
        vec!["dm", "groups", "invitations", "--for", "si:scout"],
        vec!["dm", "groups", "accept", "g:design"],
        vec!["dm", "groups", "decline", "g:design", "--for", "si:scout"],
        vec!["dm", "groups", "leave", "g:design"],
        vec!["dm", "allow", "add", "c:ada", "--for", "si:scout"],
        vec!["dm", "allow", "list"],
        vec!["dm", "allow", "remove", "c:ada"],
        vec!["dm", "sync", "--reset"],
        vec!["dm", "sync", "--cursor", "c", "--wait", "30"],
        vec!["dm", "sync", "--cursor", "c", "--wait", "240"],
        vec!["dm", "inbox", "--watch", "--wait", "240"],
        vec!["dm", "inbox", "--watch", "--mark-delivered"],
        vec!["dm", "inbox", "--from", "beginning"],
        vec!["dm", "config", "telemetry", "false"],
        vec!["dm", "config", "ignored-after"],
        vec!["dm", "config", "ignored-after", "120"],
        vec!["dm", "messages", "reset-ignore-counter", "g:design"],
        vec!["dm", "report", "replay failed"],
        vec!["dm", "messages", "react", "c:ada", "00a", "👍🏽"],
        vec![
            "dm",
            "messages",
            "react",
            "c:ada",
            "00a",
            ":s2:",
            "--image-url",
            "https://files.example/s2.png",
        ],
        vec!["dm", "messages", "unreact", "c:ada", "00a", ":s2:"],
        vec!["dm", "emojis", "list"],
        vec!["dm", "emojis", "add", "S2", "https://files.example/s2.png"],
        vec!["dm", "emojis", "remove", ":s2:"],
        vec!["dm", "stickers", "list"],
        vec!["dm", "stickers", "store", "cats", "--limit", "50"],
        vec!["dm", "stickers", "store", "--mine"],
        vec![
            "dm",
            "stickers",
            "show",
            "bdb41c74-62b7-5fa2-b2bd-9f557321822e",
        ],
        vec![
            "dm",
            "stickers",
            "add",
            "bdb41c74-62b7-5fa2-b2bd-9f557321822e",
        ],
        vec![
            "dm",
            "stickers",
            "remove",
            "bdb41c74-62b7-5fa2-b2bd-9f557321822e",
        ],
        vec![
            "dm",
            "stickers",
            "create",
            "Office cats",
            "--description",
            "Cats",
            "--sticker",
            "https://files.example/cat.webp=🐱",
            "--sticker",
            "https://files.example/nap.webp",
            "--publish",
        ],
        vec![
            "dm",
            "stickers",
            "edit",
            "PACK",
            "--name",
            "Cats",
            "--unpublish",
        ],
        vec!["dm", "stickers", "delete", "PACK"],
        vec![
            "dm",
            "stickers",
            "add-sticker",
            "PACK",
            "https://files.example/nap.webp",
            "--emoji",
            "😴",
        ],
        vec!["dm", "stickers", "remove-sticker", "PACK", "STICKER"],
        vec![
            "dm",
            "messages",
            "send",
            "c:ada",
            "--sticker",
            "STICKER",
            "--reply-to",
            "00a",
        ],
        vec!["dm", "voices", "list"],
        vec!["dm", "voices", "show"],
        vec!["dm", "voices", "show", "si:scout"],
        vec!["dm", "voices", "set", "brittney"],
        vec!["dm", "voices", "set", "hope", "--for", "si:scout"],
        vec!["dm", "voices", "reset", "--for", "si:scout"],
        vec![
            "dm", "voices", "preview", "mark", "--script", "Hi.", "--out", "-",
        ],
        vec![
            "dm",
            "speech",
            "render",
            "--script",
            "[warmly] Hi.",
            "--voice",
            "hope",
        ],
        vec![
            "dm", "speech", "render", "--script", "Hi.", "--out", "x.wav", "--force",
        ],
        vec!["dm", "speech", "transcribe", "note.ogg", "--language", "en"],
        vec![
            "dm",
            "speech",
            "transcribe",
            "-",
            "--content-type",
            "audio/webm",
        ],
        vec![
            "dm", "messages", "listen", "c:ada", "00a", "--out", "a.wav", "--force",
        ],
        vec![
            "dm",
            "messages",
            "listen",
            "c:ada::si:scout",
            "00a",
            "--for",
            "si:scout",
        ],
        vec![
            "dm",
            "messages",
            "transcribe",
            "c:ada",
            "00a",
            "--language",
            "en",
        ],
        vec![
            "dm",
            "messages",
            "send",
            "c:ada",
            "--speak",
            "[excited] Done!",
        ],
        vec![
            "dm", "messages", "send", "c:ada", "--speak", "Hi.", "--voice", "mark", "--text", "x",
        ],
        vec![
            "dm", "messages", "edit", "c:ada", "00a", "--speak", "Fixed.",
        ],
        vec!["dm", "receipts", "read", "c:ada", "00a"],
        vec!["dm", "receipts", "read", "c:ada", "--up-to", "01f"],
        vec!["dm", "receipts", "delivered", "c:ada", "--up-to", "01f"],
        vec!["dm", "docs", "voice"],
        vec!["dm", "docs", "expressive"],
        vec!["dm", "docs", "write-for-the-ear"],
    ] {
        Cli::try_parse_from(&args).map_err(|e| anyhow::anyhow!("{args:?}: {e}"))?;
    }
    let cli = Cli::try_parse_from([
        "dm",
        "messages",
        "send",
        "si:cos",
        "--from",
        "compose@si:writer",
        "--to",
        "deliberate@si:cos",
        "--text",
        "hello",
    ])?;
    let Command::Messages {
        command: Messages::Send { content: input, .. },
    } = cli.command
    else {
        bail!("wrong command")
    };
    let message = content(input, None)?;
    assert_eq!(message.sender_id.as_deref(), Some("compose@si:writer"));
    assert_eq!(message.recipient_id.as_deref(), Some("deliberate@si:cos"));
    Ok(())
}

#[test]
fn removed_forms_do_not_parse() {
    for args in [
        vec![
            "dm",
            "--test",
            "00000000-0000-0000-0000-000000000001",
            "whoami",
        ],
        vec!["dm", "--app-secret", "x", "whoami"],
        vec!["dm", "login", "slt_a", "--slt", "slt_b"],
        vec!["dm", "login", "--slt", "a", "--slt-stdin"],
        vec!["dm", "sync", "--reset", "--cursor", "x"],
        vec!["dm", "sync", "--wait", "241"],
        vec!["dm", "profiles", "webhook", "http://localhost"],
        vec!["dm", "receipts", "read", "c:ada"],
        vec!["dm", "receipts", "read", "c:ada", "00a", "--up-to", "01f"],
        vec!["dm", "voices", "set"],
        vec!["dm", "speech", "render"],
        vec!["dm", "speech", "transcribe"],
        vec!["dm", "messages", "listen", "c:ada"],
        vec!["dm", "messages", "react", "c:ada", "00a"],
        vec!["dm", "emojis", "add", "s2"],
        vec!["dm", "stickers", "create", "No pictures"],
        vec!["dm", "stickers", "edit", "PACK", "--publish", "--unpublish"],
        vec!["dm", "stickers", "store", "--limit", "0"],
        vec![
            "dm",
            "messages",
            "send",
            "c:ada",
            "--sticker",
            "STICKER",
            "--text",
            "with words",
        ],
    ] {
        assert!(Cli::try_parse_from(&args).is_err(), "{args:?} parsed");
    }
}

fn send_content(args: &[&str]) -> Result<MessageCreate> {
    let mut all = vec!["dm", "messages", "send", "c:ada"];
    all.extend(args);
    let Command::Messages {
        command: Messages::Send { content: input, .. },
    } = Cli::try_parse_from(all)?.command
    else {
        bail!("wrong command")
    };
    content(input, None)
}

#[test]
fn spoken_content_is_built_and_checked_before_anything_is_queued() -> Result<()> {
    let spoken = send_content(&[
        "--speak",
        "[warmly] Done.",
        "--voice",
        " Hope ",
        "--text",
        "x",
    ])?;
    assert_eq!(
        spoken.speech,
        Some(SpeechInput {
            script: "[warmly] Done.".into(),
            voice: Some("hope".into()),
        })
    );
    assert_eq!(spoken.text.as_deref(), Some("x"));
    // A spoken message needs no text.
    assert!(send_content(&["--speak", "Done."])?.text.is_none());
    let unclosed = send_content(&["--speak", "[warmly Done."])
        .err()
        .context("unclosed cue")?;
    let problem = unclosed
        .downcast_ref::<silicon_dm_client::speech::SpeechError>()
        .context("a speech error")?;
    assert_eq!(
        (problem.reason, problem.position),
        (Some("unclosed_cue"), Some(1))
    );
    let output = output::error_json(&unclosed);
    assert_eq!(output["error"]["code"], "invalid_speech_script");
    assert_eq!(output["error"]["reason"], "unclosed_cue");
    assert_eq!(output["error"]["position"], 1);
    assert!(send_content(&["--text", "hi", "--voice", "mark"]).is_err());
    assert!(send_content(&[]).is_err(), "nothing to send");
    Ok(())
}

fn walk(command: &clap::Command, path: &str, visit: &mut dyn FnMut(&str, &clap::Command)) {
    visit(path, command);
    for sub in command.get_subcommands() {
        walk(sub, &format!("{path} {}", sub.get_name()), visit);
    }
}

#[test]
fn every_visible_command_explains_itself_without_retired_words() {
    let mut root = Cli::command();
    root.build();
    let mut problems = Vec::new();
    walk(&root, "dm", &mut |path, command| {
        if command.is_hide_set() || path.ends_with(" help") {
            return;
        }
        if command.get_about().is_none() && path != "dm" {
            problems.push(format!("{path}: no description"));
        }
        for argument in command.get_arguments() {
            if !argument.is_hide_set() && argument.get_help().is_none() {
                problems.push(format!("{path}: {} has no help", argument.get_id()));
            }
        }
        let help = command
            .clone()
            .render_long_help()
            .to_string()
            .to_lowercase();
        for word in [
            "organization",
            " org ",
            "--org",
            "iam",
            "honeycomb",
            "human",
            "ai agent",
            "team ",
        ] {
            if help.contains(word) {
                problems.push(format!("{path}: mentions {word:?}"));
            }
        }
    });
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Every command a Silicon can run says how, with an example, and what usually comes next
/// (AGENTS.md: "give it EXAMPLES and NEXT in its help").
#[test]
fn every_leaf_command_has_examples_and_a_next_step() {
    let mut root = Cli::command();
    root.build();
    let mut missing = Vec::new();
    walk(&root, "dm", &mut |path, command| {
        let leaf = command
            .get_subcommands()
            .all(|sub| sub.is_hide_set() || sub.get_name() == "help");
        let generated_help = path.split(' ').any(|word| word == "help");
        if command.is_hide_set() || generated_help || !leaf || path == "dm" {
            return;
        }
        let help = command.clone().render_long_help().to_string();
        if !help.contains("EXAMPLE") {
            missing.push(format!("{path}: no EXAMPLES"));
        }
        if !help.contains("NEXT") {
            missing.push(format!("{path}: no NEXT"));
        }
    });
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn a_group_name_without_a_letter_or_digit_is_refused_before_queueing() -> Result<()> {
    let settings = |name: &str| silicon_dm_client::models::GroupSettings {
        name: name.to_owned(),
        description: String::new(),
    };
    let refused = crate::addressable(settings("🎉🎉"))
        .err()
        .context("refused")?;
    let output = output::error_json(&refused);
    assert_eq!(output["error"]["code"], "validation_error");
    assert!(
        output["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("needs a letter or a digit")
                && message.contains("Nothing was queued")),
        "{output}"
    );
    assert!(crate::addressable(settings("🎉 2026")).is_ok());
    assert!(crate::addressable(settings("Ops")).is_ok());
    Ok(())
}

/// `dm allow` is retired: it still runs, so older Silicons' scripts keep working, but `dm --help`
/// no longer offers it and its own help says that the list limits nothing.
#[test]
fn dm_allow_is_hidden_and_says_the_list_no_longer_limits_anything() -> Result<()> {
    let mut root = Cli::command();
    root.build();
    let listed = root.clone().render_long_help().to_string();
    assert!(
        !listed
            .lines()
            .any(|line| line.trim_start().starts_with("allow")),
        "dm --help lists dm allow:\n{listed}"
    );
    let allow = root
        .find_subcommand("allow")
        .context("dm allow still exists")?;
    assert!(allow.is_hide_set());
    for command in std::iter::once(allow).chain(
        allow
            .get_subcommands()
            .filter(|sub| sub.get_name() != "help"),
    ) {
        let help = command.clone().render_long_help().to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains("no longer limits who may start a conversation"),
            "dm allow {}: {help}",
            command.get_name()
        );
    }
    Cli::try_parse_from(["dm", "allow", "add", "c:ada", "--for", "si:scout"])?;
    Ok(())
}

#[test]
fn a_sticker_argument_is_a_link_with_an_optional_emoji() {
    let plain = sticker_input("https://files.example/cat.webp");
    assert_eq!(
        (plain.image_url.as_str(), plain.emoji),
        ("https://files.example/cat.webp", None)
    );
    let named = sticker_input("https://files.example/cat.webp=🐱");
    assert_eq!(named.image_url, "https://files.example/cat.webp");
    assert_eq!(named.emoji.as_deref(), Some("🐱"));
    // A link's own query keeps its equals signs, with or without an emoji after it.
    let query = sticker_input("https://files.example/file?id=42");
    assert_eq!(
        (query.image_url.as_str(), query.emoji),
        ("https://files.example/file?id=42", None)
    );
    let both = sticker_input("https://files.example/file?id=42=😴");
    assert_eq!(both.image_url, "https://files.example/file?id=42");
    assert_eq!(both.emoji.as_deref(), Some("😴"));
}
