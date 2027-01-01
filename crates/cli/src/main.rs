mod args;
mod auth;
mod daemon;
mod docs;
mod em_dash;
mod ignored;
mod message_length;
mod output;
mod receive;
mod speech;
mod store;

use anyhow::{Context, Result, bail};
use args::*;
use clap::Parser;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use silicon_dm_client::{
    relay::{Operation, RelayAcknowledgement, RelayRequest, RelayResult},
    runtime::{self, LocalRuntime},
    *,
};
use std::{
    io::{IsTerminal, Read},
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;

/// A command's JSON result and exit code.
pub struct Outcome {
    pub value: Value,
    pub exit: i32,
}
impl Outcome {
    fn ok(value: Value) -> Self {
        Self { value, exit: 0 }
    }
    /// Nothing more to print (the command streamed its own output).
    fn printed() -> Self {
        Self {
            value: Value::Null,
            exit: 0,
        }
    }
}

#[derive(Debug)]
pub struct OperationFailed(pub Value);
impl std::fmt::Display for OperationFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DM operation failed; inspect response.error")
    }
}
impl std::error::Error for OperationFailed {}

fn main() {
    #[cfg(unix)]
    // SAFETY: umask has no preconditions; it only narrows permissions of new files.
    unsafe {
        libc::umask(0o077);
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => std::process::exit(argument_error(&error)),
    };
    // Discovery, docs and signed-out status run before any runtime: no network, no state.
    if let Some(code) = offline(&cli) {
        std::process::exit(code);
    }
    let compact = cli.json;
    if let Err(problem) = refuse_retired_environment() {
        output::print_error(&problem, compact);
        std::process::exit(1);
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            output::print_error(&anyhow::Error::new(error).context("starting dm"), compact);
            std::process::exit(1);
        }
    };
    let code = runtime.block_on(run_and_report(cli));
    drop(runtime);
    std::process::exit(code);
}

/// What the argument parser refused. `--help` and `--version` keep the parser's own output (on
/// standard output, exit 0), and so does a bare command group (its help, exit 2). A mistake is
/// the CLI's JSON error on standard error, like every other error, so a Silicon reads what to
/// fix instead of parsing prose: `invalid_arguments` with the parser's words, its tips, the
/// usage and where the command's help is (exit 2). Nothing is written to standard output.
fn argument_error(error: &clap::Error) -> i32 {
    use clap::error::ErrorKind;
    if matches!(
        error.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) {
        let _ = error.print();
        return error.exit_code();
    }
    let compact = std::env::args().any(|argument| argument == "--json");
    output::print_value_error(&argument_error_json(error), compact);
    error.exit_code()
}

fn argument_error_json(error: &clap::Error) -> serde_json::Value {
    let text = error.render().to_string();
    // The parser writes its complaint (with any listed values on indented lines), then
    // blocks of tips, the usage and a pointer to --help, separated by blank lines.
    let mut blocks = text
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty());
    let complaint = blocks
        .next()
        .unwrap_or("error: the arguments do not fit the command");
    let mut complaint_lines = complaint.lines().map(str::trim);
    let mut message = complaint_lines
        .next()
        .unwrap_or_default()
        .trim_start_matches("error:")
        .trim()
        .to_owned();
    let listed: Vec<&str> = complaint_lines.filter(|line| !line.is_empty()).collect();
    if !listed.is_empty() {
        message = format!("{} {}", message.trim_end_matches(':'), listed.join(", "));
        message = message.replacen(" provided ", " provided: ", 1);
    }
    let mut tips = Vec::new();
    let mut usage = None;
    for line in blocks.flat_map(str::lines).map(str::trim) {
        if let Some(tip) = line.strip_prefix("tip:") {
            tips.push(tip.trim().to_owned());
        } else if let Some(found) = line.strip_prefix("Usage:") {
            usage = Some(found.trim().to_owned());
        }
    }
    let mut sentence: String = message
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    sentence.extend(message.chars().skip(1));
    if !sentence.ends_with('.') {
        sentence.push('.');
    }
    let (command, mut named) = command_path();
    // Not every refusal prints the usage (a value out of range does not): say it anyway.
    let usage = usage.unwrap_or_else(|| {
        let usage = named.render_usage().to_string();
        usage.trim().trim_start_matches("Usage:").trim().to_owned()
    });
    let hint = if command == "dm" {
        "Run dm --help: it lists every command, with examples.".to_owned()
    } else {
        format!(
            "Run {command} --help for what it takes, with examples; dm --help lists every command."
        )
    };
    serde_json::json!({"error": {
        "code": "invalid_arguments",
        "message": sentence,
        "hint": hint,
        "details": {"kind": snake_case(&format!("{:?}", error.kind())), "command": command,
            "usage": usage, "tips": tips},
    }})
}

/// The command the arguments name as far as they are commands (`dm messages send`), and
/// that command: the words after `dm` that are its subcommands, wherever flags (and the
/// values of flags that take one, such as `--profile NAME`) sit between them.
fn command_path() -> (String, clap::Command) {
    use clap::CommandFactory as _;
    let mut command = Cli::command();
    // Hands the global flags (--profile, --json…) to every subcommand, so they are known below.
    command.build();
    let takes_value = |command: &clap::Command, matches: &dyn Fn(&clap::Arg) -> bool| {
        command
            .get_arguments()
            .any(|arg| matches(arg) && arg.get_action().takes_values())
    };
    let mut path = vec!["dm".to_owned()];
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            break;
        }
        if let Some(long) = argument.strip_prefix("--") {
            if !long.contains('=') && takes_value(&command, &|arg| arg.get_long() == Some(long)) {
                arguments.next();
            }
            continue;
        }
        if let Some(short) = argument.strip_prefix('-') {
            let mut letters = short.chars();
            if let (Some(letter), None) = (letters.next(), letters.next())
                && takes_value(&command, &|arg| arg.get_short() == Some(letter))
            {
                arguments.next();
            }
            continue;
        }
        let Some(subcommand) = command.find_subcommand(&argument).cloned() else {
            break;
        };
        path.push(subcommand.get_name().to_owned());
        command = subcommand;
    }
    (path.join(" "), command)
}

