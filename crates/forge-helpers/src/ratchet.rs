//! The config ratchet (`ratchet.py` and `ratchet.mjs`): each changed tool config is compared
//! with its base copy, and each loosened setting is one line, `path: what changed`.
//!
//! Python tools: ruff, ty, pytest, coverage, mypy, pyright and basedpyright (pyproject.toml,
//! ruff.toml, .ruff.toml, ty.toml, mypy.ini, .mypy.ini, pyrightconfig.json; pytest also in
//! pytest.ini, .pytest.ini, tox.ini and setup.cfg). JavaScript tools:
//! Biome (biome.json, biome.jsonc), tsconfig*.json, and package.json check scripts.

use std::collections::BTreeMap;

use forge_core::Report;
use forge_core::builtin::{Builtin, BuiltinCtx};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::ACCEPT_HINT;
use crate::util::{
    Change, EMPTY, Lang, first_line, get, js_json, js_str, line, list, obj, parse_jsonc,
    parse_toml, py_in, py_number, py_str, regex_of, strip_script,
};

/// The ratchet's builtin data (`ratchet`, §6.4, §10.5): which files are which tool's config, and
/// what of each tool's settings counts as loosening. Each key is the pack's of its tool
/// (`packs/python/builtins/ratchet.yaml`, `packs/python/pytest/…`, `packs/typescript/…`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    /// Python configs: a file name's tool (`pyproject`: the tables below).
    pub python: Files,
    /// The tools' tables in pyproject.toml, in order.
    pub pyproject: Vec<Table>,
    pub ruff: Ruff,
    pub ty: Ty,
    pub pytest: Pytest,
    pub coverage: Coverage,
    pub mypy: MypyKeys,
    pub pyright: Pyright,
    /// JavaScript configs: a file name's tool, or a name pattern's.
    pub js: Files,
    pub biome: Biome,
    pub tsconfig: Tsconfig,
    pub scripts: Scripts,
    /// pytest's INI files and their section (the builtin data `pytest`'s `config`).
    #[serde(skip)]
    pub pytest_ini: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub patterns: BTreeMap<String, String>,
}

impl Files {
    fn tool(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str).or_else(|| {
            self.patterns
                .iter()
                .find(|(p, _)| regex_of(p).is_match(name))
                .map(|(_, t)| t.as_str())
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub tool: String,
    pub table: String,
}

/// ruff's lint settings: codes no longer selected, codes ignored, excluded paths added.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ruff {
    pub select: Vec<String>,
    pub ignore: Vec<String>,
    pub per_file_ignores: Vec<String>,
    pub exclude: Vec<String>,
}

/// ty's rule levels, lowest first.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ty {
    pub levels: Vec<String>,
}

/// pytest: addopts options that loosen (regular
/// expressions: fewer tests, a plugin off, a fixed order, the network), options and settings
/// that make hidden problems fail.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pytest {
    pub loose_options: Vec<String>,
    pub strict_options: Vec<String>,
    pub strict_keys: Vec<String>,
}

/// coverage: the lists that only grow by loosening (`section.key`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub added: Vec<String>,
}

/// mypy: the settings that are strictness (by name or prefix), and those that loosen when set.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MypyKeys {
    pub strict_keys: Vec<String>,
    pub strict_prefixes: Vec<String>,
    pub loose_keys: Vec<String>,
}

/// pyright: its type checking modes and diagnostic severities, lowest first; its diagnostic
/// settings' prefix.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pyright {
    pub modes: Vec<String>,
    pub severities: Vec<String>,
    pub diagnostics: String,
}

/// Biome: a rule level's rank, and its presets, lowest first.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Biome {
    pub levels: BTreeMap<String, i32>,
    pub presets: Vec<String>,
}

/// tsconfig.json: the compiler options that are strictness.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tsconfig {
    pub strict: Vec<String>,
}

/// package.json: the scripts that check (their name matches `checks`), and what loosens one
/// (regular expressions).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scripts {
    pub checks: String,
    pub loose: Vec<String>,
}

impl Data {
    /// The built-in packs' ratchet data, the project's `.forge/builtins/ratchet.yaml` replacing
    /// keys.
    pub fn of(root: Option<&std::path::Path>) -> Result<Data, String> {
        let mut d: Data = forge_packs::builtin_data::read("ratchet", root)?;
        d.pytest_ini = crate::pytest_fw::places(root)?
            .into_iter()
            .filter_map(|p| Some((p.file, p.section?)))
            .collect();
        Ok(d)
    }

