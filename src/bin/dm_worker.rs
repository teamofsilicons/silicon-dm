//! Silicon DM durable delivery worker process.

use std::process::ExitCode;

fn main() -> ExitCode {
    silicon_dm::programs::worker()
}
