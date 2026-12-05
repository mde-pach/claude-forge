//! Asking a unit's type service: what forge-check, forge-hooks and `forge types` use. Every answer is typed; a
//! failure is a [`TypesError`], never text to re-parse (PLAN §6 rule 7).

use std::path::{Path, PathBuf};

use forge_core::output::{Note, NoteKind};
use forge_sdk::types::{DiagFile, Diagnostic, Match, Verdict};
use serde_json::Value;

use super::{Failure, Request, Response, Status, Weigh};
use crate::error::CallError;
use crate::policy::Waits;
use crate::socket;

/// Why the type service gave no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TypesError {
    /// No service answers on the unit's socket.
    #[error("the type service is not running: {0}")]
    NotRunning(String),
    /// No answer in time.
    #[error("the type service gave no answer in time")]
    Timeout,
    /// No answer in time while the language is still loading (06.132).
    #[error("the type service is still loading the project")]
    Loading,
    /// The language's server failed or did not start.
    #[error("{0}")]
    Failed(String),
    /// The service declines to settle the change; the tool runs instead (06.130).
    #[error("declined: {0}")]
    Declined(String),
    /// The service is not configured for the language.
    #[error("{0}")]
    UnknownLanguage(String),
    /// The service is stopping.
    #[error("the type service is stopping")]
    Stopping,
    /// The request or the answer could not be read.
    #[error("{0}")]
    Unreadable(String),
}

impl TypesError {
    /// The note a failure gives the person (chapter 04's code questions; 06.132 says when a `Loading` is silent).
    pub fn note(&self) -> Note {
        let kind = match self {
            TypesError::NotRunning(_) | TypesError::Timeout | TypesError::Loading | TypesError::Stopping => {
                NoteKind::Machine
            }
            TypesError::Failed(_)
            | TypesError::Declined(_)
            | TypesError::UnknownLanguage(_)
            | TypesError::Unreadable(_) => NoteKind::ForgeFailure,
        };
        Note::new(kind, self.to_string())
    }
}

impl From<CallError> for TypesError {
    fn from(e: CallError) -> TypesError {
        match e {
            CallError::NotRunning(why) => TypesError::NotRunning(why),
            CallError::Timeout => TypesError::Timeout,
            CallError::Closed => TypesError::Failed("the type service closed the connection".to_owned()),
            CallError::Unreadable(why) => TypesError::Unreadable(why),
        }
    }
}

/// Whether the service keeps running after a session left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// Other sessions remain.
    Stays,
    /// That was the last session: the service stops (06.129).
    Stops,
}

/// A client of one unit's type service.
#[derive(Debug, Clone)]
pub struct TypesClient {
    socket: PathBuf,
    waits: Waits,
}

impl TypesClient {
    /// The client of the service on `socket` (a [`crate::server::Place`]'s, or what [`crate::start::Starter::ensure`]
    /// returned).
    pub fn new(socket: &Path, waits: Waits) -> TypesClient {
        TypesClient { socket: socket.to_path_buf(), waits }
    }

    /// One request and its raw answer: `forge types <op>`.
    pub fn ask(&self, req: &Request) -> Result<Response, TypesError> {
        let wait = match req {
            Request::Ping | Request::Register { .. } | Request::Unregister { .. } | Request::Changed { .. } => {
                self.waits.ping
            }
            Request::Types { .. } | Request::Diagnostics { .. } | Request::Check { .. } => self.waits.question,
            Request::Restart | Request::Stop => self.waits.question,
        };
        Ok(socket::call(&self.socket, req, wait)?)
    }

    fn checked(&self, req: &Request) -> Result<Response, TypesError> {
        let r = self.ask(req)?;
        let why = || r.error.clone().unwrap_or_default();
        match r.failure {
            None => Ok(r),
            Some(Failure::Unreadable) => Err(TypesError::Unreadable(why())),
            Some(Failure::Loading) => Err(TypesError::Loading),
            Some(Failure::Failed) => Err(TypesError::Failed(why())),
            Some(Failure::UnknownLanguage) => Err(TypesError::UnknownLanguage(why())),
            Some(Failure::Stopping) => Err(TypesError::Stopping),
        }
    }

    /// Its status.
    pub fn ping(&self) -> Result<Status, TypesError> {
        self.checked(&Request::Ping)?.status.ok_or_else(|| TypesError::Unreadable("no status".to_owned()))
    }

    /// Registers a session.
    pub fn register(&self, session: &str) -> Result<Status, TypesError> {
        let r = self.checked(&Request::Register { session: session.to_owned() })?;
        r.status.ok_or_else(|| TypesError::Unreadable("no status".to_owned()))
    }

    /// Unregisters a session (06.129).
    pub fn unregister(&self, session: &str) -> Result<Leaving, TypesError> {
        let r = self.checked(&Request::Unregister { session: session.to_owned() })?;
        Ok(if r.stopping { Leaving::Stops } else { Leaving::Stays })
    }

