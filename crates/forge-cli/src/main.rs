//! `claude-forge` (also installed as `forge`): layer 6 of Forge, the composition root. It builds the World and the
//! registries once, runs the version launcher, parses the command line, hands the command to its use case
//! (forge-app, the session included), the servers (forge-services) or the internal entries, and maps what
//! comes back to the output and exit code of spec 11. No decision is made here.

mod cli;
mod code;
mod internal;
mod terminal;
mod tour;

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches};
use forge_app::apply::ApplyFlags;
use forge_app::check::{CheckFlags, Scope};
use forge_app::hook::Level as HookLevel;
use forge_app::project::Target;
use forge_app::remove::RemoveFlags;
use forge_app::status::Render;
use forge_app::{AppError, Context, Exit};
use forge_apply::desired::SettingsTarget;
use forge_check::AstGrammars;
use forge_core::world::World;
use forge_launcher::Outcome;

use crate::cli::{Cli, Command, Level, PackCommand, SelfCommand};
use crate::terminal::{Console, Std, person_lines};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    let code = run(&args);
    ExitCode::from(code)
}

/// The name the program was invoked as (11.15).
fn program(args: &[OsString]) -> String {
    args.first()
        .and_then(|a| Path::new(a).file_name())
        .and_then(|n| n.to_str())
        .map_or_else(|| forge_core::PROGRAM.to_owned(), str::to_owned)
}

/// Whether the arguments are a hook call: a hook without a home exits 0 silently (12.43).
fn is_hook(args: &[OsString]) -> bool {
    args.iter().skip(1).find(|a| !a.as_encoded_bytes().starts_with(b"-")).is_some_and(|a| a == "hook")
}

fn say(text: &str) {
    let _ = std::io::stderr().lock().write_all(person_lines(text).as_bytes());
}

/// This process's own CPU time in milliseconds, the processes it ran aside; `None` where it is not read.
fn cpu_ms() -> Option<u64> {
    #[cfg(unix)]
    {
        let t = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
        let secs = u64::try_from(t.tv_sec).ok()?;
        let nanos = u64::try_from(t.tv_nsec).ok()?;
        Some(secs * 1000 + nanos / 1_000_000)
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn run(args: &[OsString]) -> u8 {
    let started = std::time::Instant::now();
    let Ok(world) = World::from_process() else {
        if is_hook(args) {
            return 0;
        }
        say(&AppError::NoHome.to_string());
        return Exit::CouldNotRun.code();
    };
    let code = run_in(&world, args);
    forge_core::world::debug::log(
        &world.env,
        serde_json::json!({
            "forge": args.iter().skip(1).map(|a| a.to_string_lossy()).collect::<Vec<_>>(),
            "exit": code,
            "ms": started.elapsed().as_millis(),
            "cpu_ms": cpu_ms(),
        }),
    );
    code
}

fn run_in(world: &World, args: &[OsString]) -> u8 {
    let name = program(args);
    let parsed = Cli::command()
        .name(name.clone())
        .bin_name(name)
        .try_get_matches_from(args)
        .and_then(|m| Cli::from_arg_matches(&m));

    // 08.68: the watcher runs as it is, never through the version launcher
    if parsed.as_ref().is_ok_and(|c| matches!(c.command, Command::Reap)) {
        forge_core::world::proc::reap(std::io::stdin().lock());
        return 0;
    }
    let registry = code::registry();
    let grammars = AstGrammars;
    let exe = world.env.current_exe().map_or_else(|| PathBuf::from(forge_core::PROGRAM), Path::to_path_buf);
    forge_core::world::proc::watch_groups(exe.clone(), &world.env);
    let ctx = Context {
        world,
        registry: &registry,
        grammars: &grammars,
        out: &Std,
        prompt: &Console,
        launcher: None,
        exe: &exe,
    };

    // 11.30: the agent's own command is refused before anything else.
    let words: Vec<String> = args.iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if parsed.is_ok()
        && let Err(e) = forge_app::check::refuse_agent(&ctx, &words)
    {
        return render(&ctx, Err(e));
    }

    // 11.35: the version launcher runs first; `--user` commands and user-level hooks run the installed Forge (12.51).
    let at_user_level = parsed.as_ref().is_ok_and(|c| c.command.at_user_level());
    let launched = if at_user_level { Outcome::Run } else { forge_launcher::launch(world, args) };
    let hook = parsed.as_ref().is_ok_and(|c| matches!(c.command, Command::Hook(_)));
    let launcher_note = match launched {
        Outcome::Run => None,
        Outcome::RunNoted(note) => Some(note.to_note()),
        Outcome::Refused(refusal) => {
            say(&refusal.to_string());
            return Exit::No.code();
        }
    };
    // 11.8: a report command shows the note in its report; a hook passes it on (09.30); the others print it.
    let reports = parsed.as_ref().is_ok_and(|c| c.command.renders_a_report());
    if let Some(note) = &launcher_note
        && !hook
        && !reports
    {
        ctx.out.note(note);
    }
    let ctx = Context { launcher: launcher_note.as_ref(), ..ctx };

    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => return usage(&e),
    };
    command(&ctx, cli.command, reports)
}

/// Help and `--version` on stdout, exit 0; a usage error as one `forge: ` line, exit 2 (11.14).
fn usage(e: &clap::Error) -> u8 {
    use clap::error::ErrorKind;
    match e.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let _ = e.print();
            if e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand { 2 } else { 0 }
        }
        _ => {
            let text = e.to_string();
            let first = text.lines().next().unwrap_or_default();
            say(first.strip_prefix("error: ").unwrap_or(first));
            Exit::CouldNotRun.code()
        }
    }
}