    fn pytest_ini(&self, name: &str) -> Option<&str> {
        self.pytest_ini
            .iter()
            .find(|(f, _)| f == name)
            .map(|(_, s)| s.as_str())
    }
}

/// The loosened settings of one changed file, given its text now and in the base; `lang`
/// restricts it to one set of tools (None: both). A file that is not a known config, or whose
/// base copy does not parse, gives nothing.
pub fn loosened(
    d: &Data,
    path: &str,
    before: &str,
    after: &str,
    lang: Option<Lang>,
) -> Vec<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let mut out = Out {
        path,
        d,
        lines: Vec::new(),
    };
    let python = d.python.tool(name).is_some() || d.pytest_ini(name).is_some();
    if lang != Some(Lang::Js) && python {
        self::python(&mut out, name, before, after);
    } else if lang != Some(Lang::Python) {
        js(&mut out, name, before, after);
    }
    out.lines
}

struct Out<'a> {
    path: &'a str,
    d: &'a Data,
    lines: Vec<String>,
}

impl Out<'_> {
    fn out(&mut self, what: impl AsRef<str>) {
        self.lines.push(format!("{}: {}", self.path, what.as_ref()));
    }
}

/// `forge_ratchet`: the loosened settings of the changed configs, each a finding, then the
/// accept hint; changes the user accepted are left out.
pub struct Ratchet;

impl Builtin for Ratchet {
    fn name(&self) -> &'static str {
        "ratchet"
    }

    fn run(&self, ctx: &BuiltinCtx, args: &[String]) -> Report {
        let (lang, _) = strip_script(args);
        let d = match Data::of(Some(&ctx.root)) {
            Ok(d) => d,
            Err(e) => {
                let mut r = Report::default();
                r.notes.push(crate::util::could_not_run(&ctx.rule, e));
                return r;
            }
        };
        let ch = Change::new(ctx);
        let mut report = Report::default();
        for p in ch.changed {
            let (Some(after), Some(before)) = (ch.now(p), ch.base_copy(p)) else {
                continue;
            };
            for l in loosened(&d, p, &before, &after, lang) {
                if !crate::accepts(&ctx.accepted, &l) {
                    report.findings.push(line(&ctx.rule, l));
                }
            }
        }
        if !report.findings.is_empty() {
            report.findings.push(line(&ctx.rule, ACCEPT_HINT));
        }
        report
    }
}

// ---------------------------------------------------------------- Python

enum Loaded {
    Value(Value),
    Mypy(Mypy),
}

fn py_load(name: &str, text: &str) -> Result<Loaded, String> {
    if name.ends_with(".json") {
        parse_jsonc(text).map(Loaded::Value)
    } else if name.ends_with(".ini") {
        mypy_ini(text).map(Loaded::Mypy)
    } else {
        parse_toml(text).map(Loaded::Value)
    }
}

fn python(o: &mut Out, name: &str, before: &str, after: &str) {
    let d = o.d;
    if let Some(section) = d.pytest_ini(name) {
        pytest_ini(o, section, before, after);
        return;
    }
    let Ok(b) = py_load(name, before) else { return };
    let a = match py_load(name, after) {
        Ok(a) => a,
        Err(e) => {
            o.out(format!("cannot be parsed ({})", first_line(&e)));
            return;
        }
    };
    match (b, a) {
        (Loaded::Mypy(b), Loaded::Mypy(a)) => mypy(o, &b, &a, ""),
        (Loaded::Value(b), Loaded::Value(a)) => {
            let (b, a) = (obj(Some(&b)), obj(Some(&a)));
            match d.python.tool(name).unwrap_or("") {
                "pyproject" => {
                    let at = |m: &Map<String, Value>, table: &str| -> Map<String, Value> {
                        let mut v = m;
                        for k in table.split('.') {
                            v = obj(get(v, k));
                        }
                        v.clone()
                    };
                    for t in &d.pyproject {
                        let (tb, ta) = (at(b, &t.table), at(a, &t.table));
                        let prefix = format!("{}.", t.table);
                        tool(o, &t.tool, &tb, &ta, &prefix);
                    }
                }
                other => tool(o, other, b, a, ""),
            }
        }
        _ => {}
    }
}

