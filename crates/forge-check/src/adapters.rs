//! Tool adapters (§16): how `forge_do` runs an operation of a tool. The adapters are pack data
//! (`<pack>/adapters/<tool>.yaml`, the project's `.forge/adapters/`), read by forge-packs'
//! [`forge_packs::adapter`]; this module finds the tool, reads its version, takes the range
//! covering it, and runs it.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use forge_core::{Note, NoteKind};
pub use forge_packs::adapter::{
    Adapter, Adapters, Audit, AuditExample, AuditRead, CodeHistory, Codes, EngineOps, OpLookup,
    OwnConfig, OwnConfigFrom, Pick, Range, Runner, Usage, cmp_version,
};
use serde::Deserialize;

use crate::tools::{ToolCmd, ToolResolver};

/// One diagnostic of the types engine as the tool prints it (the adapter's `engine.line`).
pub fn engine_line(e: &EngineOps, d: &forge_engine::Diagnostic) -> String {
    e.line
        .replace("{path}", &d.path)
        .replace("{line}", &d.line.to_string())
        .replace("{column}", &d.column.to_string())
        .replace("{code}", d.code.as_deref().unwrap_or("0"))
        .replace("{message}", &d.message)
}

/// The engine language of an adapter's `engine`.
pub fn engine_lang(e: &EngineOps) -> Option<forge_engine::Lang> {
    serde_json::from_value(serde_json::Value::String(e.lang.clone())).ok()
}

/// The adapter's words with the caller's arguments: `{1}`, `{2}`… by rank, `{args}` the others;
/// without `{args}`, the others follow.
pub fn build_args(adapter_args: &str, caller: &[String]) -> Vec<String> {
    let words: Vec<&str> = adapter_args.split(' ').filter(|w| !w.is_empty()).collect();
    let rank = |w: &str| -> Option<usize> {
        let n = w.strip_prefix('{')?.strip_suffix('}')?;
        (n.len() == 1)
            .then(|| n.parse::<usize>().ok())
            .flatten()
            .filter(|n| *n >= 1)
    };
    let used: Vec<usize> = words.iter().filter_map(|w| rank(w)).collect();
    let others: Vec<String> = caller
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(&(i + 1)))
        .map(|(_, a)| a.clone())
        .collect();
    let mut out = Vec::new();
    let mut put = false;
    for w in &words {
        if *w == "{args}" {
            out.extend(others.iter().cloned());
            put = true;
        } else if let Some(k) = rank(w) {
            if let Some(a) = caller.get(k - 1) {
                out.push(a.clone());
            }
        } else {
            out.push(w.to_string());
        }
    }
    if !put {
        out.extend(others);
    }
    out
}

/// Whether one of the repository's files (tracked, or untracked and not ignored) matches the git
/// pathspecs `specs`, and with `contains`, has that text.
fn has_file(root: &Path, specs: &[String], contains: Option<&str>) -> bool {
    let out = Command::new(crate::change::git_exe())
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
        ])
        .args(specs)
        .stderr(Stdio::null())
        .output();
    let Ok(out) = out else { return false };
    crate::change::split_z(&out.stdout).any(|f| match contains {
        None => true,
        Some(t) => std::fs::read_to_string(root.join(&f)).is_ok_and(|x| x.contains(t)),
    })
}

/// The adapter that drives the project's `tool`: the first of its `pick` whose conditions hold
/// (§16.2), else the tool itself.
pub fn picked(tool: &str, root: &Path, tools: &dyn ToolResolver) -> String {
    let Some(a) = Adapters::of(root).get(tool) else {
        return tool.to_string();
    };
    a.pick
        .iter()
        .find(|p| {
            (p.files.is_empty() || has_file(root, &p.files, p.contains.as_deref()))
                && p.missing
                    .as_ref()
                    .is_none_or(|m| tools.on_path(m).is_none())
        })
        .map_or_else(|| tool.to_string(), |p| p.tool.clone())
}

/// The first `x.y[.z]` a tool prints for `args`.
pub fn ask_version(cmd: &ToolCmd, args: &str) -> Option<String> {
    let mut c = Command::new(&cmd.argv[0]);
    c.args(&cmd.argv[1..])
        .args(args.split(' ').filter(|w| !w.is_empty()))
        .stdin(Stdio::null());
    let out = c.output().ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    first_version(&text)
}

