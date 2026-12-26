//! The programs DM runs as: the API, the delivery worker and the migrations. Each has a binary
//! of its own (`dm-api`, `dm-worker`, `dm-migrate`), and a container image holds only `dm-api`,
//! which is every one of them by its first argument.

use std::{ffi::OsString, future::Future, path::PathBuf, process::ExitCode};

const USAGE: &str = "\
Silicon DM's service.

USAGE:
    dm-api [serve]          Serve the API, with the delivery worker inside.
    dm-api worker           Run only the delivery worker.
    dm-api migrate [...]    Prepare the database (dm-api migrate --help).
    dm-api --help

Settings come from the environment; .env.example lists them all.
";

const MIGRATE_USAGE: &str = "\
dm-migrate: Silicon DM database migrations and Silicon Accounts cutover commands.

USAGE:
    dm-migrate                                   Apply the embedded schema migrations, and set the
                                                 rights of the user DM_RUNTIME_DATABASE_ROLE names.
    dm-migrate link-identities --file <mapping.csv> [--dry-run] [--offline] [--force-relink]
                                                 Re-key IAM-era identities (c:handle, si:handle) to
                                                 Silicon Accounts uuids in one transaction.
    dm-migrate draft-identity-mapping --out <mapping.csv>
                                                 Draft a mapping by looking every IAM-era id up in
                                                 Silicon Accounts. Never applies anything.
    dm-migrate --help

link-identities:
    The mapping file has the header `iam_principal_id,accounts_uuid`; the first column is the
    IAM public id DM stored (c:saket, si:cos) or an IAM principal UUID. Every uuid is checked
    with Silicon Accounts (SILICON_ACCOUNTS_BACKEND_URL, DM_APP_ID, DM_APP_SECRET) unless
    --offline. Each run is recorded in dm.identity_links / dm.identity_link_runs; running it
    again with a corrected mapping re-points links (before cutover). --dry-run reports and
    rolls back. Prints the JSON report on stdout.

Environment: DM_MIGRATOR_DATABASE_URL, else DM_DATABASE_URL (the role that owns the tables),
DM_RUNTIME_DATABASE_ROLE (unset: rights are left alone), DM_ENVIRONMENT, DM_LOG_FILTER.
";

/// `dm-api`: what its arguments name, the API without any.
#[must_use = "the exit code says whether the program worked"]
pub fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let command = arguments.next();
    let rest: Vec<OsString> = arguments.collect();
    match command.as_ref().map(|command| command.to_string_lossy()) {
        None => api(),
        Some(command) => match (&*command, rest.is_empty()) {
            ("serve", true) => api(),
            ("worker", true) => worker(),
            ("migrate", _) => migrate(rest),
            ("--help" | "-h" | "help", true) => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
            (other, _) => {
                eprintln!("dm-api does not know `{other}` with these arguments.\n\n{USAGE}");
                ExitCode::from(2)
            }
        },
    }
}

/// Serves the HTTP API.
#[must_use = "the exit code says whether the program worked"]
pub fn api() -> ExitCode {
    run(serve())
}

/// Runs the durable delivery worker.
#[must_use = "the exit code says whether the program worked"]
pub fn worker() -> ExitCode {
    run(deliver())
}

/// Applies the schema migrations, or runs an operator command, by its arguments.
#[must_use = "the exit code says whether the program worked"]
pub fn migrate(arguments: Vec<OsString>) -> ExitCode {
    let arguments = arguments
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    run(prepare(arguments))
}

/// Runs a program to its end. A `.env` file in the working directory counts as environment.
fn run(program: impl Future<Output = ExitCode>) -> ExitCode {
    dotenvy::dotenv().ok();
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    match crate::config::runtime_threads() {
        Ok(Some(threads)) => {
            runtime.worker_threads(threads.get());
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("DM configuration is invalid: {error}");
            return ExitCode::FAILURE;
        }
    }
    match runtime.enable_all().build() {
        Ok(runtime) => runtime.block_on(program),
        Err(error) => {
            eprintln!("DM could not start its runtime: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> ExitCode {
    let settings = match crate::Settings::from_env() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("DM API configuration is invalid: {error}");
            return ExitCode::FAILURE;
        }
    };
    if crate::logging::init(settings.environment, &settings.log_filter).is_err() {
        eprintln!("DM API logging initialization failed");
        return ExitCode::FAILURE;
    }
    match Box::pin(crate::bootstrap::run_api(settings)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "DM API process failed");
            ExitCode::FAILURE
        }
    }
}

