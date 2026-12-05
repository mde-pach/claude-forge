//! Terraform and OpenTofu: tflint (validate and trivy are their adapters' readers, §16.5).

use std::collections::BTreeSet;

use forge_core::{NoteKind, Report};
use regex::Regex;

use forge_check::readers::Call;

use crate::support::cx::{self, Cx, dir_of, path_arg};

/// What `forge_tflint` reads (builtin data `tflint`, `packs/terraform/builtins/tflint.yaml`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TflintData {
    /// Forge's own config, before the provider rulesets.
    config: String,
    /// The provider rulesets Forge pins (their versions are forge-tools'), by the provider a
    /// lock file names (`hashicorp/<provider>`).
    rulesets: Vec<String>,
    /// A lock file's line naming the provider (`{provider}`).
    used: String,
    plugin: Plugin,
}

/// Where tflint finds a ruleset's plugin, and its config block (`{name}`, `{provider}`,
/// `{version}`).
#[derive(serde::Deserialize)]
struct Plugin {
    dir: String,
    block: String,
}

fn fill(t: &str, name: &str, provider: &str, version: &str) -> String {
    forge_core::template::fill_with(
        t,
        &[("name", name), ("provider", provider), ("version", version)],
    )
}

/// `forge_tf_dirs`: the directories of the in-scope .tf / .tofu files.
fn tf_dirs(cx: &Cx<'_>) -> Vec<String> {
    let d: BTreeSet<String> = cx
        .scope_files()
        .iter()
        .filter(|f| f.ends_with(".tf") || f.ends_with(".tofu"))
        .map(|f| dir_of(f))
        .collect();
    d.into_iter().collect()
}

/// `forge_tflint`: the pinned tflint in each directory of a changed .tf / .tofu file (every one
/// with --all), with a config of Forge's own (a project .tflint.hcl cannot disable rules): the
/// terraform ruleset's recommended preset, plus the pinned provider ruleset (builtin data
/// `tflint`: aws, google, azurerm) when a .terraform.lock.hcl of the repository lists that
/// provider. Every issue counts, whatever its
/// severity; a file tflint cannot parse is reported at its line.
pub fn tflint(cx: &Cx<'_>, _args: &[String]) -> Report {
    let mut r = Report::default();
    let dirs = tf_dirs(cx);
    if dirs.is_empty() {
        return r;
    }
    let data: TflintData = match cx.data("tflint") {
        Ok(d) => d,
        Err(r) => return r,
    };
    if let Err(n) = cx.pinned("tflint") {
        r.notes.push(n);
        return r;
    }
    let scratch = cx.scratch();
    let base = scratch
        .path()
        .join(format!("infra-tflint.{}", std::process::id()));
    let plugins = base.join("plugins");
    let _ = std::fs::create_dir_all(&plugins);
    let mut hcl = data.config.clone();
    let locks: Vec<String> = cx
        .repo_files(&["*.terraform.lock.hcl"])
        .iter()
        .filter_map(|l| cx.now(l))
        .collect();
    let catalog = forge_tools::Catalog::builtin();
    for p in &data.rulesets {
        let Ok(used) = Regex::new(&data.used.replace("{provider}", p)) else {
            r.notes.push(cx.note(
                NoteKind::ForgeFailure,
                format!(
                    "tflint data: used {:?} is not a regular expression",
                    data.used
                ),
            ));
            return r;
        };
        if !locks.iter().any(|t| used.is_match(t)) {
            continue;
        }
        let name = format!("tflint-ruleset-{p}");
        let Some(spec) = catalog.get(&name) else {
            continue;
        };
        let path = match cx.pinned(&name) {
            Ok(b) => b,
            Err(n) => {
                r.notes.push(n);
                let _ = std::fs::remove_dir_all(&base);
                return r;
            }
        };
        // where tflint looks for an installed plugin: no tflint --init (GitHub's API)
        let dir = plugins.join(fill(&data.plugin.dir, &name, p, spec.version));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::os::unix::fs::symlink(cx::exe_path(&path), dir.join(&name));
        hcl.push_str(&fill(&data.plugin.block, &name, p, spec.version));
    }
    let cfg = base.join("tflint.hcl");
    let _ = std::fs::write(&cfg, hcl);
    let plugin_dir = path_arg(&plugins);
    for d in dirs {
        // rulesets are plugin processes reached through a Unix socket under TMPDIR, whose path
        // macOS caps at 104 bytes
        let read = cx.read_op(
            "tflint",
            "lint",
            &Call {
                args: vec![d.clone(), path_arg(&cfg)],
                env: vec![
                    ("TMPDIR".into(), "/tmp".into()),
                    ("TFLINT_PLUGIN_DIR".into(), plugin_dir.clone()),
                ],
                fails: Some((
                    NoteKind::ForgeFailure,
                    format!("tflint could not run in {d} ({{why}})"),
                )),
                ..Call::default()
            },
        );
        r.notes.extend(read.notes);
        r.findings.extend(read.hits.into_iter().map(|h| {
            cx.at_line(
                h.path.as_deref().unwrap_or_default(),
                h.line.unwrap_or(0),
                h.message,
            )
        }));
    }
    let _ = std::fs::remove_dir_all(&base);
    r
}