/// The version an executable of `tool` says, asked as its adapter says (`version_args`, else
/// `--version`; an npm package's `package.json` when the adapter names one), kept while the
/// executable is unchanged.
pub fn exe_version(tool: &str, bin: &Path) -> Option<String> {
    let adapter = Adapter::builtin(tool);
    let args = adapter
        .as_ref()
        .map_or("--version", |a| a.version_args())
        .to_string();
    let packages = adapter
        .as_ref()
        .map(|a| a.packages.clone())
        .unwrap_or_default();
    let cmd = ToolCmd::exe(bin.to_path_buf());
    if adapter.as_ref().is_some_and(|a| a.plugin) {
        return ask_version(&cmd, &args);
    }
    cached_version(bin, &args, || {
        package_version(bin, &packages).or_else(|| ask_version(&cmd, &args))
    })
}

pub fn first_version(text: &str) -> Option<String> {
    static V: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[0-9]+\.[0-9]+(\.[0-9]+)?").expect("regex")
    });
    V.find(text).map(|m| m.as_str().to_string())
}

/// The version an installed package's manifest says (its ecosystem's `installed`: npm's
/// package.json), found up from the executable's real path, for the adapter's `packages`.
fn package_version(bin: &Path, packages: &indexmap::IndexMap<String, String>) -> Option<String> {
    let data = forge_packs::ecosystem::builtin();
    let (inst, package) = packages
        .iter()
        .find_map(|(eco, name)| Some((data.installed(eco)?, name)))?;
    let real = std::fs::canonicalize(bin).ok()?;
    let mut dir = real.parent();
    while let Some(d) = dir {
        if let Ok(text) = std::fs::read_to_string(d.join(&inst.manifest))
            && let Ok(v) = forge_detect::deps::parse_format_as(inst.format, &text, true)
            && v.get(&inst.name).and_then(|n| n.as_str()) == Some(package.as_str())
        {
            return v
                .get(&inst.version)
                .and_then(|x| x.as_str())
                .and_then(first_version);
        }
        dir = d.parent();
    }
    None
}

/// Versions asked once per executable, kept while it is unchanged (§16.3, a fact).
fn version_cache_file() -> Option<PathBuf> {
    let home = forge_home::Home::from_env().ok()?;
    Some(home.state_root().join("facts").join("tool-versions.json"))
}

fn stamp(bin: &Path) -> String {
    let m = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified().map(|t| (t, m.len())))
            .map(|(t, l)| {
                format!(
                    "{}:{l}",
                    t.duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0)
                )
            })
            .unwrap_or_default()
    };
    let real = std::fs::canonicalize(bin).unwrap_or_else(|_| bin.to_path_buf());
    format!(
        "{}|{}|{}|{}",
        bin.display(),
        m(bin),
        real.display(),
        m(&real)
    )
}

/// How many versions the facts file keeps: the least recently used go first.
const VERSIONS_KEPT: usize = 200;

/// A use refreshes an entry's time only when it is older than this, so a hit rarely writes.
const USE_GRANULARITY_SECS: u64 = 3600;

/// One remembered version and when it was last used (seconds since the epoch).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
struct VersionFact {
    version: String,
    used: u64,
}

type VersionFacts = BTreeMap<String, VersionFact>;

/// The version of `key` in `facts`, its use recorded; `true` when `facts` changed.
fn recall(facts: &mut VersionFacts, key: &str, now: u64) -> (Option<String>, bool) {
    match facts.get_mut(key) {
        Some(f) => {
            let stale = now.saturating_sub(f.used) >= USE_GRANULARITY_SECS;
            if stale {
                f.used = now;
            }
            (Some(f.version.clone()), stale)
        }
        None => (None, false),
    }
}

