//! The `hex` binary: hands argv to [`hex::cli::run`].

use std::process::ExitCode;

fn main() -> ExitCode {
    hex::cli::run(std::env::args_os())
}
