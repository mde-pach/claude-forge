//! Norms files (spec 05.3–05.9, R29): one file per active pack for the norms holding in all of its units, one per
//! distinct narrower unit set, with `paths:` frontmatter where the root unit is not among them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::hash::Sha256Hex;
use forge_model::Plan;

/// Claude Code's rules directory, where norms files go.
pub const RULES_DIR: &str = ".claude/rules";

/// The defaults line (spec 05 "Defaults line").
pub const DEFAULTS: &str = "These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.";

/// The hex digits of a narrower unit set's file name suffix (05.3).
const SET_HASH: usize = 8;

/// The file name stem of a pack's norms files (`forge-<pack id, / as ->`, 05.3).
fn stem(pack: &str) -> String {
    format!("forge-{}", pack.replace('/', "-"))
}

/// The norms files as written in a repository: what the session compares the norms that hold with (05.11–05.13).
#[derive(Debug, Clone, Default)]
pub struct Written(Vec<(String, String)>);

impl Written {
    /// The norms files under the repository at `root` (none when it has no rules directory).
    pub fn read(root: &Path) -> Written {
        let files = std::fs::read_dir(root.join(RULES_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                (name.starts_with("forge-") && name.ends_with(".md"))
                    .then(|| std::fs::read_to_string(e.path()).ok().map(|t| (name, t)))
                    .flatten()
            })
            .collect();
        Written(files)
    }

    /// The norm texts `pack`'s files hold: each file's body without the frontmatter and the defaults line.
    pub fn texts_of(&self, pack: &str) -> Vec<String> {
        let stem = stem(pack);
        let is_file_of = |name: &str| {
            name.strip_suffix(".md").and_then(|n| n.strip_prefix(&stem)).is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .strip_prefix('-')
                        .is_some_and(|h| h.len() == SET_HASH && h.chars().all(|c| c.is_ascii_hexdigit()))
            })
        };
        let mut files: Vec<&(String, String)> = self.0.iter().filter(|(name, _)| is_file_of(name)).collect();
        files.sort();
        files
            .into_iter()
            .flat_map(|(_, content)| {
                let body = content
                    .strip_prefix("---\n")
                    .and_then(|rest| rest.split_once("\n---\n").map(|(_, b)| b))
                    .unwrap_or(content);
                body.split("\n\n").map(str::trim).filter(|t| !t.is_empty() && *t != DEFAULTS).map(str::to_owned)
            })
            .collect()
    }
}

struct NormsFile {
    dirs: Vec<String>,
    texts: Vec<String>,
}

/// The norms files of a project plan: `(repository path, content)`, in path order.
pub(crate) fn files(plan: &Plan<'_, '_>) -> Vec<(String, String)> {
    let units = plan.facts().units();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out: BTreeMap<String, NormsFile> = BTreeMap::new();
    for pack in plan.facts().catalog().packs() {
        let Some(pack_at) = plan.activation().at(&pack.id) else {
            continue;
        };
        let pack_dirs = pack_at.dirs(units);
        let stem = stem(pack.id.as_str());
        for n in plan.norms().iter().filter(|n| n.pack.id == pack.id) {
            let Some(at) = n.placement.at() else { continue };
            let text = n.norm.text.trim().to_owned();
            if text.is_empty() || !seen.insert(text.clone()) {
                continue;
            }
            let dirs = at.dirs(units);
            let name = if dirs == pack_dirs {
                format!("{RULES_DIR}/{stem}.md")
            } else {
                let lines: String = dirs.iter().map(|d| format!("{d}\n")).collect();
                let hash = Sha256Hex::of_bytes(lines.as_bytes()).to_string();
                format!("{RULES_DIR}/{stem}-{}.md", &hash[..SET_HASH])
            };
            out.entry(name).or_insert_with(|| NormsFile { dirs, texts: Vec::new() }).texts.push(text);
        }
    }
    let scoped = |f: &NormsFile| !f.dirs.iter().any(String::is_empty);
    let all_scoped = out.values().all(scoped);
    let mut defaults_given = false;
    out.into_iter()
        .map(|(path, f)| {
            let mut s = String::new();
            if scoped(&f) {
                s.push_str("---\npaths:\n");
                for d in &f.dirs {
                    s.push_str(&format!("  - \"{d}/**\"\n"));
                }
                s.push_str("---\n");
            }
            if all_scoped || (!scoped(&f) && !defaults_given) {
                s.push_str(DEFAULTS);
                s.push_str("\n\n");
                defaults_given = true;
            }
            s.push_str(&f.texts.join("\n\n"));
            s.push('\n');
            (path, s)
        })
        .collect()
}
