//! Where the statements of a script run: a `cd` that succeeds moves what follows it, one that fails does not, and which
//! it does is known only from what is joined to it by `&&`, `||` and `if` (spec 04.101).

use tree_sitter::Node;

use super::{Walker, named};
use crate::line::Dirs;

/// Where the shell is after a statement; none: what follows it does not run (`exit`).
pub(super) struct After {
    /// When it succeeded.
    pub(super) ok: Dirs,
    /// When it failed.
    pub(super) failed: Dirs,
}

impl After {
    /// Whichever it did.
    fn either(&self) -> Dirs {
        self.ok.clone().or(&self.failed)
    }

    /// Of its negation.
    pub(super) fn negated(self) -> After {
        After { ok: self.failed, failed: self.ok }
    }

    /// Of this or `other`.
    fn or(self, other: &After) -> After {
        After { ok: self.ok.or(&other.ok), failed: self.failed.or(&other.failed) }
    }
}

impl Walker<'_> {
    /// Where a statement that moves nothing leaves the shell.
    pub(super) fn stays(&self) -> After {
        After { ok: self.dirs.clone(), failed: self.dirs.clone() }
    }

    /// What follows runs in `dirs`; where nothing would run, it is read as run where the shell was.
    fn enter(&mut self, dirs: Dirs) {
        if !dirs.is_empty() {
            self.dirs = dirs;
        }
    }

    /// What follows runs whatever the statement did.
    pub(super) fn goes_on(&mut self, after: &After) {
        self.enter(after.either());
    }

    /// The statements among `n`'s children, one after the other; one sent to the background (`&`) runs in its own shell.
    pub(super) fn sequence(&mut self, n: Node, src: &[u8]) -> After {
        self.statements(&children(n), src)
    }

    fn statements(&mut self, nodes: &[Node], src: &[u8]) -> After {
        let mut last = self.stays();
        for (i, k) in nodes.iter().enumerate().filter(|(_, k)| k.is_named()) {
            if nodes.get(i + 1).is_some_and(|next| next.kind() == "&") {
                let dirs = self.dirs.clone();
                self.stmt(*k, src);
                self.dirs = dirs;
                last = self.stays();
            } else {
                last = self.stmt(*k, src);
                self.goes_on(&last);
            }
        }
        last
    }

    /// `a && b`, `a || b`: `second` walks `b`, which runs where `a` leaves the shell when it succeeds, or fails.
    pub(super) fn list(&mut self, n: Node, src: &[u8], second: impl FnOnce(&mut Self, Node, &[u8]) -> After) -> After {
        let kids = named(n);
        let (Some(a), Some(b)) = (kids.first(), kids.last().filter(|_| kids.len() > 1)) else {
            return self.sequence(n, src);
        };
        let first = self.stmt(*a, src);
        if children(n).iter().any(|k| k.kind() == "||") {
            self.enter(first.failed);
            let then = second(self, *b, src);
            After { ok: first.ok.or(&then.ok), failed: then.failed }
        } else {
            self.enter(first.ok);
            let then = second(self, *b, src);
            After { ok: then.ok, failed: then.failed.or(&first.failed) }
        }
    }

    /// `if`: each body runs where its condition holding leaves the shell, the next clause where it fails does.
    pub(super) fn conditional(&mut self, n: Node, src: &[u8]) -> After {
        let kids = children(n);
        let (mut after, mut not_taken) = self.clause(&kids, src);
        let has_else = kids.iter().any(|k| k.kind() == "else_clause");
        for clause in kids.iter().filter(|k| matches!(k.kind(), "elif_clause" | "else_clause")) {
            self.enter(not_taken.clone());
            if clause.kind() == "else_clause" {
                after = after.or(&self.sequence(*clause, src));
            } else {
                let (taken, not) = self.clause(&children(*clause), src);
                after = after.or(&taken);
                not_taken = not;
            }
        }
        if !has_else {
            after.ok = after.ok.or(&not_taken);
        }
        after
    }

    /// The condition and the body of an `if` or an `elif`: where its body leaves the shell, and where its condition
    /// failing does.
    fn clause(&mut self, kids: &[Node], src: &[u8]) -> (After, Dirs) {
        let then = kids.iter().position(|k| k.kind() == "then").unwrap_or(kids.len());
        let end = kids.iter().position(|k| matches!(k.kind(), "elif_clause" | "else_clause")).unwrap_or(kids.len());
        let condition = self.statements(&kids[..then], src);
        self.enter(condition.ok);
        (self.statements(&kids[then.min(end)..end], src), condition.failed)
    }

    /// A loop or a `case`: each of its parts runs, or does not.
    pub(super) fn perhaps(&mut self, n: Node, src: &[u8]) -> After {
        let before = self.stays();
        let mut after = Dirs::default();
        for k in named(n) {
            if n.kind() == "case_statement" {
                self.dirs = before.ok.clone();
            }
            let part = self.stmt(k, src);
            self.goes_on(&part);
            after = after.or(&part.either());
        }
        self.dirs = after.or(&before.ok);
        self.stays()
    }
}

/// Every child of `n`, the operators and separators too.
fn children(n: Node<'_>) -> Vec<Node<'_>> {
    let mut c = n.walk();
    n.children(&mut c).collect()
}
