//! Asking the type service for a unit: what forge-check, forge-hooks and `forge types` use. Every answer is typed; a
//! failure is a [`TypesError`], never text to re-parse (ARCHITECTURE.md design rule 7).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forge_core::output::{Note, NoteKind};
use forge_sdk::types::{Asked, DiagFile, Diagnostic, Match, ServedFile, Verdict};
use serde::Deserialize;
use serde_json::Value;

use super::{Addressed, Failure, Request, Response, Status};
use crate::error::{CallError, ServiceError};
use crate::policy::Waits;
use crate::server::Fingerprint;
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
            TypesError::Failed(_) | TypesError::UnknownLanguage(_) | TypesError::Unreadable(_) => {
                NoteKind::ForgeFailure
            }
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

/// A session's hold on a type service: the open connection that registered it.
#[derive(Debug)]
pub struct Held(
    #[allow(dead_code, reason = "held open: closing it leaves the service")] std::os::unix::net::UnixStream,
);

/// Whether the service keeps running after a session left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// Other sessions remain.
    Stays,
    /// That was the last session: the service stops (06.129).
    Stops,
}

/// A client of the type service, for one unit (06.124).
#[derive(Debug, Clone)]
pub struct TypesClient {
    socket: PathBuf,
    unit: String,
    waits: Waits,
}

impl TypesClient {
    /// The client for `unit` (repository-relative) of the service on `socket` (a [`crate::server::Place`]'s, or what
    /// [`crate::start::Starter::ensure`] returned).
    pub fn new(socket: &Path, unit: &str, waits: Waits) -> TypesClient {
        TypesClient { socket: socket.to_path_buf(), unit: unit.to_owned(), waits }
    }

    fn addressed(&self, req: &Request) -> Addressed {
        Addressed { unit: Some(self.unit.clone()), request: req.clone() }
    }

    /// One request and its raw answer: `forge types <op>`.
    pub fn ask(&self, req: &Request) -> Result<Response, TypesError> {
        let wait = match req {
            Request::Ping
            | Request::Register { .. }
            | Request::Unregister { .. }
            | Request::Changed { .. }
            | Request::Relay { .. } => self.waits.ping,
            Request::Types { .. } | Request::Diagnostics { .. } | Request::Served { .. } => self.waits.question,
            Request::Load { .. } | Request::Restart | Request::Stop => self.waits.question,
        };
        Ok(socket::call(&self.socket, &self.addressed(req), wait)?)
    }

    fn checked(&self, req: &Request) -> Result<Response, TypesError> {
        Self::failure(self.ask(req)?)
    }

