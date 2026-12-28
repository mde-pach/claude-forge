//! An MCP client of a Forge command (`forge serve mcp <server>`): one JSON message per line on its stdin, one per
//! line read from its stdout.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::Value;

use crate::process::Piped;
use crate::run::Forge;

/// The server side of a running MCP client. Ended when dropped.
pub struct Mcp(Piped);

impl Forge<'_> {
    /// Starts the command as an MCP server for the test to speak to.
    pub fn mcp(self) -> Mcp {
        Mcp(Piped::start(self, |r| {
            let line = r.lines().next()?.ok()?;
            Some(serde_json::from_str(&line).unwrap_or(Value::String(line)))
        }))
    }
}

impl Mcp {
    /// Sends one message.
    #[track_caller]
    pub fn send(&mut self, message: &Value) {
        writeln!(self.0.input(), "{message}").expect("the server reads its stdin");
    }

    /// The next message, waited for up to `secs`.
    #[track_caller]
    pub fn next(&mut self, secs: u64) -> Value {
        let wait = Duration::from_secs(secs);
        self.0.messages.recv_timeout(wait).unwrap_or_else(|e| panic!("no message within {secs} s: {e}"))
    }
}
