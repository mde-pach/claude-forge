//! The contract of a `type-service` (spec 06, "The type service"; a tool's `serve.types.code`): how a language's
//! server starts and is configured, and the questions the type service asks it (06 Formats, "Type service
//! requests"). The service itself (sockets, sessions, restarts, the JSON-lines protocol) is forge-services'; the
//! code answers in the engine's terms, and [`verdicts`] judges a rule's `where` (04.27) from what it found.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use forge_packs::model::tool_serve::TypesServer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ports::Ports;

pub use forge_packs::OneOrMany;
pub use forge_packs::model::support::ServedAsk;
pub use forge_packs::model::tool_diagnostics::Unresolved;

/// A type or declaration spec: `{package, module, name}`; an absent part matches any.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Spec {
    /// The packages, any of which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<OneOrMany<String>>,
    /// The modules (or a prefix by whole segments), any of which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<OneOrMany<String>>,
    /// The names, any of which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<OneOrMany<String>>,
}

/// The question a rule's `where` asks of one metavariable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Question {
    /// Its type is one of these.
    Type(OneOrMany<Spec>),
    /// It is declared as one of these.
    Declared(OneOrMany<Spec>),
    /// It is (or is not) deprecated.
    Deprecated(bool),
}

/// What a question asks of its metavariable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ask {
    /// Its type.
    Type,
    /// Its declaration.
    Declared,
    /// Whether it is deprecated.
    Deprecated,
}

impl Question {
    /// What it asks.
    pub fn asks(&self) -> Ask {
        match self {
            Question::Type(_) => Ask::Type,
            Question::Declared(_) => Ask::Declared,
            Question::Deprecated(_) => Ask::Deprecated,
        }
    }
}

/// The code a metavariable is bound to: byte offsets in the file as it is on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    /// The first byte.
    pub start: usize,
    /// One past the last byte.
    pub end: usize,
    /// The text.
    pub text: String,
}

/// One ast-grep match whose rule has a `where`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Match {
    /// Repository-relative path.
    pub file: String,
    /// The rule.
    pub rule: String,
    /// The match's line, from 1.
    pub line: u32,
    /// The single metavariables the match bound.
    pub bindings: BTreeMap<String, Binding>,
    /// The question on each metavariable.
    #[serde(rename = "where")]
    pub questions: BTreeMap<String, Question>,
}

/// The answer for one match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "verdict")]
pub enum Verdict {
    /// Every question holds: the match stands.
    Holds,
    /// A question does not hold: the match is dropped.
    Fails,
    /// A metavariable is bound to code whose type cannot be asked.
    Unchecked {
        /// Why.
        why: String,
    },
}

/// Where a type or a name is declared: `(package, module, name)`, each when known.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Decl {
    /// The package.
    pub package: Option<String>,
    /// The module.
    pub module: Option<String>,
    /// The name.
    pub name: Option<String>,
}

/// Whether a type is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// The server knows it.
    Known,
    /// The server says nothing of it (`Any`, `Unknown`).
    Unknown,
}

/// What the server found for each (match index, metavariable).
pub type Findings = HashMap<(usize, String), Found>;

/// What the server found for one metavariable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Its type's or declaration's declarations.
    Decls {
        /// The declarations.
        decls: Vec<Decl>,
        /// Whether the type is known.
        known: Known,
    },
    /// Whether it is deprecated.
    Deprecated(bool),
    /// It is bound to code that is not an expression.
    Unchecked,
    /// None of the packages its question names can be imported where the server type-checks (06.164): why.
    Unimportable(String),
}

/// Whether `spec` holds of `found`: one declaration has the package, module (or a prefix by whole segments joined
/// by `sep`) and name it gives; an unknown type does not hold.
pub fn satisfies(found: &Found, spec: &Spec, sep: char) -> bool {
    let Found::Decls { decls, known } = found else {
        return false;
    };
    // A list the spec gives holds when one of its entries passes.
    let any = |list: &Option<OneOrMany<String>>, pass: &dyn Fn(&String) -> bool| {
        list.as_ref().is_none_or(|l| l.as_slice().iter().any(pass))
    };
    *known != Known::Unknown
        && decls.iter().any(|d| {
            let module = d.module.as_deref().unwrap_or("");
            let in_module = |want: &String| {
                module.strip_prefix(want.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(sep))
            };
            any(&spec.package, &|p| d.package.as_ref() == Some(p))
                && any(&spec.module, &in_module)
                && any(&spec.name, &|n| d.name.as_ref() == Some(n))
        })
}

