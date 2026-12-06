//! Norms files (spec 05.3–05.9, R29): one file per active pack for the norms holding in all of its units, one per
//! distinct narrower unit set, with `paths:` frontmatter where the root unit is not among them.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::hash::Sha256Hex;
use forge_model::Plan;

/// Claude Code's rules directory, where norms files go.
pub const RULES_DIR: &str = ".claude/rules";

/// The defaults line (spec 05 "Defaults line").
pub const DEFAULTS: &str = "These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.";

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
        let stem = format!("forge-{}", pack.id.as_str().replace('/', "-"));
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
                format!("{RULES_DIR}/{stem}-{}.md", &hash[..8])
            };
            out.entry(name)
                .or_insert_with(|| NormsFile {
                    dirs,
                    texts: Vec::new(),
                })
                .texts
                .push(text);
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