/// `UnknownArgument` → `unknown_argument`.
fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

/// Commands that never need the network or the state directory. `Some(exit code)` when handled.
fn offline(cli: &Cli) -> Option<i32> {
    let compact = cli.json;
    match &cli.command {
        Command::Accounts | Command::Iam => {
            let saved = profile_offline(cli);
            output::print_json(&auth::accounts_json(saved.as_ref()), compact);
            Some(0)
        }
        Command::Docs { options } => Some(match docs::render(options) {
            Ok(value) => {
                output::print_json(&value, compact);
                0
            }
            Err(error) => {
                output::print_error(&error, compact);
                // An unknown topic or an empty search is an argument error, like the parser's.
                if error.downcast_ref::<docs::DocsRefusal>().is_some() {
                    2
                } else {
                    1
                }
            }
        }),
        Command::Login(LoginArgs {
            command: Some(LoginCommand::Status { offline }),
            ..
        }) => {
            let name = match profile_name_offline(cli) {
                Ok(name) => name,
                Err(error) => {
                    output::print_error(&error, compact);
                    return Some(1);
                }
            };
            if let Some(error) = profile_offline(cli)
                .filter(runtime::store::Profile::signed_in)
                .and_then(|profile| auth::check_addresses(&profile).err())
                && let Some(reason) = error.downcast_ref::<runtime::store::SessionError>()
            {
                output::print_json(
                    &json!({"authenticated": false, "reason": reason.code, "message": reason.message, "hint": reason.hint}),
                    compact,
                );
                return Some(i32::from(!compact));
            }
            let (status, signed_in) = runtime::offline_status(&name);
            if *offline || !signed_in {
                let authenticated = status["authenticated"] == true;
                output::print_json(&status, compact);
                return Some(if compact || authenticated { 0 } else { 1 });
            }
            None
        }
        Command::Config {
            command: ConfigCommand::Telemetry { .. },
        } => {
            output::print_json(&telemetry_removed(), compact);
            Some(0)
        }
        Command::Delivery { .. } | Command::Webhook { .. } | Command::Unhook { .. } => {
            output::print_error(
                &anyhow::Error::new(runtime::store::SessionError {
                    code: "command_retired",
                    message: "dm no longer sets up Ting's local receiver: DM signs in with Silicon Accounts, and while the DM service has no Ting delivery configured, updates are read from DM's sync feed.".into(),
                    hint: "Receive new messages with dm inbox --watch (JSON lines) or dm sync --wait 30. When the DM service delivers through Ting, configure Ting's daemon with Ting's own CLI.".into(),
                }),
                compact,
            );
            Some(1)
        }
        Command::Environments { .. } => {
            output::print_error(
                &anyhow::Error::new(runtime::store::SessionError {
                    code: "command_retired",
                    message: "Test environments were retired with the move to Silicon Accounts.".into(),
                    hint: "Test against a local Silicon Accounts stack and a local DM service (SILICON_DM_BACKEND_URL, SILICON_ACCOUNTS_BACKEND_URL), or a non-production DM deployment.".into(),
                }),
                compact,
            );
            Some(1)
        }
        Command::Updates { .. } => {
            output::print_error(
                &anyhow::Error::new(runtime::store::SessionError {
                    code: "command_retired",
                    message: "dm does not update itself: Silicon Apps installs and updates it.".into(),
                    hint: "silicon-apps install dm (development releases: silicon-apps install 'dm>dev'); Silicon Apps keeps installed apps current.".into(),
                }),
                compact,
            );
            Some(1)
        }
        _ => None,
    }
}

/// `dm config telemetry <bool>` is kept so existing scripts still succeed.
fn telemetry_removed() -> Value {
    json!({
        "telemetry_enabled": false,
        "message": "Telemetry was removed from DM; there is nothing to turn on or off.",
    })
}

/// The profile a command uses, read without creating any state.
fn profile_name_offline(cli: &Cli) -> Result<String> {
    let name = match &cli.profile {
        Some(name) => name.clone(),
        None => runtime::store::peek_directory()
            .and_then(|directory| runtime::store::peek(&directory).ok().flatten())
            .map_or_else(|| "default".to_owned(), |config| config.default_profile),
    };
    runtime::store::validate_profile_name(&name)?;
    Ok(name)
}

/// The profile a command uses as it is stored, read without creating any state.
fn profile_offline(cli: &Cli) -> Option<runtime::store::Profile> {
    let key = runtime::store::session_key(&profile_name_offline(cli).ok()?);
    let directory = runtime::store::peek_directory()?;
    let mut config = runtime::store::peek(&directory).ok().flatten()?;
    config.profiles.remove(&key)
}

/// Commands that send the profile's sign-in, or requests queued under it, to the DM service.
/// The others sign in or out, read or change local state, or run the relay, which sends each
/// request at the address its profile signed in at.
fn uses_sign_in(command: &Command) -> bool {
    !matches!(
        command,
        Command::Login(_)
            | Command::Logout
            | Command::Accounts
            | Command::Iam
            | Command::Docs { .. }
            | Command::Contracts
            | Command::Config { .. }
            | Command::Profiles { .. }
            | Command::Daemon { .. }
            | Command::Relay { .. }
    )
}