/// Remembers `version` for `key`, then keeps the [`VERSIONS_KEPT`] most recently used.
fn remember(facts: &mut VersionFacts, key: String, version: String, now: u64) {
    facts.insert(key, VersionFact { version, used: now });
    if facts.len() > VERSIONS_KEPT {
        let mut by_use: Vec<(u64, String)> =
            facts.iter().map(|(k, f)| (f.used, k.clone())).collect();
        by_use.sort();
        for (_, k) in by_use.into_iter().take(facts.len() - VERSIONS_KEPT) {
            facts.remove(&k);
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn cached_version(
    bin: &Path,
    args: &str,
    compute: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let key = format!("{}|{args}", stamp(bin));
    let file = version_cache_file();
    // an older or unreadable file is an empty cache
    let mut facts: VersionFacts = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let now = now_secs();
    let (found, changed) = recall(&mut facts, &key, now);
    let v = match found {
        Some(v) if !changed => return Some(v),
        Some(v) => v,
        None => {
            let v = compute()?;
            remember(&mut facts, key, v.clone(), now);
            v
        }
    };
    if let Some(f) = file {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = f.with_extension(format!("tmp.{}", std::process::id()));
        if std::fs::write(&tmp, serde_json::to_string(&facts).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &f);
        }
    }
    Some(v)
}

/// Where the tool of an adapter is, and its version.
pub fn locate(
    a: &Adapter,
    tools: &dyn ToolResolver,
    root: &Path,
    cwd: &Path,
) -> Result<(ToolCmd, String), String> {
    if let Some(pin) = &a.pinned {
        let cmd = tools.pinned(&a.tool, pin)?;
        return Ok((cmd, pin.clone()));
    }
    // a project tool the project does not configure runs with Forge's config: Forge's release,
    // which knows every code that config names (a machine's older one may not)
    if let Some(pin) = fallback_pin(a, cwd, root) {
        return Ok((tools.pinned(&a.tool, pin)?, pin.to_string()));
    }
    let cmd = match a.runner {
        // configured but not installed (a config `forge apply` created): Forge's release with the
        // project's config
        Runner::Project => match (tools.project(root, cwd, &a.tool), &a.fallback) {
            // a copy outside the repository (PATH, an active virtualenv) is the machine's, not the
            // project's: Forge runs its own release, which reads the config Forge wrote (an older
            // one may not)
            (Some(c), Some(pin)) if !c.bin.starts_with(root) && !crate::tools::launched(&c) => {
                return Ok((tools.pinned(&a.tool, pin)?, pin.clone()));
            }
            (Some(c), _) => c,
            (None, Some(pin)) => return Ok((tools.pinned(&a.tool, pin)?, pin.clone())),
            (None, None) => return Err(format!("{} is not installed", a.tool)),
        },
        Runner::Path => tools
            .on_path(&a.tool)
            .map(ToolCmd::exe)
            .ok_or_else(|| format!("{} is not installed", a.tool))?,
        Runner::Pinned => tools.pinned(&a.tool, &a.verified)?,
    };
    let args = a.version_args().to_string();
    let ask = || package_version(&cmd.bin, &a.packages).or_else(|| ask_version(&cmd, &args));
    // a tool run through a package manager's launcher (`uv run`) is asked each time: its
    // executable is the launcher's; so is a plugin's
    let v = if crate::tools::launched(&cmd) || a.plugin {
        ask_version(&cmd, &args)
    } else {
        cached_version(&cmd.bin, &args, ask)
    }
    .ok_or_else(|| format!("the version of {} could not be read", a.tool))?;
    Ok((cmd, v))
}

/// The pinned release Forge runs for a project tool the project does not configure (the
/// adapter's `fallback`).
pub fn fallback_pin<'a>(a: &'a Adapter, cwd: &Path, root: &Path) -> Option<&'a str> {
    a.fallback
        .as_deref()
        .filter(|_| !forge_detect::place::configures(a, cwd, root))
}

/// What an operation is where the adapter's fallback runs (the adapter's `fallback_ops`).
pub enum FallbackOp<'a> {
    /// This operation runs (the one asked, or the one in its place).
    Runs(&'a str),
    /// Nothing runs.
    Not,
}

/// `op` as it runs here: where the project does not configure the tool and Forge's fallback
/// release runs, as the adapter's `fallback_ops` says.
pub fn fallback_op<'a>(a: &'a Adapter, op: &'a str, cwd: &Path, root: &Path) -> FallbackOp<'a> {
    if a.pinned.is_some() || fallback_pin(a, cwd, root).is_none() {
        return FallbackOp::Runs(op);
    }
    match a.fallback_ops.get(op) {
        Some(Some(to)) => FallbackOp::Runs(to),
        Some(None) => FallbackOp::Not,
        None => FallbackOp::Runs(op),
    }
}

/// The note of an operation Forge's fallback release does not do.
fn not_run(tool: &str, op: &str) -> String {
    format!(
        "not run ({tool} {op}): the project does not configure {tool}, and Forge's own {tool} only lints; `forge apply` offers a {tool} config"
    )
}

