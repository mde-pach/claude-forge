//! The command line of spec 11 ("Commands", "Flags of the setup commands", "Flags of `forge check`"): every command,
//! flag and hidden command, with the spec's words as help. Parsing only; what each command does is its use case's.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use forge_app::hook::EventName;
use forge_launcher::Command as Launch;

/// The command that manages the install, which no pin ever runs (12.50), a refused line or a `--help` included.
pub(crate) const SELF: &str = "self";

/// The whole command line.
#[derive(Debug, Parser)]
#[command(
    version = forge_core::FORGE_VERSION,
    about = "Forge: the rules, policies and capabilities of a repository, for Claude Code.",
    disable_help_subcommand = true,
    subcommand_required = true,
    arg_required_else_help = false
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// One command (11 Formats, "Commands").
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Plans the level, asks for undecided decisions and proposed setups, writes the change set and the record,
    /// provisions the plan's tools, reports.
    Apply(ApplyArgs),
    /// Renders the report's `changes` and `drift`.
    Diff(ReportArgs),
    /// Renders the whole report.
    Status(ReportArgs),
    /// Renders the report for one item.
    Explain(ExplainArgs),
    /// Applies an empty desired state: takes out exactly what the record holds.
    Remove(RemoveArgs),
    /// Runs the active rules on a change, or on the whole project (`--all`, the default), and prints the run report.
    Check(CheckArgs),
    /// Prints an active, available capability's text.
    Use(UseArgs),
    /// Validates, tests and dumps packs.
    #[command(subcommand, arg_required_else_help = false)]
    Pack(PackCommand),
    /// Manages this Forge install.
    #[command(name = SELF, subcommand, arg_required_else_help = false)]
    SelfCmd(SelfCommand),
    /// Prints Forge's status line segment for Claude Code: Claude Code's status line input on stdin.
    Statusline,
    /// Answers one Claude Code hook call, at project level or (`--user`) user level: input on stdin, response on
    /// stdout.
    #[command(hide = true)]
    Hook(HookArgs),
    /// Runs an engine function or pack extension for an enforcement, typed JSON in and out.
    #[command(hide = true, subcommand, arg_required_else_help = false)]
    Internal(Internal),
    /// Runs a supervised server: `types`, `start types`, `lsp <language>`, `mcp <server>`.
    #[command(hide = true)]
    Serve(ServeArgs),
    /// Asks the unit's running type service one question, JSON in and out.
    #[command(hide = true)]
    Types(TypesArgs),
    /// Runs the agent's own call of a tool's executable, as Forge's launcher on the session's PATH does (06.102).
    #[command(hide = true)]
    Exec(ExecArgs),
    /// The shell lines that activate the project's environments (09.115), run before each of the agent's commands.
    #[command(hide = true)]
    Activate,
    /// The watcher of a Forge process's process groups (08.68): kills those still running once that Forge ends.
    #[command(hide = true)]
    Reap,
}

/// `forge exec <tool> <name> [args…]`.
#[derive(Debug, Args)]
pub(crate) struct ExecArgs {
    /// The tool.
    pub(crate) tool: String,
    /// The executable the agent called.
    pub(crate) name: String,
    /// The call's words, as given.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub(crate) args: Vec<String>,
}

/// The level of a setup command (`--user`, `--settings-local`; together they are a usage error, 11.37).
#[derive(Debug, Args)]
pub(crate) struct Level {
    /// The user level instead of the repository's.
    #[arg(long, conflicts_with = "settings_local")]
    pub(crate) user: bool,
    /// Settings entries go to `.claude/settings.local.json` (a repository the person does not own), recorded in the
    /// machine record.
    #[arg(long)]
    pub(crate) settings_local: bool,
}

/// `forge apply`.
#[derive(Debug, Args)]
#[expect(clippy::struct_excessive_bools, reason = "one field per command-line flag (11 Formats)")]
pub(crate) struct ApplyArgs {
    #[command(flatten)]
    pub(crate) level: Level,
    /// Overwrite drifted files and files that exist and are not Forge's.
    #[arg(long)]
    pub(crate) force: bool,
    /// Print the change set; write nothing, ask nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Confirm changes to shared settings files and accept proposed setups (not a hook manager's file).
    #[arg(long, short = 'y')]
    pub(crate) yes: bool,
    /// Consent to the commit check: git's pre-commit hook or a block in the hook manager's file.
    #[arg(long)]
    pub(crate) pre_commit: bool,
    /// Consent to the capability selector on this machine without a terminal.
    #[arg(long, requires = "user")]
    pub(crate) capability_selector: bool,
    /// Run the installed Forge even where the lock pins another, so the lock pins the installed one.
    #[arg(long)]
    pub(crate) upgrade: bool,
}

/// `forge diff` and `forge status`.
#[derive(Debug, Args)]
pub(crate) struct ReportArgs {
    #[command(flatten)]
    pub(crate) level: Level,
    /// Render the report as one JSON object.
    #[arg(long)]
    pub(crate) json: bool,
}

/// `forge explain <id>`.
#[derive(Debug, Args)]
pub(crate) struct ExplainArgs {
    /// A pack, rule, policy, capability or setup id.
    pub(crate) id: String,
    /// The user level instead of the repository's.
    #[arg(long)]
    pub(crate) user: bool,
    /// Render the report as one JSON object.
    #[arg(long)]
    pub(crate) json: bool,
}