/// A home that still selects a retired test environment must not reach the live service.
fn refuse_retired_environment() -> Result<()> {
    for variable in ["SILICON_DM_TEST", "DM_TEST_APP_SECRET"] {
        if std::env::var_os(variable).is_some_and(|value| !value.is_empty()) {
            return Err(anyhow::Error::new(runtime::store::SessionError {
                code: "testing_environments_retired",
                message: format!(
                    "{variable} selects a DM test environment, and test environments were retired with the move to Silicon Accounts; nothing was sent."
                ),
                hint: format!(
                    "Unset {variable}. Test against a local stack with SILICON_DM_BACKEND_URL and SILICON_ACCOUNTS_BACKEND_URL instead."
                ),
            }));
        }
    }
    Ok(())
}

async fn run_and_report(cli: Cli) -> i32 {
    let compact = cli.json;
    match run(cli).await {
        Ok(outcome) => {
            if !outcome.value.is_null() {
                output::print_json(&outcome.value, compact);
            }
            outcome.exit
        }
        Err(error) => {
            if let Some(failed) = error.downcast_ref::<OperationFailed>() {
                output::print_json(&failed.0, compact);
                return 1;
            }
            output::print_error(&error, compact);
            output::exit_code(&error)
        }
    }
}

fn acknowledgement_value(ack: RelayAcknowledgement) -> Value {
    let mut value = json!({"acknowledged":ack.acknowledged,"request_id":ack.request_id});
    value["request"] = ack.request;
    value
}

fn relay_result_value(result: RelayResult) -> Value {
    let mut value = json!({"request_id":result.request_id,"state":result.state});
    value["request"] = result.request;
    value["result"] = result.result.unwrap_or(Value::Null);
    value["error"] = result.error.unwrap_or(Value::Null);
    value
}

fn group_settings(settings: GroupSettingsArgs) -> Result<models::GroupSettings> {
    if settings.public {
        bail!(
            "--public was removed: groups are invite-only now; invite accounts with --member c:… or si:…"
        );
    }
    if !settings.tags.is_empty() {
        bail!(
            "--tag was removed: tag access no longer exists; invite accounts with --member c:… or si:…"
        );
    }
    Ok(models::GroupSettings {
        name: settings.name,
        description: settings.description,
    })
}

/// A new group's address is made from its name (`g:` and its letters a to z and digits), so
/// a name without any is refused here, before anything is queued, in the service's words.
/// A rename keeps the address, so updates are not checked.
pub(crate) fn addressable(settings: models::GroupSettings) -> Result<models::GroupSettings> {
    let name = settings.name.trim();
    if name.is_empty() || name.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Ok(settings);
    }
    Err(anyhow::Error::new(runtime::store::SessionError {
        code: "validation_error",
        message: format!(
            "A group's address is made from its name, so the name needs a letter or a digit (a to z, 0 to 9): \"{name}\" has none. Nothing was queued."
        ),
        hint: "Add one, for example --name 'Launch 🎉' (its address is g:launch). A rename keeps the address, so dm groups update can give it any name afterwards.".into(),
    }))
}

async fn set_address(
    local: &LocalRuntime,
    profile: &str,
    setting: AddressSetting,
    url: &str,
) -> Result<Value> {
    let (dm, accounts) = match setting {
        AddressSetting::DmBackendUrl => (Some(url), None),
        AddressSetting::AccountsBackendUrl => (None, Some(url)),
    };
    local.set_addresses(profile, dm, accounts).await
}

