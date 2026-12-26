//! What the extensions share: one call's view of its request ([`Call`], [`Setup`]), the crate's failures
//! ([`ExtError`]) and how they become a response, running a declared tool's operation ([`tools`]) and small text
//! helpers ([`text`]). The project's files are read with forge-core's readers.
//!
//! An extension sees only its request: the files, change, roles, data and tools its code entry declared (spec
//! 08.57). It reads the repository through [`FileView`]s of the unit and of the change's base copies, never outside
//! them, and reaches processes only through [`Ports`].

pub(crate) mod env_template;
pub(crate) mod pyast;
pub(crate) mod text;
pub(crate) mod tools;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_sdk::Ports;
use forge_sdk::SdkError;
use forge_sdk::action::{ActionRequest, ActionResponse, Candidate, Change, Coverage, Location, Nowhere, Severity};
use forge_sdk::files::FileView;
use forge_sdk::setup::{SetupRequest, SetupResponse};
use forge_sdk::tools::ToolFinding;
use serde::de::DeserializeOwned;

/// A regular expression literal compiled once: `regex!(r"^\s*#")` is a `&'static Pattern`.
macro_rules! regex {
    ($src:expr) => {{
        static RE: forge_core::pattern::Fixed = forge_core::pattern::fixed($src);
        &*RE
    }};
}
pub(crate) use regex;

/// Why an extension could not do its work. A check answers it as the SDK says (spec 08.60),
/// a setup action as `Failed`; neither fails the run.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ExtError {
    /// The SDK refused (an undeclared role, data or tool; data of the wrong shape; a file it cannot read).
    #[error(transparent)]
    Sdk(#[from] SdkError),
    /// The code expected an operation with `findings` (or without) and the tool file says otherwise.
    #[error("{tool}'s operation {op} is not read the way its code expects (a tool file and its code disagree)")]
    OtherAnswer {
        /// The tool.
        tool: String,
        /// The operation.
        op: String,
    },
    /// Pack data or a `with`/`value` the code cannot use (a pattern that does not compile).
    #[error("{what}: {why}")]
    Unusable {
        /// What was read.
        what: String,
        /// Why it cannot be used.
        why: String,
    },
    /// A temporary file of the call's own could not be written.
    #[error("could not write {}: {source}", .path.display())]
    Write {
        /// The path.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
}

/// Creates `dir`, of the call's own, and its parents.
pub(crate) fn create_dir(dir: &Path) -> Result<(), ExtError> {
    std::fs::create_dir_all(dir).map_err(|source| ExtError::Write { path: dir.to_path_buf(), source })
}

impl ExtError {
    /// The response a check gives for it (08.60).
    fn into_response(self) -> ActionResponse {
        match self {
            ExtError::Sdk(e) => ActionResponse::failed(e),
            other => ActionResponse::failure(&other),
        }
    }
}

/// What a check's own code returns: its response, or why it could not do its work.
pub(crate) type Answer = Result<ActionResponse, ExtError>;

/// Runs a check's code on its request and answers its response; its failure becomes a skip or a note.
pub(crate) fn respond(request: &ActionRequest, ports: &Ports<'_>, code: fn(&Call<'_>) -> Answer) -> ActionResponse {
    code(&Call::new(request, ports)).unwrap_or_else(ExtError::into_response)
}

