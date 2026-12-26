//! `dm login` (device flow or short-lived token), and the offline `dm accounts --json`.
use crate::{args::LoginArgs, output};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use silicon_dm_client::{
    accounts::{
        DeviceEvent, DeviceStart, SILICON_ACCOUNTS_SIGN_IN, SILICON_SIGN_IN, normalize_accounts_url,
    },
    endpoints::{
        ACCOUNTS_BACKEND_URL_VARIABLE, DM_BACKEND_URL_VARIABLE, DM_DOCS_URL, DM_URL,
        DM_URL_VARIABLE,
    },
    runtime::{DaemonCommand, LocalRuntime, ServiceCheck, SignInTarget, store},
};

/// DM's app id at Silicon Accounts; `DM_APP_ID` selects a development app.
pub fn app_id() -> String {
    std::env::var("DM_APP_ID")
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| silicon_dm_client::APP_ID.to_owned())
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn normalized(accounts_url: String) -> String {
    normalize_accounts_url(&accounts_url).unwrap_or(accounts_url)
}

/// Where a command finds the DM service and Silicon Accounts: the environment, then the
/// addresses the profile keeps, then the production ones. (An option of `dm login` comes
/// before them all.)
pub fn addresses(profile: Option<&store::Profile>) -> (String, String) {
    let api_url = variable(DM_BACKEND_URL_VARIABLE)
        .or_else(|| profile.map(|saved| saved.base_url.clone()))
        .unwrap_or_else(|| store::DEFAULT_API_URL.to_owned());
    let accounts_url = variable(ACCOUNTS_BACKEND_URL_VARIABLE)
        .or_else(|| profile.map(|saved| saved.accounts_url.clone()))
        .unwrap_or_else(|| store::DEFAULT_ACCOUNTS_URL.to_owned());
    (
        api_url.trim_end_matches('/').to_owned(),
        normalized(accounts_url),
    )
}

/// Refuses a stored sign-in when the environment names another address than the one it was
/// made at: a token is never sent anywhere else.
pub fn check_addresses(profile: &store::Profile) -> Result<()> {
    let (api_url, accounts_url) = addresses(Some(profile));
    let (made_at, now, name) = if api_url != profile.base_url.trim_end_matches('/') {
        (&profile.base_url, api_url, DM_BACKEND_URL_VARIABLE)
    } else if accounts_url != normalized(profile.accounts_url.clone()) {
        (
            &profile.accounts_url,
            accounts_url,
            ACCOUNTS_BACKEND_URL_VARIABLE,
        )
    } else {
        return Ok(());
    };
    Err(store::SessionError {
        code: "sign_in_bound_elsewhere",
        message: format!(
            "The DM profile `{}` is signed in at {made_at}, and {name} now names {now}; a sign-in is never used at another address.",
            profile.name
        ),
        hint: format!(
            "Unset {name} to keep using this sign-in, or sign in there. {}",
            store::sign_in_hint(&profile.name)
        ),
    }
    .into())
}

/// `dm accounts --json`: how DM signs in. Offline: reads only the environment and the
/// addresses the profile keeps, writes nothing, never fails.
pub fn accounts_json(profile: Option<&store::Profile>) -> Value {
    let app_id = app_id();
    let (api_url, accounts_url) = addresses(profile);
    json!({
        "app_id": app_id,
        "client_id": app_id,
        "accounts_url": accounts_url,
        "api_url": api_url,
        "version": env!("CARGO_PKG_VERSION"),
        "contract_version": silicon_dm_client::CONTRACT_VERSION,
        "device_flow": true,
        "public_client": true,
        "sign_in": {
            "carbon": "dm login",
            "silicon": SILICON_SIGN_IN,
            // Before the first short-lived token: a Silicon signs in to Silicon Accounts.
            "silicon_accounts_first": SILICON_ACCOUNTS_SIGN_IN,
            "silicon_accounts_status": "silicon-accounts login status --json",
        },
        "status": "dm login status --json",
        "install": "silicon-apps install dm",
        "website_url": variable(DM_URL_VARIABLE).unwrap_or_else(|| DM_URL.to_owned()),
        "docs_url": DM_DOCS_URL,
        "repository_url": "https://github.com/teamofsilicons/silicon-dm",
        "package_url": "https://crates.io/crates/silicon-dm-client",
    })
}