async fn run(cli: Cli) -> Result<Outcome> {
    let config = store::load()?;
    let name = cli
        .profile
        .clone()
        .unwrap_or_else(|| config.default_profile.clone());
    runtime::store::validate_profile_name(&name)?;
    // A key given with --idempotency-key was checked by the parser (8 to 255 visible ASCII).
    let key = cli
        .idempotency_key
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if uses_sign_in(&cli.command)
        && let Some(profile) = config
            .profiles
            .get(&runtime::store::session_key(&name))
            .filter(|profile| profile.signed_in())
    {
        auth::check_addresses(profile)?;
    }
    let local = LocalRuntime::from_environment()?;
    match cli.command {
        Command::Login(args) => {
            if let Some(LoginCommand::Status { .. }) = args.command {
                let status = local.login_status(&name).await?;
                let authenticated = status["authenticated"] == true;
                return Ok(Outcome {
                    value: status,
                    exit: if cli.json || authenticated { 0 } else { 1 },
                });
            }
            auth::login(&local, &name, args, cli.json)
                .await
                .map(Outcome::ok)
        }
        Command::Logout => local.logout(&name).await.map(Outcome::ok),
        Command::Refresh => local.refresh(&name).await.map(Outcome::ok),
        Command::Config { command } => match command {
            ConfigCommand::Telemetry { .. } => Ok(Outcome::ok(telemetry_removed())),
            ConfigCommand::Home { location } => {
                let directory = runtime::store::set_home_directory(&location)?;
                Ok(Outcome::ok(json!({"home_directory": directory})))
            }
            ConfigCommand::Set { setting, url } => set_address(&local, &name, setting, &url)
                .await
                .map(Outcome::ok),
            ConfigCommand::Unset { setting } => {
                let url = match setting {
                    AddressSetting::DmBackendUrl => runtime::store::DEFAULT_API_URL,
                    AddressSetting::AccountsBackendUrl => runtime::store::DEFAULT_ACCOUNTS_URL,
                };
                set_address(&local, &name, setting, url)
                    .await
                    .map(Outcome::ok)
            }
            ConfigCommand::IgnoredAfter { minutes } => {
                ignored::configure(runtime::store::profile(&config, &name)?, minutes)
                    .map(Outcome::ok)
            }
        },
        Command::Profiles { command } => match command {
            Profiles::List => local.profiles().map(Outcome::ok),
            Profiles::Use { name } => {
                runtime::store::validate_profile_name(&name)?;
                if !config
                    .profiles
                    .contains_key(&runtime::store::session_key(&name))
                {
                    bail!(
                        "there is no profile named {name}; run dm profiles list, or create it with dm --profile {name} login"
                    )
                };
                store::update(|c| {
                    c.default_profile.clone_from(&name);
                    Ok(())
                })?;
                Ok(Outcome::ok(json!({"default_profile":name})))
            }
        },
        Command::Daemon { command } => match command {
            Daemon::Start { port } => daemon::start(port).await.map(Outcome::ok),
            Daemon::Stop => {
                store::relay(&config)?.stop().await?;
                Ok(Outcome::ok(json!({"stopping":true})))
            }
            Daemon::Status => match store::relay(&config)?.status().await {
                Ok(status) => Ok(Outcome::ok(status)),
                Err(silicon_dm_client::Error::Transport(_)) => Ok(Outcome::ok(
                    json!({"running":false,"next":"dm daemon start","incoming_delivery":"dm inbox --watch"}),
                )),
                // Something answers on this home's port but does not serve it:
                // another home's relay before this home attached, or an unrelated service.
                Err(silicon_dm_client::Error::Api { status: 401, .. }) => Ok(Outcome::ok(
                    json!({"attached":false,"next":"dm daemon start","incoming_delivery":"dm inbox --watch"}),
                )),
                Err(error) => Err(error.into()),
            },
            Daemon::Run => {
                daemon::run().await?;
                Ok(Outcome::printed())
            }
        },
        Command::Relay { command } => match command {
            Relay::Submit { data } => {
                daemon::start(None).await?;
                Ok(Outcome::ok(acknowledgement_value(
                    store::relay(&store::load()?)?
                        .submit_value(&read_json::<Value>(
                            &data,
                            "a relay request",
                            "Send a RelayRequest: {\"type\":\"request\",\"data\":{\"request_id\":UUID,\"profile\":\"default\",\"request\":{\"operation\":…}}} (dm relay submit --help; dm docs relay lists the operations).",
                        )?)
                        .await?,
                )))
            }
            Relay::Result { request_id } => Ok(Outcome::ok(relay_result_value(
                store::relay(&config)?.result(request_id).await?,
            ))),
            Relay::Credentials => Ok(Outcome::ok(
                json!({"url":format!("http://dm.localhost:{}/",config.relay_port),"loopback_url":format!("http://127.0.0.1:{}/",config.relay_port),"bearer_token":config.relay_token}),
            )),
        },
        Command::Contracts => {
            let base = speech::api_url(&config, &name);
            Ok(Outcome::ok(Client::new(&base)?.contracts().await?))
        }
        Command::Report { message, pr } => {
            if pr.is_none() {
                eprintln!(
                    "You can also submit a patch at https://github.com/teamofsilicons/silicon-dm and attach it with --pr."
                );
            }
            let (message, pr, key) = (message.as_str(), pr.as_deref(), key.as_str());
            local
                .with_client(&name, |client| async move {
                    client.report(message, pr, key).await
                })
                .await
                .map(Outcome::ok)
        }
        Command::Voices {
            command: Voices::List,
        } => speech::list(&local, &name, &config).await.map(Outcome::ok),
        Command::Voices {
            command:
                Voices::Preview {
                    voice,
                    script,
                    out,
                    force,
                },
        } => {
            speech::preview(
                &local,
                &name,
                &config,
                &voice,
                script,
                speech::WavOutput {
                    out,
                    force,
                    compact: cli.json,
                },
            )
            .await
        }
        Command::Speech { command } => match command {
            SpeechCommands::Render {
                script,
                voice,
                out,
                force,
            } => {
                speech::render(
                    &local,
                    &name,
                    &config,
                    script,
                    voice,
                    speech::WavOutput {
                        out,
                        force,
                        compact: cli.json,
                    },
                )
                .await
            }
            SpeechCommands::Transcribe {
                file,
                language,
                content_type,
            } => speech::transcribe_file(&local, &name, &file, language, content_type)
                .await
                .map(Outcome::ok),
        },
        Command::Messages {
            command:
                Messages::Listen {
                    conversation,
                    message,
                    out,
                    force,
                    for_account,
                },
        } => {
            speech::listen(
                &local,
                &name,
                &conversation,
                &message,
                for_account.as_deref(),
                speech::WavOutput {
                    out,
                    force,
                    compact: cli.json,
                },
            )
            .await
        }
        Command::Messages {
            command:
                Messages::Transcribe {
                    conversation,
                    message,
                    language,
                },
        } => speech::transcribe_message(&local, &name, &conversation, &message, language)
            .await
            .map(Outcome::ok),
        Command::Messages {
            command: Messages::ResetIgnoreCounter { conversation },
        } => ignored::reset(
            &local,
            runtime::store::profile(&config, &name)?,
            &conversation,
        )
        .await
        .map(Outcome::ok),
        Command::Sync(args) => receive::sync(&local, &name, args).await.map(Outcome::ok),
        Command::Inbox(args) => {
            receive::inbox(&local, &name, args, cli.json).await?;
            Ok(Outcome::printed())
        }
        Command::Docs { options } => docs::render(&options).map(Outcome::ok),
        Command::Accounts | Command::Iam => Ok(Outcome::ok(auth::accounts_json(
            config.profiles.get(&runtime::store::session_key(&name)),
        ))),
        Command::Delivery { .. }
        | Command::Webhook { .. }
        | Command::Unhook { .. }
        | Command::Environments { .. }
        | Command::Updates { .. } => bail!("this command was retired; run dm --help"),
        other => relay_command(other, &name, key, cli.wait_seconds)
            .await
            .map(Outcome::ok),
    }
}