    /// Files changed on disk (06.128).
    pub fn changed(&self, paths: &[String]) -> Result<(), TypesError> {
        self.checked(&Request::Changed { paths: paths.to_vec() }).map(|_| ())
    }

    /// The verdict of each match. A timeout while `lang` is loading is [`TypesError::Loading`] (06.132).
    pub fn types(&self, lang: &str, matches: &[Match]) -> Result<Vec<Verdict>, TypesError> {
        let req = Request::Types { lang: lang.to_owned(), matches: matches.to_vec() };
        let verdicts = self.loading_aware(lang, &req)?.verdicts.unwrap_or_default();
        if verdicts.len() == matches.len() {
            Ok(verdicts)
        } else {
            Err(TypesError::Failed("the type service gave an incomplete answer".to_owned()))
        }
    }

    /// The diagnostics a change added to `files`.
    pub fn diagnostics(&self, lang: &str, files: &[DiagFile], weigh: Weigh) -> Result<Vec<Diagnostic>, TypesError> {
        let req = Request::Diagnostics {
            lang: lang.to_owned(),
            files: files.to_vec(),
            warnings: weigh == Weigh::ErrorsAndWarnings,
        };
        Ok(self.loading_aware(lang, &req)?.diagnostics.unwrap_or_default())
    }

    /// A settled operation's answer (06.130); [`TypesError::Declined`] when the tool must run instead.
    pub fn check(&self, lang: &str, files: &[DiagFile]) -> Result<Vec<Diagnostic>, TypesError> {
        let req = Request::Check { lang: lang.to_owned(), files: files.to_vec() };
        let r = self.loading_aware(lang, &req)?;
        match r.declined {
            Some(why) => Err(TypesError::Declined(why)),
            None => Ok(r.diagnostics.unwrap_or_default()),
        }
    }

    /// The servers stop; the next question starts them.
    pub fn restart(&self) -> Result<(), TypesError> {
        self.checked(&Request::Restart).map(|_| ())
    }

    /// Stops the service and waits for its socket to go away.
    pub fn stop(&self) -> Result<(), TypesError> {
        self.checked(&Request::Stop)?;
        let until = std::time::Instant::now() + self.waits.socket_gone;
        while self.socket.exists() && std::time::Instant::now() < until {
            std::thread::sleep(self.waits.poll);
        }
        Ok(())
    }

    fn loading_aware(&self, lang: &str, req: &Request) -> Result<Response, TypesError> {
        match self.checked(req) {
            Err(TypesError::Timeout) => {
                let loading = self.ping().is_ok_and(|s| s.loading.iter().any(|l| l == lang));
                Err(if loading { TypesError::Loading } else { TypesError::Timeout })
            }
            other => other,
        }
    }
}

/// `forge types <op>` (11): the request `op` with the fields of `fields` (a JSON object, or nothing), asked of the
/// service on `socket`; the answer as JSON.
pub fn question(client: &TypesClient, op: &str, fields: Option<&[u8]>) -> Result<Value, TypesError> {
    let mut body: serde_json::Map<String, Value> = match fields {
        Some(bytes) if !bytes.iter().all(u8::is_ascii_whitespace) => {
            serde_json::from_slice(bytes).map_err(|e| TypesError::Unreadable(format!("unreadable request: {e}")))?
        }
        _ => serde_json::Map::new(),
    };
    body.insert("op".to_owned(), Value::String(op.to_owned()));
    let req: Request = serde_json::from_value(Value::Object(body))
        .map_err(|e| TypesError::Unreadable(format!("unreadable request: {e}")))?;
    let r = client.ask(&req)?;
    serde_json::to_value(&r).map_err(|e| TypesError::Unreadable(e.to_string()))
}

/// How notes name a unit's type service.
pub fn label(unit: &str) -> String {
    if unit.is_empty() { "the type service".to_owned() } else { format!("the type service of {unit}") }
}

/// Makes sure the unit's type service runs with `config`'s fingerprint, starting it detached when none answers or
/// a stale one does (06.126: `forge check`, the Stop hook, SessionStart); then its client, and what starting it
/// said for the person. After an edit the service is only asked ([`TypesClient::new`] on the place's socket), never
/// started.
pub fn ensure(
    config: &super::config::TypesConfig,
    place: &crate::server::Place,
    starter: &crate::start::Starter<'_>,
) -> Result<(TypesClient, Vec<Note>), crate::error::ServiceError> {
    let name = crate::server::ServerName::Types { unit: config.unit.clone() };
    let running = starter.ensure(&name, place, &label(&config.unit), &config.fingerprint)?;
    Ok((TypesClient::new(&running.socket, *starter.waits), running.notes))
}