/// [`respond`], for a check that judges what the change does.
pub(crate) fn respond_to_change(
    request: &ActionRequest,
    change: &Change,
    ports: &Ports<'_>,
    code: fn(&Call<'_>, &Change) -> Answer,
) -> ActionResponse {
    code(&Call::new(request, ports), change).unwrap_or_else(ExtError::into_response)
}

/// Runs a setup action's code on its request; its failure becomes `Failed` with the reason.
pub(crate) fn propose(
    request: &SetupRequest,
    code: fn(&Setup<'_>) -> Result<SetupResponse, ExtError>,
) -> SetupResponse {
    code(&Setup::new(request)).unwrap_or_else(|e| SetupResponse::Failed(e.to_string()))
}

/// One call of a check: its request, its ports, and a view of the unit.
pub(crate) struct Call<'a> {
    /// The request.
    pub(crate) req: &'a ActionRequest,
    /// The ports.
    pub(crate) ports: &'a Ports<'a>,
    unit: FileView,
}

impl<'a> Call<'a> {
    fn new(req: &'a ActionRequest, ports: &'a Ports<'a>) -> Call<'a> {
        Call { req, ports, unit: FileView::new(req.unit_dir()) }
    }

    /// The unit's files.
    pub(crate) fn unit(&self) -> &FileView {
        &self.unit
    }

    /// Writes the call's temporary file `rel`, its missing directories made; its path.
    pub(crate) fn write_tmp(&self, rel: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> Result<PathBuf, ExtError> {
        let path = self.req.tmp.join(rel);
        path.parent().map_or(Ok(()), create_dir)?;
        std::fs::write(&path, bytes).map_err(|source| ExtError::Write { path: path.clone(), source })?;
        Ok(path)
    }

    /// The run's files for this action, unit-relative: the changed files in scope, or every one in the whole
    /// project.
    pub(crate) fn files(&self) -> &'a [String] {
        &self.req.files
    }

    /// The change, `None` for the whole project.
    pub(crate) fn change(&self) -> Option<&'a Change> {
        match &self.req.change {
            Coverage::Change(c) => Some(c),
            Coverage::Whole => None,
        }
    }

    /// Whether `rel` is one of the change's paths (deleted ones included).
    pub(crate) fn is_changed(&self, rel: &str) -> bool {
        self.change().is_some_and(|c| c.is_changed(rel))
    }

    /// The text of `rel` now, a changed symbolic link's its link text (08.70); `None` when there is no such file. In a
    /// run at the base in the working tree (08.71), its text there.
    pub(crate) fn read(&self, rel: &str) -> Result<Option<String>, ExtError> {
        self.unit.path(rel)?;
        if self.req.as_base.is_some() {
            return self.before(rel);
        }
        match self.change().filter(|c| c.is_changed(rel)) {
            Some(c) => Ok(c.text_now(&self.req.unit_dir(), rel)),
            None => Ok(self.unit.read_text(rel)?),
        }
    }

    /// The text of `rel` at the base: its base copy when the change touched it, the file itself when not; `None`
    /// when the base has no such file (or there is no base).
    pub(crate) fn before(&self, rel: &str) -> Result<Option<String>, ExtError> {
        // a path that leaves the unit is refused, as `read` refuses it
        self.unit.path(rel)?;
        Ok(self.change().and_then(|c| c.text_at_base(&self.req.unit_dir(), rel)))
    }

    /// The lines of `rel` the `change` added (08.12), each with its number from 1.
    pub(crate) fn added_lines(&self, change: &Change, rel: &str) -> Result<Vec<(u32, String)>, ExtError> {
        let text = self.read(rel)?.unwrap_or_default();
        Ok(text
            .lines()
            .enumerate()
            .map(|(i, l)| (forge_core::lines::number(i), l))
            .filter(|(n, _)| change.is_added(rel, *n))
            .map(|(n, l)| (n, l.to_owned()))
            .collect())
    }

    /// The lines of `rel`'s base copy the `change` removed (every one of a deleted file).
    pub(crate) fn removed_lines(&self, change: &Change, rel: &str) -> Result<Vec<String>, ExtError> {
        let before = change.text_at_base(&self.req.unit_dir(), rel).unwrap_or_default();
        let now = self.read(rel)?.unwrap_or_default();
        Ok(forge_core::lines::removed(&before, &now).into_iter().map(str::to_owned).collect())
    }

    /// The unit's files `keep` takes (the request's listing: excluded files left out), those under a directory of
    /// `skip` (unit-relative) left out too.
    pub(crate) fn listed_where(&self, skip: &[String], keep: impl Fn(&str) -> bool) -> Vec<String> {
        let skipped = |f: &str| skip.iter().any(|d| forge_core::relpath::under(d, f));
        self.req.listing.iter().filter(|f| !skipped(f) && keep(f)).cloned().collect()
    }

    /// The files of the declared role `name`, unit-relative.
    pub(crate) fn role(&self, name: &str) -> Result<&'a [String], ExtError> {
        Ok(self.req.role(name)?)
    }

    /// The directories holding the files of `roles`, the top-most ones: what a walk or a tool's scan leaves out.
    pub(crate) fn role_dirs(&self, roles: &[String]) -> Result<Vec<String>, ExtError> {
        let mut dirs: BTreeSet<&str> = BTreeSet::new();
        for r in roles {
            dirs.extend(self.role(r)?.iter().map(|f| text::dir_of(f)).filter(|d| !d.is_empty()));
        }
        let inside = |d: &str| dirs.iter().any(|o| *o != d && forge_core::relpath::under(o, d));
        Ok(dirs.iter().filter(|d| !inside(d)).map(|d| (*d).to_owned()).collect())
    }

    /// Whether `rel` is a file of the declared role `name`.
    pub(crate) fn in_role(&self, name: &str, rel: &str) -> Result<bool, ExtError> {
        Ok(self.role(name)?.iter().any(|f| f == rel))
    }

    /// The declared data `name`, read as `T`.
    pub(crate) fn data<T: DeserializeOwned>(&self, name: &str) -> Result<T, ExtError> {
        Ok(self.req.data.get(name)?)
    }

    /// The action's `with`, read as `T`.
    pub(crate) fn with<T: DeserializeOwned>(&self) -> Result<T, ExtError> {
        Ok(self.req.with()?)
    }

    /// The rule's severity: what a candidate weighs unless the extension says otherwise.
    pub(crate) fn severity(&self) -> Severity {
        self.req.rule.severity
    }

    /// A candidate of the rule's severity at a line of `file` (line 0: the file as a whole).
    pub(crate) fn at_line(&self, file: &str, line: u32, message: impl Into<String>) -> Candidate {
        let location = match line {
            0 => Location::File { file: file.to_owned() },
            line => Location::Line { file: file.to_owned(), line, column: None },
        };
        candidate(location, message, self.severity())
    }

    /// A tool's finding as a candidate of the rule's severity, with its code: at its line, about its file as a
    /// whole, or nowhere.
    pub(crate) fn tool_finding(&self, f: ToolFinding) -> Candidate {
        let location = match (f.file, f.line) {
            (Some(file), Some(line)) if line > 0 => Location::Line { file, line, column: f.column },
            (Some(file), _) => Location::File { file },
            (None, _) => Location::Nowhere(Nowhere::Nowhere),
        };
        Candidate { code: f.code, unread: f.unread, ..candidate(location, f.message, self.severity()) }
    }

    /// A candidate of the rule's severity about `file` as a whole.
    pub(crate) fn at_file(&self, file: &str, message: impl Into<String>) -> Candidate {
        candidate(Location::File { file: file.to_owned() }, message, self.severity())
    }
}