/// Whether `question` holds of `found`.
pub fn holds(found: &Found, question: &Question, sep: char) -> bool {
    match question {
        Question::Deprecated(want) => matches!(found, Found::Deprecated(d) if d == want),
        Question::Type(specs) | Question::Declared(specs) => specs.as_slice().iter().any(|s| satisfies(found, s, sep)),
    }
}

/// The verdict of each of `matches` from what was found per (match index, metavariable).
pub fn verdicts(matches: &[Match], found: &Findings, sep: char) -> Vec<Verdict> {
    matches
        .iter()
        .enumerate()
        .map(|(n, m)| {
            // 06.164: a type the server cannot see is not answered `fails`
            if let Some(Found::Unimportable(why)) = m
                .questions
                .keys()
                .find_map(|v| found.get(&(n, v.clone())).filter(|f| matches!(f, Found::Unimportable(_))))
            {
                return Verdict::Unchecked { why: why.clone() };
            }
            if let Some(var) =
                m.questions.keys().find(|v| matches!(found.get(&(n, (*v).clone())), Some(Found::Unchecked)))
            {
                let text: String = m
                    .bindings
                    .get(var)
                    .map(|b| b.text.lines().next().unwrap_or("").chars().take(40).collect())
                    .unwrap_or_default();
                return Verdict::Unchecked {
                    why: format!(
                        "{}:{}: ${var} is bound to `{text}`, which is not an expression: its type cannot be asked",
                        m.file, m.line
                    ),
                };
            }
            let ok = m.questions.iter().all(|(v, q)| found.get(&(n, v.clone())).is_none_or(|f| holds(f, q, sep)));
            if ok { Verdict::Holds } else { Verdict::Fails }
        })
        .collect()
}

/// A changed file a diagnostics question names, with its base copy when it has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagFile {
    /// Repository-relative path.
    pub path: String,
    /// Its base copy; absent for a file the change created.
    #[serde(default)]
    pub base: Option<PathBuf>,
}

/// How much a diagnostic weighs, as the server says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagSeverity {
    /// An error.
    Error,
    /// A warning.
    Warning,
    /// Information.
    Info,
    /// A hint.
    Hint,
}

impl DiagSeverity {
    /// The severity LSP writes as `n`; one it does not write is an error, as LSP leaves it to the client.
    pub fn of_lsp(n: Option<u64>) -> DiagSeverity {
        match n {
            Some(2) => DiagSeverity::Warning,
            Some(3) => DiagSeverity::Info,
            Some(4) => DiagSeverity::Hint,
            _ => DiagSeverity::Error,
        }
    }

    /// As LSP writes it.
    pub fn lsp(self) -> u8 {
        match self {
            DiagSeverity::Error => 1,
            DiagSeverity::Warning => 2,
            DiagSeverity::Info => 3,
            DiagSeverity::Hint => 4,
        }
    }
}

/// One diagnostic of the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Repository-relative path.
    pub path: String,
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
    /// How much it weighs.
    pub severity: DiagSeverity,
    /// The server's code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// What it says, its lines as written.
    pub message: String,
}

/// A file's diagnostics now and with its base text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiagnostics {
    /// Repository-relative path.
    pub path: String,
    /// With the file as it is.
    pub now: Vec<Diagnostic>,
    /// With its base text.
    pub base: Vec<Diagnostic>,
}

/// A server failure, said as a note by the type service.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServerError {
    /// The server is still loading the project (06.132).
    #[error("still loading")]
    Loading,
    /// The server failed.
    #[error("{0}")]
    Failed(String),
}

/// A running language server, whatever asks it: its lifecycle, one for every protocol and caller.
pub trait RunningServer: Send {
    /// The server's name and version (`ty 0.0.86`).
    fn describe(&self) -> String;
    /// Whether it still runs.
    fn alive(&self) -> bool;
    /// Stops it.
    fn stop(&mut self);
    /// A file changed on disk, or went (06.128): one it was shown is shown again as it is, or closed when it is gone.
    fn changed(&mut self, path: &Path);
    /// Its LSP connection, when it speaks LSP: what the type service relays an editor's client to (06.133).
    fn relay(&mut self) -> Option<&mut crate::lsp::Lsp> {
        None
    }
}

