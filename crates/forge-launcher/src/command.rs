//! The command line as far as the launcher cares: which command runs, and what it may do when the pinned release is
//! not in the cache (spec 12.25).

use std::ffi::{OsStr, OsString};

/// The hook event that downloads in the background.
const SESSION_START: &str = "session-start";

/// One run of the binary, classified from its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// A command the running binary started for itself (`internal`, `serve`, `types`, spec 11.35), or `self`, which
    /// manages the installed binary: never launched.
    Exempt,
    /// `forge hook [--user] session-start`.
    SessionStart,
    /// `forge apply`.
    Apply,
    /// `forge apply --upgrade`: the installed Forge runs whatever the lock pins (spec 12.40).
    ApplyUpgrade,
    /// Any other command or hook.
    Other,
}

/// What a command does when the pinned release is not in the cache (spec 12.25).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnMissing {
    /// Start a detached download, run the installed version now.
    DownloadInBackground,
    /// Download now (a person is waiting), then run it.
    DownloadThenRun,
    /// Run the installed version; never download.
    RunInstalled,
}

impl Command {
    /// Classifies the full argument list (`argv[0]` included).
    pub fn classify(args: &[OsString]) -> Command {
        let mut words = args.iter().skip(1).map(OsString::as_os_str).filter(|a| !is_flag(a));
        match words.next().and_then(OsStr::to_str) {
            Some("exec" | "internal" | "serve" | "types" | "self") => Command::Exempt,
            Some("hook") if words.next() == Some(OsStr::new(SESSION_START)) => Command::SessionStart,
            Some("apply") if args.iter().any(|a| a == "--upgrade") => Command::ApplyUpgrade,
            Some("apply") => Command::Apply,
            _ => Command::Other,
        }
    }

    /// The policy of spec 12.25.
    pub fn on_missing(self) -> OnMissing {
        match self {
            Command::SessionStart => OnMissing::DownloadInBackground,
            Command::Apply => OnMissing::DownloadThenRun,
            Command::Exempt | Command::ApplyUpgrade | Command::Other => OnMissing::RunInstalled,
        }
    }
}

fn is_flag(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().starts_with(b"-")
}
