//! A language's server as the pack host gives it to the type service: each question is a call into pack code, so a
//! panic in one is a failure of that question, and the server is then dead (its supervisor starts another, 06.114).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use forge_packs::CodeKind;
use forge_sdk::lsp::Lsp;
use forge_sdk::types::{
    Asked, DiagFile, FileChange, FileDiagnostics, Findings, Match, RunningServer, ServedFile, ServerError, TypeServer,
};

use super::caught;

/// The server of the `type-service` code `name`.
pub(super) struct Guarded {
    name: String,
    server: Box<dyn TypeServer>,
    /// Its code panicked: what it holds of its files cannot be trusted.
    broke: bool,
}

impl Guarded {
    pub(super) fn new(name: &str, server: Box<dyn TypeServer>) -> Guarded {
        Guarded { name: name.to_owned(), server, broke: false }
    }

    /// Asks the server; a panic is a failure.
    fn ask<R>(&mut self, ask: impl FnOnce(&mut dyn TypeServer) -> Result<R, ServerError>) -> Result<R, ServerError> {
        let answer = caught(CodeKind::TypeService, &self.name, || ask(self.server.as_mut()));
        self.broke |= answer.is_err();
        answer.map_err(|e| ServerError::Failed(e.to_string()))?
    }

    /// Tells the server something it does not answer.
    fn tell(&mut self, tell: impl FnOnce(&mut dyn TypeServer)) {
        // a failure here is said by the next question: its server is dead
        let _ = self.ask(|s| {
            tell(s);
            Ok(())
        });
    }
}

impl RunningServer for Guarded {
    fn describe(&self) -> String {
        self.server.describe()
    }

    fn alive(&self) -> bool {
        !self.broke && self.server.alive()
    }

    fn stop(&mut self) {
        self.tell(|s| s.stop());
    }

    fn changed(&mut self, changes: &[FileChange]) {
        self.tell(|s| s.changed(changes));
    }

    fn relay(&mut self) -> Option<&mut Lsp> {
        self.server.relay()
    }
}

impl TypeServer for Guarded {
    fn asking(&mut self) {
        self.tell(|s| s.asking());
    }

    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError> {
        self.ask(|s| s.find(matches))
    }

    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        self.ask(|s| s.diagnose(files))
    }

    fn served(&mut self, asked: &Asked, gone: &AtomicBool) -> Result<Vec<ServedFile>, ServerError> {
        self.ask(|s| s.served(asked, gone))
    }

    fn module_separator(&self) -> char {
        self.server.module_separator()
    }

    fn preload(&self) -> Vec<PathBuf> {
        self.server.preload()
    }

    fn warm(&mut self, file: &Path) {
        self.tell(|s| s.warm(file));
    }
}
