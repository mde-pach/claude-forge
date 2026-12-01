//! The JavaScript package managers' release cooldowns (`forge_npm_cooldown`,
//! `forge_pnpm_cooldown`, `forge_yarn_cooldown`, `forge_bun_cooldown`): the setting that makes
//! the package manager install only versions published at least the cooldown ago, and, where an
//! older release ignores the setting, a package manager pinned new enough to read it.
//!
//! | package manager | setting | first release that reads it |
//! |---|---|---|
//! | npm | `.npmrc` `min-release-age` (days) | 11.10 (required in package.json) |
//! | pnpm | `pnpm-workspace.yaml` `minimumReleaseAge` (minutes) | 10.16 (a pin below it is reported) |
//! | Yarn | `.yarnrc.yml` `npmMinimalAgeGate` (minutes; a duration such as `7d` from 4.11) | 4.10 (a pin below it is reported) |
//! | Bun | `bunfig.toml` `[install] minimumReleaseAge` (seconds) | |
//!
//! Like `forge_uv_cooldown` (§10.5), with `--all` every missing or weak setting is reported; in a
//! change only what the change broke: a setting its file's base copy had right, or one in a file
//! the change created. A setting the project already lacked is its setup, which `forge apply`
//! offers ([`setup`]), not the agent's to fix.

use std::sync::Arc;

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, Report};
use serde_json::Value;

use crate::Options;
use crate::ctx::{Extra, base_copy, is_all, read};
use crate::js::duration;
use forge_check::builtins::CheckBuiltin;

/// A setting the config lacks: its key, the file it belongs in, the finding's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub key: &'static str,
    pub file: &'static str,
    pub text: String,
}

/// The files a package manager's cooldown reads.
pub fn files(pm: &str) -> &'static [&'static str] {
    match pm {
        "npm" => &[".npmrc", "package.json"],
        "pnpm" => &["pnpm-workspace.yaml", "package.json"],
        "yarn" => &[".yarnrc.yml", "package.json"],
        "bun" => &["bunfig.toml"],
        _ => &[],
    }
}

/// What `pm`'s cooldown lacks, the files read through `read` (None: absent), for a cooldown of
/// `min` seconds.
pub fn problems(pm: &str, read: &dyn Fn(&str) -> Option<String>, min: u64) -> Vec<Problem> {
    let mut out = Vec::new();
    let pkg = read("package.json")
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    match pm {
        "npm" => {
            let days = min.div_ceil(86_400).max(1);
            let rc = npmrc(&read(".npmrc").unwrap_or_default());
            let age = rc
                .iter()
                .rev()
                .find(|(k, _)| k == "min-release-age")
                .map(|(_, v)| v.as_str());
            if age
                .and_then(|a| a.parse::<f64>().ok())
                .is_none_or(|a| a < days as f64)
            {
                out.push(Problem {
                    key: "min-release-age",
                    file: ".npmrc",
                    text: format!(
                        ".npmrc: min-release-age is {}; set min-release-age={days} (days) or more so a freshly published (possibly compromised) version is not installed. Packages you must update sooner go in min-release-age-exclude.",
                        age.unwrap_or("unset")
                    ),
                });
            }
            let wanted = pinned(&pkg, "npm");
            if wanted.is_empty()
                || wanted
                    .iter()
                    .any(|w| lowest(w).is_none_or(|v| !version_ge(&v, "11.10.0")))
            {
                let req = if wanted.is_empty() {
                    "nothing".to_owned()
                } else {
                    wanted.join(", ")
                };
                out.push(Problem {
                    key: "npm-version",
                    file: "package.json",
                    text: format!(
                        "package.json: npm is required as {req}; require npm >= 11.10 (devEngines.packageManager {{\"name\": \"npm\", \"version\": \">=11.10.0\"}}, or packageManager \"npm@11.10.0\" or later): older npm ignores min-release-age."
                    ),
                });
            }
        }
        "pnpm" | "yarn" => {
            let (file, key, first, exclude) = if pm == "pnpm" {
                (
                    "pnpm-workspace.yaml",
                    "minimumReleaseAge",
                    "10.16.0",
                    "minimumReleaseAgeExclude",
                )
            } else {
                (
                    ".yarnrc.yml",
                    "npmMinimalAgeGate",
                    "4.10.0",
                    "npmPreapprovedPackages",
                )
            };
            let want = min.div_ceil(60);
            let v = yaml_scalar(&read(file).unwrap_or_default(), key);
            let minutes = v.as_deref().and_then(|v| {
                if pm == "pnpm" {
                    v.parse::<f64>().ok()
                } else {
                    yarn_minutes(v)
                }
            });
            if minutes.is_none_or(|m| m < want as f64) {
                out.push(Problem {
                    key,
                    file,
                    text: format!(
                        "{file}: {key} is {}; set {key}: {want} (minutes, {}) or more so a freshly published (possibly compromised) version is not installed. Packages you must update sooner go in {exclude}.",
                        v.as_deref().unwrap_or("unset"),
                        duration(want * 60)
                    ),
                });
            }
            // a pin below the first release that reads the setting
            let old: Vec<String> = pinned(&pkg, pm)
                .into_iter()
                .filter(|w| lowest(w).is_some_and(|v| !version_ge(&v, first)))
                .collect();
            if !old.is_empty() {
                let name = if pm == "pnpm" { "pnpm" } else { "Yarn" };
                out.push(Problem {
                    key: "pm-version",
                    file: "package.json",
                    text: format!(
                        "package.json: {pm} is required as {}; require {pm} >= {} (packageManager \"{pm}@{first}\" or later): older {name} does not read {key}.",
                        old.join(", "),
                        first.trim_end_matches(".0")
                    ),
                });
            }
        }
        "bun" => {
            let value = read("bunfig.toml").and_then(|t| install_value(&t));
            if !matches!(&value, Some(Value::Number(n)) if n.as_u64().is_some_and(|v| v >= min)) {
                let shown = match &value {
                    None => "unset".to_string(),
                    Some(Value::String(s)) => format!("\"{s}\""),
                    Some(v) => v.to_string(),
                };
                out.push(Problem {
                    key: "minimumReleaseAge",
                    file: "bunfig.toml",
                    text: format!(
                        "bunfig.toml: [install] minimumReleaseAge is {shown}; set it to at least {min} ({}, in seconds) so a freshly published (possibly compromised) version is not installed. Packages you must update sooner go in minimumReleaseAgeExcludes.",
                        duration(min)
                    ),
                });
            }
        }
        _ => {}
    }
    out
}