async fn deliver() -> ExitCode {
    let settings = match crate::Settings::from_env() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("DM worker configuration is invalid: {error}");
            return ExitCode::FAILURE;
        }
    };
    if crate::logging::init(settings.environment, &settings.log_filter).is_err() {
        eprintln!("DM worker logging initialization failed");
        return ExitCode::FAILURE;
    }
    match Box::pin(crate::bootstrap::run_worker(settings)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "DM delivery worker failed");
            ExitCode::FAILURE
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "the operator commands and their arguments stay together"
)]
async fn prepare(arguments: Vec<String>) -> ExitCode {
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        print!("{MIGRATE_USAGE}");
        return ExitCode::SUCCESS;
    }
    let settings = match crate::config::MigrationSettings::from_env() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("DM migration configuration is invalid: {error}");
            return ExitCode::FAILURE;
        }
    };
    if crate::logging::init(settings.environment, &settings.log_filter).is_err() {
        eprintln!("DM migration logging initialization failed");
        return ExitCode::FAILURE;
    }
    match arguments.first().map(String::as_str) {
        None => match crate::bootstrap::run_migrations(settings).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                // The whole chain: "internal server error" alone tells an operator nothing.
                let cause = causes(&error);
                tracing::error!(error = %error, cause = %cause, "DM migration failed");
                eprintln!("DM migration failed: {cause}");
                ExitCode::FAILURE
            }
        },
        Some("link-identities") => {
            let mut link = crate::operator::LinkArguments::default();
            let mut rest = arguments.iter().skip(1);
            while let Some(argument) = rest.next() {
                match argument.as_str() {
                    "--file" => match rest.next() {
                        Some(path) => link.file = PathBuf::from(path),
                        None => return usage_error("--file needs a path"),
                    },
                    "--dry-run" => link.dry_run = true,
                    "--offline" => link.offline = true,
                    "--force-relink" => link.force_relink = true,
                    other => return usage_error(&format!("unknown argument `{other}`")),
                }
            }
            if link.file.as_os_str().is_empty() {
                return usage_error("link-identities needs --file <mapping.csv>");
            }
            match crate::operator::link(&settings, &link).await {
                Ok(report) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_default()
                    );
                    eprintln!(
                        "{}: {} linked, {} re-pointed, {} unchanged, {} IAM-era ids still unmapped, {} conversations superseded",
                        if report.dry_run {
                            "dry run (rolled back)"
                        } else {
                            "applied"
                        },
                        report.linked.len(),
                        report.relinked.len(),
                        report.unchanged.len(),
                        report.unmatched.len(),
                        report.superseded
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("link-identities failed, nothing was changed: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("draft-identity-mapping") => {
            let out = match (arguments.get(1).map(String::as_str), arguments.get(2)) {
                (Some("--out"), Some(path)) => PathBuf::from(path),
                _ => return usage_error("draft-identity-mapping needs --out <mapping.csv>"),
            };
            match crate::operator::draft_mapping(&settings, &out).await {
                Ok(summary) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&summary).unwrap_or_default()
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("draft-identity-mapping failed: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some(other) => usage_error(&format!("unknown command `{other}`")),
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("dm-migrate: {message}\n\n{MIGRATE_USAGE}");
    ExitCode::from(2)
}

/// An error and its sources, outermost first ("database migration failed: while executing
/// migration 43: error returned from database: canceling statement due to statement timeout").
/// DM's errors never carry the database URL or its password.
fn causes(error: &crate::AppError) -> String {
    let mut words = vec![error.to_string()];
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        let text = cause.to_string();
        if words.last() != Some(&text) {
            words.push(text);
        }
        source = cause.source();
    }
    if words.len() > 1 && words[0] == "internal server error" {
        words.remove(0);
    }
    words.join(": ")
}
