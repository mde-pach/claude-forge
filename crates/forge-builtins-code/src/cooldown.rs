//! The JavaScript package managers' release cooldowns (`forge_cooldown <pm>`): the setting that
//! makes the package manager install only versions published at least the cooldown ago, and,
//! where an older release ignores the setting, a package manager pinned new enough to read it.
//!
//! What each package manager's setting is comes from the builtin data `cooldown`, keyed by
//! package manager (`packs/typescript/<pm>/builtins/cooldown.yaml`, §6.4): its file and that
//! file's format (`npmrc`, `yaml`: a top-level scalar, `toml`: a dotted key whose value is an
//! integer), the key, its unit (`days`, `minutes`, `seconds`; `durations`: a value may also be
//! a duration such as `3d`), the finding's text, and the first release that reads it, which the
//! manifest's pins (`devEngines.packageManager`, `packageManager`) must reach (`required`: a
//! pin is required too).
//!
//! Like `forge_uv_cooldown` (§10.5), with `--all` every missing or weak setting is reported; in a
//! change only what the change broke: a setting its file's base copy had right, or one in a file
//! the change created. A setting the project already lacked is its setup, which `forge apply`
//! offers, not the agent's to fix.

use std::sync::Arc;

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, Report};
use serde::Deserialize;
use serde_json::Value;

use crate::Options;
use crate::ctx::{Extra, base_copy, is_all, read};
use crate::js::duration;
use forge_check::builtins::CheckBuiltin;

/// A package manager's cooldown setting (builtin data `cooldown`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub file: String,
    pub format: Format,
    /// The key (dotted in TOML).
    pub key: String,
    pub unit: Unit,
    /// A value may be a duration (`3d`, `72h`) besides a number of `unit`s.
    #[serde(default)]
    pub durations: bool,
    /// The finding: `{file}`, `{key}`, `{value}` (as set, or `unset`), `{want}` (in `unit`),
    /// `{duration}` (`want` in words).
    pub says: String,
    #[serde(default)]
    pub version: Option<Version>,
}

/// The first release that reads the setting, as the manifest's pins must allow.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    /// The manifest whose `devEngines.packageManager` and `packageManager` pin it.
    pub manifest: String,
    pub first: String,
    /// A pin is required: none is a finding too, and `{pins}` lists every pin.
    #[serde(default)]
    pub required: bool,
    /// The finding: `{pins}` (the pins below `first`, or every pin with `required`).
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Npmrc,
    Yaml,
    Toml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Days,
    Minutes,
    Seconds,
}

impl Unit {
    fn seconds(self) -> u64 {
        match self {
            Unit::Days => 86_400,
            Unit::Minutes => 60,
            Unit::Seconds => 1,
        }
    }
}

/// A setting the config lacks: what it is about, the file it belongs in, the finding's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub key: &'static str,
    pub file: String,
    pub text: String,
}

/// What `pm`'s cooldown lacks, the files read through `read` (None: absent), for a cooldown of
/// `min` seconds.
pub fn problems(
    s: &Setting,
    pm: &str,
    read: &dyn Fn(&str) -> Option<String>,
    min: u64,
) -> Vec<Problem> {
    let mut out = Vec::new();
    let unit = s.unit.seconds();
    let want = min.div_ceil(unit).max(1);
    let text = read(&s.file);
    let (shown, value): (Option<String>, Option<f64>) = match s.format {
        Format::Npmrc => {
            let v = npmrc(text.as_deref().unwrap_or_default())
                .into_iter()
                .rev()
                .find(|(k, _)| *k == s.key)
                .map(|(_, v)| v);
            let n = v.as_deref().and_then(|v| number(v, s));
            (v, n)
        }
        Format::Yaml => {
            let v = yaml_scalar(text.as_deref().unwrap_or_default(), &s.key);
            let n = v.as_deref().and_then(|v| number(v, s));
            (v, n)
        }
        Format::Toml => {
            let v = text.as_deref().and_then(|t| toml_value(t, &s.key));
            let n = match &v {
                Some(Value::Number(n)) => n.as_u64().map(|n| n as f64),
                _ => None,
            };
            let shown = v.map(|v| match v {
                Value::String(s) => format!("\"{s}\""),
                v => v.to_string(),
            });
            (shown, n)
        }
    };
    if value.is_none_or(|v| v < want as f64) {
        out.push(Problem {
            key: "setting",
            file: s.file.clone(),
            text: s
                .says
                .replace("{file}", &s.file)
                .replace("{key}", &s.key)
                .replace("{value}", shown.as_deref().unwrap_or("unset"))
                .replace("{want}", &want.to_string())
                .replace("{duration}", &duration(want * unit)),
        });
    }
    if let Some(v) = &s.version {
        let pkg = read(&v.manifest)
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        let wanted = pinned(&pkg, pm);
        let old: Vec<String> = wanted
            .iter()
            .filter(|w| lowest(w).is_none_or(|l| !version_ge(&l, &v.first)))
            .cloned()
            .collect();
        let pins = if v.required {
            (wanted.is_empty() || !old.is_empty()).then(|| {
                if wanted.is_empty() {
                    "nothing".to_owned()
                } else {
                    wanted.join(", ")
                }
            })
        } else {
            // a pin below the first release that reads the setting (one that names no version
            // it can read is the project's)
            let old: Vec<String> = wanted
                .into_iter()
                .filter(|w| lowest(w).is_some_and(|l| !version_ge(&l, &v.first)))
                .collect();
            (!old.is_empty()).then(|| old.join(", "))
        };
        if let Some(pins) = pins {
            out.push(Problem {
                key: "version",
                file: v.manifest.clone(),
                text: v.says.replace("{pins}", &pins),
            });
        }
    }
    out
}