/// A language's server, as the type service asks it.
pub trait TypeServer: RunningServer {
    /// A `types` request begins, asked file by file with `find` (06.162): files may have changed since the last.
    fn asking(&mut self) {}
    /// What each metavariable of `matches` is: the `types` request.
    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError>;
    /// Each file's diagnostics now and with its base text: the `diagnostics` request.
    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError>;
    /// The diagnostics a served operation asks (06.155), with each of the overlay's files read as its text, the
    /// files as they are again after (06.156).
    fn served(&mut self, asked: &Asked) -> Result<Vec<ServedFile>, ServerError> {
        let _ = asked;
        Err(ServerError::Failed("this server answers no served operation".to_owned()))
    }
    /// The separator of module paths in its language (`.`, `/`).
    fn module_separator(&self) -> char;
    /// Files to load in the background once started (the section's `preload`).
    fn preload(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Loads the project of `file`.
    fn warm(&mut self, file: &Path);
}

/// A file read as another text for one question (06.156): repository-relative, and its text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Overlaid {
    /// The file, repository-relative.
    pub path: String,
    /// Its text for the question.
    pub text: String,
}

/// What a served operation asks of its server (06.155): how, of which files, and the files read as other texts.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Asked {
    /// The LSP method; `None`: `workspace/diagnostic`.
    #[serde(default)]
    pub ask: Option<ServedAsk>,
    /// The files asked of a file-by-file ask, repository-relative.
    #[serde(default)]
    pub files: Vec<String>,
    /// The files read as other texts (06.156).
    #[serde(default)]
    pub overlay: Vec<Overlaid>,
}

/// One file's diagnostics as a server gave them (06.155): the file, absolute, and its LSP diagnostics.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ServedFile {
    /// The file, absolute.
    pub path: PathBuf,
    /// Its diagnostics, as LSP objects (`range`, `severity`, `code`, `message`).
    #[serde(default)]
    pub items: Vec<Value>,
    /// Asked its formatting: its text as the server formats it, when that differs from the text it was shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatted: Option<String>,
}

/// A type-service server as it runs (06.124): what its tool file's entry says that the running server reads, once
/// its launch resolved. Its starter hands it to the service, which never reads a tool file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerEntry {
    /// Its name (`ty server`).
    pub name: String,
    /// The protocol, for a `type-service` code that speaks several; absent: the code's own default.
    pub protocol: Option<String>,
    /// Its language ids, by file extension (`*`: any other).
    pub languages: BTreeMap<String, String>,
    /// The text-document capabilities it is initialized with.
    pub capabilities: Option<Value>,
    /// What it is configured with once started.
    pub configure: Option<Value>,
    /// Its diagnostic codes that mean a deprecated symbol.
    pub deprecated: Vec<i64>,
}

impl ServerEntry {
    /// What a tool file's server entry says that its running server reads.
    pub fn of(server: &TypesServer) -> ServerEntry {
        ServerEntry {
            name: server.name.clone(),
            protocol: server.protocol.clone(),
            languages: server.languages.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            capabilities: server.capabilities.clone(),
            configure: server.configure.clone(),
            deprecated: server.deprecated.clone(),
        }
    }
}

/// How a server is started: what the type service resolved for it.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerLaunch {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The one workspace folder it opens, absolute: its units' directory, never more (06.124).
    pub folder: PathBuf,
    /// The unit, repository-relative.
    pub unit: String,
    /// The command line of the launch candidate that resolved (06.123).
    pub command: Vec<String>,
    /// The variables its tool is launched with (`env`, 06.44).
    pub env: BTreeMap<String, String>,
    /// The server entry (its protocol, languages, capabilities).
    pub server: ServerEntry,
    /// Its `configuration`, rendered (06.152): its answers to `workspace/configuration`, by section.
    pub settings: Value,
    /// Its `initialization`, rendered (06.152): its `initializationOptions`.
    pub initialization: Value,
    /// The tool's unresolved-import line (06.82): what its diagnostics say of a module it cannot import (06.164).
    pub unresolved: Option<Unresolved>,
    /// Where it logs.
    pub log: PathBuf,
    /// The unit's files, repository-relative.
    pub files: Vec<String>,
}

/// An answer a language server owes: requests are sent at once and waited for later, so they can be pipelined.
pub struct Pending(Box<dyn FnOnce() -> Result<Value, ServerError> + Send>);

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pending")
    }
}

impl Pending {
    /// The answer `wait` gives.
    pub fn new(wait: impl FnOnce() -> Result<Value, ServerError> + Send + 'static) -> Pending {
        Pending(Box::new(wait))
    }

    /// The answer: the request's result, or why there is none.
    pub fn wait(self) -> Result<Value, ServerError> {
        (self.0)()
    }
}

/// What a message from a language server is, as its [`Wire`] reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// The answer to request `id`: its result, or its error's message.
    Answer(i64, Result<Value, String>),
    /// A request of the server's: the message that answers it.
    Request(Value),
    /// A notification: its method and params.
    Notice(String, Value),
    /// Anything else (events).
    Other,
}