/// `forge remove`.
#[derive(Debug, Args)]
#[expect(clippy::struct_excessive_bools, reason = "one field per command-line flag (11 Formats)")]
pub(crate) struct RemoveArgs {
    #[command(flatten)]
    pub(crate) level: Level,
    /// Take out drifted files too (never a block whose markers are gone).
    #[arg(long)]
    pub(crate) force: bool,
    /// Print the change set; write nothing, ask nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Confirm changes to shared settings files.
    #[arg(long, short = 'y')]
    pub(crate) yes: bool,
}

/// `forge check`.
#[derive(Debug, Args)]
#[expect(clippy::struct_excessive_bools, reason = "one field per command-line flag (11 Formats)")]
#[command(group = clap::ArgGroup::new("change").args(["changed", "since", "all"]).multiple(false))]
pub(crate) struct CheckArgs {
    /// The commit check: the staged change against `HEAD`.
    #[arg(long)]
    pub(crate) changed: bool,
    /// Everything since `git merge-base <ref> HEAD` (a pull request in CI).
    #[arg(long, value_name = "ref")]
    pub(crate) since: Option<String>,
    /// The full report: every project file (the default).
    #[arg(long)]
    pub(crate) all: bool,
    /// Run only these rules (comma-separated), whether or not they are active.
    #[arg(long, value_name = "ids", value_delimiter = ',')]
    pub(crate) rules: Option<Vec<String>>,
    /// Print the run report as JSON.
    #[arg(long)]
    pub(crate) json: bool,
}

/// `forge use <name> [<path>]`.
#[derive(Debug, Args)]
pub(crate) struct UseArgs {
    /// The capability or catalogue.
    pub(crate) name: String,
    /// For a catalogue: the file or directory whose reach is listed (the working directory without one).
    pub(crate) path: Option<String>,
}

/// `forge pack …`.
#[derive(Debug, Subcommand)]
pub(crate) enum PackCommand {
    /// Loads the bundled and project packs (or `<dir>` as a packs directory) and prints every load issue and warning.
    Validate {
        /// A packs directory to load instead of the project's.
        dir: Option<PathBuf>,
        /// Print the issues as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Runs the test cases of every loaded rule and policy, or of the packs and items named.
    Test {
        /// Packs and items whose cases run (all when none).
        ids: Vec<String>,
        /// Print the results as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Prints the loaded packs as JSON.
    Dump,
}

/// `forge self …`.
#[derive(Debug, Subcommand)]
pub(crate) enum SelfCommand {
    /// Replaces the installed binary with a release.
    Update {
        /// The release to install (the latest when not given).
        #[arg(long, value_name = "v")]
        version: Option<String>,
    },
}

/// `forge hook [--user] <event>`.
#[derive(Debug, Args)]
pub(crate) struct HookArgs {
    /// The user level's entry.
    #[arg(long)]
    pub(crate) user: bool,
    /// The event (`session-start`, `pre-tool`, `stop`, …).
    pub(crate) event: String,
}

/// `forge internal …`.
#[derive(Debug, Subcommand)]
pub(crate) enum Internal {
    /// The version launcher's detached download of a pinned Forge (12.33).
    DownloadForge {
        /// The version.
        version: String,
    },
    /// An engine function or pack extension for an enforcement: `<function>`, the request on stdin.
    #[command(external_subcommand)]
    Function(Vec<String>),
}

/// `forge serve <server>`.
#[derive(Debug, Args)]
pub(crate) struct ServeArgs {
    /// `types`, `start types`, `lsp <language>` or `mcp <server>`.
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub(crate) words: Vec<String>,
}

/// `forge types <op>`.
#[derive(Debug, Args)]
pub(crate) struct TypesArgs {
    /// The request (`ping`, `types`, `diagnostics`, `check`, …); its fields are a JSON object on stdin.
    pub(crate) op: String,
    /// The unit, repository-relative (the root when not given).
    #[arg(long, default_value = "")]
    pub(crate) unit: String,
}

impl Command {
    /// Whether it renders a report, where its notes go (11.8): `check`, `status`, `explain`.
    pub(crate) fn renders_a_report(&self) -> bool {
        matches!(self, Command::Check(_) | Command::Status(_) | Command::Explain(_))
    }

    /// What it is to the version launcher (11.35, 12.25): the installed Forge runs what it started for itself, `self`
    /// and the user level (12.50, 12.51).
    pub(crate) fn launch(&self) -> Launch {
        match self {
            Command::Internal(_) | Command::Exec(_) | Command::Types(_) | Command::Reap | Command::SelfCmd(_) => {
                Launch::Installed
            }
            Command::Apply(ApplyArgs { level: Level { user: true, .. }, .. })
            | Command::Diff(ReportArgs { level: Level { user: true, .. }, .. })
            | Command::Status(ReportArgs { level: Level { user: true, .. }, .. })
            | Command::Explain(ExplainArgs { user: true, .. })
            | Command::Remove(RemoveArgs { level: Level { user: true, .. }, .. })
            | Command::Hook(HookArgs { user: true, .. }) => Launch::Installed,
            Command::Apply(a) if a.upgrade => Launch::ApplyUpgrade,
            Command::Apply(_) => Launch::Apply,
            Command::Hook(h) if h.event.parse() == Ok(EventName::SessionStart) => Launch::SessionStart,
            Command::Hook(_)
            | Command::Diff(_)
            | Command::Status(_)
            | Command::Explain(_)
            | Command::Remove(_)
            | Command::Check(_)
            | Command::Use(_)
            | Command::Pack(_)
            | Command::Statusline
            | Command::Serve(_)
            | Command::Activate => Launch::Other,
        }
    }
}
