//! An MCP client of a Forge command (`forge serve mcp <server>`): one JSON message per line on its stdin, one per
//! line read from its stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::Value;

use crate::process::end;
use crate::run::Forge;

/// The server side of a running MCP client. Ended when dropped.
pub struct Mcp {
    child: Child,
    input: ChildStdin,
    messages: Receiver<Value>,
}

impl Forge<'_> {
    /// Starts the command as an MCP server for the test to speak to.
    pub fn mcp(self) -> Mcp {
        let (mut cmd, shown, _) = self.into_command();
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let msg = serde_json::from_str(&line).unwrap_or(Value::String(line));
                if tx.send(msg).is_err() {
                    return;
                }
            }
        });
        Mcp { child, input, messages }
    }
}

impl Mcp {
    /// Sends one message.
    #[track_caller]
    pub fn send(&mut self, message: &Value) {
        writeln!(self.input, "{message}").expect("the server reads its stdin");
    }

    /// The next message, waited for up to `secs`.
    #[track_caller]
    pub fn next(&mut self, secs: u64) -> Value {
        let wait = Duration::from_secs(secs);
        self.messages.recv_timeout(wait).unwrap_or_else(|e| panic!("no message within {secs} s: {e}"))
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        end(&mut self.child);
    }
}