    fn failure(r: Response) -> Result<Response, TypesError> {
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

    /// The unit prepared, again when the service prepared it with another fingerprint than `fingerprint` (06.124);
    /// its status.
    pub fn load(&self, fingerprint: Option<&Fingerprint>) -> Result<Status, TypesError> {
        let r = self.checked(&Request::Load { fingerprint: fingerprint.cloned() })?;
        r.status.ok_or_else(|| TypesError::Unreadable("no status".to_owned()))
    }

    /// The unit's status; a unit the service has not prepared has no fingerprint and no servers.
    pub fn ping(&self) -> Result<Status, TypesError> {
        self.checked(&Request::Ping)?.status.ok_or_else(|| TypesError::Unreadable("no status".to_owned()))
    }

    /// Registers a session.
    pub fn register(&self, session: &str) -> Result<Status, TypesError> {
        let r = self.checked(&Request::Register { session: session.to_owned(), held: false })?;
        r.status.ok_or_else(|| TypesError::Unreadable("no status".to_owned()))
    }

    /// Registers a session for as long as the returned connection lives (06.126): dropping it, or the process
    /// ending however it ends, leaves the service, and the last session to leave stops it (06.129).
    pub fn hold(&self, session: &str) -> Result<Held, TypesError> {
        let req = Request::Register { session: session.to_owned(), held: true };
        let (stream, _): (_, Response) = socket::opened(&self.socket, &self.addressed(&req), self.waits.ping)?;
        Ok(Held(stream))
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

    /// The verdict of each match, waited for while the service's answers progress, within `left` (06.162). A
    /// timeout while `lang` is loading is [`TypesError::Loading`] (06.132).
    pub fn types(&self, lang: &str, matches: &[Match], left: Duration) -> Result<Vec<Verdict>, TypesError> {
        let req = Request::Types { lang: lang.to_owned(), matches: matches.to_vec() };
        let deadline = Instant::now() + left;
        let mut seen = self.ping().map_or(0, |s| s.answered);
        let progressed = || {
            let now = self.ping().map_or(seen, |s| s.answered);
            let more = now > seen && Instant::now() < deadline;
            seen = now;
            more
        };
        let asked = socket::call_while(&self.socket, &self.addressed(&req), self.waits.question.min(left), progressed);
        let answer = match asked.map_err(TypesError::from).and_then(Self::failure) {
            Err(TypesError::Timeout) if self.ping().is_ok_and(|s| s.loading.iter().any(|l| l == lang)) => {
                Err(TypesError::Loading)
            }
            other => other,
        };
        let verdicts = answer?.verdicts.unwrap_or_default();
        if verdicts.len() == matches.len() {
            Ok(verdicts)
        } else {
            Err(TypesError::Failed("the type service gave an incomplete answer".to_owned()))
        }
    }

    /// The diagnostics a change added to `files`.
    pub fn diagnostics(&self, lang: &str, files: &[DiagFile], warnings: bool) -> Result<Vec<Diagnostic>, TypesError> {
        let req = Request::Diagnostics { lang: lang.to_owned(), files: files.to_vec(), warnings };
        Ok(self.loading_aware(lang, &req)?.diagnostics.unwrap_or_default())
    }

    /// The diagnostics a served operation asks of the server in `slot` (06.155, 06.156).
    pub fn served(&self, slot: &str, by: &str, asked: Asked) -> Result<Vec<ServedFile>, TypesError> {
        let req = Request::Served { slot: slot.to_owned(), by: by.to_owned(), asked };
        Ok(self.loading_aware(slot, &req)?.served.unwrap_or_default())
    }

    /// The servers stop; the next question starts them.
    pub fn restart(&self) -> Result<(), TypesError> {
        self.checked(&Request::Restart).map(|_| ())
    }

    /// Stops the service and waits for its socket to go away.
    pub fn stop(&self) -> Result<(), TypesError> {
        self.checked(&Request::Stop)?;
        crate::control::wait_gone(&self.socket, self.waits.socket_gone, self.waits.poll);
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
    let req = Request::deserialize(Value::Object(body))
        .map_err(|e| TypesError::Unreadable(format!("unreadable request: {e}")))?;
    let r = client.ask(&req)?;
    serde_json::to_value(&r).map_err(|e| TypesError::Unreadable(e.to_string()))
}

/// How notes name the type service.
pub fn label() -> String {
    "the type service".to_owned()
}

/// Makes sure the repository's type service runs, starting it detached when none answers or a stale one does
/// (06.126: `forge check`, the Stop hook, SessionStart), and that it has `config`'s unit prepared with its
/// fingerprint (06.124); then the unit's client, and what starting it said for the person. After an edit the service
/// is only asked, never started.
pub fn ensure(
    config: &super::config::TypesConfig,
    place: &crate::server::Place,
    starter: &crate::start::Starter<'_>,
) -> Result<(TypesClient, Vec<Note>), crate::error::ServiceError> {
    let running = starter.ensure(
        &crate::server::ServerName::Types,
        place,
        &label(),
        &super::service::fingerprint(&config.root),
    )?;
    let client = TypesClient::new(&running.socket, &config.unit, *starter.waits);
    client.load(Some(&config.fingerprint)).map_err(|e| crate::error::ServiceError::Unavailable(e.to_string()))?;
    Ok((client, running.notes))
}

/// `forge serve lsp <language>` (06.133): this process's stdin and stdout relayed, as an LSP client's, to the server
/// the service relays `language` to, until the client or the service closes.
pub fn relay(client: &TypesClient, language: &str) -> Result<(), ServiceError> {
    let unavailable = |e: std::io::Error| ServiceError::Unavailable(format!("the type service does not answer: {e}"));
    let stream = UnixStream::connect(&client.socket).map_err(unavailable)?;
    let mut to_service = stream.try_clone().map_err(unavailable)?;
    let req = client.addressed(&Request::Relay { language: language.to_owned() });
    crate::rpc::write_line(&mut to_service, &serde_json::json!(req)).map_err(unavailable)?;
    let mut from_service = BufReader::new(stream);
    let mut line = String::new();
    from_service.read_line(&mut line).map_err(unavailable)?;
    let answer: Response =
        serde_json::from_str(&line).map_err(|e| ServiceError::Unavailable(format!("unreadable answer: {e}")))?;
    if let Some(why) = answer.error {
        return Err(ServiceError::Unavailable(why));
    }
    std::thread::spawn(move || {
        pump(std::io::stdin().lock(), &to_service);
        let _ = to_service.shutdown(std::net::Shutdown::Write);
    });
    pump(from_service, std::io::stdout().lock());
    Ok(())
}

/// Copies bytes from `from` to `to` until either side closes.
fn pump(mut from: impl Read, mut to: impl Write) {
    let mut buf = [0u8; 8192];
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).and_then(|()| to.flush()).is_err() {
                    return;
                }
            }
        }
    }
}
