//! pnpm's workspace policies (`pm_policy.mjs <mode>`): what a changed package.json depends on,
//! held to names another file lists. The package managers' settings (install-script approvals,
//! overrides, cooldowns) are `keys` targets (§6.2).
//!
//! Modes (the change against the base copies):
//! - `pnpm-workspace`: a changed package.json depends on a workspace package with `workspace:`;
//! - `pnpm-catalog`: a dependency added or changed whose name is in the catalog uses `catalog:`.

use std::collections::HashSet;

use forge_core::Report;
use forge_core::builtin::{Builtin, BuiltinCtx};
use serde_json::{Map, Value};

use crate::util::{
    Change, at, could_not_run, esc, js_str, line_of, list, obj, parse_yaml, regex_static,
    strip_script,
};

pub struct PmPolicy;

/// Why a mode could not run (a note).
struct Skip(String);

impl Builtin for PmPolicy {
    fn name(&self) -> &'static str {
        "pm_policy"
    }

    fn run(&self, ctx: &BuiltinCtx, args: &[String]) -> Report {
        let (_, args) = strip_script(args);
        let ch = Change::new(ctx);
        let mut p = Policy {
            ch: &ch,
            rule: &ctx.rule,
            report: Report::default(),
        };
        let mode = args.first().map(String::as_str).unwrap_or("");
        let res = match mode {
            "pnpm-workspace" => p.pnpm_workspace(),
            "pnpm-catalog" => p.pnpm_catalog(),
            other => Err(Skip(format!("unknown package manager policy {other}"))),
        };
        match res {
            Ok(()) => p.report,
            Err(Skip(why)) => {
                let mut r = Report::default();
                r.notes.push(could_not_run(&ctx.rule, why));
                r
            }
        }
    }
}

struct Policy<'a> {
    ch: &'a Change<'a>,
    rule: &'a str,
    report: Report,
}

type Res = Result<(), Skip>;

fn json(text: Option<&str>, path: &str) -> Result<Map<String, Value>, Skip> {
    let Some(text) = text else {
        return Ok(Map::new());
    };
    match serde_json::from_str::<Value>(text) {
        Ok(v) => Ok(obj(Some(&v)).clone()),
        Err(_) => Err(Skip(format!("{path} is not valid JSON"))),
    }
}

fn yaml(text: Option<&str>, path: &str) -> Result<Map<String, Value>, Skip> {
    let Some(text) = text else {
        return Ok(Map::new());
    };
    match parse_yaml(text) {
        Ok(v) => Ok(obj(Some(&v)).clone()),
        Err(_) => Err(Skip(format!("{path} is not valid YAML"))),
    }
}

fn re(p: &str) -> regex::Regex {
    regex::Regex::new(p).expect("regex")
}

struct Dep {
    section: String,
    name: String,
    spec: String,
}

fn deps(pkg: &Map<String, Value>) -> Vec<Dep> {
    let mut out = vec![];
    for s in crate::util::npm_sections() {
        for (name, spec) in obj(pkg.get(s.as_str())) {
            if let Some(spec) = spec.as_str() {
                out.push(Dep {
                    section: s.clone(),
                    name: name.clone(),
                    spec: spec.to_owned(),
                });
            }
        }
    }
    out
}

