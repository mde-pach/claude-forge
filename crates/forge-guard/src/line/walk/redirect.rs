//! Redirections, heredocs and here-strings: what they hold, and the command they go to.

use tree_sitter::Node;

use super::flow::After;
use super::{Pending, Raw, Walker, index, named, text};
use crate::line::{Redirect, Stage, Word};

/// Where a heredoc's parts go.
struct HeredocParts<'t, 'p> {
    pending: &'p mut Pending,
    continuation: &'p mut Vec<Node<'t>>,
    right: &'p mut Vec<Node<'t>>,
}

impl Walker<'_> {
    pub(super) fn redirected(&mut self, n: Node, src: &[u8]) -> After {
        let mut pending = Pending::default();
        let mut continuation: Vec<Node> = Vec::new();
        let mut right: Vec<Node> = Vec::new();
        let mut body = None;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match (n.field_name_for_child(i), k.kind()) {
                (Some("body"), _) => body = Some(k),
                (Some("redirect"), "heredoc_redirect") => self.heredoc(
                    k,
                    src,
                    &mut HeredocParts { pending: &mut pending, continuation: &mut continuation, right: &mut right },
                ),
                (_, "herestring_redirect") => pending.input = Some(self.herestring(k, src)),
                (Some("redirect"), _) => pending.redirects.push(self.file_redirect(k, src)),
                _ => {}
            }
        }
        let Some(body) = body else { return self.redirections(pending) };
        // a heredoc piped on (`cat <<EOF | sh`): the body command is the pipeline's first stage
        let pipe = (!continuation.is_empty()).then(|| self.new_pipeline());
        let mut after = self.body_with(body, src, pending, pipe);
        if let Some(id) = pipe {
            after = self.stays();
            for (i, k) in continuation.into_iter().enumerate() {
                self.stage(k, src, Stage { pipeline: id, index: index(i) + 1 }, true);
            }
        }
        for k in right {
            self.goes_on(&after);
            after = self.stmt(k, src);
        }
        after
    }

    /// The redirections of what is no simple command (`(…) > f`, `> f`), opened where the shell is.
    pub(super) fn redirections(&mut self, pending: Pending) -> After {
        let Pending { redirects, input } = pending;
        if redirects.is_empty() {
            return self.stays();
        }
        self.emit(Raw { assigns: vec![], words: vec![], redirects, input, stage: None })
    }

    /// Walks the body of a redirected statement, its redirections and input going to the command they apply to:
    /// the command itself, a pipeline's last stage, or (tree-sitter attaches them to a whole `a && b <<EOF` list)
    /// the list's last command.
    fn body_with(&mut self, body: Node, src: &[u8], mut pending: Pending, pipe: Option<u32>) -> After {
        match body.kind() {
            "command" => {
                self.pending = Some(pending);
                if let Some(id) = pipe {
                    self.stage = Some(Stage { pipeline: id, index: 0 });
                }
                let after = self.command(body, src);
                self.pending = None;
                after
            }
            "pipeline" => {
                let id = self.new_pipeline();
                let stages = named(body);
                let last = stages.len().saturating_sub(1);
                for (i, k) in stages.into_iter().enumerate() {
                    if i == last {
                        let pending = std::mem::take(&mut pending);
                        if k.kind() == "command" {
                            self.pending = Some(pending);
                        } else {
                            self.redirections(pending);
                        }
                    }
                    self.stage(k, src, Stage { pipeline: id, index: index(i) }, true);
                }
                self.stays()
            }
            "list" => self.list(body, src, |w, last, src| w.body_with(last, src, pending, pipe)),
            _ => {
                self.redirections(pending);
                self.stmt(body, src)
            }
        }
    }

    fn heredoc<'t>(&mut self, n: Node<'t>, src: &[u8], parts: &mut HeredocParts<'t, '_>) {
        let HeredocParts { pending, continuation, right } = parts;
        let mut strip_tabs = false;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match (n.field_name_for_child(i), k.kind()) {
                (_, "<<-") => strip_tabs = true,
                (_, "heredoc_body") => {
                    let body = text(k, src);
                    pending.input = Some(if strip_tabs {
                        body.lines().map(|l| l.trim_start_matches('\t')).collect::<Vec<_>>().join("\n")
                    } else {
                        body.to_owned()
                    });
                }
                (Some("redirect"), _) => pending.redirects.push(self.file_redirect(k, src)),
                (Some("right"), _) => right.push(k),
                (_, "pipeline") => {
                    let mut c = k.walk();
                    continuation.extend(k.named_children(&mut c));
                }
                // a command after the delimiter word on the same line (`<<EOF; ls`)
                (None, kind) if k.is_named() && !kind.starts_with("heredoc") => right.push(k),
                _ => {}
            }
        }
    }

    pub(super) fn herestring(&mut self, n: Node, src: &[u8]) -> String {
        let kids = named(n).into_iter().filter(|k| k.kind() != "file_descriptor");
        kids.map(|k| self.word(k, src).text).collect()
    }

    pub(super) fn file_redirect(&mut self, n: Node, src: &[u8]) -> Redirect {
        let mut op = String::new();
        let mut target: Option<Word> = None;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match n.field_name_for_child(i) {
                Some("descriptor") => op.insert_str(0, text(k, src)),
                Some("destination") => {
                    let w = self.word(k, src);
                    match target.as_mut() {
                        None => target = Some(w),
                        Some(t) => t.text.push_str(&w.text),
                    }
                }
                _ if !k.is_named() => op.push_str(text(k, src)),
                _ => {}
            }
        }
        Redirect { op, target: target.unwrap_or_default() }
    }
}
