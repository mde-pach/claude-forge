//! Where Forge keeps a project's state and cache (spec 12, "State root", "Cache root"), and the JSON a person reads
//! from it: `forge status --json` sections and notes, `forge pack validate --json` issues. Paths are computed as
//! spec 12 says, never asked of Forge.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::files::sha256_hex;
use crate::project::Project;
use crate::report::{of_kind, texts};
use crate::run::{Forge, Run};

/// The repo id of a repository root (12 Definitions): the first 16 hex digits of the sha256 of its physical path.
pub fn repo_id(root: &Path) -> String {
    let physical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    sha256_hex(physical.display().to_string())[..16].to_string()
}

/// The socket of the type service of repository `repo` (06.124): `<cache>/types/<repo-id>.sock`, else, for a path
/// longer than 103 bytes, `<tmpdir>/forge-<the first 16 hex digits of its sha256>.sock`.
pub(crate) fn types_socket_of(cache: &Path, repo: &str, tmpdir: &Path) -> PathBuf {
    let own = cache.join("types").join(format!("{repo}.sock"));
    let path = own.display().to_string();
    if path.len() <= 103 { own } else { tmpdir.join(format!("forge-{}.sock", &sha256_hex(path)[..16])) }
}

impl Project {
    // ----- state root (12 "State root") -----

    /// This project's repo id (12 Definitions).
    pub fn repo_id(&self) -> String {
        repo_id(self.root())
    }

    /// `<state>/<repo-id>/`: everything Forge keeps about this repository on this machine.
    pub fn repo_state(&self) -> PathBuf {
        self.state_root().join(self.repo_id())
    }

    /// `<state>/<repo-id>/record.toml`: the machine record (chapter 10).
    pub fn machine_record(&self) -> PathBuf {
        self.repo_state().join("record.toml")
    }

    /// `<state>/<repo-id>/sessions/<session>/`: one session's store (09.103).
    pub fn session_store(&self, session: &str) -> PathBuf {
        self.repo_state().join("sessions").join(session)
    }

    /// `<state>/user/sessions/<session>/`: one user-level session's store.
    pub fn user_session_store(&self, session: &str) -> PathBuf {
        self.state_root().join("user/sessions").join(session)
    }

    /// `<state>/<repo-id>/rules/<rule id>/`: a rule's state directory (04.131).
    pub fn rule_state(&self, rule: &str) -> PathBuf {
        self.repo_state().join("rules").join(rule)
    }

    /// `<state>/<repo-id>/capabilities.log`: the selector's decisions and the agent's loads (chapter 05).
    pub fn capability_log_path(&self) -> PathBuf {
        self.repo_state().join("capabilities.log")
    }

    /// The capability log's text (empty when absent).
    pub fn capability_log(&self) -> String {
        fs::read_to_string(self.capability_log_path()).unwrap_or_default()
    }

    /// `<state>/facts/`: what each tool executable is and reports, shared by every repository.
    pub fn facts_dir(&self) -> PathBuf {
        self.state_root().join("facts")
    }

    /// `<state>/user/selector/`: the capability selector's consent and key (05.40).
    pub fn selector_dir(&self) -> PathBuf {
        self.state_root().join("user/selector")
    }

    // ----- config and cache roots -----

    /// The config root (`$XDG_CONFIG_HOME/forge`, 12.49).
    pub fn config_root(&self) -> PathBuf {
        self.sandbox().join("config/forge")
    }

    /// The type service's socket of this repository (`types_socket_of`), when it exists.
    pub fn types_socket(&self) -> Option<PathBuf> {
        Some(types_socket_of(&self.cache_root(), &self.repo_id(), &self.tmp())).filter(|sock| sock.exists())
    }

    // ----- a cold cache -----

    /// `claude-forge <args>` with an empty cache of this test's own and no read-only tool cache: nothing is
    /// installed, every tool is downloaded again. Makes the project's cache private ([`Project::private_cache`]).
    pub fn cold<I, S>(&self, args: I) -> Forge<'_>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.private_cache();
        self.forge_cmd().args(args).env_remove("FORGE_TOOL_CACHE")
    }

    // ----- `forge pack validate --json` -----

    /// `forge pack validate --json`'s run.
    pub fn pack_validate(&self) -> Run {
        self.forge(["pack", "validate", "--json"])
    }

    /// The load issues, which must make `forge pack validate` exit 1.
    #[track_caller]
    pub fn load_errors(&self) -> Vec<Value> {
        let run = self.pack_validate();
        run.exit(1);
        run.load_issues()
    }

    /// Asserts a load issue in a file whose path ends with `file`, whose message contains `message`.
    #[track_caller]
    pub fn assert_refused(&self, file: &str, message: &str) -> &Self {
        let issues = self.load_errors();
        assert!(
            issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(file))
                && i["message"].as_str().is_some_and(|m| m.contains(message))),
            "no load issue in {file} saying {message:?}: {issues:#?}"
        );
        self
    }

    /// Asserts a load issue in a file whose path contains `file`, at a JSON pointer starting with `pointer` (02.52,
    /// 02.61); returns it.
    #[track_caller]
    pub fn assert_refused_at(&self, file: &str, pointer: &str) -> Value {
        let issues = self.load_errors();
        issues
            .iter()
            .find(|i| {
                i["file"].as_str().is_some_and(|f| f.contains(file))
                    && i["pointer"].as_str().is_some_and(|ptr| ptr.starts_with(pointer))
            })
            .cloned()
            .unwrap_or_else(|| panic!("no load issue in {file} at {pointer}: {issues:#?}"))
    }

    /// Asserts a load issue whose message contains `text`; returns it.
    #[track_caller]
    pub fn assert_refused_saying(&self, text: &str) -> Value {
        let issues = self.load_errors();
        issues
            .iter()
            .find(|i| i["message"].as_str().is_some_and(|m| m.contains(text)))
            .cloned()
            .unwrap_or_else(|| panic!("no load issue saying {text:?}: {issues:#?}"))
    }

    /// Asserts the packs load: `forge pack validate --json` exits 0.
    #[track_caller]
    pub fn assert_loads(&self) -> &Self {
        self.pack_validate().success();
        self
    }

    // ----- `forge status`, `forge explain` -----

    /// `forge status` as text, which must exit 0 (11.20).
    #[track_caller]
    pub fn status_text(&self) -> String {
        let run = self.forge(["status"]);
        run.success();
        run.stdout
    }

    /// `forge explain <id> --json`, which must exit 0.
    #[track_caller]
    pub fn explain(&self, id: &str) -> Value {
        let run = self.forge(["explain", id, "--json"]);
        run.success();
        run.json()
    }

    /// The notes recorded so far, of `kind`, read (and cleared) through `forge status --json`.
    #[track_caller]
    pub fn take_notes_of(&self, kind: &str) -> Vec<Value> {
        of_kind(&self.take_notes(), kind)
    }

    /// The text of every note recorded so far, read (and cleared) through `forge status --json`.
    #[track_caller]
    pub fn take_note_texts(&self) -> Vec<String> {
        texts(&self.take_notes())
    }
}