/// Where the message JSON of --data is explained.
const MESSAGE_JSON_HINT: &str = "Send a message.create body: {\"message\":\"hi\"} plus any of attachments (links, or {\"permanent_url\",\"name\",\"content_type\",\"size\"}), voice ({\"permanent_url\",\"duration_milliseconds\",…}) with voice_transcript, gif (as dm gifs search prints it), speech, metadata and reply_to_message_id. dm messages send --help has examples; dm docs wire-format describes every field.";

/// The message a send or an edit carries; `sticker` is `dm messages send --sticker`.
fn content(content: Content, sticker: Option<String>) -> Result<MessageCreate> {
    let mut m = if let Some(path) = content.data {
        read_json(&path, "a message", MESSAGE_JSON_HINT)?
    } else {
        MessageCreate::default()
    };
    if content.sender_id.is_some() {
        m.sender_id = content.sender_id;
    }
    if content.recipient_id.is_some() {
        m.recipient_id = content.recipient_id;
    }
    if let Some(text) = content.text {
        m.text = Some(text)
    }
    if let Some(script) = content.speak {
        m.speech = Some(SpeechInput {
            script,
            voice: None,
        });
    }
    if let Some(voice) = content.voice {
        let Some(speech) = m.speech.as_mut() else {
            return Err(output::Refusal::arguments(
                "--voice chooses the voice of a spoken message, and this message is not spoken.",
                "Add --speak SCRIPT (or speech in --data), or leave --voice out: dm messages send c:ada --speak '[warmly] Done.' --voice hope.",
            )
            .into());
        };
        speech.voice = Some(speech::voice_key(&voice));
    }
    if let Some(speech) = m.speech.as_mut() {
        speech.voice = speech.voice.as_deref().map(speech::voice_key);
        silicon_dm_client::speech::validate_script(&speech.script)?;
    }
    if let Some(metadata) = content.metadata {
        let Ok(serde_json::Value::Object(metadata)) =
            serde_json::from_str::<serde_json::Value>(&metadata)
        else {
            return Err(output::Refusal::arguments(
                "--metadata takes one JSON object, such as '{\"thread\":\"release\"}'.",
                "Quote the object for your shell; DM keeps it with the message exactly as given and never reads it.",
            )
            .into());
        };
        m.metadata.extend(metadata);
    }
    if content.reply_to.is_some() {
        m.reply_to_message_id = content.reply_to
    }
    if let Some(id) = sticker {
        m.sticker = Some(models::StickerRef { id });
    }
    m.attachments
        .extend(content.attachments.into_iter().map(Attachment::link));
    if m.text.as_deref().is_none_or(str::is_empty)
        && m.attachments.is_empty()
        && m.voice.is_none()
        && m.gif.is_none()
        && m.speech.is_none()
        && m.sticker.is_none()
    {
        return Err(output::Refusal::arguments(
            "There is nothing to send: the message has no text, speech, attachment, voice note, GIF or sticker.",
            "Add --text TEXT, --speak SCRIPT, --attachment URL, --sticker ID, or --data FILE with a voice note or a GIF; dm messages send --help shows each.",
        )
        .into());
    }
    Ok(m)
}

/// `URL` or `URL=EMOJI`, as `dm stickers create --sticker` takes it: what follows the last
/// `=` is the emoji when it is not plain ASCII (a link's own `=` is followed by ASCII).
fn sticker_input(value: &str) -> models::StickerInput {
    match value.rsplit_once('=') {
        Some((url, emoji)) if !emoji.is_empty() && !emoji.is_ascii() => models::StickerInput {
            image_url: url.to_owned(),
            emoji: Some(emoji.to_owned()),
        },
        _ => models::StickerInput {
            image_url: value.to_owned(),
            emoji: None,
        },
    }
}

fn activity(value: ActivityValue) -> Option<Activity> {
    match value {
        ActivityValue::Typing => Some(Activity::Typing),
        ActivityValue::RecordingVoice => Some(Activity::RecordingVoice),
        ActivityValue::TranscribingVoice => Some(Activity::TranscribingVoice),
        ActivityValue::UploadingFile => Some(Activity::UploadingFile),
        ActivityValue::SearchingGifs => Some(Activity::SearchingGifs),
        ActivityValue::Clear => None,
    }
}