/// A candidate at `location`.
pub(crate) fn candidate(location: Location, message: impl Into<String>, severity: Severity) -> Candidate {
    Candidate { location, message: message.into(), code: None, severity, unread: false, same: None }
}

/// One call of a setup action: its request and a view of the unit. Setup actions propose; they run nothing.
pub(crate) struct Setup<'a> {
    /// The request.
    pub(crate) req: &'a SetupRequest,
    unit: FileView,
}

impl<'a> Setup<'a> {
    fn new(req: &'a SetupRequest) -> Setup<'a> {
        Setup { req, unit: FileView::new(req.unit_dir()) }
    }

    /// The unit's files.
    pub(crate) fn unit(&self) -> &FileView {
        &self.unit
    }

    /// The text of `rel`; `None` when there is no such file.
    pub(crate) fn read(&self, rel: &str) -> Result<Option<String>, ExtError> {
        Ok(self.unit.read_text(rel)?)
    }

    /// The action's value, read as `T`.
    pub(crate) fn value<T: DeserializeOwned>(&self) -> Result<T, ExtError> {
        Ok(self.req.value()?)
    }

    /// The declared data `name`, read as `T`.
    pub(crate) fn data<T: DeserializeOwned>(&self, name: &str) -> Result<T, ExtError> {
        Ok(self.req.data.get(name)?)
    }
}