/// What `forge_do` did.
#[derive(Debug, Default)]
pub struct DoOutcome {
    pub status: i32,
    pub notes: Vec<Note>,
}

/// An operation of a tool, resolved: what runs and with which arguments.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub adapter: Adapter,
    /// The adapter's tool (after `pick`).
    pub name: String,
    pub version: String,
    pub cmd: ToolCmd,
    /// The arguments after the command's words (the operation's, then the caller's).
    pub args: Vec<String>,
}

impl Resolved {
    /// The whole command line.
    pub fn argv(&self) -> Vec<String> {
        let mut v = self.cmd.argv.clone();
        v.extend(self.args.iter().cloned());
        v
    }

    /// Why the tool rejected the command line (a usage error, which says the adapter does not
    /// fit the installed version), from its exit status and output; None when it did not.
    pub fn usage_error(
        &self,
        op: &str,
        status: i32,
        stdout: &[u8],
        stderr: &[u8],
    ) -> Option<String> {
        let u = self.adapter.usage.as_ref()?;
        if !u.exit.contains(&status) || op.ends_with("-stdin") {
            return None;
        }
        let re = regex::Regex::new(&crate::grep::ere_to_regex(&u.pattern)).ok()?;
        let (out, err) = (
            String::from_utf8_lossy(stdout),
            String::from_utf8_lossy(stderr),
        );
        let text = strip_ansi(&format!("{out}{err}"));
        if !text.lines().any(|l| re.is_match(l)) {
            return None;
        }
        let errtext = strip_ansi(&format!("{err}{out}"));
        let why = errtext
            .lines()
            .find(|l| {
                let ll = l.to_ascii_lowercase();
                ll.starts_with("error") || ll.contains(": error")
            })
            .or_else(|| errtext.lines().find(|l| re.is_match(l)))
            .unwrap_or("")
            .trim_start_matches("error: ")
            .trim_start_matches("Error: ")
            .to_string();
        Some(format!(
            "skipped: {} {} rejected the command ({} {}): {why}",
            self.name,
            self.version,
            self.name,
            self.args.join(" ")
        ))
    }
}

/// How `op` of `tool` runs here with `args`, as its adapter says for the installed version;
/// a note (the tool is absent, its version cannot, no adapter covers it) when it cannot.
pub fn resolve(tool: &str, op: &str, args: &[String], ctx: &DoCtx<'_>) -> Result<Resolved, Note> {
    let (mut r, words) = resolve_words(tool, op, ctx)?;
    let op = match fallback_op(&r.adapter, op, ctx.cwd, ctx.root) {
        FallbackOp::Runs(op) => op.to_string(),
        FallbackOp::Not => op.to_string(),
    };
    r.args = build_args(&words, args);
    r.args
        .extend(own_config_args(&r.adapter, &op, ctx.cwd, ctx.root));
    Ok(r)
}

/// What runs `op` of `tool` here, and the operation's words for the installed version (with
/// their placeholders), the arguments left empty; a note when it cannot run.
pub fn resolve_words(tool: &str, op: &str, ctx: &DoCtx<'_>) -> Result<(Resolved, String), Note> {
    let note = |kind: NoteKind, text: String| {
        let n = Note::new(kind, text);
        if ctx.rule.is_empty() {
            n
        } else {
            n.for_rule(ctx.rule.to_string())
        }
    };
    let name = picked(tool, ctx.root, ctx.tools);
    let adapters = Adapters::of(ctx.root);
    if let Some(e) = adapters.error() {
        return Err(note(NoteKind::ForgeFailure, e.to_string()));
    }
    let Some(a) = adapters.get(&name).filter(|a| a.adapted()) else {
        return Err(note(
            NoteKind::ForgeFailure,
            format!("Forge has no adapter for {name}"),
        ));
    };
    let a = (*a).clone();
    let op = match fallback_op(&a, op, ctx.cwd, ctx.root) {
        FallbackOp::Runs(op) => op,
        FallbackOp::Not => {
            return Err(note(NoteKind::NotEnforced, not_run(&name, op)));
        }
    };
    let (cmd, version) = locate(&a, ctx.tools, ctx.root, ctx.cwd)
        .map_err(|why| note(NoteKind::MissingTool, format!("skipped: {why}")))?;
    let words = match a.lookup(&version, op) {
        OpLookup::Args(w) => w,
        OpLookup::Cannot { need } => {
            let need = need
                .map(|n| format!(" (it needs {name} {n} or later)"))
                .unwrap_or_default();
            return Err(note(
                NoteKind::NotEnforced,
                format!("not enforced: {name} {version} cannot {op}{need}"),
            ));
        }
        OpLookup::NotCovered { first } => {
            return Err(note(
                NoteKind::NotEnforced,
                format!(
                    "not enforced: no Forge adapter covers {name} {version} (Forge drives {name} {first} and later)"
                ),
            ));
        }
    };
    Ok((
        Resolved {
            args: Vec::new(),
            adapter: a,
            name,
            version,
            cmd,
        },
        words,
    ))
}

