#[path = "../../../../../tests/support/pty.rs"]
mod common;
pub use common::*;
use std::process::Command;

impl Terminal {
    pub fn command(&self, fixture: &str) -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", fixture, "--ignored", "--nocapture"])
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "")
            .env_remove("NO_COLOR")
            .env("COLUMNS", "80")
            .env("LINES", "24")
            .stdin(self.slave.try_clone().unwrap());
        cmd
    }
}
