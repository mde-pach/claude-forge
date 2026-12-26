//! What a JSON(C) or YAML text holds and where: the tree [`crate::jsonc`] and [`crate::yaml`] each parse, whose places
//! an editor changes one at a time, leaving the rest as written.

use std::ops::Range;

/// A node of a text's document, and where it is. `S` is what the parser keeps of a scalar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<S> {
    /// Its bytes: from its first key, dash, bracket or character to the end of its content, comments and line breaks
    /// after it left out. Empty for a value that is not written (YAML's `key:`), right after the key's colon.
    pub at: Range<usize>,
    /// Whether it is written between brackets (`[a, b]`, `{a: b}`), as JSON's collections all are.
    pub flow: bool,
    /// What it is.
    pub kind: Kind<S>,
}

/// What a [`Node`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind<S> {
    /// A scalar, or a YAML alias.
    Scalar(S),
    /// A list's items.
    List(Vec<Node<S>>),
    /// A mapping's entries, in source order: a repeated key's are all kept.
    Map(Vec<Member<S>>),
}

/// An entry of a mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member<S> {
    /// Its key, unquoted.
    pub key: String,
    /// Its bytes, from its key to the end of its value.
    pub at: Range<usize>,
    /// Its value.
    pub value: Node<S>,
}

impl<S> Node<S> {
    /// A mapping's value at `key` (the last of that key); `None` for a missing key or another node.
    pub fn get(&self, key: &str) -> Option<&Node<S>> {
        self.member(key).map(|m| &m.value)
    }

    fn member(&self, key: &str) -> Option<&Member<S>> {
        match &self.kind {
            Kind::Map(members) => members.iter().rev().find(|m| m.key == key),
            _ => None,
        }
    }

    /// Where the value at `path` starts: its key, or itself for an item of a list, which its index names; `None` when it
    /// is not there.
    pub(crate) fn place(&self, path: &[String]) -> Option<usize> {
        let (mut at, mut start) = (self, None);
        for segment in path {
            (at, start) = match &at.kind {
                Kind::List(items) => {
                    items.get(segment.parse::<usize>().ok()?).map(|item| (item, Some(item.at.start)))?
                }
                _ => at.member(segment).map(|m| (&m.value, Some(m.at.start)))?,
            };
        }
        start
    }
}