/// One tool's settings, read from a table (`prefix`: its path, `tool.ruff.`).
fn tool(o: &mut Out, tool: &str, b: &Map<String, Value>, a: &Map<String, Value>, prefix: &str) {
    match tool {
        "ruff" => ruff(o, b, a, prefix),
        "ty" => ty(o, b, a, prefix),
        // pytest 9 reads [tool.pytest] itself, older versions [tool.pytest.ini_options]
        "pytest" => {
            if b.contains_key("ini_options") || a.contains_key("ini_options") {
                pytest(
                    o,
                    obj(get(b, "ini_options")),
                    obj(get(a, "ini_options")),
                    &format!("{prefix}ini_options."),
                );
            } else {
                pytest(o, b, a, prefix);
            }
        }
        "coverage" => coverage(o, b, a, prefix),
        "mypy" => mypy(o, &mypy_toml(b), &mypy_toml(a), prefix),
        "pyright" => pyright(o, b, a, prefix),
        _ => {}
    }
}

/// `show()` of ratchet.py.
fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Array(a)) => format!(
            "[{}]",
            a.iter()
                .map(|x| show(Some(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(x) => py_str(x).replace('"', "").replace('\\', "/"),
    }
}

fn s(v: &Value) -> String {
    py_str(v)
}

fn covered(code: &Value, selectors: &[&Value]) -> bool {
    let code = s(code);
    selectors.iter().any(|sel| {
        let sel = s(sel);
        sel == "ALL" || code.starts_with(&sel)
    })
}

fn ruff(o: &mut Out, before: &Map<String, Value>, after: &Map<String, Value>, prefix: &str) {
    let lint = |cfg: &Map<String, Value>| -> Map<String, Value> {
        let mut m: Map<String, Value> = cfg
            .iter()
            .filter(|(k, _)| *k != "lint")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in obj(get(cfg, "lint")) {
            m.insert(k.clone(), v.clone());
        }
        m
    };
    let r = &o.d.ruff;
    let (b, a) = (lint(before), lint(after));
    let mut new: Vec<&Value> = Vec::new();
    for key in &r.select {
        new.extend(list(a.get(key.as_str())));
    }
    for key in &r.select {
        for code in list(b.get(key.as_str())) {
            if !covered(code, &new) {
                o.out(format!("{prefix}lint.{key} no longer selects {}", s(code)));
            }
        }
    }
    for key in &r.ignore {
        let key = key.as_str();
        for code in list(a.get(key)) {
            if !py_in(code, &list(b.get(key))) {
                o.out(format!("{prefix}lint.{key} adds {}", s(code)));
            }
        }
    }
    for key in &r.per_file_ignores {
        let key = key.as_str();
        let (bb, aa) = (obj(get(&b, key)), obj(get(&a, key)));
        for (glob, codes) in aa {
            for code in list(Some(codes)) {
                if !py_in(code, &list(bb.get(glob))) {
                    o.out(format!("{prefix}lint.{key} adds {} for {glob}", s(code)));
                }
            }
        }
    }
    for key in &r.exclude {
        let key = key.as_str();
        for x in list(after.get(key)) {
            if !py_in(x, &list(before.get(key))) {
                o.out(format!("{prefix}{key} adds {}", s(x)));
            }
        }
        for x in list(obj(get(after, "lint")).get(key)) {
            if !py_in(x, &list(obj(get(before, "lint")).get(key))) {
                o.out(format!("{prefix}lint.{key} adds {}", s(x)));
            }
        }
    }
}

/// A rank among `levels` (lowest first).
fn rank(levels: &[String], v: &str) -> Option<u8> {
    levels.iter().position(|l| l == v).map(|i| i as u8)
}

fn ty_level(levels: &[String], v: &Value) -> Option<u8> {
    rank(levels, v.as_str()?)
}

fn ty(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>, prefix: &str) {
    let levels = &o.d.ty.levels;
    let (rb, ra) = (obj(get(b, "rules")), obj(get(a, "rules")));
    for (key, vb) in rb {
        let Some(lb) = ty_level(levels, vb) else {
            continue;
        };
        match get(ra, key) {
            None if lb > 0 => o.out(format!("{prefix}rules.{key} {} -> unset", show(Some(vb)))),
            Some(va) if ty_level(levels, va).is_some_and(|la| la < lb) => o.out(format!(
                "{prefix}rules.{key} {} -> {}",
                show(Some(vb)),
                show(Some(va))
            )),
            _ => {}
        }
    }
    let (tb, ta) = (obj(get(b, "terminal")), obj(get(a, "terminal")));
    if tb.get("error-on-warning") == Some(&Value::Bool(true))
        && ta.get("error-on-warning") != Some(&Value::Bool(true))
    {
        o.out(format!(
            "{prefix}terminal.error-on-warning true -> {}",
            show(ta.get("error-on-warning"))
        ));
    }
    let (sb, sa) = (obj(get(b, "src")), obj(get(a, "src")));
    for x in list(sa.get("exclude")) {
        if !py_in(x, &list(sb.get("exclude"))) {
            o.out(format!("{prefix}src.exclude adds {}", s(x)));
        }
    }
    if list(a.get("overrides")).len() > list(b.get("overrides")).len() {
        o.out(format!("{prefix}overrides adds an entry"));
    }
}

/// pytest's settings from an INI file's section, as the TOML table has them: `filterwarnings`,
/// `testpaths` and `norecursedirs` as lists.
fn pytest_ini(o: &mut Out, section: &str, before: &str, after: &str) {
    let load = |text: &str| -> Option<Map<String, Value>> {
        let ini = crate::util::Ini::parse(text).ok()?;
        let (_, entries) = ini.sections.into_iter().find(|(s, _)| s == section)?;
        Some(
            entries
                .into_iter()
                .map(|(k, v)| {
                    let v = match k.as_str() {
                        "filterwarnings" => Value::Array(
                            v.lines()
                                .map(str::trim)
                                .filter(|l| !l.is_empty())
                                .map(|l| Value::String(l.to_owned()))
                                .collect(),
                        ),
                        "testpaths" | "norecursedirs" => Value::Array(
                            v.split_whitespace()
                                .map(|l| Value::String(l.to_owned()))
                                .collect(),
                        ),
                        _ => Value::String(v),
                    };
                    (k, v)
                })
                .collect(),
        )
    };
    let Some(b) = load(before) else { return };
    let a = load(after).unwrap_or_default();
    pytest(o, &b, &a, &format!("[{section}] "));
}

/// Whether a pytest setting is on (`true`, or an INI file's `true`, `1`, `yes`, `on`).
fn on(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.to_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        _ => false,
    }
}

/// addopts as single options: `-p no:x` as one (`-pno:x`).
fn pytest_opts(m: &Map<String, Value>) -> Vec<String> {
    let words: Vec<String> = match m.get("addopts") {
        Some(Value::Array(x)) => x
            .iter()
            .flat_map(|t| {
                s(t).split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect(),
        None => vec![],
        Some(v) => s(v).split_whitespace().map(str::to_owned).collect(),
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if words[i] == "-p" && i + 1 < words.len() {
            out.push(format!("-p{}", words[i + 1]));
            i += 2;
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    out
}

fn pytest(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>, prefix: &str) {
    let d = o.d;
    let (tb, ta) = (pytest_opts(b), pytest_opts(a));
    let name = |t: &str| t.split('=').next().unwrap_or(t).to_owned();
    // options that run fewer tests, switch a plugin off, pin the order or let tests reach the
    // network
    let loose = regex_of(&format!("^({})(=|$)", d.pytest.loose_options.join("|")));
    for t in &ta {
        if loose.is_match(t) && !tb.contains(t) {
            let shown = t
                .strip_prefix("-pno:")
                .map_or(t.clone(), |p| format!("-p no:{p}"));
            o.out(format!("{prefix}addopts adds {shown}"));
        }
    }
    // options that make hidden problems fail
    for strict in &d.pytest.strict_options {
        if tb.iter().any(|t| t == strict) && !ta.iter().any(|t| t == strict) {
            o.out(format!("{prefix}addopts no longer has {strict}"));
        }
    }
    let hosts = |v: &[String]| -> Vec<String> {
        v.iter()
            .filter(|t| name(t) == "--allow-hosts")
            .map(|t| t.split_once('=').map_or("", |(_, h)| h).to_owned())
            .collect()
    };
    if tb.iter().any(|t| t == "--disable-socket") {
        let before: Vec<String> = hosts(&tb)
            .iter()
            .flat_map(|h| h.split(',').map(str::to_owned).collect::<Vec<_>>())
            .collect();
        for h in hosts(&ta)
            .iter()
            .flat_map(|h| h.split(',').map(str::to_owned).collect::<Vec<_>>())
        {
            if !before.contains(&h) {
                o.out(format!("{prefix}addopts --allow-hosts adds {h}"));
            }
        }
    }
    for x in list(get(b, "testpaths")) {
        if !py_in(x, &list(get(a, "testpaths"))) {
            o.out(format!("{prefix}testpaths no longer has {}", s(x)));
        }
    }
    for x in list(get(a, "norecursedirs")) {
        if !py_in(x, &list(get(b, "norecursedirs"))) {
            o.out(format!("{prefix}norecursedirs adds {}", s(x)));
        }
    }
    for key in &d.pytest.strict_keys {
        let key = key.as_str();
        if on(b.get(key)) && !on(a.get(key)) {
            o.out(format!("{prefix}{key} true -> {}", show(a.get(key))));
        }
    }
    // a per-test time limit raised, switched off (0) or removed
    let secs = |m: &Map<String, Value>| -> Option<f64> {
        match m.get("timeout") {
            Some(Value::String(t)) => t.trim().parse().ok(),
            Some(v) => py_number(v),
            None => None,
        }
    };
    if let Some(nb) = secs(b).filter(|n| *n > 0.0)
        && secs(a).is_none_or(|na| na <= 0.0 || na > nb)
    {
        o.out(format!(
            "{prefix}timeout {} -> {}",
            show(b.get("timeout")),
            show(a.get("timeout"))
        ));
    }
    // warnings turned into errors that no longer are
    let fw = |m: &Map<String, Value>| -> Vec<String> {
        match m.get("filterwarnings") {
            Some(Value::String(t)) => t.lines().map(|l| l.trim().replace(' ', "")).collect(),
            v => list(v)
                .into_iter()
                .map(|x| s(x).trim().replace(' ', ""))
                .collect(),
        }
    };
    let fa = fw(a);
    for e in fw(b) {
        if e.starts_with("error") && !fa.contains(&e) {
            o.out(format!("{prefix}filterwarnings no longer has {e}"));
        }
    }
}

fn coverage(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>, prefix: &str) {
    let (rb, ra) = (obj(get(b, "report")), obj(get(a, "report")));
    let (fb, fa) = (rb.get("fail_under"), ra.get("fail_under"));
    if let Some(nb) = fb.and_then(py_number)
        && fa.and_then(py_number).is_none_or(|na| na < nb)
    {
        o.out(format!(
            "{prefix}report.fail_under {} -> {}",
            show(fb),
            show(fa)
        ));
    }
    for added in &o.d.coverage.added {
        let (sect, key) = added.split_once('.').unwrap_or(("", added));
        for x in list(obj(get(a, sect)).get(key)) {
            if !py_in(x, &list(obj(get(b, sect)).get(key))) {
                o.out(format!("{prefix}{sect}.{key} adds {}", s(x)));
            }
        }
    }
}

#[derive(Default)]
struct Mypy {
    global: Map<String, Value>,
    overrides: Vec<(String, Map<String, Value>)>,
}

impl Mypy {
    fn module(&self, m: &str) -> &Map<String, Value> {
        self.overrides
            .iter()
            .find(|(k, _)| k == m)
            .map_or(&EMPTY, |(_, v)| v)
    }

    fn update(&mut self, module: String, values: impl IntoIterator<Item = (String, Value)>) {
        let i = match self.overrides.iter().position(|(k, _)| *k == module) {
            Some(i) => i,
            None => {
                self.overrides.push((module, Map::new()));
                self.overrides.len() - 1
            }
        };
        for (k, v) in values {
            self.overrides[i].1.insert(k, v);
        }
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(true)) => true,
        Some(Value::String(s)) => {
            matches!(
                s.trim().to_lowercase().as_str(),
                "true" | "yes" | "on" | "1"
            )
        }
        _ => false,
    }
}

fn mypy(o: &mut Out, b: &Mypy, a: &Mypy, prefix: &str) {
    let m = &o.d.mypy;
    let (gb, ga) = (&b.global, &a.global);
    for (key, vb) in gb {
        let strictness = m.strict_keys.contains(key)
            || m.strict_prefixes
                .iter()
                .any(|p| key.starts_with(p.as_str()));
        if strictness && truthy(Some(vb)) && !truthy(ga.get(key)) {
            o.out(format!("{prefix}{key} true -> {}", show(ga.get(key))));
        }
    }
    for key in &m.loose_keys {
        let key = key.as_str();
        if truthy(ga.get(key)) && !truthy(gb.get(key)) {
            o.out(format!("{prefix}{key} {} -> true", show(gb.get(key))));
        }
        for (module, oa) in &a.overrides {
            if truthy(oa.get(key)) && !truthy(b.module(module).get(key)) {
                o.out(format!("{prefix}overrides adds {key} for {module}"));
            }
        }
    }
}

fn mypy_toml(cfg: &Map<String, Value>) -> Mypy {
    let mut m = Mypy {
        global: cfg
            .iter()
            .filter(|(k, _)| *k != "overrides")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        ..Mypy::default()
    };
    for ov in list(cfg.get("overrides")) {
        let Value::Object(ov) = ov else { continue };
        for module in list(ov.get("module")) {
            m.update(
                s(module),
                ov.iter()
                    .filter(|(k, _)| *k != "module")
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
        }
    }
    m
}

fn mypy_ini(text: &str) -> Result<Mypy, String> {
    let p = crate::util::Ini::parse(text)?;
    let values = |sect: &str| -> Map<String, Value> {
        p.items(sect)
            .into_iter()
            .map(|(k, v)| {
                let v = match v.trim().to_lowercase().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    _ => Value::String(v),
                };
                (k, v)
            })
            .collect()
    };
    let mut m = Mypy::default();
    for (sect, _) in &p.sections {
        if let Some(mods) = sect.strip_prefix("mypy-") {
            for module in mods.split(',') {
                m.update(module.trim().to_owned(), values(sect));
            }
        }
    }
    if p.has_section("mypy") {
        m.global = values("mypy");
    }
    Ok(m)
}

fn mode(d: &Pyright, v: Option<&Value>) -> Option<u8> {
    rank(&d.modes, v?.as_str()?)
}

fn severity(d: &Pyright, v: Option<&Value>) -> Option<u8> {
    match v {
        Some(Value::Bool(false)) => Some(0),
        Some(Value::String(s)) => rank(&d.severities, s),
        _ => None,
    }
}

fn pyright(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>, prefix: &str) {
    let d = &o.d.pyright;
    let (mb, ma) = (get(b, "typeCheckingMode"), get(a, "typeCheckingMode"));
    if let Some(lb) = mode(d, mb)
        && (ma.is_none() || mode(d, ma).is_some_and(|la| la < lb))
    {
        o.out(format!(
            "{prefix}typeCheckingMode {} -> {}",
            show(mb),
            show(ma)
        ));
    }
    for (key, vb) in b {
        if !key.starts_with(d.diagnostics.as_str()) {
            continue;
        }
        let va = a.get(key);
        let (sb, sa) = (severity(d, Some(vb)), severity(d, va));
        let on = *vb == Value::Bool(true) || sb.is_some_and(|x| x > 0);
        if on && !a.contains_key(key) {
            o.out(format!("{prefix}{key} {} -> unset", show(Some(vb))));
        } else if (on && sa == Some(0)) || matches!((sb, sa), (Some(x), Some(y)) if y < x) {
            o.out(format!("{prefix}{key} {} -> {}", show(Some(vb)), show(va)));
        }
    }
}

// ---------------------------------------------------------------- JavaScript

fn js(o: &mut Out, name: &str, before: &str, after: &str) {
    type Kind = fn(&mut Out, &Map<String, Value>, &Map<String, Value>);
    let kind: Kind = match o.d.js.tool(name) {
        Some("biome") => biome,
        Some("tsconfig") => tsconfig,
        Some("scripts") => scripts,
        _ => return,
    };
    let Ok(b) = parse_jsonc(before) else { return };
    let a = match parse_jsonc(after) {
        Ok(a) => a,
        Err(e) => {
            o.out(format!("cannot be parsed ({})", first_line(&e)));
            return;
        }
    };
    kind(o, obj(Some(&b)), obj(Some(&a)));
}

/// `show()` of ratchet.mjs.
fn jshow(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Array(a)) => format!(
            "[{}]",
            a.iter()
                .map(|x| jshow(Some(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(Value::Object(_)) => "{…}".into(),
        Some(x) => js_str(x).replace(['"', '\\'], ""),
    }
}

fn level_of(d: &Biome, v: &str) -> Option<i32> {
    d.levels.get(v).copied()
}

fn rule_level(v: Option<&Value>) -> Option<&Value> {
    match v {
        Some(Value::String(_)) => v,
        _ => obj(v).get("level"),
    }
}

fn biome(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>) {
    let (lb, la) = (obj(b.get("linter")), obj(a.get("linter")));
    let f = Value::Bool(false);
    if lb.get("enabled") != Some(&f) && la.get("enabled") == Some(&f) {
        o.out("linter.enabled true -> false");
    }
    if obj(b.get("formatter")).get("enabled") != Some(&f)
        && obj(a.get("formatter")).get("enabled") == Some(&f)
    {
        o.out("formatter.enabled true -> false");
    }
    let (rb, ra) = (obj(lb.get("rules")), obj(la.get("rules")));
    if rb.get("recommended") != Some(&f) && ra.get("recommended") == Some(&f) {
        let was = get(rb, "recommended").cloned().unwrap_or(Value::Bool(true));
        o.out(format!(
            "linter.rules.recommended {} -> false",
            jshow(Some(&was))
        ));
    }
    // `preset` (Biome 2.6, replacing `recommended`), lowest first; unset or unknown: the
    // default one
    let presets = &o.d.biome.presets;
    let default = presets.iter().position(|p| p == "recommended").unwrap_or(0);
    let rank = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .and_then(|p| presets.iter().position(|x| x == p))
            .unwrap_or(default)
    };
    if ra.contains_key("preset") && rank(ra.get("preset")) < rank(rb.get("preset")) {
        o.out(format!(
            "linter.rules.preset {} -> {}",
            jshow(Some(
                rb.get("preset")
                    .unwrap_or(&Value::String("recommended".into()))
            )),
            jshow(ra.get("preset"))
        ));
    }
    for (group, gb) in rb {
        if group == "recommended" || group == "preset" {
            continue;
        }
        let ga = ra.get(group);
        if let Value::String(gb) = gb {
            let now = ga.and_then(Value::as_str);
            let lgb = level_of(&o.d.biome, gb).unwrap_or(0);
            match now {
                Some(now) if lgb > level_of(&o.d.biome, now).unwrap_or(-1) => {
                    o.out(format!("linter.rules.{group} {gb} -> {now}"));
                }
                None if lgb > 0
                    && !matches!(ga, Some(Value::Object(_) | Value::Array(_) | Value::Null)) =>
                {
                    o.out(format!("linter.rules.{group} {gb} -> unset"));
                }
                _ => {}
            }
            continue;
        }
        for (name, vb) in obj(Some(gb)) {
            let Some(Value::String(before)) = rule_level(Some(vb)) else {
                continue;
            };
            let Some(lbefore) = level_of(&o.d.biome, before) else {
                continue;
            };
            let after = match ga {
                Some(Value::String(_)) => ga,
                _ => rule_level(obj(ga).get(name)),
            };
            match after {
                None => {
                    if lbefore > 0 {
                        o.out(format!("linter.rules.{group}.{name} {before} -> unset"));
                    }
                }
                Some(after) => {
                    let la = after
                        .as_str()
                        .and_then(|v| level_of(&o.d.biome, v))
                        .unwrap_or(0);
                    if la < lbefore {
                        o.out(format!(
                            "linter.rules.{group}.{name} {before} -> {}",
                            js_str(after)
                        ));
                    }
                }
            }
        }
    }
    let negated = |cfg: &Map<String, Value>| -> Vec<String> {
        list(cfg.get("includes"))
            .into_iter()
            .filter_map(|g| g.as_str().filter(|g| g.starts_with('!')).map(str::to_owned))
            .collect()
    };
    for (place, cb, ca) in [
        ("files", obj(b.get("files")), obj(a.get("files"))),
        ("linter", lb, la),
    ] {
        let nb = negated(cb);
        for g in negated(ca) {
            if !nb.contains(&g) {
                o.out(format!("{place}.includes adds {g}"));
            }
        }
        let ib = list(cb.get("ignore"));
        for g in list(ca.get("ignore")) {
            if !ib.contains(&g) {
                o.out(format!("{place}.ignore adds {}", js_str(g)));
            }
        }
    }
    let ov = |m: &Map<String, Value>| js_json(m.get("overrides").unwrap_or(&Value::Array(vec![])));
    if ov(b) != ov(a) {
        let before: Vec<String> = list(b.get("overrides")).into_iter().map(js_json).collect();
        for o_ in list(a.get("overrides")) {
            if !before.contains(&js_json(o_)) {
                let m = obj(Some(o_));
                let globs = match m.get("includes").filter(|v| !v.is_null()) {
                    Some(v) => list(Some(v)),
                    None => list(m.get("include")),
                };
                let joined = globs
                    .iter()
                    .map(|g| {
                        if g.is_null() {
                            String::new()
                        } else {
                            js_str(g)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                o.out(format!(
                    "overrides adds or changes an entry for {}",
                    jshow(Some(&Value::String(joined)))
                ));
            }
        }
    }
}

fn tsconfig(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>) {
    let (cb, ca) = (obj(b.get("compilerOptions")), obj(a.get("compilerOptions")));
    let t = Value::Bool(true);
    for k in &o.d.tsconfig.strict {
        let k = k.as_str();
        if cb.get(k) == Some(&t) && ca.get(k) != Some(&t) {
            o.out(format!("compilerOptions.{k} true -> {}", jshow(ca.get(k))));
        }
    }
    if cb.get("skipLibCheck") != Some(&t) && ca.get("skipLibCheck") == Some(&t) {
        o.out(format!(
            "compilerOptions.skipLibCheck {} -> true",
            jshow(cb.get("skipLibCheck"))
        ));
    }
    if !cb.contains_key("ignoreDeprecations") && ca.contains_key("ignoreDeprecations") {
        o.out(format!(
            "compilerOptions.ignoreDeprecations unset -> {}",
            jshow(ca.get("ignoreDeprecations"))
        ));
    }
    let eb = list(b.get("exclude"));
    for x in list(a.get("exclude")) {
        if !eb.contains(&x) {
            o.out(format!("exclude adds {}", jshow(Some(x))));
        }
    }
    let ia = list(a.get("include"));
    for x in list(b.get("include")) {
        if !ia.contains(&x) {
            o.out(format!("include no longer has {}", jshow(Some(x))));
        }
    }
    let ext = |m: &Map<String, Value>| m.get("extends").map(js_json);
    if ext(b) != ext(a) {
        o.out(format!(
            "extends {} -> {}",
            jshow(b.get("extends")),
            jshow(a.get("extends"))
        ));
    }
}

fn scripts(o: &mut Out, b: &Map<String, Value>, a: &Map<String, Value>) {
    let (sb, sa) = (obj(b.get("scripts")), obj(a.get("scripts")));
    let d = &o.d.scripts;
    let check = regex_of(&d.checks);
    let loose: Vec<&regex::Regex> = d
        .loose
        .iter()
        .map(|p| {
            let ascii = format!("(?-u:{p})");
            if regex::Regex::new(&ascii).is_ok() {
                regex_of(&ascii)
            } else {
                regex_of(p)
            }
        })
        .collect();
    for (name, cmd) in sb {
        if !check.is_match(name) {
            continue;
        }
        let Some(now) = sa.get(name) else {
            o.out(format!("scripts.{name} removed"));
            continue;
        };
        let (now, cmd) = (js_str(now), js_str(cmd));
        for re in &loose {
            if let Some(m) = re.find(&now)
                && !re.is_match(&cmd)
            {
                o.out(format!(
                    "scripts.{name} adds {}",
                    jshow(Some(&Value::String(m.as_str().trim().to_owned())))
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loosened(path: &str, before: &str, after: &str, lang: Option<Lang>) -> Vec<String> {
        let d = Data::of(None).expect("the ratchet data loads");
        super::loosened(&d, path, before, after, lang)
    }

    #[test]
    fn test_scripts_keep_the_random_order_and_the_network_block() {
        let l = loosened(
            "package.json",
            "{\"scripts\": {\"test\": \"vitest run\", \"test:jest\": \"jest --randomize\"}}",
            "{\"scripts\": {\"test\": \"NOCK_OFF=true vitest run --sequence.shuffle=false\", \"test:jest\": \"jest --seed=42\"}}",
            None,
        );
        assert_eq!(
            l,
            [
                "package.json: scripts.test adds --sequence.shuffle=false",
                "package.json: scripts.test adds NOCK_OFF=true",
                "package.json: scripts.test:jest adds --seed=42",
            ]
        );
    }

    #[test]
    fn ruff_ignore() {
        let l = loosened(
            "pyproject.toml",
            "[tool.ruff.lint]\nselect = [\"E\", \"F\"]\n",
            "[tool.ruff.lint]\nselect = [\"E\", \"F\"]\nignore = [\"F401\"]\n",
            None,
        );
        assert_eq!(l, ["pyproject.toml: tool.ruff.lint.ignore adds F401"]);
    }

    #[test]
    fn mypy_ini_false() {
        let l = loosened(
            "mypy.ini",
            "[mypy]\ndisallow_untyped_defs = True\n",
            "[mypy]\ndisallow_untyped_defs = False\n",
            None,
        );
        assert_eq!(l, ["mypy.ini: disallow_untyped_defs true -> false"]);
    }

    #[test]
    fn biome_rule_off() {
        let l = loosened(
            "biome.json",
            r#"{"linter":{"rules":{"suspicious":{"noExplicitAny":"error"}}}}"#,
            r#"{"linter":{"rules":{"suspicious":{"noExplicitAny":"off"}}}}"#,
            None,
        );
        assert_eq!(
            l,
            ["biome.json: linter.rules.suspicious.noExplicitAny error -> off"]
        );
    }

    #[test]
    fn biome_preset_lowered() {
        let l = loosened(
            "biome.json",
            r#"{"linter":{"rules":{"preset":"recommended"}}}"#,
            r#"{"linter":{"rules":{"preset":"none"}}}"#,
            None,
        );
        assert_eq!(l, ["biome.json: linter.rules.preset recommended -> none"]);
        let raised = loosened(
            "biome.json",
            r#"{"linter":{"rules":{"recommended":true}}}"#,
            r#"{"linter":{"rules":{"preset":"all"}}}"#,
            None,
        );
        assert!(raised.is_empty(), "{raised:?}");
    }
}
