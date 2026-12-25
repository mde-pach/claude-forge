//! The version launcher (spec 12 "The version launcher"): before any command, the binary runs the Forge release
//! the repository's lock pins, rustup-style.
//!
//! `forge-cli`'s `main` calls [`launch`] first (or [`dispatch`] then [`perform`]). [`dispatch`] reads what the
//! decision needs (the lock's `forge` key, the cache) and [`decide`] turns it into a [`Decision`]
//! without touching anything; [`perform`] carries it out: it downloads, starts the detached download, or replaces
//! this process with the cached release. When [`perform`] returns, this process runs the command, with the
//! [`LauncherNote`] to record when the pin could not be honoured.
//!
//! Loops are impossible: the launched binary gets `FORGE_LAUNCHED_VERSION=<version>`, and a binary started with it
//! equal to the pin never launches again (spec 12.24).

mod command;
mod download;
mod note;
mod pin;

use std::cmp::Ordering;
use std::ffi::OsString;
use std::path::PathBuf;

use forge_core::ids::{ReleaseVersion, THIS_RELEASE};
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_core::world::proc::{Colour, Invocation};

pub use command::{Command, OnMissing};
pub use download::{DownloadError, Fetched, background_download, latest_release};
pub use note::{CannotStart, Download, LauncherNote, NoDownload};
use pin::read_lock_state;
pub use pin::{LockError, LockState};

/// The variable the launcher sets on the binary it runs to the version it runs it as (spec 12.23).
pub const LAUNCHED_VERSION_VAR: &str = "FORGE_LAUNCHED_VERSION";

/// The hidden command the detached download runs: `claude-forge internal download-forge <version>` (spec 12.33).
/// `forge-cli` answers it with [`background_download`]; `internal` is never launched (spec 11.35).
pub const BACKGROUND_DOWNLOAD: [&str; 2] = ["internal", "download-forge"];

/// Everything the decision depends on, read once.
#[derive(Debug)]
pub struct Situation {
    /// The command being run.
    pub command: Command,
    /// What the repository's lock pins.
    pub lock: LockState,
    /// This binary's version.
    pub running: &'static ReleaseVersion,
    /// `FORGE_LAUNCHED_VERSION`, when set.
    pub launched: Option<String>,
    /// The pinned release's executable in the first tool cache layer holding it (spec 12.47).
    pub cached: Cached,
    /// Whether downloads are allowed (spec 12.34).
    pub downloads: Switch,
}

/// Whether the pinned release is in the cache.
#[derive(Debug)]
pub enum Cached {
    /// At this path; whether it can start is learnt by starting it (12.28).
    At(PathBuf),
    /// At this path, a file that cannot be started, and why.
    Broken(PathBuf, CannotStart),
    /// In no layer (or nothing is pinned).
    Absent,
}

impl Situation {
    /// Reads the situation of `command` from the world. The repository is found from `CLAUDE_PROJECT_DIR`, else the
    /// working directory (spec 12.20); the user-level lock is never read (spec 12.30).
    pub fn read(world: &World, command: Command) -> Situation {
        let start = world.env.claude_project_dir().or_else(|| world.env.cwd().map(PathBuf::from));
        let lock = match (command, start) {
            (Command::Installed, _) | (_, None) => LockState::Unpinned,
            (_, Some(dir)) => read_lock_state(&dir),
        };
        let cached = match &lock {
            LockState::Pins(pin) => world
                .home
                .tool_cache_layers()
                .into_iter()
                .map(|layer| layer.forge_binary(pin))
                // present is cached: one that cannot start says so (12.28), never "not downloaded yet"
                .find(|p| p.is_file())
                .map_or(Cached::Absent, |path| match download::unusable(&path) {
                    Some(why) => Cached::Broken(path, why),
                    None => Cached::At(path),
                }),
            LockState::Unpinned | LockState::Unreadable(_) => Cached::Absent,
        };
        Situation {
            command,
            lock,
            running: &THIS_RELEASE,
            launched: world.env.launched_version().map(str::to_owned),
            cached,
            downloads: world.env.downloads(),
        }
    }
}

