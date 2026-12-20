//! The type service (spec 06, "The type service"): one per repository, on its socket, keeping each unit's servers
//! running (one instance per server and folder, shared by the units that run it alike) and answering code questions
//! through each language's `type-service` code (pack code on the SDK).
//!
//! - [`config`]: what a unit's servers run with, prepared the same way by its starters and by the service itself,
//!   so they agree on its fingerprint.
//! - [`service`]: the server (`forge serve types`).
//! - [`client`]: the questions others ask it (forge-check, forge-hooks, `forge types`), with typed errors.
//! - This module: the wire of 06 Formats, "Type service requests" (one JSON object per line).

pub mod client;
pub mod config;
mod diag;
pub mod running;
pub mod service;

use std::collections::BTreeMap;
use std::path::PathBuf;

use forge_sdk::types::{Asked, DiagFile, Diagnostic, Match, ServedFile, Verdict};
use serde::{Deserialize, Serialize};

use crate::server::Fingerprint;

pub use diag::added;

/// A request for a unit (06 Formats, 06.124): `unit` absent is the root, except that a `ping` without one asks the
/// service's own status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Addressed {
    /// The unit, repository-relative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The request.
    #[serde(flatten)]
    pub request: Request,
}

/// A request (06 Formats).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    /// Health and status.
    Ping,
    /// The unit prepared, again when its fingerprint is another than `fingerprint` (06.124).
    Load {
        /// The fingerprint its starter prepared it with; absent: prepared only when it is not yet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fingerprint: Option<Fingerprint>,
    },
    /// A session uses the service.
    Register {
        /// The session.
        session: String,
        /// Whether it uses it only while this connection stays open (a check's, 06.126): it leaves when it closes.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        held: bool,
    },
    /// A session left (06.129).
    Unregister {
        /// The session.
        session: String,
    },
    /// Files changed on disk, repository-relative (06.128).
    Changed {
        /// The files.
        paths: Vec<String>,
    },
    /// The verdict of each match of rules with a `where` (04.27).
    Types {
        /// The language (`serve.types.language`).
        lang: String,
        /// The matches.
        matches: Vec<Match>,
    },
    /// The diagnostics a change added to files, against their base copies.
    Diagnostics {
        /// The language.
        lang: String,
        /// The files.
        files: Vec<DiagFile>,
        /// Whether warnings count too (errors always do).
        #[serde(default)]
        warnings: bool,
    },
    /// The diagnostics a served operation asks (06.155), its overlay's files read as their texts (06.156).
    Served {
        /// The slot of the server: its language's, or for a server without code its tool's.
        slot: String,
        /// The server the operation names (`served.by`): the slot's must be it.
        by: String,
        /// What it asks.
        #[serde(default)]
        asked: Asked,
    },
    /// The servers stop; the next question starts them.
    Restart,
    /// The service stops; answered once its servers have exited.
    Stop,
    /// The connection becomes an LSP client of the server `language` is relayed to (06.133): answered, then
    /// `Content-Length` framed messages both ways.
    Relay {
        /// A `serve.lsp.languages` id.
        language: String,
    },
}

/// What kind of failure an answer's `error` is, for the client to type it (ARCHITECTURE.md design rule 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    /// The request could not be read (06.127).
    Unreadable,
    /// The language's server is still loading the project (06.132).
    Loading,
    /// The language's server failed or did not start.
    Failed,
    /// The service is not configured for the language.
    UnknownLanguage,
    /// The service is stopping.
    Stopping,
}

/// The service's status (`ping`, `register`, `unregister`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// Its process id.
    pub pid: u32,
    /// The repository.
    pub root: PathBuf,
    /// The unit, repository-relative.
    pub unit: String,
    /// What it runs with.
    pub fingerprint: Fingerprint,
    /// The servers running, by language: name and version (`ty 0.0.86`).
    pub servers: BTreeMap<String, String>,
    /// Languages whose server could not start (or gave up), with why.
    pub failed: BTreeMap<String, String>,
    /// Languages whose project is still loading.
    pub loading: Vec<String>,
    /// How many sessions are registered.
    pub sessions: usize,
    /// How many files' code questions it has answered since it started: an asker waits while this grows (06.162).
    #[serde(default)]
    pub answered: u64,
    /// What its supervision said for the person since it started (restarts, giving up: 06.118).
    #[serde(default)]
    pub notes: Vec<forge_core::output::Note>,
}

/// An answer (06 Formats).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Response {
    /// What went wrong, for the person (`unreadable request: …`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What kind of failure `error` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// The status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// The verdicts of a `types` request, in the matches' order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<Verdict>>,
    /// The diagnostics of a `diagnostics` request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<Vec<Diagnostic>>,
    /// The files and their diagnostics of a `served` request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub served: Option<Vec<ServedFile>>,
    /// The service is stopping (a `stop`, or the last session left).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
}

impl Response {
    pub(crate) fn failed(failure: Failure, error: impl Into<String>) -> Response {
        Response { error: Some(error.into()), failure: Some(failure), ..Response::default() }
    }
}
