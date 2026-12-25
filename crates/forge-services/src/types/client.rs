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

use super::config::TypesConfig;
use super::{Addressed, Failure, Request, Response, Status};
use crate::error::{CallError, ServiceError};
use crate::policy::Waits;
use crate::server::Fingerprint;
use crate::socket;

/// Why the type service gave no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TypesError {
    /// The call on its socket gave no answer (nothing answers, no answer in time, the connection closed, an
    /// unreadable answer).
    #[error("the type service: {0}")]
    Call(#[from] CallError),
    /// No answer in time while the language is still loading (06.132).
    #[error("the type service is still loading the project")]
    Loading,
    /// The language's server failed or did not start.
    #[error("{0}")]
    Failed(String),
    /// The service is not configured for the language.
    #[error("{0}")]
    UnknownLanguage(String),
    /// No starter handed the service the unit (06.124).
    #[error("{0}")]
    NotLoaded(String),
    /// The service is stopping.
    #[error("the type service is stopping")]
    Stopping,
    /// The service could not read the request (06.127).
    #[error("{0}")]
    Unreadable(String),
}

impl TypesError {
    /// The note a failure gives the person (chapter 04's code questions; 06.132 says when a `Loading` is silent).
    pub fn note(&self) -> Note {
        let kind = match self {
            TypesError::Call(_) | TypesError::Loading | TypesError::Stopping | TypesError::NotLoaded(_) => {
                NoteKind::Machine
            }
            TypesError::Failed(_) | TypesError::UnknownLanguage(_) | TypesError::Unreadable(_) => {
                NoteKind::ForgeFailure
            }
        };
        Note::new(kind, self.to_string())
    }
}