/// What the launcher does, decided before any side effect.
#[derive(Debug)]
pub enum Decision {
    /// Run the command in this process: nothing is pinned, the pin is this version, the command is the installed
    /// Forge's, or
    /// `forge apply --upgrade` (spec 12.40).
    RunHere,
    /// Run the command in this process although the lock pins another version; record the note.
    RunInstead(LauncherNote),
    /// Replace this process with the cached pinned release (spec 12.23).
    Exec {
        /// The pinned version.
        pin: ReleaseVersion,
        /// Its cached executable.
        path: PathBuf,
        /// What to do when it does not start.
        otherwise: Otherwise,
    },
    /// Download the pinned release now, then run it (`forge apply`, spec 12.25).
    DownloadThenExec {
        /// The pinned version.
        pin: ReleaseVersion,
        /// The running version.
        running: &'static ReleaseVersion,
        /// What to do when it is not downloaded, or does not start.
        otherwise: Otherwise,
    },
    /// Start a detached download of the pinned release and run the installed version now (session start, 12.25).
    DownloadInBackground {
        /// The pinned version.
        pin: ReleaseVersion,
        /// The running version.
        running: &'static ReleaseVersion,
    },
    /// Refuse the command: exit 1 with the refusal (spec 12.40).
    Refuse(Refusal),
}

/// What a command does when the pinned release does not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Otherwise {
    /// The installed version runs it, and says so (spec 12.26-12.28).
    RunInstalled,
    /// It is refused: another version would write the project's files as the pinned one does not (spec 12.40).
    Refuse,
}

impl Otherwise {
    fn of(command: Command) -> Otherwise {
        if command == Command::Apply { Otherwise::Refuse } else { Otherwise::RunInstalled }
    }

    /// What `note`, why the release `pin` did not run, comes to.
    fn end(self, pin: ReleaseVersion, note: LauncherNote) -> Result<LauncherNote, Refusal> {
        match self {
            Otherwise::RunInstalled => Ok(note),
            Otherwise::Refuse => Err(Refusal::PinDoesNotRun { pinned: pin, installed: &THIS_RELEASE, why: note }),
        }
    }

    fn decision(self, pin: ReleaseVersion, note: LauncherNote) -> Decision {
        self.end(pin, note).map_or_else(Decision::Refuse, Decision::RunInstead)
    }

    fn outcome(self, pin: ReleaseVersion, note: LauncherNote) -> Outcome {
        self.end(pin, note).map_or_else(Outcome::Refused, Outcome::RunNoted)
    }
}

/// Whether the release `pin` is newer than the version `running`.
fn is_newer(pin: &ReleaseVersion, running: &ReleaseVersion) -> bool {
    pin.version().cmp(running.version()) == Ordering::Greater
}

/// What to do about a pinned release that `why` says did not run.
fn advice(pinned: &ReleaseVersion, installed: &ReleaseVersion, why: &LauncherNote) -> String {
    let program = forge_core::PROGRAM;
    let again = match why {
        LauncherNote::CachedReportsOther { .. } => "delete the cached binary, then run",
        _ => "run",
    };
    let other = if is_newer(pinned, installed) {
        format!("update the installed one (`{program} self update`)")
    } else {
        format!("move the project to {installed} (`{program} apply --upgrade`)")
    };
    format!("{again} `{program} apply` again where it can be downloaded, or {other}")
}

/// A command the launcher refuses.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// `forge apply` where the pinned release does not run (spec 12.40).
    #[error("this project pins Forge {pinned}, {}; nothing was applied; {}", why.cause(), advice(pinned, installed, why))]
    PinDoesNotRun {
        /// The pinned version.
        pinned: ReleaseVersion,
        /// The running (installed) version.
        installed: &'static ReleaseVersion,
        /// Why it did not run.
        why: LauncherNote,
    },
    /// `forge apply --upgrade` with an installed version older than the pin (spec 12.40).
    #[error(
        "this project pins Forge {pinned}, newer than the installed {installed}; update Forge first ({} self update)",
        forge_core::PROGRAM
    )]
    PinNewerThanInstalled {
        /// The pinned version.
        pinned: ReleaseVersion,
        /// The running (installed) version.
        installed: &'static ReleaseVersion,
    },
}

/// What this process does after [`perform`]; a successful exec never returns.
#[derive(Debug)]
pub enum Outcome {
    /// Run the command.
    Run,
    /// Run the command and record the note (and, for the SessionStart hook, show it as `systemMessage`, 09.30).
    RunNoted(LauncherNote),
    /// Print `forge: <refusal>` on stderr and exit 1.
    Refused(Refusal),
}

