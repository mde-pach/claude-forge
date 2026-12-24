//! A command as far as the launcher cares: whether a pin may run it, and what it may do when the pinned release is
//! not in the cache (spec 12.25). `forge-cli` says which of its commands is which.

/// One run of the binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// A command this binary runs whatever the lock pins: one the running binary started for itself (spec 11.35),
    /// `self`, which manages the install (12.50), and the user level's (12.51).
    Installed,
    /// The project's `forge hook session-start`.
    SessionStart,
    /// `forge apply`, which writes the project's files as the pinned release does, or nothing (spec 12.40).
    Apply,
    /// `forge apply --dry-run`, which writes nothing.
    ApplyDryRun,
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
    /// The policy of spec 12.25.
    pub fn on_missing(self) -> OnMissing {
        match self {
            Command::SessionStart => OnMissing::DownloadInBackground,
            Command::Apply | Command::ApplyDryRun => OnMissing::DownloadThenRun,
            Command::Installed | Command::ApplyUpgrade | Command::Other => OnMissing::RunInstalled,
        }
    }
}
