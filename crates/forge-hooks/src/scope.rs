//! What a hook process knows about where it runs (spec 09 "Hook scope"), resolved once: its level, the project of
//! the call, the session store, and which level holds the duties.

use std::path::{Path, PathBuf};

use forge_apply::place::{SHARED_RECORD, USER_RECORD};
use forge_core::world::World;
use forge_core::world::git::GitRepo;
use forge_core::world::home::RepoId;
pub use forge_packs::model::items::Level;

use crate::event::Envelope;
use crate::notes::NoteStore;
use crate::store::SessionStore;

/// The files that make a directory a project (spec 09 "Project of a call"), in preference order.
const PROJECT_FILES: &[&str] = &[SHARED_RECORD, "forge.yaml"];

/// The project a call is made in.
#[derive(Debug, Clone)]
pub(crate) struct Project {
    /// Its root (absolute, physical).
    pub root: PathBuf,
    /// Its id in the state root.
    pub repo: RepoId,
    /// Git, rooted there.
    pub git: GitRepo,
    /// Whether it was applied (its record exists): without a record no policy is active (09.21).
    pub applied: Applied,
}

/// Whether a level's record exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Applied {
    /// It does.
    Yes,
    /// It does not.
    No,
}

/// Which level answers the duties (spec 09 "Duty", "Deferral rule"): the internals refusal, the command-line
/// refusal, ask review and the reviewer lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Duties {
    /// The level holding them.
    pub holder: Level,
}

impl Duties {
    /// The user level when it is applied on this machine, else the project level.
    pub(crate) fn of(user_level: Applied) -> Duties {
        Duties {
            holder: if user_level == Applied::Yes {
                Level::User
            } else {
                Level::Project
            },
        }
    }
}

/// The scope of one hook process.
#[derive(Debug, Clone)]
pub(crate) struct Scope {
    /// The level whose entry runs.
    pub level: Level,
    /// The project of the call, when there is one.
    pub project: Option<Project>,
    /// The duties.
    pub duties: Duties,
    /// The session store.
    pub store: SessionStore,
    /// Where notes go.
    pub notes: NoteStore,
    /// The directory the call is made from.
    pub cwd: PathBuf,
}

impl Scope {
    /// Whether this level answers the duties.
    pub(crate) fn holds_duties(&self) -> bool {
        self.duties.holder == self.level
    }

    /// Whether this level's record exists: without one, the level has no opinion (09.21).
    pub(crate) fn applied(&self) -> bool {
        match self.level {
            Level::Project => self
                .project
                .as_ref()
                .is_some_and(|p| p.applied == Applied::Yes),
            Level::User => self.duties.holder == Level::User,
        }
    }

    /// The repository root, else the directory the session runs in.
    pub(crate) fn root(&self) -> &Path {
        self.project.as_ref().map_or(&self.cwd, |p| &p.root)
    }
}

/// The nearest directory from `start` up to `top` holding one of the project files, in their preference order.
fn nearest(start: &Path, top: &Path) -> Option<PathBuf> {
    PROJECT_FILES.iter().find_map(|f| {
        start
            .ancestors()
            .take_while(|d| d.starts_with(top))
            .find(|d| d.join(f).is_file())
            .map(Path::to_path_buf)
    })
}

/// Resolves the scope of `envelope` at `level` (09.17), once.
pub(crate) fn resolve(world: &World, envelope: &Envelope, level: Level) -> Scope {
    let cwd = envelope
        .cwd
        .clone()
        .or_else(|| world.env.claude_project_dir())
        .or_else(|| world.env.cwd().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("/"));
    let project = world.git.toplevel(&cwd).ok().and_then(|top| {
        let top = top.canonicalize().unwrap_or(top);
        let start = cwd.canonicalize().unwrap_or_else(|_| cwd.clone());
        let root = nearest(&start, &top)?;
        let repo = RepoId::of_root(&root).ok()?;
        let applied =
            if root.join(SHARED_RECORD).is_file() || world.home.machine_record(&repo).is_file() {
                Applied::Yes
            } else {
                Applied::No
            };
        Some(Project {
            git: world.git.repo(&root),
            root,
            repo,
            applied,
        })
    });
    let user = match world.env.claude_config_dir() {
        Some(d) if d.join(USER_RECORD).is_file() => Applied::Yes,
        _ => Applied::No,
    };
    let (store, notes) = match &project {
        Some(p) => (
            SessionStore::at(world.home.session_dir(&p.repo, &envelope.session)),
            NoteStore::in_dir(&world.home.notes_dir(&p.repo)),
        ),
        None => (
            SessionStore::at(world.home.user_session_dir(&envelope.session)),
            NoteStore::in_dir(&world.home.user_state_dir().join("notes")),
        ),
    };
    Scope {
        level,
        project,
        duties: Duties::of(user),
        store,
        notes,
        cwd,
    }
}