/// The variable that carries, to `forge_do`, the settings Forge's runs of `tool` take where the
/// project does not configure it (the adapter's `own_config`), one per line; set by the checker.
pub fn own_config_env(tool: &str) -> String {
    format!(
        "FORGE_OWN_CONFIG_{}",
        tool.to_ascii_uppercase().replace(['-', '.'], "_")
    )
}

/// The settings Forge's runs of `a`'s tool take from the active rules' tool targets of it
/// (`expects`: the codes, sorted and once each; `snippets`: the snippets merged, one setting per
/// table): none without an `own_config`.
pub fn own_config_lines<'a>(
    a: &Adapter,
    targets: impl IntoIterator<Item = &'a forge_packs::model::ToolTarget>,
) -> Vec<String> {
    let Some(oc) = &a.own_config else {
        return Vec::new();
    };
    let targets: Vec<&forge_packs::model::ToolTarget> =
        targets.into_iter().filter(|t| t.tool == a.tool).collect();
    match oc.from {
        OwnConfigFrom::Expects => {
            let set: std::collections::BTreeSet<String> =
                targets.iter().map(|t| t.expects.clone()).collect();
            set.into_iter().collect()
        }
        OwnConfigFrom::Snippets => {
            crate::own_config::overrides(oc, targets.iter().map(|t| t.snippet.as_str()))
        }
    }
}

/// `arg <setting>` for each setting.
pub fn own_config_pairs<'a>(
    oc: &OwnConfig,
    lines: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    lines
        .into_iter()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .flat_map(|l| [oc.arg.clone(), l.to_string()])
        .collect()
}

/// The settings `forge_do` adds to `op` of `a`'s tool where the project does not configure it
/// (§11.2): what the checker passed for the active rules (`FORGE_OWN_CONFIG_<TOOL>`), for the
/// operations the adapter's `own_config` names. A project that configures the tool is the
/// authority, and the audit says what its config lacks.
pub fn own_config_args(a: &Adapter, op: &str, cwd: &Path, root: &Path) -> Vec<String> {
    let Some(oc) = &a.own_config else {
        return Vec::new();
    };
    if oc
        .ops
        .as_ref()
        .is_some_and(|ops| !ops.iter().any(|o| o == op))
        || forge_detect::place::configures(a, cwd, root)
    {
        return Vec::new();
    }
    let Some(lines) = std::env::var_os(own_config_env(&a.tool)) else {
        return Vec::new();
    };
    own_config_pairs(oc, lines.to_string_lossy().lines())
}

/// `forge_do <tool> <op> [args]` (§16.1): runs `op` by the installed tool as its adapter says,
/// with the tool's stdout and stderr passed on once it has exited. A version that cannot (or
/// that no range covers), a tool that is absent, and a usage error of the command line are
/// notes for the person, and status 0: never a finding.
pub fn run_do(
    tool: &str,
    op: &str,
    args: &[String],
    ctx: &DoCtx<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> DoOutcome {
    let note = |kind: NoteKind, text: String| {
        let n = Note::new(kind, text);
        if ctx.rule.is_empty() {
            n
        } else {
            n.for_rule(ctx.rule.to_string())
        }
    };
    let r = match resolve(tool, op, args, ctx) {
        Ok(r) => r,
        Err(n) => {
            return DoOutcome {
                status: 0,
                notes: vec![n],
            };
        }
    };
    let name = &r.name;
    let mut c = Command::new(&r.cmd.argv[0]);
    c.args(&r.cmd.argv[1..]).args(&r.args).current_dir(ctx.cwd);
    c.stdin(if ctx.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });
    let child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match child {
        Ok(ch) => ch,
        Err(e) => {
            return DoOutcome {
                status: 0,
                notes: vec![note(
                    NoteKind::MissingTool,
                    format!("skipped: {name} could not run: {e}"),
                )],
            };
        }
    };
    if let (Some(input), Some(mut sin)) = (ctx.stdin.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = sin.write_all(&input);
        });
    }
    let output = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            return DoOutcome {
                status: 0,
                notes: vec![note(
                    NoteKind::ForgeFailure,
                    format!("{name} could not run: {e}"),
                )],
            };
        }
    };
    let status = output.status.code().unwrap_or(128 + 9);
    if let Some(why) = r.usage_error(op, status, &output.stdout, &output.stderr) {
        return DoOutcome {
            status: 0,
            notes: vec![note(NoteKind::NotEnforced, why)],
        };
    }
    let _ = out.write_all(&output.stdout);
    let _ = err.write_all(&output.stderr);
    DoOutcome {
        status,
        notes: Vec::new(),
    }
}

