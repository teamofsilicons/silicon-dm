//! Silicon DM schema migrations and cutover operator commands.

use std::process::ExitCode;

fn main() -> ExitCode {
    silicon_dm::programs::migrate(std::env::args_os().skip(1).collect())
}
