//! The `forge` command line (also installed as `claude-forge`). Stage 1: `--version`,
//! `packs dump`, `packs lint`; `hook` is reserved for the hook runtime.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

pub mod check;
mod hook;
pub mod mcp;
pub mod project;
pub mod provisioning;
mod staged;
pub mod test_cmd;
mod use_cmd;

#[derive(Parser)]
#[command(
    name = "forge",
    version,
    about = "Generates a standalone Claude Code setup from rule packs."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Project(project::ProjectCommand),
    /// The rule packs Forge loads.
    Packs {
        #[command(subcommand)]
        command: PacksCommand,
    },
    /// Checks the change (or the whole project) against the active rules.
    Check(check::CheckArgs),
    /// Runs the examples of this repository's local rules (with --builtin, the built-in packs').
    Test(test_cmd::TestArgs),
    /// Prints a capability's text (what the agent runs to load an on-demand capability).
    Use {
        /// The capability: its name, or its whole id.
        name: String,
    },
    /// Runs a builtin of a check command (`forge_<name>`).
    #[command(hide = true)]
    Internal(check::InternalArgs),
    /// Answers a Claude Code hook call (what the settings' hook entries run).
    #[command(hide = true)]
    Hook {
        /// The hook event (session-start, pre-tool-use, stop, ...).
        event: String,
    },
    /// Starts one of Forge's MCP servers (what the project's `.mcp.json` runs).
    #[command(hide = true)]
    Mcp {
        /// The server (a pack's, `serena`).
        server: String,
    },
    /// Forge's language-server hub for this repository (what an MCP server, Serena, starts as its server).
    #[command(hide = true)]
    Lsp {
        /// The language (`python_ty`).
        language: String,
        /// Run as the hub itself (the shim starts it).
        #[arg(long)]
        hub: bool,
        /// What the client adds (Serena's `server`): ignored.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
        rest: Vec<String>,
    },
    /// The types engine (started by the SessionStart hook).
    #[command(hide = true)]
    Engine {
        #[command(subcommand)]
        command: hook::EngineCommand,
    },
}

#[derive(Args)]
struct LoadArgs {
    /// Also load this repository's local packs (.forge/packs) and rules (.forge/rules).
    #[arg(long)]
    repo: Option<PathBuf>,
    /// Cache parsed packs in this directory.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum PacksCommand {
    /// Prints the loaded packs as JSON (what the docs site reads).
    Dump {
        /// Print JSON (the only format so far; accepted for scripts).
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        load: LoadArgs,
    },
    /// Reports the content lints' findings; exits 1 when there are any.
    Lint {
        #[command(flatten)]
        load: LoadArgs,
    },
}

fn load(args: &LoadArgs) -> Result<forge_packs::PackSet, String> {
    let opts = forge_packs::Options {
        cache_dir: args.cache_dir.as_deref(),
    };
    forge_packs::load(args.repo.as_deref(), opts).map_err(|e| e.to_string())
}

/// The command line, named as it was invoked (`claude-forge` or `forge`) in help and `--version`.
fn parse_cli() -> Cli {
    let invoked = std::env::args_os()
        .next()
        .map(PathBuf::from)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    let name = match invoked.as_deref() {
        Some("claude-forge") => "claude-forge",
        _ => "forge",
    };
    let matches = Cli::command().name(name).get_matches();
    Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit())
}

/// What the agent is told when it runs Forge's command line itself.
pub const AGENT_REFUSAL: &str = "This project's checks run by themselves after each edit and when you stop; they are not run by hand.";

/// Whether this run comes from a Claude Code agent's command (`CLAUDECODE` is set) and is not one
/// of the hook entries or what they start (`hook`, `internal`, `engine`, `mcp`, `lsp`): Forge is the agent's
/// harness, never a tool it operates. `forge test` stays open: it runs a project's local rules'
/// examples, which the agent writes when asked to, and checks nothing of its work. So does `use`,
/// which prints a capability's text (§20.6).
fn run_by_the_agent() -> bool {
    std::env::var_os("CLAUDECODE").is_some_and(|v| !v.is_empty())
        && !matches!(
            std::env::args().nth(1).as_deref(),
            Some("hook" | "internal" | "engine" | "test" | "use" | "mcp" | "lsp")
        )
}

/// A command whose output a person pipes into a reader that stops early (`forge status | head`)
/// ends quietly instead of panicking on the broken pipe: `println!`'s panic on a closed stdout
/// exits at once, with the status a SIGPIPE gives (141). SIGPIPE itself stays ignored (Rust's
/// default), so a write to a child or a socket that closed is an error Forge handles, never its
/// death.
fn quiet_on_a_closed_pipe() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if text.starts_with("failed printing to stdout") && text.contains("Broken pipe") {
            std::process::exit(141);
        }
        default(info);
    }));
}

pub fn main() -> ExitCode {
    quiet_on_a_closed_pipe();
    if let Some(code) = provisioning::intercept() {
        return code;
    }
    if run_by_the_agent() {
        eprintln!("{AGENT_REFUSAL}");
        return ExitCode::from(1);
    }
    provisioning::use_forge_path();
    // Runs the version pinned in forge.lock (execs it and never returns) when it is not this one;
    // its notes are recorded for `forge status`. Builtins of a check command and the types engine
    // are run by the binary that started them: no launch.
    let notes = if matches!(
        std::env::args().nth(1).as_deref(),
        Some("internal" | "engine")
    ) {
        Vec::new()
    } else {
        forge_launcher::launch_from_env(env!("CARGO_PKG_VERSION"), &provisioning::fetcher())
    };
    let cli = parse_cli();
    let cli = match cli.command {
        Command::Check(args) => return check::run(args),
        Command::Test(args) => return test_cmd::run(args),
        Command::Use { name } => return use_cmd::run(&name),
        Command::Internal(args) => return check::internal(args),
        Command::Mcp { server } => return mcp::run(&server),
        Command::Lsp { language, hub, .. } => return mcp::lsp(&language, hub),
        command => Cli { command },
    };
    let result = match cli.command {
        Command::Packs {
            command:
                PacksCommand::Dump {
                    json: _,
                    load: args,
                },
        } => load(&args).map(|set| {
            let source = if args.repo.is_some() {
                None
            } else {
                Some(forge_packs::PackSource::Builtin)
            };
            let mut out = std::io::stdout().lock();
            let _ = serde_json::to_writer(&mut out, &set.bundle(source));
            let _ = writeln!(out);
            ExitCode::SUCCESS
        }),
        Command::Packs {
            command: PacksCommand::Lint { load: args },
        } => load(&args).map(|set| {
            print!("{}", forge_packs::lint::render(&set.findings));
            if set.findings.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }),
        Command::Hook { event } => Ok(hook::run(&event, notes)),
        Command::Engine { command } => Ok(hook::engine(command)),
        Command::Project(c) => Ok(project::run(c)),
        Command::Check(_)
        | Command::Test(_)
        | Command::Use { .. }
        | Command::Internal(_)
        | Command::Mcp { .. }
        | Command::Lsp { .. } => {
            unreachable!("handled above")
        }
    };
    result.unwrap_or_else(|e| {
        eprintln!("forge: {e}");
        ExitCode::from(2)
    })
}
