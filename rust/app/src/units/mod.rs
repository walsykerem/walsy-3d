//! Command handlers.

use std::process::ExitCode;

mod scripts;

pub fn dispatch() -> ExitCode {
    scripts::run()
}