/// How a language server's messages are written and read (resolution 116). It is the server's code's: the engine
/// knows no server's protocol. Messages from the server are `Content-Length` frames.
pub trait Wire: Send + Sync {
    /// Whether messages to the server are JSON lines rather than frames.
    fn lines(&self) -> bool {
        false
    }
    /// The message of request `id`; a notification when no answer is `awaited`.
    fn message(&self, id: i64, method: &str, params: Value, awaited: bool) -> Value;
    /// What a message from the server is.
    fn incoming(&self, msg: &Value) -> Incoming;
}

/// LSP's JSON-RPC 2.0. A server's own requests are answered as the hub answers them (06.135): each item of
/// `workspace/configuration` from `configuration` by its section (none when absent), `workspace/workspaceFolders`
/// with the workspace folder, any other with null.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JsonRpc {
    /// The answers to `workspace/configuration`, by section.
    pub configuration: serde_json::Map<String, Value>,
    /// The one workspace folder (06.124).
    pub folder: PathBuf,
}

impl JsonRpc {
    /// The workspace folder.
    pub fn folder(&self) -> Value {
        let name = self.folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        serde_json::json!({"uri": forge_core::file_uri::uri(&self.folder), "name": name})
    }

    /// The result of the server's request `method`.
    pub fn answer(&self, method: &str, params: &Value) -> Value {
        match method {
            "workspace/configuration" => Value::Array(
                params["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|i| i["section"].as_str().and_then(|s| self.configuration.get(s)).cloned().unwrap_or_default())
                    .collect(),
            ),
            "workspace/workspaceFolders" => Value::Array(vec![self.folder()]),
            _ => Value::Null,
        }
    }

    /// The error answer to request `id` (`-32603`, internal error).
    pub fn error(id: &Value, message: &str) -> Value {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": message}})
    }
}

impl Wire for JsonRpc {
    fn message(&self, id: i64, method: &str, params: Value, awaited: bool) -> Value {
        if awaited {
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        } else {
            serde_json::json!({"jsonrpc": "2.0", "method": method, "params": params})
        }
    }

    fn incoming(&self, msg: &Value) -> Incoming {
        let id = msg.get("id").filter(|i| !i.is_null());
        if let (Some(method), Some(id)) = (msg.get("method").and_then(Value::as_str), id) {
            let result = self.answer(method, msg.get("params").unwrap_or(&Value::Null));
            return Incoming::Request(serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}));
        }
        match id.and_then(Value::as_i64) {
            Some(id) => Incoming::Answer(
                id,
                match msg.get("error") {
                    Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("error").to_owned()),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                },
            ),
            None => match msg.get("method").and_then(Value::as_str) {
                Some(method) => Incoming::Notice(method.to_owned(), msg.get("params").cloned().unwrap_or_default()),
                None => Incoming::Other,
            },
        }
    }
}

/// A started language server (resolution 116): requests and notifications as its [`Wire`] writes them.
pub trait LanguageConnection: Send {
    /// Whether it still runs.
    fn alive(&self) -> bool;
    /// Ends it: its input closed, a grace to exit by itself, then killed.
    fn stop(&mut self);
    /// Sends a request; its answer is waited for with [`Pending::wait`].
    fn request(&self, method: &str, params: Value) -> Pending;
    /// Sends a notification.
    fn notify(&self, method: &str, params: Value);
    /// Hands each notification it sends from now on to `listener` too, until the listener returns `false`.
    fn listen(&self, listener: Listener) {
        let _ = listener;
    }
}

/// What hears a server's notifications (its method and params): `false` when it no longer listens.
pub type Listener = Box<dyn Fn(&str, &Value) -> bool + Send>;

/// Opens language-server clients (resolution 116): the port `type-service` code drives its servers through. The
/// client starts the launch's command in the repository, with its stderr in the launch's log, and speaks `wire`.
pub trait LanguageClients {
    /// Starts the server `launch` resolved.
    fn start(&self, launch: &ServerLaunch, wire: Box<dyn Wire>) -> Result<Box<dyn LanguageConnection>, ServerError>;
}

/// Starts a server, its connections opened through `clients`.
pub type StartFn = fn(&ServerLaunch, &dyn LanguageClients, &Ports<'_>) -> Result<Box<dyn TypeServer>, ServerError>;

/// A `type-service`'s code.
#[derive(Debug, Clone, Copy)]
pub struct TypeServiceCode {
    /// Starts the server.
    pub start: StartFn,
}
