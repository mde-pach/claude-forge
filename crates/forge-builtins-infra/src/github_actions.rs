//! GitHub Actions: zizmor and actionlint.

use std::sync::LazyLock;

use forge_core::{NoteKind, Report};
use regex::Regex;

use crate::cx::{self, Cx, path_arg};

macro_rules! re {
    ($name:ident, $src:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($src).expect("regex"));
    };
}

/// The fields of a GitHub annotation line (`::error file=…,line=…,title=…::message`).
pub fn annotation(l: &str) -> Option<(String, std::collections::BTreeMap<String, String>, String)> {
    re!(ANN, r"^::(error|warning|notice) ([^:]*)::(.*)$");
    let c = ANN.captures(l)?;
    let meta = c[2]
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Some((c[1].to_string(), meta, c[3].to_string()))
}

/// `forge_zizmor <audit>...`: zizmor (offline audits, inline ignores and ignore rules not
/// honoured) on the change's in-scope files (every one with --all; none when only a
/// `when_changed` file changed); the findings of the named audits.
pub fn zizmor(cx: &Cx<'_>, audits: &[String]) -> Report {
    re!(LOC, r"^[^:]*:[0-9]+: ");
    let mut r = Report::default();
    let files = cx.change_files();
    if files.is_empty() {
        return r;
    }
    let bin = match cx.pinned("zizmor") {
        Ok(b) => b,
        Err(n) => {
            r.notes.push(n);
            return r;
        }
    };
    let mut argv = cx::with(
        &bin,
        vec![
            "--offline".into(),
            "--no-progress".into(),
            "--no-ignores".into(),
            "--format".into(),
            "github".into(),
        ],
    );
    argv.extend(files);
    let o = cx::run(&argv, cx.root(), &[]);
    // 0 clean, 11-14 findings; 1-3 an error, a usage error, no input it could read
    match o.code {
        Some(0) => return r,
        Some(c) if c >= 10 => {}
        _ => {
            let why = o.error.clone().unwrap_or_else(|| cx::last_line(&o.stderr));
            r.notes.push(cx.note(
                NoteKind::ForgeFailure,
                format!("zizmor could not run ({why})"),
            ));
            return r;
        }
    }
    for l in o.stdout.lines() {
        let Some((_, meta, msg)) = annotation(l) else {
            continue;
        };
        let title = meta.get("title").cloned().unwrap_or_default();
        if !audits.contains(&title) {
            continue;
        }
        let file = meta.get("file").cloned().unwrap_or_default();
        let line = meta.get("line").and_then(|l| l.parse().ok()).unwrap_or(0);
        r.findings
            .push(cx.at(&file, line, format!("{title}: {}", LOC.replace(&msg, ""))));
    }
    r
}

const ACTIONLINT_FORMAT: &str = r#"{{range $err := .}}{{$err.Filepath}}:{{$err.Line}}:{{$err.Column}}: {{$err.Kind}}: {{$err.Message}}\n{{end}}"#;

/// What `forge_actionlint` reads (builtin data `actionlint`,
/// `packs/github-actions/builtins/actionlint.yaml`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionlintData {
    /// The project's actionlint configs.
    configs: Vec<String>,
    /// Their top-level blocks Forge's config keeps.
    kept: Vec<String>,
}

/// `forge_actionlint`: the pinned actionlint on the in-scope workflows. Its shellcheck and
/// pyflakes integrations are off (results do not depend on what is installed), and its config
/// is Forge's own, with only the blocks of the project's .github/actionlint.y*ml the builtin
/// data `actionlint` keeps (self-hosted-runner, config-variables; the project's `paths:`
/// ignores do not apply).
pub fn actionlint(cx: &Cx<'_>, _args: &[String]) -> Report {
    re!(TOP, r"^[^\s#]");
    re!(LOC, r"^(\S+?):([0-9]+):([0-9]+): (.*)$");
    let mut r = Report::default();
    let data: ActionlintData = match cx.data("actionlint") {
        Ok(d) => d,
        Err(r) => return r,
    };
    let files = cx.scope_files();
    if files.is_empty() {
        return r;
    }
    let bin = match cx.pinned("actionlint") {
        Ok(b) => b,
        Err(n) => {
            r.notes.push(n);
            return r;
        }
    };
    let mut config = String::new();
    let mut keep = false;
    for f in &data.configs {
        for l in cx.now(f).unwrap_or_default().lines() {
            if TOP.is_match(l) {
                keep = data.kept.iter().any(|k| {
                    l.strip_prefix(k.as_str())
                        .is_some_and(|rest| rest.trim_start().starts_with(':'))
                });
            }
            if keep {
                config.push_str(l);
                config.push('\n');
            }
        }
    }
    let scratch = cx.scratch();
    let cfg = scratch
        .path()
        .join(format!("infra-actionlint.{}.yaml", std::process::id()));
    let _ = std::fs::write(&cfg, config);
    let mut argv = cx::with(
        &bin,
        vec![
            "-shellcheck=".into(),
            "-pyflakes=".into(),
            "-no-color".into(),
            "-format".into(),
            ACTIONLINT_FORMAT.into(),
            "-config-file".into(),
            path_arg(&cfg),
        ],
    );
    argv.extend(files);
    let o = cx::run(&argv, cx.root(), &[]);
    let _ = std::fs::remove_file(&cfg);
    match o.code {
        Some(0) => {}
        Some(1) => {
            for l in o.stdout.lines().filter(|l| !l.trim().is_empty()) {
                r.findings.push(match LOC.captures(l) {
                    Some(c) => cx.at(&c[1], c[2].parse().unwrap_or(0), c[4].to_string()),
                    None => cx.error(l),
                });
            }
        }
        _ => {
            let why = o.error.clone().unwrap_or_else(|| cx::last_line(&o.both()));
            r.notes.push(cx.note(
                NoteKind::ForgeFailure,
                format!("actionlint could not run ({why})"),
            ));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotations() {
        let (lvl, m, msg) =
            annotation("::error file=a.yml,line=3,title=unpinned-uses::a.yml:3: x: y").unwrap();
        assert_eq!(lvl, "error");
        assert_eq!(m["line"], "3");
        assert_eq!(msg, "a.yml:3: x: y");
    }
}
