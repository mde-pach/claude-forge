//! The one runner (06.43): every process run of a tool, whatever asks for it (an enforcement, pack code, an audit,
//! a server, a version question, a pack extension), is built and run here, with the same environment (06.44) and
//! the same reading of how it ended (06.49, 06.50).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_core::template::Template;
use forge_core::world::home::Home;
use forge_core::world::proc::{ExitStatus, Invocation, Proc};

use crate::output::ToolOutput;
use crate::served::Servers;
use forge_packs::model::support::{EnvHole, Tool};

/// The directories executables are looked up in (06.23): Forge's exposed PATH directories, then the `PATH` Forge
/// read at startup. Forge never changes its own environment; children get this as their `PATH`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchPath {
    dirs: Vec<PathBuf>,
}

impl SearchPath {
    /// `exposed` before `inherited`, with empty entries dropped.
    pub fn new(exposed: Vec<PathBuf>, inherited: Vec<PathBuf>) -> SearchPath {
        let dirs = exposed.into_iter().chain(inherited).filter(|d| !d.as_os_str().is_empty()).collect();
        SearchPath { dirs }
    }

    /// The first executable named `name`.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') {
            return None;
        }
        self.dirs.iter().map(|d| d.join(name)).find(|p| forge_core::fs::is_executable(p))
    }

    /// The value of `PATH` for a child.
    pub fn value(&self) -> String {
        self.dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect::<Vec<_>>().join(":")
    }
}

/// A run that gave no output to read (06.49, 06.50). Never a finding.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunFailure {
    /// The program could not be started.
    #[error("skipped: {tool} could not run: {error}")]
    CouldNotStart {
        /// The tool.
        tool: ToolId,
        /// Why.
        error: String,
    },
    /// A signal ended it.
    #[error("{tool} was killed by signal {signal}")]
    Killed {
        /// The tool.
        tool: ToolId,
        /// The signal.
        signal: i32,
    },
    /// It ran past its timeout.
    #[error("{tool} did not finish within {} s and was stopped", after.as_secs())]
    TimedOut {
        /// The tool.
        tool: ToolId,
        /// The timeout.
        after: Duration,
        /// What it printed until then.
        output: String,
    },
}

impl RunFailure {
    /// The note it gives (06.49: `missing-tool`; 06.50: `forge-failure`).
    pub fn note(&self) -> Note {
        let (kind, tool) = match self {
            RunFailure::CouldNotStart { tool, .. } => (NoteKind::MissingTool, tool),
            RunFailure::Killed { tool, .. } | RunFailure::TimedOut { tool, .. } => (NoteKind::ForgeFailure, tool),
        };
        Note::new(kind, self.to_string()).about(tool)
    }
}

/// The variables every process of `tool` is launched with (`env`, 06.44), `None` taking one away: `{home}` is the
/// folder of the MCP server it is, and `${NAME}` the machine's variable; one that names a variable not set there, or
/// empty, is taken away.
pub fn variables(tool: &Tool, proc: &Proc, home: &Home) -> BTreeMap<String, Option<String>> {
    let value = |written: &Template<EnvHole>| {
        expanded(&written.fill(|EnvHole::Home| home.server_home(&tool.id).to_string_lossy().into_owned().into()), proc)
    };
    tool.env.iter().map(|(name, written)| (name.clone(), written.as_ref().and_then(value))).collect()
}

/// `text` with each `${NAME}` as the variable `proc`'s children inherit; `None` when one is not set, or empty.
fn expanded(text: &str, proc: &Proc) -> Option<String> {
    let mut parts = text.split("${");
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}')?;
        out.push_str(proc.inherited().get(name)?);
        out.push_str(rest);
    }
    Some(out)
}

/// Builds and runs every tool process, and asks the repository's running servers the operations they answer
/// (06.155).
#[derive(Debug, Clone, Copy)]
pub struct ToolRunner<'w> {
    proc: &'w Proc,
    home: &'w Home,
    search: &'w SearchPath,
    servers: Option<&'w dyn Servers>,
    env: &'w [(String, OsString)],
}

impl<'w> ToolRunner<'w> {
    /// A runner over the Proc port and Forge's own directories, giving children `search` as their `PATH`, asking
    /// `servers` what they answer.
    pub fn new(
        (proc, home): (&'w Proc, &'w Home),
        search: &'w SearchPath,
        servers: Option<&'w dyn Servers>,
    ) -> ToolRunner<'w> {
        ToolRunner { proc, home, search, servers, env: &[] }
    }

    /// The running servers it asks.
    pub fn servers(&self) -> Option<&'w dyn Servers> {
        self.servers
    }

    /// The same runner asking no server: every operation runs its command line (a pack test judging a served
    /// operation both ways, 06.155).
    pub fn unserved(self) -> ToolRunner<'w> {
        ToolRunner { servers: None, ..self }
    }

    /// The same runner setting `env` in every run: the variables of the tree it runs in (a base tree copy's, 08.44).
    pub fn in_tree(self, env: &'w [(String, OsString)]) -> ToolRunner<'w> {
        ToolRunner { env, ..self }
    }

    /// The search path.
    pub fn search(&self) -> &'w SearchPath {
        self.search
    }

    /// The invocation of `argv` (program, then words) for `spec`'s tool: colour off (`NO_COLOR=1`), the tool's
    /// `env` and the tree's set or taken away, the search path as `PATH`, nothing else changed (06.44).
    pub fn invocation(&self, spec: &Tool, argv: &[String]) -> Invocation {
        let inv = self.plain(argv).variables(&variables(spec, self.proc, self.home));
        self.env.iter().fold(inv, |inv, (k, v)| inv.env(k, v))
    }

    /// [`ToolRunner::invocation`] of a program no tool file describes.
    pub fn plain(&self, argv: &[String]) -> Invocation {
        let (program, words) = argv.split_first().map_or(("", &[][..]), |(p, w)| (p.as_str(), w));
        Invocation::new(program).args(words).env("PATH", self.search.value())
    }

    /// Runs `inv` for `tool`: its cleaned output, or why it gave none.
    pub fn run(&self, tool: &ToolId, inv: &Invocation) -> Result<ToolOutput, RunFailure> {
        let out =
            self.proc.run(inv).map_err(|e| RunFailure::CouldNotStart { tool: tool.clone(), error: e.to_string() })?;
        match out.status {
            ExitStatus::Signalled(signal) => Err(RunFailure::Killed { tool: tool.clone(), signal }),
            ExitStatus::TimedOut => {
                let output = ToolOutput::of(&out).both();
                Err(RunFailure::TimedOut { tool: tool.clone(), after: out.took, output })
            }
            ExitStatus::Exited(_) => Ok(ToolOutput::of(&out)),
        }
    }
}