/// A session's hold on a type service: the open connection that registered it.
#[derive(Debug)]
pub struct Held {
    /// Held open: closing it leaves the service.
    _connection: UnixStream,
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
            Some(Failure::NotLoaded) => Err(TypesError::NotLoaded(why())),
            Some(Failure::Stopping) => Err(TypesError::Stopping),
        }
    }

    /// The unit run with `config`, the configuration its starter prepared (06.124); its status.
    pub fn load(&self, config: &TypesConfig) -> Result<Status, TypesError> {
        let r = self.checked(&Request::Load { config: Box::new(config.clone()) })?;
        r.status.ok_or_else(|| CallError::Unreadable("no status".to_owned()).into())
    }

    /// The unit's status; a unit the service has not loaded has no fingerprint and no servers.
    pub fn ping(&self) -> Result<Status, TypesError> {
        self.checked(&Request::Ping)?.status.ok_or_else(|| CallError::Unreadable("no status".to_owned()).into())
    }

    /// Registers a session.
    pub fn register(&self, session: &str) -> Result<Status, TypesError> {
        let r = self.checked(&Request::Register { session: session.to_owned(), held: false })?;
        r.status.ok_or_else(|| CallError::Unreadable("no status".to_owned()).into())
    }

    /// Registers a session for as long as the returned connection lives (06.126): dropping it, or the process
    /// ending however it ends, leaves the service, and the last session to leave stops it (06.129).
    pub fn hold(&self, session: &str) -> Result<Held, TypesError> {
        let req = Request::Register { session: session.to_owned(), held: true };
        let (stream, _): (_, Response) = socket::opened(&self.socket, &self.addressed(&req), self.waits.ping)?;
        Ok(Held { _connection: stream })
    }

    /// Unregisters a session (06.129): the last one to leave stops the service.
    pub fn unregister(&self, session: &str) -> Result<(), TypesError> {
        self.checked(&Request::Unregister { session: session.to_owned() }).map(|_| ())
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
            Err(TypesError::Call(CallError::Timeout))
                if self.ping().is_ok_and(|s| s.loading.iter().any(|l| l == lang)) =>
            {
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

    /// The errors a change added to `files`.
    pub fn diagnostics(&self, lang: &str, files: &[DiagFile]) -> Result<Vec<Diagnostic>, TypesError> {
        let req = Request::Diagnostics { lang: lang.to_owned(), files: files.to_vec() };
        Ok(self.loading_aware(lang, &req)?.diagnostics.unwrap_or_default())
    }

    /// The diagnostics a served operation asks of the server in `slot` (06.155, 06.156).
    pub fn served(&self, slot: &str, by: &str, asked: Asked) -> Result<Vec<ServedFile>, TypesError> {
        let req = Request::Served { slot: slot.to_owned(), by: by.to_owned(), asked };
        Ok(self.loading_aware(slot, &req)?.served.unwrap_or_default())
    }

    /// Stops the service and waits for its socket to go away.
    pub fn stop(&self) -> Result<(), TypesError> {
        self.checked(&Request::Stop)?;
        crate::control::wait_gone(&self.socket, self.waits.socket_gone, self.waits.poll);
        Ok(())
    }

    fn loading_aware(&self, lang: &str, req: &Request) -> Result<Response, TypesError> {
        match self.checked(req) {
            Err(TypesError::Call(CallError::Timeout))
                if self.ping().is_ok_and(|s| s.loading.iter().any(|l| l == lang)) =>
            {
                Err(TypesError::Loading)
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
    serde_json::to_value(&r).map_err(|e| CallError::Unreadable(e.to_string()).into())
}

/// How notes name the type service.
pub fn label() -> String {
    "the type service".to_owned()
}

/// What starting the type service for some units gave: what starting it said for the person, the session's hold when
/// one was asked (06.126), and its socket.
#[derive(Debug)]
pub struct Started {
    /// What starting it and loading the units said (restarts, 06.118; a unit that could not be loaded).
    pub notes: Vec<Note>,
    /// The hold of the session that asked for one, while it lives.
    pub held: Option<Held>,
    /// The service's socket.
    pub socket: PathBuf,
}

/// Who holds the type service a starter makes sure of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder<'a> {
    /// A run of its own (`check-<pid>`), held while the returned hold lives (06.126).
    Held(&'a str),
    /// A Claude Code session, registered until its SessionEnd unregisters it (09.29, 06.129).
    Session(&'a str),
}

/// Makes sure the repository's type service runs, started detached by `starter` when none answers or a stale one
/// does (06.115, 06.116); `holder` then registers with the service that answers with the wanted fingerprint, never
/// with one about to be replaced; and each of `configs`' units runs with its configuration (06.124). After an edit
/// the service is only asked, never started.
pub fn start(
    starter: &crate::start::Starter<'_>,
    place: &crate::server::Place,
    configs: &[TypesConfig],
    holder: Option<Holder<'_>>,
) -> Result<Started, ServiceError> {
    let root = &place.root;
    let session = holder.map(|(Holder::Held(session) | Holder::Session(session))| session);
    let (label, fingerprint) = (label(), super::service::fingerprint(root));
    let wanted = crate::start::Wanted { label: &label, fingerprint: &fingerprint, session };
    let running = starter.ensure(&crate::server::ServerName::Types, place, wanted)?;
    let mut started = Started { notes: running.notes, held: None, socket: running.socket };
    let service = TypesClient::new(&started.socket, "", *starter.waits());
    match holder {
        Some(Holder::Held(session)) => started.held = service.hold(session).ok(),
        Some(Holder::Session(session)) => {
            if let Err(e) = service.register(session) {
                forge_core::output::record(&mut started.notes, e.note());
            }
        }
        None => {}
    }
    for config in configs {
        let client = TypesClient::new(&started.socket, &config.unit, *starter.waits());
        if let Err(e) = client.load(config) {
            forge_core::output::record(&mut started.notes, e.note());
        }
    }
    Ok(started)
}

/// Whether the type service the starters want answers on `place`'s socket (its fingerprint the wanted one, never a
/// stale one about to be replaced) with each of `units` loaded, each asked within `waits`; it never starts one.
pub fn answers(place: &crate::server::Place, units: &[String], waits: Waits) -> bool {
    let Some(socket) = place.socket.as_deref() else {
        return false;
    };
    let wanted = super::service::fingerprint(&place.root);
    crate::control::ping(socket, waits.ping).is_ok_and(|h| h.fingerprint == wanted)
        && units
            .iter()
            .all(|u| TypesClient::new(socket, u, waits).ping().is_ok_and(|s| s.fingerprint != Fingerprint::default()))
}

/// `forge serve lsp <language>` (06.133): this process's stdin and stdout relayed, as an LSP client's, to the server
/// the service relays `language` to, until the client or the service closes.
pub fn relay(socket: &Path, language: &str, config: TypesConfig) -> Result<(), ServiceError> {
    let unavailable = |e: std::io::Error| ServiceError::Unavailable(format!("the type service does not answer: {e}"));
    let stream = UnixStream::connect(socket).map_err(unavailable)?;
    let mut to_service = stream.try_clone().map_err(unavailable)?;
    let req =
        Addressed { unit: None, request: Request::Relay { language: language.to_owned(), config: Box::new(config) } };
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