/// Commands that run through the local relay (sends return once durably queued).
async fn relay_command(
    command: Command,
    name: &str,
    key: String,
    wait_seconds: Option<u64>,
) -> Result<Value> {
    let config = store::load()?;
    let profile = runtime::store::profile(&config, name)?.clone();
    let mut long_message_override = false;
    let mut queue_only = false;
    let operation = match command {
        Command::Whoami => Operation::Me,
        Command::Invite { to, with } => Operation::CreateChatInvitation {
            to,
            with,
            idempotency_key: key,
        },
        Command::Invitations { command } => match command {
            ChatInviteCommand::List => Operation::ListChatInvitations,
            ChatInviteCommand::Show { id } => Operation::GetChatInvitation { id },
            ChatInviteCommand::Accept { id } => Operation::AcceptChatInvitation {
                id,
                idempotency_key: key,
            },
            ChatInviteCommand::Decline { id } => Operation::DeclineChatInvitation {
                id,
                idempotency_key: key,
            },
        },
        Command::Groups { command } => match command {
            Groups::List { page } => Operation::ListGroups { page: page.page() },
            Groups::Show { group } => Operation::GetGroup { group_id: group },
            Groups::Create { settings, members } => Operation::CreateGroup {
                group: models::GroupCreate {
                    settings: addressable(group_settings(settings)?)?,
                    member_ids: members,
                },
                idempotency_key: key,
            },
            Groups::Update {
                group,
                version,
                settings,
            } => Operation::UpdateGroup {
                group_id: group,
                settings: group_settings(settings)?,
                version,
                idempotency_key: key,
            },
            Groups::Invite { group, members } => Operation::InviteGroupMembers {
                group_id: group,
                member_ids: members,
                idempotency_key: key,
            },
            Groups::Remove { group, members } => Operation::RemoveGroupMembers {
                group_id: group,
                member_ids: members,
                idempotency_key: key,
            },
            Groups::Owners { command } => match command {
                GroupOwners::Add { group, members } => Operation::AddGroupOwners {
                    group_id: group,
                    member_ids: members,
                    idempotency_key: key,
                },
                GroupOwners::Remove { group, members } => Operation::RemoveGroupOwners {
                    group_id: group,
                    member_ids: members,
                    idempotency_key: key,
                },
            },
            Groups::Invitations { for_account } => Operation::ListInvitations { for_account },
            Groups::Accept { group } => Operation::AcceptInvitation { group_id: group },
            Groups::Decline { group, for_account } => Operation::DeclineInvitation {
                group_id: group,
                for_account,
            },
            Groups::Leave { group } => Operation::LeaveGroup { group_id: group },
        },
        Command::Allow { command } => match command {
            Allow::List { for_account } => Operation::GetAllowList { for_account },
            Allow::Add {
                accounts,
                for_account,
            } => Operation::Allow {
                account_ids: accounts,
                for_account,
            },
            Allow::Remove {
                accounts,
                for_account,
            } => Operation::Disallow {
                account_ids: accounts,
                for_account,
            },
        },
        Command::Conversations { command } => match command {
            Conversations::List { page, for_account } => Operation::ListConversations {
                page: page.page(),
                for_account,
            },
            Conversations::Show {
                conversation,
                for_account,
            } => Operation::GetConversation {
                conversation_id: conversation,
                for_account,
            },
            Conversations::Create { participants } => Operation::CreateConversation {
                participant_ids: participants,
                idempotency_key: key,
            },
        },
        Command::Messages { command } => match command {
            Messages::List {
                conversation,
                page,
                include_bundled_members,
            } => Operation::ListMessages {
                conversation_id: conversation,
                page: page.page(),
                include_bundled_members,
            },
            Messages::Pinned { conversation, page } => Operation::ListPinnedMessages {
                conversation_id: conversation,
                page: page.page(),
            },
            Messages::Show {
                conversation,
                message,
            } => Operation::GetMessage {
                conversation_id: conversation,
                message_id: message,
            },
            Messages::Send {
                conversation,
                content: input,
                sticker,
                dangerously_send_long_message,
                dangerously_use_em_dash,
                dangerously_send_after_getting_ignored,
                wait,
            } => {
                queue_only = !wait && wait_seconds.is_none();
                let mut message = content(input, sticker)?;
                let actor = profile
                    .account
                    .as_ref()
                    .map(runtime::store::ProfileAccount::actor)
                    .context("the profile has no signed-in account")?;
                if em_dash::replace(&actor, &mut message, dangerously_use_em_dash) {
                    eprintln!("{}", em_dash::NOTICE);
                }
                message_length::within_limit(&message)?;
                if let Some(spoken) = &message.speech {
                    speech::print_notes(&spoken.script);
                    speech::check_spoken_send(
                        &LocalRuntime::from_environment()?,
                        &profile.base_url,
                        spoken.voice.as_deref(),
                    )
                    .await?;
                }
                if message_length::needs_check(&actor, &message) {
                    let session = runtime::store::session_key(name);
                    let (config, fresh) = store::fresh_profile(&session).await?;
                    long_message_override = message_length::check(
                        &runtime::store::client(&config, &fresh)?,
                        &actor,
                        &conversation,
                        &message,
                        dangerously_send_long_message,
                    )
                    .await?;
                }
                if actor.actor_type == ActorType::Silicon && !dangerously_send_after_getting_ignored
                {
                    let local = LocalRuntime::from_environment()?;
                    ignored::check(&local, &profile, &conversation).await?;
                }
                Operation::send_message(conversation, message, key)
            }
            Messages::Edit {
                conversation,
                message,
                content: input,
            } => {
                // Edits keep the documented exemption from the 140-character and em-dash rules;
                // a spoken edit's cues and voice are still checked before it is queued.
                let content = content(input, None)?;
                message_length::within_limit(&content)?;
                if let Some(spoken) = &content.speech {
                    speech::print_notes(&spoken.script);
                    speech::check_spoken_send(
                        &LocalRuntime::from_environment()?,
                        &profile.base_url,
                        spoken.voice.as_deref(),
                    )
                    .await?;
                }
                Operation::edit_message(conversation, message, content, key)
            }
            Messages::Delete {
                conversation,
                message,
            } => Operation::DeleteMessage {
                conversation_id: conversation,
                message_id: message,
                idempotency_key: key,
            },
            Messages::Pin {
                conversation,
                message,
            } => Operation::PinMessage {
                conversation_id: conversation,
                message_id: message,
                idempotency_key: key,
            },
            Messages::Unpin {
                conversation,
                message,
            } => Operation::UnpinMessage {
                conversation_id: conversation,
                message_id: message,
                idempotency_key: key,
            },
            Messages::React {
                conversation,
                message,
                emoji,
                image_url,
                replace,
            } => Operation::React {
                conversation_id: conversation,
                message_id: message,
                emoji,
                image_url,
                replace,
            },
            Messages::Unreact {
                conversation,
                message,
                emoji,
            } => Operation::Unreact {
                conversation_id: conversation,
                message_id: message,
                emoji,
            },
            Messages::Listen { .. }
            | Messages::Transcribe { .. }
            | Messages::ResetIgnoreCounter { .. } => {
                bail!(
                    "dm messages listen, transcribe and reset-ignore-counter do not use the relay"
                )
            }
        },
        Command::Receipts { command } => {
            let (conversation, message, up_to, status) = match command {
                Receipts::Delivered {
                    conversation,
                    message,
                    up_to,
                } => (conversation, message, up_to, ReceiptStatus::Delivered),
                Receipts::Read {
                    conversation,
                    message,
                    up_to,
                } => (conversation, message, up_to, ReceiptStatus::Read),
            };
            match (message, up_to) {
                (_, Some(up_to)) => Operation::ReceiptsUpTo {
                    conversation_id: conversation,
                    up_to,
                    status,
                },
                (Some(message), None) => Operation::Receipt {
                    conversation_id: conversation,
                    message_id: message,
                    status,
                    device_id: profile.device_id.clone(),
                },
                (None, None) => bail!("name the message, or every message up to one with --up-to"),
            }
        }
        Command::Voices { command } => {
            // Your own voice is addressed by your permanent uuid: ids can be renamed.
            let own = || {
                profile
                    .account
                    .as_ref()
                    .map(|account| account.uuid.clone())
                    .context("the profile has no signed-in account")
            };
            match command {
                Voices::Show { account } => Operation::GetVoice {
                    account: account.map_or_else(own, Ok)?,
                },
                Voices::Set { voice, for_account } => Operation::SetVoice {
                    account: for_account.map_or_else(own, Ok)?,
                    voice: speech::voice_key(&voice),
                    idempotency_key: key,
                },
                Voices::Reset { for_account } => Operation::ResetVoice {
                    account: for_account.map_or_else(own, Ok)?,
                },
                Voices::List | Voices::Preview { .. } => {
                    bail!("dm voices list and preview do not use the relay")
                }
            }
        }
        Command::Drafts { command } => match command {
            Drafts::Get { conversation } => Operation::GetDraft {
                conversation_id: conversation,
            },
            Drafts::Put {
                conversation,
                data,
                version,
            } => {
                let draft = read_json(
                    &data,
                    "a draft",
                    "Send a DraftInput: {\"message_content\":\"text\"} plus any of attachments, voice, voice_transcript, gif, metadata and reply_to_message_id (dm drafts put --help).",
                )?;
                message_length::draft_within_limit(&draft)?;
                Operation::PutDraft {
                    conversation_id: conversation,
                    draft,
                    version,
                }
            }
            Drafts::Delete { conversation } => Operation::DeleteDraft {
                conversation_id: conversation,
            },
        },
        Command::Bundles { command } => match command {
            Bundles::Create { conversation, data } => {
                let bundle: models::BundleCreate = read_json(
                    &data,
                    "a bundle",
                    "Send {\"message_ids\":[\"001\",\"002\"],\"display_message\":{\"message\":\"Checklist: two of three done\"}}: 1 to 100 codes of your own messages, and the message shown in their place (any message content). dm bundles create --help has an example.",
                )?;
                message_length::within_limit(&bundle.display_message)?;
                Operation::CreateBundle {
                    conversation_id: conversation,
                    bundle,
                    idempotency_key: key,
                }
            }
            Bundles::Show {
                conversation,
                bundle,
            } => Operation::GetBundle {
                conversation_id: conversation,
                bundle_id: bundle,
            },
        },
        Command::Presence { command } => match command {
            PresenceCommands::Get {
                actor_id,
                conversation: None,
                for_account: None,
            } => Operation::GetPresence { actor_id },
            PresenceCommands::Get {
                actor_id,
                conversation,
                for_account,
            } => Operation::GetScopedPresence {
                actor_id,
                conversation_id: conversation,
                for_account,
            },
            PresenceCommands::Set {
                activity: value,
                conversation: None,
            } => Operation::SetPresence {
                activity: activity(value),
            },
            PresenceCommands::Set {
                activity: value,
                conversation: Some(conversation_id),
            } => Operation::SetScopedPresence {
                activity: activity(value),
                conversation_id,
            },
        },
        Command::Gifs { command } => match command {
            Gifs::Trending => Operation::TrendingGifs,
            Gifs::Search { query } => Operation::SearchGifs { query },
            Gifs::Recent => Operation::RecentGifs,
        },
        Command::Stickers { command } => match command {
            Stickers::List => Operation::ListStickerPacks,
            Stickers::Store {
                query,
                mine,
                limit,
                offset,
            } => Operation::ListStickerStore {
                query,
                mine,
                limit,
                offset,
            },
            Stickers::Show { pack } => Operation::GetStickerPack { pack_id: pack },
            Stickers::Add { pack } => Operation::AddStickerPack { pack_id: pack },
            Stickers::Remove { pack } => Operation::RemoveStickerPack { pack_id: pack },
            Stickers::Create {
                name,
                description,
                stickers,
                publish,
            } => Operation::CreateStickerPack {
                name,
                description,
                published: publish,
                stickers: stickers
                    .iter()
                    .map(|sticker| sticker_input(sticker))
                    .collect(),
                idempotency_key: key,
            },
            Stickers::Edit {
                pack,
                name,
                description,
                publish,
                unpublish,
            } => Operation::UpdateStickerPack {
                pack_id: pack,
                name,
                description,
                published: publish.then_some(true).or(unpublish.then_some(false)),
            },
            Stickers::Delete { pack } => Operation::DeleteStickerPack { pack_id: pack },
            Stickers::AddSticker {
                pack,
                image_url,
                emoji,
            } => Operation::AddSticker {
                pack_id: pack,
                sticker: models::StickerInput { image_url, emoji },
            },
            Stickers::RemoveSticker { pack, sticker } => Operation::RemoveSticker {
                pack_id: pack,
                sticker_id: sticker,
            },
        },
        Command::Emojis { command } => match command {
            Emojis::List => Operation::ListCustomEmoji,
            Emojis::Add { name, image_url } => Operation::AddCustomEmoji { name, image_url },
            Emojis::Remove { name } => Operation::RemoveCustomEmoji { name },
        },
        _ => bail!("unsupported command"),
    };
    let result = if queue_only {
        queue(name, operation).await?
    } else {
        execute(name, operation, wait_seconds.unwrap_or(30)).await?
    };
    // The warning reports a delivered message, so a send that is only
    // queued (the default) prints it when waited for with --wait.
    if message_length::sent_warning(long_message_override, &result) {
        eprintln!("{}", message_length::SENT_WARNING);
    }
    Ok(result)
}