/// Where `forge_do` runs.
pub struct DoCtx<'a> {
    pub root: &'a Path,
    pub cwd: &'a Path,
    pub rule: &'a str,
    pub tools: &'a dyn ToolResolver,
    /// Bytes for the tool's stdin (`format-stdin`); None: inherited.
    pub stdin: Option<Vec<u8>>,
}

pub fn strip_ansi(s: &str) -> String {
    static ANSI: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new("\x1b\\[[0-9;]*[A-Za-z]").expect("regex"));
    ANSI.replace_all(s, "").into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_facts_drop_the_least_recently_used() {
        use super::{VERSIONS_KEPT, VersionFacts, recall, remember};
        let mut facts = VersionFacts::new();
        // the oldest entry, and its key sorts first: an alphabetical cap would drop it
        remember(&mut facts, "a-used".into(), "2.0".into(), 50);
        for i in 0..VERSIONS_KEPT - 1 {
            remember(&mut facts, format!("z{i:03}"), "1.0".into(), 100 + i as u64);
        }
        assert_eq!(facts.len(), VERSIONS_KEPT);
        // a use refreshes it (its time is older than the granularity)
        let (v, changed) = recall(&mut facts, "a-used", 10_000);
        assert_eq!((v.as_deref(), changed), (Some("2.0"), true));
        // a use soon after does not rewrite the file
        assert!(!recall(&mut facts, "a-used", 10_001).1);
        remember(&mut facts, "b-new".into(), "3.0".into(), 10_002);
        remember(&mut facts, "c-new".into(), "3.0".into(), 10_003);
        assert_eq!(facts.len(), VERSIONS_KEPT);
        // the two least recently used went; the used one and the new ones stay
        assert!(
            ["a-used", "b-new", "c-new", "z002"]
                .iter()
                .all(|k| facts.contains_key(*k))
        );
        assert!(!facts.contains_key("z000") && !facts.contains_key("z001"));
    }

    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn every_adapter_loads() {
        // the tools (adapters with only commands' grammars, §9.7, are no tools)
        let all: Vec<_> = Adapters::builtin()
            .all()
            .unwrap()
            .into_iter()
            .filter(|a| a.is_tool())
            .collect();
        assert_eq!(all.len(), 57);
        for a in all.iter().filter(|a| a.tool != "python") {
            assert!(!a.ranges.is_empty(), "{}", a.tool);
            // oldest first, without gaps
            for w in a.ranges.windows(2) {
                assert_eq!(w[0].to.as_deref(), Some(w[1].from.as_str()), "{}", a.tool);
            }
            assert!(
                a.ranges.last().unwrap().to.is_none(),
                "{}: last range open",
                a.tool
            );
            if let Some(u) = &a.usage {
                regex::Regex::new(&crate::grep::ere_to_regex(&u.pattern))
                    .unwrap_or_else(|e| panic!("{}: {e}", a.tool));
            }
        }
        let ruff = Adapter::builtin("ruff").unwrap();
        assert!(ruff.codes.as_ref().unwrap().history.contains_key("ANN001"));
        // an operation the engine settles is one the tool has
        for a in &all {
            if let Some(e) = &a.engine {
                for op in &e.ops {
                    assert!(a.ops().contains(op), "{}: engine op {op}", a.tool);
                }
            }
        }
    }

    #[test]
    fn the_engine_takes_the_changed_code_files_and_prints_as_the_tool() {
        let e = Adapter::builtin("tsc").unwrap().engine.clone().unwrap();
        assert_eq!(engine_lang(&e), Some(forge_engine::Lang::Typescript));
        for name in ["a.ts", "b.tsx", "c.mts"] {
            assert!(EngineOps::matches(&e.files, name), "{name}");
        }
        assert!(!EngineOps::matches(&e.files, "a.js"));
        for name in [
            "types.d.ts",
            "tsconfig.json",
            "tsconfig.build.json",
            "package.json",
        ] {
            assert!(EngineOps::matches(&e.whole, name), "{name}");
        }
        assert!(!EngineOps::matches(&e.whole, "a.ts"));
        // a pattern's two ends never overlap
        assert!(!EngineOps::matches(&["ab*ba".into()], "aba"));
        let d = forge_engine::Diagnostic {
            path: "src/use.ts".into(),
            line: 3,
            column: 14,
            severity: "error".into(),
            code: Some("2322".into()),
            message: "Type 'string' is not assignable to type 'number'.".into(),
        };
        assert_eq!(
            engine_line(&e, &d),
            "src/use.ts(3,14): error TS2322: Type 'string' is not assignable to type 'number'."
        );
    }

    #[test]
    fn ranges_and_ops() {
        let t = Adapter::builtin("terraform").unwrap();
        assert_eq!(t.lookup("1.5.0", "format"), OpLookup::Args("fmt".into()));
        assert_eq!(
            t.lookup("1.2.0", "format"),
            OpLookup::Cannot {
                need: Some("1.3.0".into())
            }
        );
        assert_eq!(
            t.lookup("0.15.0", "format"),
            OpLookup::NotCovered {
                first: "1.0.0".into()
            }
        );
        let r = Adapter::builtin("ruff").unwrap();
        assert_eq!(
            r.lookup("0.1.10", "settings-warnings"),
            OpLookup::Cannot {
                need: Some("0.2.0".into())
            }
        );
    }

    #[test]
    fn args_by_rank() {
        let c = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            build_args("check --x", &c(&["a", "b"])),
            c(&["check", "--x", "a", "b"])
        );
        assert_eq!(
            build_args("format --stdin-filename {args} -", &c(&["f.py"])),
            c(&["format", "--stdin-filename", "f.py", "-"])
        );
        assert_eq!(
            build_args("lint -c {1}", &c(&["cfg", "x", "y"])),
            c(&["lint", "-c", "cfg", "x", "y"])
        );
        assert_eq!(
            build_args("a {2} {args}", &c(&["x", "y", "z"])),
            c(&["a", "y", "x", "z"])
        );
    }

    #[test]
    fn versions() {
        assert_eq!(cmp_version("0.10.0", "0.9.1"), Ordering::Greater);
        assert_eq!(cmp_version("1.2", "1.2.0"), Ordering::Equal);
        assert_eq!(first_version("ruff 0.6.9\n").as_deref(), Some("0.6.9"));
    }
}

