//! What compiling an enforcement of several parts needs: where its texts are written and what they may name, each
//! refusal reported at its place.

use std::fmt::Display;

use forge_core::template::{Hole, Template};

use crate::issues::FileRef;
use crate::load::Ctx;

/// The file an enforcement is written in, and what its texts may name.
pub(super) struct Compile<'a, 'c> {
    pub(super) file: &'a FileRef,
    pub(super) ctx: &'a mut Ctx<'c>,
}

/// What `read` makes of a part that may be left out: `Some(None)` where it is, `None` where it is refused.
pub(super) fn optional<W, T>(written: Option<W>, read: impl FnOnce(W) -> Option<T>) -> Option<Option<T>> {
    match written {
        Some(written) => read(written).map(Some),
        None => Some(None),
    }
}

impl Compile<'_, '_> {
    pub(super) fn refused<T>(&mut self, pointer: impl Into<String>, why: impl Display) -> Option<T> {
        self.ctx.issues.error(self.file, pointer.into(), why.to_string());
        None
    }

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    pub(super) fn template<H: Hole>(&mut self, text: &str, pointer: String) -> Option<Template<H>> {
        Template::parse(text).map_err(|e| self.refused::<()>(pointer, e)).ok()
    }
}
