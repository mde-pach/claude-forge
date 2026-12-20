import json, os
O='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
F=[]
def f(code,fam,concept,at,others,what,evidence,sev,inp=""):
    d={"code":code,"family":fam,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":sev}
    if sev=="defect": d["input"]=inp
    d["verdict"]="confirmed"; d["gap"]="G10"
    F.append(d)

# ---------------- DR1 ----------------
f("DR1","tool-run","regex of a key name in a data file","crates/forge-check/src/exec/keys/doc.rs:67",[],
  "The line of a key is found by building and compiling a regex from the pack's key name on every locate call; a regex that does not compile answers None silently.",
  'let re = Regex::new(&format!("(?m){pattern}")).ok()?;',"smell")
f("DR1","servers","unresolved-import line of a type server","crates/forge-ecosystems/src/python/types.rs:38",["crates/forge-sdk/src/types.rs:406"],
  "The tool file's unresolved-import line travels as Option<String> in the SDK launch and is compiled at each server launch; a pattern that does not compile becomes None and every unimportable module goes unreported.",
  'let unresolved = launch.unresolved.as_deref().and_then(|p| regex::Regex::new(p).ok());',"smell")
f("DR1","extensions","Testcontainers import pattern of a language","crates/forge-extensions/src/docker/compose/advice.rs:78",[],
  "Pack data's `imports` regex is compiled on every call of the extension; a bad pattern is found at run time (ExtError::Unusable) instead of at load.",
  'let imports = Regex::new(&lang.imports).map_err(|e| ExtError::Unusable {',"smell")
f("DR1","extensions","images exempt from the non-root rule","crates/forge-extensions/src/docker/nonroot.rs:38",[],
  "The docker data's nonroot_images regex is compiled on every check call, its error found at run time.",
  'let exempt = Regex::new(&data.nonroot_images)',"smell")
f("DR1","extensions","lock entry naming a tflint ruleset's provider","crates/forge-extensions/src/terraform/tflint.rs:138",[],
  "The data's `used` template is filled per provider and compiled as a regex on every call; a template giving an invalid regex fails at run time.",
  'let source = forge_core::template::fill(&data.used, &[("provider", provider)]);\n        let used = Regex::new(&source)',"smell")
f("DR1","extensions","place of a test runner's settings object","crates/forge-extensions/src/typescript/test_runners/edit.rs:226",["crates/forge-extensions/src/typescript/test_runners/edit.rs:103"],
  "The runner data's `object` pattern is compiled at each edit; one that does not compile answers None (no edit) with no note.",
  'fn single_end(pattern: &str, text: &str) -> Option<usize> {\n    let re = Regex::new(pattern).ok()?;',"smell")
f("DR1","project-facts","directory an environment way names","crates/forge-app/src/environments.rs:221",["crates/forge-app/src/environments.rs:375"],
  "An ecosystem's environment way (path, holds) stays text in the Catalog and is compiled as a glob at each lookup; a glob that does not compile finds nothing (Vec::new / false) with no note.",
  'let Ok(glob) = Glob::new(path, Dialect { hidden: Hidden::Matched }) else { return Vec::new() };',"smell")
f("DR1","tool-run","file a keys enforcement reads","crates/forge-check/src/exec/keys/tree.rs:39",[],
  "The enforcement's file glob is compiled on every matches() call, once per candidate file; a bad glob silently matches nothing.",
  'Glob::new(&self.file, Dialect::FILES).is_ok_and(|g| g.is_match(unit_relative))',"smell")
f("DR1","project-facts","manifest files of a dependency source","crates/forge-model/src/deps.rs:193",["crates/forge-model/src/deps.rs:287"],
  "DepSource.files (pack data) stays text and is compiled at each manifests()/reads_file() call.",
  'forge_core::glob::Glob::new(f, forge_core::glob::Dialect::FILES).is_ok_and(|g| g.is_match(name))',"smell")
f("DR1","conditions-plan","globs the conditions read","crates/forge-model/src/inputs.rs:68",["crates/forge-model/src/inputs.rs:28","crates/forge-app/src/hook/cache.rs:424"],
  "The atoms' globs are already compiled Globs in the Catalog; ConditionInputs turns them back to text (as_str) and compiles them again, dropping any that fail.",
  'globs: globs.into_iter().filter_map(|g| Glob::new(&g, Dialect::FILES).ok()).collect(),',"smell")
f("DR1","units-placement","patterns of a role","crates/forge-model/src/roles.rs:199",["crates/forge-model/src/roles.rs:157","crates/forge-packs/src/model/support.rs:60"],
  "A role's default files are compiled Globs at load; compute() takes them back as strings (globs.patterns()) and compiles each again on every plan build.",
  'let compiled = Glob::new(&glob, Dialect::FILES).map_err(|e| notes.push(e.to_string())).ok()?;',"smell")
f("DR1","tool-resolution-provision","whether an audited tool applies in a unit","crates/forge-packs/src/model/tool_audit.rs:187",[],
  "The Catalog type itself keeps `sources` as text and compiles each glob on every applies() call; a bad glob is false.",
  'let globbed = |g: &str| Glob::new(g, Dialect::FILES).is_ok_and(|g| files.iter().any(|f| g.is_match(f)));',"smell")
f("DR1","tool-run","identities of the files a launch is kept by","crates/forge-tools/src/launch.rs:141",["crates/forge-tools/src/launch.rs:66","crates/forge-tools/src/provided.rs:34"],
  "Kept-by globs from tool data are compiled on every identities() call, which still() runs on each `forge exec`; a bad glob is skipped.",
  'let Ok(glob) = Glob::new(name, Dialect::FILES) else { continue };',"smell")
f("DR1","servers","file a served tool's pattern names","crates/forge-tools/src/serve.rs:71",[],
  "Each segment of a tool-data path pattern is compiled at every first_match call; a segment that does not compile answers None.",
  'let glob = Glob::new(seg, dialect).ok()?;',"smell")
f("DR1","notes-text-output","`{name}` template of a pack","crates/forge-core/src/template.rs:16",
  ["crates/forge-tools/src/ops.rs:335","crates/forge-check/src/exec/shell.rs:175","crates/forge-check/src/exec/shell.rs:211","crates/forge-check/src/exec/action/once.rs:190","crates/forge-check/src/exec/records.rs:205","crates/forge-tools/src/read/mod.rs:199","crates/forge-tools/src/served.rs:234","crates/forge-packs/src/load/support/versions.rs:216"],
  "Templates stay String in the Catalog and parts() re-scans them at every fill (66 call sites in 23 product files). Placeholder names are matched as strings in at least six engine places; only versions.rs checks names at load, so a misspelt placeholder (`{fiel}`) in a message, path or script is kept as written with no load issue, and `{op:tool/op}` is parsed and refused per run (Skip::DoesNotCompile).",
  'pub fn parts(template: &str) -> Vec<Part<\'_>> {',"drift")
f("DR1","tool-run","ast-grep rule of an enforcement","crates/forge-check/src/exec/astgrep.rs:114",["crates/forge-check/src/exec/astgrep.rs:55","crates/forge-check/src/catalogue.rs:43","crates/forge-check/src/functions/tests.rs:127"],
  "The loader compiles each ast-grep rule (Grammars::check_ast_grep) and throws the result away; every job serialises the JSON rule and compiles it again (serde_json::from_value + RuleConfig::try_from).",
  'compile(job.rule.id.as_str(), lang, &a.rule)',"smell")
f("DR1","conditions-plan","release range of a version span","crates/forge-model/src/plan.rs:941",[],
  "Two typed Versions are formatted to text and re-parsed into a VersionRange, with .ok() hiding the impossible error.",
  'forge_core::version::VersionRange::parse(&text).ok()',"smell")
f("DR1","tool-run","operation an audit runs","crates/forge-app/src/audit.rs:140",["crates/forge-app/src/audit.rs:235"],
  "A tool's audit op (and an effective entry's op) is kept as text and parsed into OpName at each audit; an invalid one becomes 'has no operation' at run time.",
  'let Ok(op) = OpName::parse(&audit.op) else {',"smell")
f("DR1","packs-loading-model","tools and ecosystems a pack case names","crates/forge-app/src/pack/project.rs:91",["crates/forge-app/src/pack/project.rs:141"],
  "Tool ids and ecosystem ids in pack data are parsed when a pack test builds its project; failures are dropped (filter_map) or turned into strings.",
  '.filter_map(|s| s.split_once(\'/\').and_then(|(t, _)| ToolId::parse(t).ok())),',"smell")
f("DR1","apply-writing","files of a role a setup names","crates/forge-apply/src/setup/propose.rs:194",[],
  "A setup's role name is text, parsed at proposal time; an invalid name gives no files silently.",
  'let Some(r) = forge_packs::ids::RoleName::parse(role).ok().and_then(|name| facts.roles().get(&name)) else {',"smell")
f("DR1","tool-run","tool an engine function is given","crates/forge-check/src/exec/action/code.rs:30",["crates/forge-check/src/exec/action/code.rs:83"],
  "An engine function's `with` is untyped JSON; its tool id is read by key and parsed per run, an invalid id silently means no tool.",
  'let tools = with.get("tool").and_then(Value::as_str).and_then(|t| ToolId::parse(t).ok());',"smell")
f("DR1","tool-run","key a file set compares","crates/forge-check/src/exec/files/sets.rs:260",["crates/forge-model/src/doc.rs:11","crates/forge-model/src/deps.rs:332"],
  "Key paths from pack data are parsed at each read; an invalid one answers None (no value) instead of a load error.",
  'match forge_core::keypath::KeyPath::parse(key).ok()?.value(&doc)? {',"smell")
f("DR1","servers","files a lister operation names","crates/forge-tools/src/served.rs:160",[],
  "A tool-data operation name is parsed at each call; an invalid name answers None silently.",
  'let lister = bound.sibling(&OpName::parse(op).ok()?).ok()?;',"smell")
f("DR1","guard-commands","tool a refused server call belongs to","crates/forge-app/src/hook/decide/pre.rs:155",[],
  "The plan carries the server's tool as String and decide parses it per call; a value that does not parse silently skips the refusal text.",
  '&& let Ok(id) = ToolId::parse(&s.tool)',"smell")

# ---------------- DR3 ----------------
f("DR3","tool-run","what a run phase implies","crates/forge-check/src/run/jobs.rs:42",
  ["crates/forge-check/src/run/jobs.rs:57","crates/forge-check/src/run/plan.rs:142","crates/forge-model/src/plan.rs:806","crates/forge-packs/src/model/items.rs:508","crates/forge-packs/src/load/checks.rs:305"],
  "Behaviour per phase is decided by inline comparisons with Phase::Format, Phase::Lint and Phase::Typecheck in five modules, though PhaseTraits (forge-check policy.rs:401) is the table of what a phase implies; a new phase or a changed trait needs every site edited.",
  '.find(|r| r.phase != Phase::Format && r.actions().any(|a| a.tools().contains(tool)))',"drift")
f("DR3","cli-composition","commands the agent may run","crates/forge-app/src/check.rs:64",["crates/forge-app/src/check.rs:53"],
  "The statusline exception is an inline string comparison on the raw first word, beside the AGENT_COMMANDS list that holds every other exception.",
  'let statusline = words.first().is_some_and(|w| w.as_ref() == "statusline");',"smell")

# ---------------- DR4 ----------------
f("DR4","report-status","how a report is printed","crates/forge-app/src/check.rs:49",["crates/forge-app/src/pack/test.rs:47","crates/forge-app/src/pack/test.rs:108","crates/forge-cli/src/cli.rs:130","crates/forge-app/src/status.rs:21"],
  "`forge check` and `forge pack test` carry the output form as `json: bool` while forge-app has the Render {Text, Json} enum for the same choice.",
  'pub json: bool,',"smell")
f("DR4","tool-run","rules a run is limited to","crates/forge-check/src/run.rs:61",["crates/forge-app/src/check.rs:47","crates/forge-cli/src/cli.rs:179"],
  "An Option means 'every rule the policy runs' when None and 'only these' when Some; an explicit selection type is what DR4 asks for.",
  '/// Only these rules (`forge check --rules`); `None`: every rule the policy runs.\n    pub only: Option<&\'a BTreeSet<RuleId>>,',"smell")
f("DR4","packs-loading-model","triggers a code check runs at","crates/forge-packs/src/model/code.rs:190",[],
  "Option<Vec<RunsAt>> where None means every trigger.",
  '/// The triggers a `check` runs at; `None`: every one.\n    pub runs: Option<Vec<RunsAt>>,',"smell")
f("DR4","packs-loading-model","files a file set covers","crates/forge-packs/src/model/files.rs:299",["crates/forge-packs/src/model/files.rs:383","crates/forge-packs/src/model/files.rs:427"],
  "Option<Vec<String>> where absent means 'the rule's files' in three Catalog types (also raw strings, see DR1).",
  '/// directory); absent: the rule\'s files.\n    pub files: Option<Vec<String>>,',"smell")
f("DR4","guard-commands","calls a behaviour decides","crates/forge-packs/src/model/guard.rs:327",["crates/forge-packs/src/model/guard.rs:344"],
  "Option<Vec<CallMatcher>> where None means any counted call.",
  '/// The counted calls it decides; `None`: any.\n    pub decides: Option<Vec<CallMatcher>>,',"smell")
f("DR4","apply-writing","OS a sandbox entry applies to","crates/forge-packs/src/model/items.rs:813",[],
  "Option<Os> where None means every OS: the 'everywhere' meaning carried by an Option.",
  '/// The OS it applies to; `None`: every OS.\n    pub os: Option<Os>,',"smell")
f("DR4","git-change-turn","base of a turn-end change","crates/forge-check/src/change.rs:77",[],
  "Option<TurnStart> where None means 'every uncommitted change': a base kind carried by an Option rather than a Base variant.",
  '/// The turn snapshot; `None`: every uncommitted change (09.77).\n        turn: Option<TurnStart>,',"smell")

# ---------------- DR5 ----------------
f("DR5","servers","answer of the type service","crates/forge-services/src/types/mod.rs:153",[],
  "One Response struct carries error, failure, status, verdicts, diagnostics, served (all Options) and stopping: every request kind's answer, so an answer with both verdicts and an error, or none of them, is representable.",
  'pub struct Response {\n    pub error: Option<String>,\n    ... pub verdicts: Option<Vec<Verdict>>,\n    pub diagnostics: Option<Vec<Diagnostic>>,\n    pub served: Option<Vec<ServedFile>>,\n    pub stopping: bool,',"smell")
f("DR5","capabilities","whether the selector is asked here","crates/forge-app/src/hook/runtime/mod.rs:158",[],
  "The catch-all arm maps a consent-store read error (Some(Err(_))) to OffReason::NoConsent, so the person is told nobody consented and to run `forge apply --user`, instead of the read failure.",
  '(_, Some(Ok(SelectorState::Off(why)))) => SelectorHere::Off(why),\n            _ => SelectorHere::Off(OffReason::NoConsent),',"defect",
  "a configured selector whose consent store file is unreadable or corrupt: the hook reports 'nobody consented to the capability selector on this machine (forge apply --user asks)' instead of the store error")
f("DR5","hooks-session","inputs of the plan cache","crates/forge-app/src/hook/runtime/planning.rs:175",[],
  "The catch-all treats (Level::Project, None) like the user level: a project-level scope without a project silently plans with user inputs.",
  '(Level::Project, Some(p)) => CacheInputs::Project { root: &p.root, machine_record: &record },\n                _ => CacheInputs::User { record: &record },',"smell")
f("DR5","conditions-plan","activation of a nested pack","crates/forge-model/src/activation.rs:133",[],
  "A parent missing from the computed packs (None) is folded into 'parent inactive' by the catch-all; that case cannot be there after load and is represented anyway.",
  'Some(PackState::Active { at, .. }) => at.clone(),\n                _ => return PackState::Inactive(Inactive::ParentInactive(parent.clone())),',"smell")

# ---------------- DR6 ----------------
f("DR6","other","monotonic clock read","clippy.toml:10",["crates/forge-app/src/hook/runtime/types.rs:96","crates/forge-check/src/run.rs:226","crates/forge-services/src/start.rs:164"],
  "clippy.toml disallows SystemTime::now but not std::time::Instant::now, so the clock DR6 names enters 28 times outside forge-core with no lint; commit 02272c0f removed Clock::instant instead of adding it to the port.",
  '{ path = "std::time::SystemTime::now", reason = "use forge-core\'s Clock port" },',"drift")
f("DR6","hooks-session","monotonic clock read","crates/forge-app/src/hook/runtime/types.rs:96",["crates/forge-app/src/hook/snapshot.rs:214","crates/forge-app/src/pack/judge.rs:95","crates/forge-app/src/pack/rules.rs:121","crates/forge-app/src/pack/test.rs:54"],
  "forge-app reads Instant::now directly in five places (waits and timings) outside the Clock port.",
  'let until = std::time::Instant::now() + live.budgets.types_start;',"smell")
f("DR6","tool-run","monotonic clock read","crates/forge-check/src/run.rs:226",["crates/forge-check/src/exec/action/once.rs:63"],
  "forge-check computes the run deadline and an action's remaining time from Instant::now directly.",
  'let deadline = std::time::Instant::now() + policy.budget;',"smell")
f("DR6","servers","monotonic clock read","crates/forge-services/src/start.rs:164",
  ["crates/forge-services/src/child.rs:153","crates/forge-services/src/control.rs:62","crates/forge-services/src/lock.rs:33","crates/forge-services/src/server.rs:139","crates/forge-services/src/types/client.rs:177","crates/forge-services/src/types/service/connections.rs:85","crates/forge-services/src/types/service/host.rs:70","crates/forge-services/src/types/service/host.rs:123","crates/forge-services/src/types/service/host.rs:294","crates/forge-services/src/types/service/mod.rs:262","crates/forge-services/src/types/service/mod.rs:316","crates/forge-services/src/types/service/mod.rs:327"],
  "forge-services reads Instant::now in 13 places for waits, idle tracking and timings; supervision timing cannot be driven by a test clock.",
  'let until = Instant::now() + self.supervision.start_wait;',"smell")
f("DR6","other","process identity","crates/forge-app/src/check.rs:97",["crates/forge-app/src/hook/runtime/types.rs:205","crates/forge-app/src/pack/test.rs:56","crates/forge-services/src/types/service/host.rs:64"],
  "std::process::id() is read in library code for holder names, copy directories, scratch directories and the service's pid, outside the World (not in clippy.toml either).",
  'let holder = format!("check-{}", std::process::id());',"smell")
f("DR6","notes-text-output","standard output of a command","crates/forge-app/src/activate.rs:124",["crates/forge-services/src/types/client.rs:293","crates/forge-services/src/types/client.rs:296"],
  "Library code writes std::io::stdout and reads std::io::stdin itself instead of through the context's output (ctx.out) or a stream given by the edge.",
  'let _ = writeln!(std::io::stdout().lock(), "{}", lines.join("\\n"));',"smell")

# ---------------- DR7 ----------------
import collections
sites=[l.strip() for l in open(O+'c10_dr7_sites.txt')]
by=collections.defaultdict(list)
for s in sites:
    c=s.split('/')[1]; by[c].append(s)
famc={"forge-app":"cli-composition","forge-check":"tool-run","forge-packs":"packs-loading-model","forge-services":"servers","forge-apply":"apply-writing","forge-tools":"tool-run","forge-core":"other","forge-sdk":"sdk","forge-extensions":"extensions","forge-capabilities":"capabilities"}
for c,ss in sorted(by.items()):
    first=ss[0]
    fp,ln=first.split(':'); code=open('/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'+fp).read().split('\n')[int(ln)-1].strip()
    f("DR7",famc.get(c,"other"),"failure of a library function",first,ss[1:],
      f"{c} has {len(ss)} functions returning Result<_, String>: failures become prose inside the library instead of a thiserror variant, so callers can only show or drop them.",
      code,"smell")

# ---------------- DR8 ----------------
f("DR8","ecosystems","environment a Python interpreter reports","crates/forge-ecosystems/src/python/probe.rs:36",["crates/forge-ecosystems/src/python/probe.rs:17"],
  "Forge's own probe script prints prefix, version and package directories as positional lines that Rust re-parses by position after trim(); Forge writes both sides and could exchange JSON.",
  'let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());\n    let (prefix, version) = (lines.next()?, lines.next()?);',"defect",
  "a virtual environment whose prefix path ends with a space or contains a newline: the prefix and package directories are read wrong")

# ---------------- DR9 ----------------
f("DR9","hooks-session","whether Forge was applied here","crates/forge-app/src/hook/scope.rs:117",["crates/forge-app/src/hook/scope.rs:125"],
  "Applied::Yes is decided by the record files' existence alone, never reading them: an empty or refused record counts as applied.",
  'let applied = if root.join(SHARED_RECORD).is_file() || world.home.machine_record(&repo).is_file() {',"smell")
f("DR9","tool-resolution-provision","install state of a pin","crates/forge-tools/src/provision.rs:401",["crates/forge-tools/src/provision.rs:452"],
  "A package install is complete when the MARKER file exists, and Incomplete when the tool directory exists: existence carries the state.",
  'PinSource::Package(_) => dir.join(MARKER).is_file() && is_executable(&exe),',"smell")
f("DR9","state-cache","records of this machine","crates/forge-app/src/remove.rs:40",["crates/forge-app/src/remove.rs:31"],
  "remove enumerates the state root and builds `<repo>/record.toml` by hand, a second knowledge of the state-root layout that Home owns (machine_record).",
  'let record = d.path().join("record.toml");\n            if record.is_file() {',"drift")

# ---------------- DR10 ----------------
f("DR10","git-change-turn","transition of the turn","crates/forge-app/src/hook/turn.rs:269",["crates/forge-app/src/hook/turn.rs:363","crates/forge-app/src/hook/turn.rs:219","crates/forge-app/src/hook/turn.rs:227","crates/forge-app/src/hook/turn.rs:240"],
  "Turn is a state enum, but it changes in on_person_prompt, on_stop and three with_* mutators: there is no one transition function.",
  'pub(crate) fn on_person_prompt(\n... pub(crate) fn on_stop(',"smell")
f("DR10","tool-run","lifecycle of a run","crates/forge-check/src/run.rs:165",["crates/forge-check/src/policy.rs:231"],
  "DR10 names Run as a lifecycle with a state enum and one transition function; the run is a straight-line function over the Step order with no state type.",
  'pub fn run(&self, request: &Request) -> Result<RunResult, CheckError> {',"smell")
f("DR10","tool-resolution-provision","lifecycle of an install","crates/forge-tools/src/provision.rs:98",[],
  "InstallState is recomputed from disk (failures file, marker, directory) on each query; transitions happen as side effects of install code, with no transition function.",
  'pub enum InstallState {\n    Absent,\n    Incomplete,\n    Installed {',"smell")

# ---------------- DR11 ----------------
f("DR11","apply-writing","files kept because another record lists them","crates/forge-app/src/remove.rs:63",["crates/forge-app/src/remove.rs:31"],
  "remove has code of its own: after diff(Desired::empty) it releases changes for files another record lists (keep_shared/other_records). Apply has no such step, so remove is not just apply of the empty desired state, and an apply that stops desiring a machine-wide file does not consult other records.",
  'let cs = keep_shared(world, &bases, cs);',"drift")

# ---------------- DR12 ----------------
f("DR12","hooks-session","effects of a hook decision","crates/forge-app/src/hook/decide/mod.rs:100",
  ["crates/forge-app/src/hook/runtime/mod.rs:506","crates/forge-app/src/hook/decide/events.rs:62","crates/forge-app/src/hook/runtime/mod.rs:280","crates/forge-app/src/hook/decide/pre.rs:241","crates/forge-app/src/hook/decide/post.rs:221","crates/forge-app/src/hook/decide/stop.rs:23"],
  "decide's Ports perform effects during the decision: launch_dirs writes launcher scripts ('written when missing'), bash_tree/snapshot write index copies, git objects and base copies, and after_edit/turn_end run rules (processes, fixes). The module doc says decision code never writes.",
  'fn launch_dirs(&self, tools: &[crate::hook::cache::Exposed]) -> Vec<std::path::PathBuf>;  // impl: crate::exec::write_launchers(...)',"drift")

# ---------------- DR13 ----------------
lits=[
 ("crates/forge-app/src/hook/snapshot.rs:236","hooks-session","time limit of a git diff-tree","let out = self.proc.run(&self.invocation(&args, None, &objects, Duration::from_secs(30)))?;"),
 ("crates/forge-app/src/pack/judge.rs:100","packs-loading-model","poll interval of a pack test's type wait","std::thread::sleep(Duration::from_millis(500));"),
 ("crates/forge-services/src/types/service/connections.rs:259","servers","poll interval of a connection","match rx.recv_timeout(Duration::from_millis(200)) {"),
 ("crates/forge-core/src/world/proc.rs:307","other","retries of a busy executable","Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {"),
 ("crates/forge-core/src/world/proc.rs:520","other","back-off of a process wait","let mut pause = Duration::from_micros(200);"),
 ("crates/forge-app/src/hook/decide/events.rs:97","notes-text-output","notes shown at session start","for n in waiting.iter().take(2) {"),
 ("crates/forge-app/src/hook/runtime/planning.rs:79","notes-text-output","load issues shown in a hook error","HookError::Packs(issues.errors().take(3).map(ToString::to_string)"),
 ("crates/forge-check/src/exec/files/sets.rs:231","notes-text-output","items named in a finding","let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(\", \");"),
 ("crates/forge-check/src/functions/locks.rs:164","notes-text-output","missing entries named in a finding","let what = missing.iter().take(5).cloned().collect::<Vec<_>>().join(\"; \");"),
 ("crates/forge-check/src/functions/tests.rs:182","notes-text-output","length of a test's name","h.text.chars().take(40).collect()"),
 ("crates/forge-sdk/src/types.rs:218","notes-text-output","length of a bound code excerpt","b.text.lines().next().unwrap_or(\"\").chars().take(40).collect()"),
 ("crates/forge-ecosystems/src/python/types.rs:413","ecosystems","classes walked for a hierarchy","while let Some(item) = todo.pop().filter(|_| seen.len() < 64) {"),
 ("crates/forge-ecosystems/src/typescript/types.rs:347","ecosystems","classes walked for a hierarchy","while let Some(l) = todo.pop().filter(|_| seen.len() < 64) {"),
 ("crates/forge-tools/src/audit.rs:65","notes-text-output","lines of unreadable audit output shown","let lines: Vec<&str> = output.lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect();"),
 ("crates/forge-tools/src/audit.rs:97","notes-text-output","length of an audit line","if one.chars().count() <= 60 { one } else { format!(\"{}...\", one.chars().take(57).collect::<String>()) }"),
]
for at,fam,concept,ev in lits:
    f("DR13",fam,concept,at,[],"A behaviour number is a bare literal in logic, not a cell of RunPolicy, PhaseTraits or Budgets.",ev,"smell")
consts={
 "forge-app":("hook-session/apply/pack limits",["crates/forge-app/src/apply/mod.rs:24","crates/forge-app/src/environments.rs:29","crates/forge-app/src/hook/runtime/mod.rs:52","crates/forge-app/src/hook/runtime/mod.rs:54","crates/forge-app/src/hook/runtime/mod.rs:58","crates/forge-app/src/host/hooks.rs:84","crates/forge-app/src/pack/install.rs:21","crates/forge-app/src/pack/judge.rs:31","crates/forge-app/src/pack/rules.rs:18","crates/forge-app/src/self_update.rs:16"],"cli-composition","const TYPES_LOADED_WAIT: Duration = Duration::from_secs(180);"),
 "forge-capabilities":("selector limits",["crates/forge-capabilities/src/select.rs:11","crates/forge-capabilities/src/selector.rs:20"],"capabilities","pub const DEFAULT_THRESHOLD: f64 = 0.7;"),
 "forge-check":("release cooldown",["crates/forge-check/src/exec/keys.rs:31"],"tool-run","const COOLDOWN_SECONDS: u64 = 3 * 86_400;"),
 "forge-core":("port limits",["crates/forge-core/src/failure.rs:4","crates/forge-core/src/failure.rs:6","crates/forge-core/src/world/http.rs:70","crates/forge-core/src/world/http.rs:72","crates/forge-core/src/world/http.rs:74","crates/forge-core/src/world/interrupt.rs:21","crates/forge-core/src/release.rs:18"],"other","const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);"),
 "forge-ecosystems":("probe limits",["crates/forge-ecosystems/src/docker/socket.rs:17","crates/forge-ecosystems/src/python/probe.rs:28"],"ecosystems","const LIMIT: Duration = Duration::from_secs(10);"),
 "forge-extensions":("extension limits",["crates/forge-extensions/src/docker/nonroot.rs:19","crates/forge-extensions/src/docs/mentions.rs:26","crates/forge-extensions/src/docs/mentions.rs:29","crates/forge-extensions/src/openapi/specs.rs:32","crates/forge-extensions/src/supply_chain/new_deps/mod.rs:34","crates/forge-extensions/src/typescript/snapshot_stale.rs:19"],"extensions","const MAX_SHOWN: usize = 10;"),
 "forge-tools":("tool run limits",["crates/forge-tools/src/provided.rs:17","crates/forge-tools/src/provision.rs:85","crates/forge-tools/src/resolve.rs:224","crates/forge-tools/src/served.rs:19","crates/forge-tools/src/versions.rs:57"],"tool-run","const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);"),
 "forge-model":("file limits",["crates/forge-model/src/files.rs:24","crates/forge-model/src/memory.rs:35"],"project-facts","pub(crate) const CONTENT_LIMIT: usize = 1 << 20;"),
 "forge-launcher":("download limits",["crates/forge-launcher/src/download.rs:18"],"other","const SUMS_LIMIT: u64 = 64 * 1024;"),
}
for c,(concept,ss,fam,ev) in consts.items():
    f("DR13",fam,concept,ss[0],ss[1:],f"{c} keeps {len(ss)} behaviour numbers (timeouts, waits, limits, counts) as module constants outside the policy types DR13 names (RunPolicy, PhaseTraits, Budgets, Supervision); nothing gathers or reports them. forge-app's pack install timeout (600 s) and forge-tools' (900 s) differ for the same kind of wait." if c=="forge-app" else f"{c} keeps {len(ss)} behaviour numbers as module constants outside the policy types DR13 names (RunPolicy, PhaseTraits, Budgets, Supervision).",ev,"smell")

# ---------------- DR14 ----------------
f("DR14","guard-commands","what a command does","crates/forge-packs/src/model/command.rs:68",["crates/forge-guard/src/decider/package.rs:238"],
  "The engine's command-model kind `Venv` names a Python concept (a virtual environment, `uv venv`); the engine should name a generic kind (creates an environment) and packs the thing.",
  '/// Creates a virtual environment.\n    Venv,',"smell")

# ---------------- DR15 ----------------
f("DR15","docs-ci","concept a commit fixes","CONTRIBUTING.md:1",[],
  "DR15 asks commit messages to name the concept; nothing checks it, and the history has subjects naming no concept: 'R222', 'R223-R224', 'Q.4: done', 'Round 6 input', 'Run 2: 18 failed', 'cargo fmt' (5), 'Rework log' (40).",
  "git log --format=%s | awk 'length($0)<20' -> 'R222', 'R223-R224', 'Q.4: done', 'Rework log' x40","smell")

# ---------------- DR16 ----------------
f("DR16","docs-ci","dead code allowed in product","crates/forge-services/src/types/client.rs:75",["scripts/ci/architecture.py:91",".github/workflows/ci.yml:41"],
  "A field kept only to hold a socket open is #[allow(dead_code)]; scripts/ci/architecture.py counts it (its exception covers only forge-packs/build.rs), so the CI step `architecture.py --schemas schemas --strict` exits 1 on this tree.",
  '#[allow(dead_code, reason = "held open: closing it leaves the service")] std::os::unix::net::UnixStream,',"defect",
  "running `python3 scripts/ci/architecture.py --strict` on the current tree prints '-- #[allow(dead_code)] in product code 1 target 0' and exits 1")
f("COMPAT","state-cache","fields of Forge's own stored files","crates/forge-app/src/hook/cache.rs:153",["crates/forge-app/src/hook/cache.rs:156","crates/forge-app/src/hook/notes.rs:23","crates/forge-tools/src/resolve.rs:70","crates/forge-tools/src/resolve.rs:73","crates/forge-services/src/control.rs:31"],
  "#[serde(default)] without skip_serializing_if on fields Forge always writes (plan cache trace/tool_configs, a stored note's about, a resolved tool's values/notes, the service health notes): it only lets files of another Forge version load (DR16, no compatibility).",
  '#[serde(default)]\n    pub trace: Trace,\n    #[serde(default)]\n    pub tool_configs: Vec<ToolAnswer>,',"smell")

with open(O+'c10-dr.findings.jsonl','w') as fh:
    for d in F: fh.write(json.dumps(d)+'\n')
print(len(F))