/// `forge_<pm>_cooldown`.
pub struct Cooldown {
    pub opts: Arc<Options>,
    pub pm: &'static str,
    pub name: &'static str,
}

impl Cooldown {
    pub fn all(opts: &Arc<Options>) -> Vec<Cooldown> {
        [
            ("npm", "npm_cooldown"),
            ("pnpm", "pnpm_cooldown"),
            ("yarn", "yarn_cooldown"),
            ("bun", "bun_cooldown"),
        ]
        .into_iter()
        .map(|(pm, name)| Cooldown {
            opts: opts.clone(),
            pm,
            name,
        })
        .collect()
    }
}

impl CheckBuiltin for Cooldown {
    fn name(&self) -> &'static str {
        self.name
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, _args: &[String]) -> Report {
        // compared with the base here: its findings are the change's as they are
        x.mark_attributed();
        let min = self.opts.cooldown_seconds;
        let now = problems(self.pm, &|f| read(&ctx.root, f), min);
        let changed = |f: &str| ctx.changed.iter().any(|c| c == f);
        let created = |f: &str| changed(f) && base_copy(ctx, f).is_none();
        let before = if is_all(ctx) {
            Vec::new()
        } else {
            // the files as they were: the base copy of a changed one, else as they are
            problems(
                self.pm,
                &|f| {
                    if changed(f) {
                        base_copy(ctx, f).and_then(|p| std::fs::read_to_string(p).ok())
                    } else {
                        read(&ctx.root, f)
                    }
                },
                min,
            )
        };
        let mut r = Report::default();
        for p in now {
            if is_all(ctx) || created(p.file) || !before.iter().any(|b| b.key == p.key) {
                r.findings.push(Finding::error(&ctx.rule, p.text));
            }
        }
        r
    }
}

/// `.npmrc` entries, in order (`key[]` as `key`, quotes removed).
fn npmrc(text: &str) -> Vec<(String, String)> {
    let mut m = Vec::new();
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let k = k.strip_suffix("[]").unwrap_or(k).to_owned();
        let v = v.trim();
        let v = if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"'))
                || (v.starts_with('\'') && v.ends_with('\'')))
        {
            &v[1..v.len() - 1]
        } else {
            v
        };
        m.push((k, v.to_owned()));
    }
    m
}

/// Whether a top-level `key:` line exists (whatever its value).
fn has_top_key(text: &str, key: &str) -> bool {
    text.lines().any(|l| {
        l.strip_prefix(key)
            .is_some_and(|r| r.trim_start().starts_with(':'))
    })
}

/// A top-level scalar of a YAML file: `key: value`, without its comment or quotes; None when
/// absent or not a scalar on the key's line.
fn yaml_scalar(text: &str, key: &str) -> Option<String> {
    let line = text
        .lines()
        .find(|l| has_top_key(l, key))?
        .strip_prefix(key)?;
    let v = line.trim_start().strip_prefix(':')?;
    let v = v.split(" #").next().unwrap_or("").trim();
    let v = v.trim_matches(|c| c == '"' || c == '\'');
    (!v.is_empty()).then(|| v.to_string())
}