/// A setting's text as a number of its unit (a duration with `durations`).
fn number(v: &str, s: &Setting) -> Option<f64> {
    if s.durations {
        duration_in(v, s.unit)
    } else {
        v.parse::<f64>().ok()
    }
}

/// `forge_cooldown <pm>`.
pub struct Cooldown {
    pub opts: Arc<Options>,
}

impl CheckBuiltin for Cooldown {
    fn name(&self) -> &'static str {
        "cooldown"
    }

    fn run(&self, ctx: &BuiltinCtx, x: &Extra, args: &[String]) -> Report {
        // compared with the base here: its findings are the change's as they are
        x.mark_attributed();
        let pm = args.first().map(String::as_str).unwrap_or("");
        let s: Setting = match crate::util::data_entry(ctx, "cooldown", pm) {
            Ok(s) => s,
            Err(n) => {
                return Report {
                    findings: vec![],
                    notes: vec![n],
                };
            }
        };
        let min = self.opts.cooldown_seconds;
        let now = problems(&s, pm, &|f| read(&ctx.root, f), min);
        let changed = |f: &str| ctx.changed.iter().any(|c| c == f);
        let created = |f: &str| changed(f) && base_copy(ctx, f).is_none();
        let before = if is_all(ctx) {
            Vec::new()
        } else {
            // the files as they were: the base copy of a changed one, else as they are
            problems(
                &s,
                pm,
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
            if is_all(ctx) || created(&p.file) || !before.iter().any(|b| b.key == p.key) {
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

/// A duration in `unit`s: a number of them, or a duration (`3d`, `72h`, `90s`, `500ms`, `2w`).
fn duration_in(v: &str, unit: Unit) -> Option<f64> {
    let suffix = v.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let n: f64 = v[..v.len() - suffix.len()].parse().ok()?;
    let ms = match suffix {
        "" => unit.seconds() as f64 * 1000.0,
        "m" => 60_000.0,
        "ms" => 1.0,
        "s" => 1000.0,
        "h" => 3_600_000.0,
        "d" => 86_400_000.0,
        "w" => 604_800_000.0,
        _ => return None,
    };
    Some(n * ms / (unit.seconds() as f64 * 1000.0))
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

/// A dotted key of a TOML file (None: absent or unreadable).
fn toml_value(text: &str, key: &str) -> Option<Value> {
    let t: toml::Table = text.parse().ok()?;
    let mut parts = key.split('.');
    let mut v = t.get(parts.next()?)?;
    for k in parts {
        v = v.get(k)?;
    }
    serde_json::to_value(v).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(pm: &str, read: &dyn Fn(&str) -> Option<String>, min: u64) -> Vec<Problem> {
        let s: Setting = forge_packs::builtin_data::entry("cooldown", pm, None)
            .unwrap()
            .unwrap();
        super::problems(&s, pm, read, min)
    }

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
        assert_eq!(p[0].key, "version");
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
