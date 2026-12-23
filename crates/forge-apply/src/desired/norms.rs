//! Norms files (spec 05.3–05.9): one file per active pack for the norms holding in all of its units, one per
//! distinct narrower unit set, with `paths:` frontmatter where the root unit is not among them.

use std::collections::BTreeMap;
use std::path::Path;

use forge_model::Plan;
use forge_packs::model::norms_file::{self, RULES_DIR};

/// The defaults line (spec 05 "Defaults line").
pub const DEFAULTS: &str = "These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.";

/// The files of the rules directory: what the session compares the norms that hold with (05.11–05.13).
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
                Some((name, std::fs::read_to_string(e.path()).ok()?))
            })
            .collect();
        Written(files)
    }

    /// The norm texts `pack`'s files hold: each file's body without the frontmatter and the defaults line.
    pub fn texts_of(&self, pack: &str) -> Vec<String> {
        let mut files: Vec<&(String, String)> =
            self.0.iter().filter(|(name, _)| norms_file::is_of(name, pack)).collect();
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

impl NormsFile {
    /// Whether it holds in some units only (the root unit, `""`, is not among them).
    fn scoped(&self) -> bool {
        !self.dirs.iter().any(String::is_empty)
    }

    /// Its content: `paths:` frontmatter when scoped, the defaults line when `defaults`, then its norms.
    fn render(&self, defaults: bool) -> String {
        let mut s = String::new();
        if self.scoped() {
            let paths: String = self.dirs.iter().map(|d| format!("  - \"{d}/**\"\n")).collect();
            s.push_str(&format!("---\npaths:\n{paths}---\n"));
        }
        if defaults {
            s.push_str(DEFAULTS);
            s.push_str("\n\n");
        }
        s.push_str(&self.texts.join("\n\n"));
        s.push('\n');
        s
    }
}

/// The norms of a project plan by file: the norms that hold, each text once (`Plan::holding_norms`).
fn by_file(plan: &Plan<'_, '_>) -> BTreeMap<String, NormsFile> {
    let units = plan.facts().units();
    let mut out: BTreeMap<String, NormsFile> = BTreeMap::new();
    for (n, text) in plan.holding_norms() {
        let (Some(pack_at), Some(at)) = (plan.activation().at(&n.pack.id), n.placement.at()) else {
            continue;
        };
        let dirs = at.dirs(units);
        let narrower = (dirs != pack_at.dirs(units)).then_some(dirs.as_slice());
        let path = format!("{RULES_DIR}/{}", norms_file::name(n.pack.id.as_str(), narrower));
        out.entry(path).or_insert_with(|| NormsFile { dirs, texts: Vec::new() }).texts.push(text);
    }
    out
}

/// The norms files of a project plan: `(repository path, content)`, in path order. The defaults line is in the
/// first file holding everywhere, or in every file when all are scoped.
pub(crate) fn files(plan: &Plan<'_, '_>) -> Vec<(String, String)> {
    let files = by_file(plan);
    let all_scoped = files.values().all(NormsFile::scoped);
    let mut defaults_given = false;
    files
        .into_iter()
        .map(|(path, f)| {
            let defaults = all_scoped || (!f.scoped() && !defaults_given);
            defaults_given |= defaults;
            (path, f.render(defaults))
        })
        .collect()
}
