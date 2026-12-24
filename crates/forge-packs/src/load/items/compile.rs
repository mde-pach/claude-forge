//! What compiling an enforcement of several parts needs: where its texts are written and what they may name, each
//! refusal reported at its place.

use std::fmt::Display;

use forge_core::template::{Hole, Template};

use crate::issues::{FileRef, RefusedEntry, ptr};
use crate::load::Ctx;

/// The file an enforcement is written in, and what its texts may name.
pub(super) struct Compile<'a, 'c> {
    pub(super) file: &'a FileRef,
    pub(super) ctx: &'a mut Ctx<'c>,
}

impl Compile<'_, '_> {
    pub(super) fn refused<T>(&mut self, pointer: impl Into<String>, why: impl Display) -> Option<T> {
        self.ctx.issues.error(self.file, pointer.into(), why.to_string());
        None
    }

    /// An entry of the list at `pointer`, refused.
    pub(super) fn refused_entry<T>(&mut self, pointer: &str, entry: &RefusedEntry) -> Option<T> {
        self.refused(ptr(pointer, entry.index), &entry.why)
    }

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    pub(super) fn template<H: Hole>(&mut self, text: &str, pointer: String) -> Option<Template<H>> {
        Template::parse(text).map_err(|e| self.refused::<()>(pointer, e)).ok()
    }
}
