//! Silicon DM API process; by its first argument also the worker and the migrations.

use std::process::ExitCode;

fn main() -> ExitCode {
    silicon_dm::programs::main()
}