#[cfg(test)]
mod pick_tests {
    use super::picked;
    use crate::tools::LocalTools;

    fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::process::Command::new(crate::change::git_exe())
            .args(["init", "-q"])
            .current_dir(d.path())
            .status()
            .unwrap();
        for (f, t) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        d
    }

    #[test]
    fn a_pick_is_the_first_whose_conditions_hold() {
        let none = LocalTools {
            path: Some(String::new()),
            ..LocalTools::default()
        };
        let tf = repo(&[("main.tf", "")]);
        assert_eq!(picked("terraform", tf.path(), &none), "terraform");
        let tofu = repo(&[("infra/main.tofu", "")]);
        assert_eq!(picked("terraform", tofu.path(), &none), "tofu");
        let lock = repo(&[(
            "infra/.terraform.lock.hcl",
            "provider \"registry.opentofu.org/hashicorp/aws\" {}\n",
        )]);
        assert_eq!(picked("terraform", lock.path(), &none), "tofu");
        let hashicorp = repo(&[(
            ".terraform.lock.hcl",
            "provider \"registry.terraform.io/hashicorp/aws\" {}\n",
        )]);
        assert_eq!(picked("terraform", hashicorp.path(), &none), "terraform");
        // kustomize is not on this PATH: kubectl's embedded copy
        assert_eq!(picked("kustomize", tf.path(), &none), "kubectl");
        assert_eq!(picked("ruff", tf.path(), &none), "ruff");
    }
}
