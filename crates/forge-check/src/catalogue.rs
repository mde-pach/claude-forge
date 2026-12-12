//! Catalogue entries (spec 05 "Catalogues"): what one catalogue's entry rule matches in a file, and where a path's
//! reach lies. The files to read and the plan come from the caller; this module only parses and orders.

use std::collections::BTreeSet;

use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use forge_packs::model::items::{Catalogue, Reach};

use crate::exec::astgrep::{compile, grammar, hits};

/// One entry of a catalogue (05 Definitions).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// The repository path of its file.
    pub path: String,
    /// Its 1-based line.
    pub line: u32,
    /// The text its name metavariable binds.
    pub name: String,
    /// The match's first line, trimmed.
    pub signature: String,
}

impl Entry {
    /// The entry line: `<path>:<line>  <signature>` (05 Definitions).
    pub fn line_text(&self) -> String {
        format!("{}:{}  {}", self.path, self.line, self.signature)
    }
}

/// A catalogue's entry rule, compiled for its language's grammar.
pub struct EntryReader {
    lang: SupportLang,
    config: RuleConfig<SupportLang>,
    name: String,
}

impl EntryReader {
    /// The catalogue's entry rule compiled for `grammar_name`, or why it cannot be.
    pub fn new(catalogue: &Catalogue, grammar_name: &str) -> Result<EntryReader, String> {
        let lang = grammar(grammar_name).ok_or_else(|| format!("this Forge has no grammar {grammar_name}"))?;
        let config = compile(catalogue.id.as_str(), lang, &catalogue.entry.rule)?;
        Ok(EntryReader { lang, config, name: catalogue.entry.name.clone() })
    }

    /// The entries of the file at `path` holding `source`, in line order; a match whose name metavariable binds
    /// nothing is not an entry, and two matches with the same line and name are one (05.95).
    pub fn entries(&self, path: &str, source: &str) -> Vec<Entry> {
        let mut seen = BTreeSet::new();
        hits(&self.config, self.lang, source, &[self.name.as_str()])
            .into_iter()
            .filter_map(|h| {
                let name = h.bindings.get(&self.name)?.text.clone();
                seen.insert((h.line, name.clone())).then(|| Entry {
                    path: path.to_owned(),
                    line: h.line,
                    name,
                    signature: h.first,
                })
            })
            .collect()
    }
}

/// The directory of a repository path (`""` at the root).
pub fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn segments(dir: &str) -> Vec<&str> {
    dir.split('/').filter(|s| !s.is_empty()).collect()
}

/// Whether the file at `path` is in reach of a path in directory `from` (05 "Reach"): for `inherited`, its
/// directory is `from` or one above it (05.98). Both are in one unit; the caller checks that.
pub fn in_reach(reach: Reach, from: &str, path: &str) -> bool {
    match reach {
        Reach::Project => true,
        Reach::Inherited => {
            let (from, dir) = (segments(from), segments(dir_of(path)));
            dir.len() <= from.len() && from.starts_with(&dir)
        }
    }
}

/// The directories climbed from `from` to the deepest directory both are under, plus those descended to the
/// file's directory (05 "Distance").
pub fn distance(from: &str, path: &str) -> usize {
    let (from, dir) = (segments(from), segments(dir_of(path)));
    let common = from.iter().zip(&dir).take_while(|(a, b)| a == b).count();
    (from.len() - common) + (dir.len() - common)
}

/// Entries nearest first: by distance from `from`, then path, then line (05.97).
pub fn order(entries: &mut [Entry], from: &str) {
    entries.sort_by(|a, b| {
        (distance(from, &a.path), &a.path, a.line, &a.name).cmp(&(distance(from, &b.path), &b.path, b.line, &b.name))
    });
}
