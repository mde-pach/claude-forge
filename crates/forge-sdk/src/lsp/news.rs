//! What a language server says by itself, and the wait for it to have said all (06.174).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use forge_core::file_uri::path_of;
use serde_json::{Value, json};

use super::{DIAGNOSTIC, OWN_WORK, QUIET, WORKSPACE, list};
use crate::types::{Incoming, JsonRpc, LanguageConnection, ServerError, Wire};

/// How often a wait for what a server says looks whether the server still runs.
const LOOKS_AGAIN: Duration = Duration::from_millis(100);

/// What a server says by itself (06.174).
#[derive(Default)]
pub(super) struct Said {
    /// The diagnostics it announced last for each file, since the file was last shown, with the version it read.
    pub(super) announced: HashMap<PathBuf, (Option<i64>, Vec<Value>)>,
    /// The work it says is under way, by its token.
    pub(super) working: HashSet<String>,
    /// When it last announced something, or said something of its work.
    pub(super) heard: Option<Instant>,
    /// It registered that it is asked the diagnostics of a file.
    pub(super) asked: bool,
    /// The questions about the whole repository.
    pub(super) whole: Whole,
    /// It did not settle in the time it had once: it is waited for no more.
    late: bool,
}

/// The questions about the whole repository (06.179).
#[derive(Default)]
pub(super) struct Whole {
    /// What the server gave so far of each it has not answered, by the request's id.
    asked: BTreeMap<i64, Streamed>,
    /// It holds a question once it gave all: it answers it only when the next one comes.
    pub(super) holds: bool,
}

/// What a server gave of a question before it answers it (LSP's partial results).
#[derive(Default)]
struct Streamed {
    /// The files' reports.
    items: Vec<Value>,
    /// When it said that its work on the question ended.
    ended: Option<Instant>,
    /// Its answer came.
    answered: bool,
}

impl Streamed {
    /// Takes what is said of the question under one of its tokens: files' reports, or how its work goes.
    fn take(&mut self, value: &Value) {
        self.items.extend(list(&value["items"]));
        match value["kind"].as_str() {
            Some("begin") => self.ended = None,
            Some("end") => self.ended = Some(Instant::now()),
            _ => {}
        }
    }
}

/// The tokens of what is said of the work on request `id`, and of its partial results.
fn tokens(id: i64) -> [Value; 2] {
    [json!(format!("{OWN_WORK} {id}")), json!(format!("{OWN_WORK} {id} items"))]
}

/// What the server has said so far, and what wakes who waits for more.
#[derive(Clone, Default)]
pub(super) struct News(Arc<(Mutex<Said>, Condvar)>);

impl News {
    pub(super) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `ready` takes of what `server` says by itself, once it says that no work is under way: waited for while
    /// `wait` says, and no more once that was not enough.
    pub(super) fn settled<T>(
        &self,
        server: &dyn LanguageConnection,
        wait: &Wait<'_>,
        ready: impl Fn(&Said) -> Option<T>,
    ) -> Result<T, ServerError> {
        let mut said = self.said();
        loop {
            if let Some(found) = said.working.is_empty().then(|| ready(&said)).flatten() {
                return Ok(found);
            }
            if !server.alive() {
                return Err(ServerError::Failed("the language server exited".to_owned()));
            }
            let left = wait.until.saturating_duration_since(Instant::now());
            said.late |= left.is_zero();
            if said.late || wait.gone.load(Ordering::SeqCst) {
                return Err(ServerError::Failed("the language server did not end its work in time".to_owned()));
            }
            said = self.0.1.wait_timeout(said, LOOKS_AGAIN.min(left)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl News {
    /// The question about the whole repository sent last.
    pub(super) fn asked_last(&self) -> i64 {
        self.said().whole.asked.last_key_value().map_or(0, |(id, _)| *id)
    }

    /// What `server` gave of question `id` before its answer, and whether the answer came: waited for until then or,
    /// where not `answered` alone will do, until it says that its work on it ended (at once from a server that holds
    /// its answers, else after a moment without one).
    pub(super) fn streamed(
        &self,
        server: &dyn LanguageConnection,
        id: i64,
        answered: bool,
    ) -> Result<(Vec<Value>, bool), ServerError> {
        let until = Instant::now() + server.answers_within();
        let mut guard = self.said();
        loop {
            let said = &mut *guard;
            let holds = said.whole.holds;
            let over = |s: &Streamed| !answered && s.ended.is_some_and(|at| holds || at.elapsed() >= QUIET);
            if let Some(whole) = said.whole.asked.get_mut(&id).filter(|s| s.answered || over(s)) {
                let given = (std::mem::take(&mut whole.items), whole.answered);
                if given.1 || holds {
                    said.whole.asked.remove(&id);
                }
                return Ok(given);
            }
            if !server.alive() {
                return Err(ServerError::Failed("the language server exited".to_owned()));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ServerError::Failed(format!("{WORKSPACE} got no answer in time")));
            }
            guard = self.0.1.wait_timeout(guard, LOOKS_AGAIN.min(left)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// How long what a server says by itself is waited for, and whether who asked still waits.
pub(super) struct Wait<'g> {
    pub(super) until: Instant,
    pub(super) gone: &'g AtomicBool,
}

/// LSP's messages, and what the server says by itself in them.
pub(super) struct Hearing(pub(super) JsonRpc, pub(super) News);

impl Wire for Hearing {
    fn message(&self, id: i64, method: &str, mut params: Value, awaited: bool) -> Value {
        if method == WORKSPACE {
            [params["workDoneToken"], params["partialResultToken"]] = tokens(id);
            self.1.said().whole.asked.insert(id, Streamed::default());
        }
        self.0.message(id, method, params, awaited)
    }

    fn incoming(&self, msg: &Value) -> Incoming {
        let (params, mut said) = (&msg["params"], self.1.said());
        if let (None, Some(id)) = (msg["method"].as_str(), msg["id"].as_i64())
            && let Some(whole) = said.whole.asked.get_mut(&id)
        {
            whole.answered = true;
        }
        match msg["method"].as_str().unwrap_or_default() {
            "textDocument/publishDiagnostics" => {
                if let Some(file) = params["uri"].as_str() {
                    said.heard = Some(Instant::now());
                    let (file, version) = (path_of(file), params["version"].as_i64());
                    // what it says of an earlier text may come after what it says of this one
                    let earlier = |(read, _): &(Option<i64>, _)| version.is_some() && version < *read;
                    if !said.announced.get(&file).is_some_and(earlier) {
                        said.announced.insert(file, (version, list(&params["diagnostics"])));
                    }
                }
            }
            // what is said of Forge's own question is no other work
            "$/progress" if params["token"].as_str().is_some_and(|t| t.starts_with(OWN_WORK)) => {
                if let Some((_, whole)) =
                    said.whole.asked.iter_mut().find(|(id, _)| tokens(**id).contains(&params["token"]))
                {
                    whole.take(&params["value"]);
                }
            }
            "$/progress" => {
                said.heard = Some(Instant::now());
                let token = params["token"].to_string();
                match params["value"]["kind"].as_str() {
                    Some("begin") => said.working.insert(token),
                    Some("end") => said.working.remove(&token),
                    _ => false,
                };
            }
            "client/registerCapability" => {
                said.asked |= list(&params["registrations"]).iter().any(|r| r["method"] == json!(DIAGNOSTIC));
            }
            _ => {}
        }
        self.1.0.1.notify_all();
        self.0.incoming(msg)
    }
}