/// `dm CLI on <host>`, from the system host name (no subprocess).
fn default_label() -> String {
    let host = std::env::var("HOSTNAME")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(host_name)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    match host {
        Some(host) => format!("dm CLI on {host}"),
        None => "dm CLI".to_owned(),
    }
}
#[cfg(unix)]
fn host_name() -> Option<String> {
    let mut buffer = [0_u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname NUL-terminates on success.
    let status = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
    String::from_utf8(buffer[..end].to_vec()).ok()
}
#[cfg(not(unix))]
fn host_name() -> Option<String> {
    None
}

fn open_in_browser(url: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        std::process::Command::new("xdg-open")
    };
    command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

fn announce(start: &DeviceStart, compact: bool) -> Result<()> {
    if compact {
        output::print_line(&json!({
            "event": "device_code",
            "user_code": start.user_code,
            "verification_uri": start.verification_uri,
            "verification_uri_complete": start.verification_uri_complete,
            "expires_in": start.expires_in,
            "interval": start.interval,
        }))?;
    } else {
        let page = start
            .verification_uri_complete
            .as_deref()
            .unwrap_or(&start.verification_uri);
        eprintln!(
            "To sign in to DM, open\n  {page}\nand approve the code {} (it expires in {} minutes). Waiting for approval…",
            start.user_code,
            start.expires_in.clamp(60, 600) / 60
        );
    }
    Ok(())
}

/// The short-lived token from whichever input the command named; never echoed.
fn short_lived_token(args: &LoginArgs) -> Result<Option<String>> {
    const PROMPT: &str = "Short-lived token for dm (hidden): ";
    let (token, source) = if let Some(token) = args.slt.as_ref().or(args.slt_option.as_ref()) {
        (token.trim().to_owned(), "The short-lived token given")
    } else if args.slt_stdin {
        (
            crate::read_secret(&crate::stdin_path(), PROMPT)?,
            "Standard input",
        )
    } else if let Some(path) = &args.token_file {
        (crate::read_secret(path, PROMPT)?, "The token file")
    } else {
        return Ok(None);
    };
    if token.is_empty() {
        return Err(no_token(source).into());
    }
    Ok(Some(token))
}

/// `slt_missing`: the token was empty, which in a pipe means the command before it printed
/// none. For a Silicon that is almost always the step it skipped: signing in to Silicon
/// Accounts (without a session, `silicon-accounts login --app dm` starts a Carbon's device
/// sign-in instead, which nobody approves).
fn no_token(source: &str) -> output::Refusal {
    output::Refusal {
        code: "slt_missing",
        message: format!(
            "{source} held no short-lived token, so dm could not sign in: the command before the pipe printed none (it failed, or waited for a sign-in that never came)."
        ),
        hint: format!(
            "A Silicon signs in to Silicon Accounts first, once, with its si:id and STK: {SILICON_ACCOUNTS_SIGN_IN} (silicon-accounts login status --json says whether it is). Then: {SILICON_SIGN_IN}. A Carbon runs dm login instead."
        ),
        exit: 1,
    }
}

/// `dm login`: signs the profile in and starts the relay.
pub async fn login(
    local: &LocalRuntime,
    profile: &str,
    args: LoginArgs,
    compact: bool,
) -> Result<Value> {
    let config = local.store().load()?;
    let (api_url, accounts_url) = addresses(config.profiles.get(&store::session_key(profile)));
    let target = SignInTarget::new(
        profile,
        args.dm_backend_url.as_deref().unwrap_or(&api_url),
        args.accounts_backend_url
            .as_deref()
            .unwrap_or(&accounts_url),
        &app_id(),
    )?;
    // Read the token before any network call, so an empty input fails without spending anything.
    let slt = short_lived_token(&args)?;
    match LocalRuntime::check_service(&target).await? {
        ServiceCheck::Matches(_) => {}
        ServiceCheck::Unreachable(why) => eprintln!(
            "The DM service at {} could not be asked which Silicon Accounts it trusts ({why}); signing in anyway.",
            target.api_url
        ),
    }
    let client = local.public_client(&target)?;
    let (session, method) = match slt {
        Some(slt) => (client.exchange_slt(&slt).await?, "slt"),
        None => {
            let label = args.label.clone().unwrap_or_else(default_label);
            let start = client.start_device(Some(&label)).await?;
            announce(&start, compact)?;
            if args.open {
                let page = start
                    .verification_uri_complete
                    .as_deref()
                    .unwrap_or(&start.verification_uri);
                if !open_in_browser(page) {
                    eprintln!("Could not open a browser; open the page above yourself.");
                }
            }
            let session = client
                .wait_for_device(&start, |event| match event {
                    DeviceEvent::SlowDown { interval } => {
                        if compact {
                            let _ = output::print_line(&json!({"event":"slow_down","interval":interval}));
                        } else {
                            eprintln!("Silicon Accounts asked dm to check less often (every {interval} s).");
                        }
                    }
                    DeviceEvent::Retrying { message } => {
                        eprintln!("{message} Still waiting for approval…");
                    }
                })
                .await?;
            (session, "device")
        }
    };
    let launch = DaemonCommand {
        executable: std::env::current_exe()
            .context("cannot locate the dm executable to start its relay")?,
        arguments: vec!["daemon".into(), "run".into()],
    };
    let result = local
        .save_sign_in(&target, &session, method, &launch)
        .await?;
    if !compact {
        eprintln!(
            "Signed in to DM as {} ({}). NEXT: dm conversations list; dm inbox --watch to receive.",
            result["id"].as_str().unwrap_or("?"),
            result["kind"].as_str().unwrap_or("?")
        );
    }
    Ok(result)
}
