//! Terraform and OpenTofu: tflint and trivy (validate is its adapter's reader, §16.5).

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use forge_core::{NoteKind, Report};
use regex::Regex;

use forge_check::readers::{Call, Hit};

use crate::support::cx::{self, Cx, dir_of, join, path_arg};

/// What `forge_tflint` reads (builtin data `tflint`, `packs/terraform/builtins/tflint.yaml`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TflintData {
    /// Forge's own config, before the provider rulesets.
    config: String,
    /// The provider rulesets Forge pins (their versions are forge-tools'), by the provider a
    /// lock file names (`hashicorp/<provider>`).
    rulesets: Vec<String>,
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
        let used = Regex::new(&format!(
            r#"provider "registry\.(terraform\.io|opentofu\.org)/hashicorp/{p}""#
        ))
        .expect("regex");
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
        let dir = plugins
            .join("github.com/terraform-linters")
            .join(&name)
            .join(spec.version);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::os::unix::fs::symlink(cx::exe_path(&path), dir.join(&name));
        hcl.push_str(&format!(
            "plugin \"{p}\" {{\n  enabled = true\n  version = \"{}\"\n  source  = \"github.com/terraform-linters/{name}\"\n}}\n",
            spec.version
        ));
    }
    let cfg = base.join("tflint.hcl");
    let _ = std::fs::write(&cfg, hcl);
    let plugin_dir = path_arg(&plugins);
    for d in dirs {
        // rulesets are plugin processes reached through a Unix socket under TMPDIR, whose path
        // macOS caps at 104 bytes
        let read = cx.read(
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
            cx.at(
                h.path.as_deref().unwrap_or_default(),
                h.line.unwrap_or(0),
                h.message,
            )
        }));
    }
    let _ = std::fs::remove_dir_all(&base);
    r
}

/// `forge_trivy_config`: the pinned trivy (its bundled checks, no update; an empty ignore file
/// of Forge's, so .trivyignore does not apply) on each directory of a changed .tf / .tofu file,
/// now and as it was at the base: each HIGH or CRITICAL Terraform misconfiguration (check,
/// resource) the change introduced, in any file of the directory (its findings are marked as
/// the change's). Not with --all (no base to compare).
pub fn trivy_config(cx: &Cx<'_>, _args: &[String]) -> Report {
    let mut r = Report::default();
    if cx.all() {
        return r;
    }
    let dirs = tf_dirs(cx);
    if dirs.is_empty() {
        return r;
    }
    if let Err(n) = cx.pinned("trivy") {
        r.notes.push(n);
        return r;
    }
    let scratch = cx.scratch();
    let cache = cx.cache("trivy", &scratch);
    let work = scratch
        .path()
        .join(format!("infra-trivy.{}", std::process::id()));
    let _ = std::fs::create_dir_all(&work);
    let repo = cx.repo_files(&["."]);
    for (i, d) in dirs.iter().enumerate() {
        // the directory as it was: its files now, with the change undone
        let then_dir = work.join(format!("base{i}"));
        let _ = std::fs::create_dir_all(&then_dir);
        for f in repo.iter().filter(|f| dir_of(f) == *d) {
            let name = f.rsplit('/').next().unwrap_or(f);
            if cx.is_changed(f) {
                if let Some(b) = cx.base_path(f) {
                    let _ = std::fs::copy(b, then_dir.join(name));
                }
            } else if cx.exists(f) {
                let _ = std::fs::copy(cx.path(f), then_dir.join(name));
            }
        }
        for f in cx
            .ctx
            .changed
            .iter()
            .filter(|f| dir_of(f) == *d && !repo.contains(f))
        {
            if let Some(b) = cx.base_path(f) {
                let _ = std::fs::copy(b, then_dir.join(f.rsplit('/').next().unwrap_or(f)));
            }
        }
        let scan = |target: &Path| {
            cx.read(
                "trivy",
                "scan",
                &Call {
                    args: vec![path_arg(&cache), path_arg(target)],
                    fails: Some((
                        NoteKind::ForgeFailure,
                        format!("trivy could not scan {d} ({{why}})"),
                    )),
                    ..Call::default()
                },
            )
        };
        let now = scan(&cx.path(d));
        let then = scan(&then_dir);
        if !now.notes.is_empty() || !then.notes.is_empty() {
            r.notes.extend(now.notes);
            r.notes.extend(then.notes);
            continue;
        }
        let key = |h: &Hit| {
            let f = |k: &str| h.fields.get(k).cloned().unwrap_or_default();
            (f("code"), f("resource"))
        };
        let old: HashSet<(String, String)> = then.hits.iter().map(key).collect();
        for h in &now.hits {
            let target = join(d, h.fields.get("target").map_or("", String::as_str));
            // every misconfiguration of a changed file; elsewhere, only a new one
            if old.contains(&key(h)) && !cx.is_changed(&target) {
                continue;
            }
            r.findings.push(cx.at(&target, 0, h.message.clone()));
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    // compared with the base here: every finding of a changed file, and a new one in an
    // unchanged file of the directory (a variable the change set), is the change's
    if !r.findings.is_empty() {
        cx.check.mark_attributed();
    }
    r
}