/// Yarn's `npmMinimalAgeGate` in minutes: a number of minutes, or a duration (`3d`, `72h`).
fn yarn_minutes(v: &str) -> Option<f64> {
    let unit = v.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let n: f64 = v[..v.len() - unit.len()].parse().ok()?;
    let ms = match unit {
        "" | "m" => 60_000.0,
        "ms" => 1.0,
        "s" => 1000.0,
        "h" => 3_600_000.0,
        "d" => 86_400_000.0,
        "w" => 604_800_000.0,
        _ => return None,
    };
    Some(n * ms / 60_000.0)
}

/// The versions of `pm` that package.json requires (`devEngines.packageManager` entries named
/// `pm`, `packageManager` `pm@<version>`), as written.
fn pinned(pkg: &Value, pm: &str) -> Vec<String> {
    let mut out = Vec::new();
    let dev = pkg.pointer("/devEngines/packageManager");
    let entries: Vec<&Value> = match dev {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => vec![],
    };
    for e in entries {
        if e.get("name").and_then(Value::as_str) == Some(pm)
            && let Some(v) = e.get("version").and_then(Value::as_str)
        {
            out.push(v.to_owned());
        }
    }
    if let Some(v) = pkg
        .get("packageManager")
        .and_then(Value::as_str)
        .and_then(|s| s.strip_prefix(&format!("{pm}@")))
    {
        out.push(v.split('+').next().unwrap_or(v).to_owned());
    }
    out
}

fn parts(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|x| {
            let digits: String = x.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().unwrap_or(0)
        })
        .collect()
}

fn version_ge(a: &str, b: &str) -> bool {
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (
            x.get(i).copied().unwrap_or(0),
            y.get(i).copied().unwrap_or(0),
        );
        if p != q {
            return p > q;
        }
    }
    true
}

/// The lowest version a semver range allows, or None.
fn lowest(range: &str) -> Option<String> {
    let re = regex::Regex::new(r"^(?:>=|\^|~|=|v)?\s*(\d+(?:\.\d+){0,2})(?:[-+]\S*)?(?:\s|$)")
        .expect("regex");
    let mut low: Option<String> = None;
    for r in range.split("||").map(str::trim) {
        let v = re.captures(r)?[1].to_owned();
        if low.as_deref().is_none_or(|l| !version_ge(&v, l)) {
            low = Some(v);
        }
    }
    low
}

/// `[install] minimumReleaseAge` of a bunfig.toml (None: absent or unreadable).
fn install_value(text: &str) -> Option<Value> {
    let t: toml::Table = text.parse().ok()?;
    let v = t.get("install")?.get("minimumReleaseAge")?;
    serde_json::to_value(v).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of<'a>(files: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |f| {
            files
                .iter()
                .find(|(n, _)| *n == f)
                .map(|(_, t)| t.to_string())
        }
    }

    #[test]
    fn settings_read_per_package_manager() {
        let min = 259_200;
        assert!(
            problems(
                "pnpm",
                &of(&[("pnpm-workspace.yaml", "minimumReleaseAge: 4320\n")]),
                min
            )
            .is_empty()
        );
        let p = problems(
            "pnpm",
            &of(&[("pnpm-workspace.yaml", "minimumReleaseAge: 1440 # a day\n")]),
            min,
        );
        assert_eq!(p.len(), 1);
        assert!(p[0].text.contains("is 1440"), "{p:?}");
        assert!(
            problems(
                "yarn",
                &of(&[(".yarnrc.yml", "npmMinimalAgeGate: 3d\n")]),
                min
            )
            .is_empty()
        );
        assert!(
            problems(
                "yarn",
                &of(&[(".yarnrc.yml", "npmMinimalAgeGate: \"10080\"\n")]),
                min
            )
            .is_empty()
        );
        assert_eq!(
            problems(
                "yarn",
                &of(&[(".yarnrc.yml", "npmMinimalAgeGate: 1d\n")]),
                min
            )
            .len(),
            1
        );
        // a pin below the first release that reads the setting
        let p = problems(
            "yarn",
            &of(&[
                (".yarnrc.yml", "npmMinimalAgeGate: 7d\n"),
                ("package.json", "{\"packageManager\": \"yarn@4.9.4\"}"),
            ]),
            min,
        );
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].key, "pm-version");
        assert!(
            problems(
                "bun",
                &of(&[("bunfig.toml", "[install]\nminimumReleaseAge = 259200\n")]),
                min
            )
            .is_empty()
        );
        assert!(
            problems(
                "npm",
                &of(&[
                    (".npmrc", "min-release-age=3\n"),
                    ("package.json", "{\"packageManager\": \"npm@11.10.0\"}")
                ]),
                min
            )
            .is_empty()
        );
    }
}