/// A use case's end as its exit code; its error as `forge: <error>` (11.14), a closed stdout quietly (11.16).
fn render(ctx: &Context<'_>, result: Result<Exit, AppError>) -> u8 {
    match result {
        Ok(exit) => exit.code(),
        Err(AppError::StdoutClosed) => Exit::StdoutClosed.code(),
        Err(e) => {
            ctx.out.tell(&e.to_string());
            e.exit().code()
        }
    }
}

fn target(level: &Level) -> Target {
    match (level.user, level.settings_local) {
        (true, _) => Target::User,
        (false, true) => Target::Project(SettingsTarget::Local),
        (false, false) => Target::Project(SettingsTarget::Shared),
    }
}

fn render_as(json: bool) -> Render {
    if json { Render::Json } else { Render::Text }
}

/// Runs a command: the session, an internal entry, a server, or a use case.
fn command(ctx: &Context<'_>, command: Command, reports: bool) -> u8 {
    let result = match command {
        Command::Hook(h) => return hook_call(ctx, &h),
        Command::Statusline => {
            let input = stdin_request().unwrap_or_default();
            let line = forge_app::hook::statusline(ctx.world, &input);
            let _ = std::io::stdout().lock().write_all(line.as_bytes());
            return 0;
        }
        Command::Internal(i) => return internal::run(ctx, &i),
        Command::Exec(e) => return forge_app::exec::exec(ctx, &e.tool, &e.name, &e.args),
        Command::Activate => return forge_app::activate::activate(ctx),
        Command::Reap => return 0,
        Command::Serve(s) => forge_app::servers::serve(ctx, &s.words),
        Command::Apply(a) => forge_app::apply::apply(
            ctx,
            ApplyFlags {
                target: target(&a.level),
                dry_run: a.dry_run,
                yes: a.yes,
                force: a.force,
                pre_commit: a.pre_commit,
                capability_selector: a.capability_selector,
                upgrade: a.upgrade,
            },
        ),
        Command::Remove(a) => forge_app::remove::remove(
            ctx,
            RemoveFlags { target: target(&a.level), dry_run: a.dry_run, yes: a.yes, force: a.force },
        ),
        Command::Status(a) => forge_app::status::status(ctx, target(&a.level), render_as(a.json)),
        Command::Diff(a) => forge_app::status::diff(ctx, target(&a.level), render_as(a.json)),
        Command::Explain(a) => {
            let level = Level { user: a.user, settings_local: false };
            forge_app::status::explain(ctx, target(&level), &a.id, render_as(a.json))
        }
        Command::Check(a) => {
            let scope = match (a.changed, a.since) {
                (true, _) => Scope::Changed,
                (false, Some(reference)) => Scope::Since(reference),
                (false, None) => Scope::All,
            };
            forge_app::check::check(ctx, &CheckFlags { scope, rules: a.rules, json: a.json })
        }
        Command::Use(u) => forge_app::capability::use_named(ctx, &u.name, u.path.as_deref()),
        Command::Pack(PackCommand::Validate { dir, json }) => forge_app::pack::validate(ctx, dir.as_deref(), json),
        Command::Pack(PackCommand::Test { ids, json }) => forge_app::pack::test(ctx, &ids, json),
        Command::Pack(PackCommand::Dump) => forge_app::pack::dump(ctx),
        Command::SelfCmd(SelfCommand::Update { version }) => {
            forge_app::self_update::self_update(ctx, version.as_deref())
        }
        Command::Types(t) => forge_app::types::types(ctx, &t.unit, &t.op, stdin_request().as_deref()),
    };
    // 11.8: a report command that could not render its report still says the launcher's note, on stderr.
    if reports
        && result.is_err()
        && let Some(note) = ctx.launcher
    {
        ctx.out.note(note);
    }
    render(ctx, result)
}

/// The JSON a hidden command was given on stdin; nothing when stdin is a terminal.
fn stdin_request() -> Option<Vec<u8>> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut bytes = Vec::new();
    stdin.lock().read_to_end(&mut bytes).ok().map(|_| bytes)
}

/// `forge hook [--user] <event>`: Claude Code's input on stdin, the response on stdout (11.33).
fn hook_call(ctx: &Context<'_>, h: &cli::HookArgs) -> u8 {
    let level = if h.user { HookLevel::User } else { HookLevel::Project };
    let input = stdin_request().unwrap_or_default();
    let emitted = forge_app::hook::run(*ctx, level, &h.event, &input);
    let _ = std::io::stdout().lock().write_all(&emitted.stdout);
    let _ = std::io::stderr().lock().write_all(&emitted.stderr);
    u8::try_from(emitted.code).unwrap_or(0)
}