/// Durably queues a send and returns without waiting for DM's service. The
/// relay starts it immediately when running, or as soon as it attaches this
/// home; the message is in the Waiting state until the service accepts it.
async fn queue(profile: &str, request: Operation) -> Result<Value> {
    let request = RelayRequest::new(profile, request);
    let starter = runtime::DaemonCommand {
        executable: std::env::current_exe()?,
        arguments: vec!["daemon".into(), "start".into()],
    };
    let ack = match LocalRuntime::from_environment()?
        .submit_or_queue(&request, &starter)
        .await
    {
        Ok(ack) => ack,
        // Nothing was queued; use the relay's full submission path.
        Err(_) => return execute(profile, request.request, 0).await,
    };
    let request_id = ack.request_id;
    let envelope = ack.request.clone();
    Ok(json!({
        "acknowledgement": acknowledgement_value(ack),
        "response": {
            "request_id": request_id,
            "state": "pending",
            "request": envelope,
            "result": null,
            "error": null,
        },
        "message_state": "waiting",
        "next": format!("dm relay result {request_id}  (or send with --wait for the message code)"),
    }))
}

async fn execute(profile: &str, request: Operation, wait: u64) -> Result<Value> {
    daemon::start(None).await?;
    let request = RelayRequest::new(profile, request);
    let relay = store::relay(&store::load()?)?;
    let ack = relay.submit(&request).await?;
    let request_id = request.request_id;
    drop(request);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(wait);
    let mut lightweight_status = true;
    loop {
        let result = if lightweight_status {
            match relay.request_status(request_id).await {
                Ok(status)
                    if status.state == "pending" && tokio::time::Instant::now() < deadline =>
                {
                    None
                }
                Ok(_) => Some(relay.result(request_id).await?),
                // An older already-running daemon has no status route. Keep
                // its original full-result polling behavior until restarted.
                Err(silicon_dm_client::Error::Api { status: 404, .. }) => {
                    lightweight_status = false;
                    Some(relay.result(request_id).await?)
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            Some(relay.result(request_id).await?)
        };
        if let Some(result) = result
            && (result.state != "pending" || tokio::time::Instant::now() >= deadline)
        {
            if result.state == "pending" {
                // Say why it is still waiting when an attempt failed (signed out, the
                // service unreachable…), so nobody has to inspect it to find out.
                match result
                    .error
                    .as_ref()
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                {
                    Some(reason) => eprintln!(
                        "Request remains durably queued; its last attempt: {reason} Inspect: dm relay result {request_id}"
                    ),
                    None => eprintln!(
                        "Request remains durably queued. Inspect: dm relay result {request_id}"
                    ),
                }
            }
            let failed = result.state == "failed";
            let mut value = serde_json::Map::new();
            if !failed && result.error.is_none() {
                value.insert("acknowledgement".into(), acknowledgement_value(ack));
            }
            value.insert("response".into(), relay_result_value(result));
            let value = Value::Object(value);
            if failed {
                return Err(OperationFailed(value).into());
            }
            return Ok(value);
        }
        // Loopback status reads are cheap; poll finely so a completed request
        // is reported within milliseconds rather than on a coarse tick.
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Reads the JSON of `what` (a message, a bundle, a draft…) from a --data file or standard
/// input ('-'); `hint` says what the JSON looks like. Problems are `invalid_input` (exit 2),
/// before anything is queued.
fn read_json<T: DeserializeOwned>(path: &Path, what: &str, hint: &str) -> Result<T> {
    let source = if path == Path::new("-") {
        "standard input".to_owned()
    } else {
        path.display().to_string()
    };
    let mut body = String::new();
    let read = if path == Path::new("-") {
        std::io::stdin().read_to_string(&mut body).map(|_| ())
    } else {
        std::fs::read_to_string(path).map(|text| body = text)
    };
    if let Err(error) = read {
        return Err(output::Refusal::input(
            format!("dm cannot read {what} from {source}: {error}."),
            "Check the path (--data FILE, or --data - with the JSON on standard input); nothing was queued.",
        )
        .into());
    }
    if body.trim().is_empty() {
        return Err(output::Refusal::input(
            format!("{source} is empty, and dm needs {what} in JSON there."),
            hint,
        )
        .into());
    }
    serde_json::from_str(&body).map_err(|error| {
        output::Refusal::input(
            format!("The JSON in {source} is not {what} DM takes: {error}."),
            hint,
        )
        .into()
    })
}

/// Reads a secret from a file, or standard input for '-' (hidden when typed on a terminal),
/// trimmed; it may be empty.
pub fn read_secret(path: &Path, prompt: &str) -> Result<String> {
    let value = if path == Path::new("-") {
        if std::io::stdin().is_terminal() {
            rpassword::prompt_password(prompt)?
        } else {
            let mut value = String::new();
            std::io::stdin().read_to_string(&mut value)?;
            value
        }
    } else {
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
    };
    // An empty value is the caller's to explain (dm login says which step printed nothing).
    Ok(value.trim().to_owned())
}

/// The standard-input path, for `--slt-stdin`.
pub fn stdin_path() -> PathBuf {
    PathBuf::from("-")
}

#[cfg(test)]
mod command_tests;
