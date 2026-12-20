//! The control requests every socket server answers, whatever its kind: `ping` (its health: process id and
//! fingerprint, the ready check of 06.114) and `stop`. One JSON object per line; a server whose own protocol is
//! framed otherwise (the hub's LSP) tells a control line by its first byte, `{`.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::CallError;
use crate::server::Fingerprint;

/// A control request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Control {
    /// Health.
    Ping,
    /// Stop; answered once the server's children have exited.
    Stop,
}

/// What every server says of itself in its `ping` answer's `status` (other fields are the kind's own).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    /// Its process id.
    pub pid: u32,
    /// What it runs with.
    pub fingerprint: Fingerprint,
    /// What its supervision said for the person since it started (06.118): `forge status` shows it.
    #[serde(default)]
    pub notes: Vec<forge_core::output::Note>,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    status: Option<Health>,
    #[serde(default)]
    error: Option<String>,
}

/// The server's health on `addr`.
pub fn ping(addr: &Path, wait: Duration) -> Result<Health, CallError> {
    let a: Answer = crate::socket::call(addr, &Control::Ping, wait)?;
    match (a.status, a.error) {
        (Some(h), _) => Ok(h),
        (None, Some(e)) => Err(CallError::Unreadable(e)),
        (None, None) => Err(CallError::Unreadable("a ping answer without a status".to_owned())),
    }
}

/// Asks the server on `addr` to stop, then waits up to `gone` for its socket to go away.
pub fn stop(addr: &Path, wait: Duration, gone: Duration, poll: Duration) -> Result<(), CallError> {
    let _: serde_json::Value = crate::socket::call(addr, &Control::Stop, wait)?;
    wait_gone(addr, gone, poll);
    Ok(())
}

/// Waits up to `gone` for the socket `addr` to go away.
pub(crate) fn wait_gone(addr: &Path, gone: Duration, poll: Duration) {
    let until = std::time::Instant::now() + gone;
    while addr.exists() && std::time::Instant::now() < until {
        std::thread::sleep(poll);
    }
}