fn dep_line(text: &str, d: &Dep) -> usize {
    line_of(
        text,
        &re(&format!(r#""{}"\s*:\s*"{}""#, esc(&d.name), esc(&d.spec))),
    )
}

impl Policy<'_> {
    fn out_at(&mut self, path: &str, l: usize, s: String) {
        self.report.findings.push(at(self.rule, path, l, s));
    }

    fn manifests(&self) -> Vec<String> {
        self.ch
            .changed
            .iter()
            .filter(|p| {
                regex_static(r"(^|/)package\.json$").is_match(p)
                    && !regex_static(r"(^|/)node_modules/").is_match(p)
                    && self.ch.exists(p)
            })
            .cloned()
            .collect()
    }

    fn pnpm_workspace(&mut self) -> Res {
        let ws = yaml(
            self.ch.now("pnpm-workspace.yaml").as_deref(),
            "pnpm-workspace.yaml",
        )?;
        let globs: Vec<String> = list(ws.get("packages")).into_iter().map(js_str).collect();
        if globs.is_empty() {
            return Ok(());
        }
        let files = self
            .ch
            .ls_files(&["package.json", "*/package.json"])
            .map_err(Skip)?;
        let clean = |g: &str| -> String {
            let g = g.strip_prefix("./").unwrap_or(g);
            g.strip_suffix('/').unwrap_or(g).to_owned()
        };
        let compile = |g: &str| {
            globset::GlobBuilder::new(&clean(g))
                .literal_separator(true)
                .build()
                .map(|g| g.compile_matcher())
                .ok()
        };
        let inc: Vec<_> = globs
            .iter()
            .filter(|g| !g.starts_with('!'))
            .filter_map(|g| compile(g))
            .collect();
        let exc: Vec<_> = globs
            .iter()
            .filter_map(|g| g.strip_prefix('!'))
            .filter_map(compile)
            .collect();
        let mut names: HashSet<String> = HashSet::new();
        for f in files {
            if regex_static(r"(^|/)node_modules/").is_match(&f) {
                continue;
            }
            let dir = f.rsplit_once('/').map_or(".", |(d, _)| d);
            let out = if dir == "." {
                !globs.iter().any(|g| g == ".")
            } else {
                !inc.iter().any(|g| g.is_match(dir))
                    || exc
                        .iter()
                        .any(|g| g.is_match(dir) || g.is_match(format!("{dir}/x")))
            };
            if out {
                continue;
            }
            let pkg = json(self.ch.now(&f).as_deref(), &f)?;
            if let Some(n) = pkg.get("name").and_then(Value::as_str) {
                names.insert(n.to_owned());
            }
        }
        for p in self.manifests() {
            let text = self.ch.now(&p).unwrap_or_default();
            for d in deps(&json(Some(&text), &p)?) {
                if names.contains(&d.name) && !d.spec.contains(':') {
                    let want = if d.spec == "*" { "*" } else { "^" };
                    let l = dep_line(&text, &d);
                    self.out_at(&p, l, format!("{} is a package of this workspace: depend on it as \"workspace:{want}\" so pnpm links it instead of installing a registry copy", d.name));
                }
            }
        }
        Ok(())
    }

    fn pnpm_catalog(&mut self) -> Res {
        let ws = yaml(
            self.ch.now("pnpm-workspace.yaml").as_deref(),
            "pnpm-workspace.yaml",
        )?;
        if ws.get("catalogMode").and_then(Value::as_str) == Some("strict") {
            return Ok(());
        }
        let mut named: Vec<(String, String)> = vec![];
        for n in obj(ws.get("catalog")).keys() {
            named.push((n.clone(), "catalog:".into()));
        }
        for (c, entries) in obj(ws.get("catalogs")) {
            for n in obj(Some(entries)).keys() {
                if !named.iter().any(|(x, _)| x == n) {
                    let v = if c == "default" {
                        "catalog:".to_owned()
                    } else {
                        format!("catalog:{c}")
                    };
                    named.push((n.clone(), v));
                }
            }
        }
        if named.is_empty() {
            return Ok(());
        }
        for p in self.manifests() {
            let text = self.ch.now(&p).unwrap_or_default();
            let had: HashSet<String> = deps(&json(self.ch.before(&p).as_deref(), &p)?)
                .into_iter()
                .map(|d| format!("{}\0{}\0{}", d.section, d.name, d.spec))
                .collect();
            for d in deps(&json(Some(&text), &p)?) {
                let Some((_, use_)) = named.iter().find(|(n, _)| *n == d.name) else {
                    continue;
                };
                if !d.spec.starts_with("catalog:")
                    && !d.spec.starts_with("workspace:")
                    && !had.contains(&format!("{}\0{}\0{}", d.section, d.name, d.spec))
                {
                    let l = dep_line(&text, &d);
                    self.out_at(&p, l, format!("{} is in the pnpm catalog: use \"{use_}\" instead of \"{}\" so every package gets the same version", d.name, d.spec));
                }
            }
        }
        Ok(())
    }
}