/// The decision of spec 12.20–12.40, from the situation alone.
pub fn decide(s: Situation) -> Decision {
    let pin = match s.lock {
        LockState::Unpinned => return Decision::RunHere,
        LockState::Unreadable(e) => return Decision::RunInstead(LauncherNote::BadLock(e)),
        LockState::Pins(pin) => pin,
    };
    if &pin == s.running {
        return Decision::RunHere;
    }
    if s.command == Command::ApplyUpgrade {
        return upgrade(pin, s.running);
    }
    let otherwise = Otherwise::of(s.command);
    if s.launched.as_deref() == Some(pin.as_str()) {
        let note = LauncherNote::CachedReportsOther { pinned: pin.clone(), running: s.running };
        return otherwise.decision(pin, note);
    }
    match s.cached {
        Cached::At(path) => Decision::Exec { pin, path, otherwise },
        // a command that waits for a download gets it again
        Cached::Broken(..) if s.downloads == Switch::On && s.command.on_missing() == OnMissing::DownloadThenRun => {
            Decision::DownloadThenExec { pin, running: s.running, otherwise }
        }
        Cached::Broken(path, error) => otherwise.decision(pin, LauncherNote::CannotStart { path, error }),
        Cached::Absent => missing(pin, s.running, s.command, s.downloads),
    }
}

/// `apply --upgrade` with another release pinned: it runs here, unless the pin is newer than this release.
fn upgrade(pin: ReleaseVersion, running: &'static ReleaseVersion) -> Decision {
    if is_newer(&pin, running) {
        Decision::Refuse(Refusal::PinNewerThanInstalled { pinned: pin, installed: running })
    } else {
        Decision::RunHere
    }
}

/// The pinned release is in no cache layer: downloaded as the command wants it, unless downloads are off.
fn missing(pin: ReleaseVersion, running: &'static ReleaseVersion, command: Command, downloads: Switch) -> Decision {
    let otherwise = Otherwise::of(command);
    let not_done = |why| LauncherNote::NotDownloaded { pinned: pin.clone(), running, download: Download::NotDone(why) };
    if downloads == Switch::Off {
        let note = not_done(NoDownload::TurnedOff);
        return otherwise.decision(pin, note);
    }
    match command.on_missing() {
        OnMissing::DownloadInBackground => Decision::DownloadInBackground { pin, running },
        OnMissing::DownloadThenRun => Decision::DownloadThenExec { pin, running, otherwise },
        OnMissing::RunInstalled => Decision::RunInstead(not_done(NoDownload::NotThisCommand)),
    }
}

/// [`Situation::read`] then [`decide`].
pub fn dispatch(world: &World, command: Command) -> Decision {
    decide(Situation::read(world, command))
}

/// Carries out a decision. `args` is the full argument list (`argv[0]` included); the launched release gets the
/// rest, with stdio and the environment (spec 12.23).
pub fn perform(world: &World, decision: Decision, args: &[OsString]) -> Outcome {
    match decision {
        Decision::RunHere => Outcome::Run,
        Decision::RunInstead(note) => Outcome::RunNoted(note),
        Decision::Refuse(refusal) => Outcome::Refused(refusal),
        Decision::Exec { pin, path, otherwise } => exec(world, (pin, otherwise), path, args),
        Decision::DownloadThenExec { pin, running, otherwise } => match download::download(world, &pin) {
            Ok(path) => exec(world, (pin, otherwise), path, args),
            Err(e) => {
                let download = Download::NotDone(NoDownload::Failed(e));
                let note = LauncherNote::NotDownloaded { pinned: pin.clone(), running, download };
                otherwise.outcome(pin, note)
            }
        },
        Decision::DownloadInBackground { pin, running } => {
            let download = match start_background(world, &pin) {
                Ok(()) => Download::InBackground,
                Err(why) => Download::NotDone(why),
            };
            Outcome::RunNoted(LauncherNote::NotDownloaded { pinned: pin, running, download })
        }
    }
}

/// [`dispatch`] then [`perform`]: what `forge-cli` calls before any command.
pub fn launch(world: &World, command: Command, args: &[OsString]) -> Outcome {
    perform(world, dispatch(world, command), args)
}

/// Replaces this process with the cached release; returns only when it could not be started (spec 12.28).
fn exec(world: &World, (pin, otherwise): (ReleaseVersion, Otherwise), path: PathBuf, args: &[OsString]) -> Outcome {
    let inv = Invocation::new(&path)
        .args(args.iter().skip(1))
        .env(LAUNCHED_VERSION_VAR, pin.as_str())
        .colour(Colour::Inherit);
    let error = world.proc.exec(&inv).into();
    otherwise.outcome(pin, LauncherNote::CannotStart { path, error })
}

/// Starts this executable's detached download of `pin` (spec 12.33): own process group, stdio on `/dev/null`,
/// working directory `/`.
fn start_background(world: &World, pin: &ReleaseVersion) -> Result<(), NoDownload> {
    let exe = world.env.current_exe().ok_or(NoDownload::NoExecutable)?;
    let inv = Invocation::new(exe).args(BACKGROUND_DOWNLOAD).arg(pin.as_str()).cwd("/");
    world.proc.spawn_detached(&inv).map(drop).map_err(NoDownload::NotStarted)
}
