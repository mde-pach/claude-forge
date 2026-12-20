import json
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
F=[]
def f(code,family,concept,at,what,evidence,severity,others=(),input=""):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":list(others),"what":what,"evidence":evidence,"severity":severity,"verdict":"confirmed","gap":"G10"}
    if input: d["input"]=input
    F.append(d)

# ---------- INV1
f("INV1","packs-loading-model","pack file shape as serde types","crates/forge-packs/src/model/command.rs:462",
  "The public model module is the wire format: 197 pub types in forge_packs::model derive Deserialize/JsonSchema and the private wire types are built from them (wire/*.rs `use crate::model::...`). The loader reads them straight from the YAML (e.g. Command via serde try_from CommandFile), so the serde shape leaves the crate through `pub mod model` and downstream crates (forge-guard, forge-tools, forge-check, forge-sdk) hold file-format types. Wire and model are not two stages.",
  "#[derive(Debug, Clone, Deserialize, JsonSchema)] #[serde(try_from = \"CommandFile\")] pub struct Command  /  wire/rule.rs:12 use crate::model::keys::{Absent, DurationUnit, KeyIf, ...}",
  "drift",["crates/forge-packs/src/lib.rs:18","crates/forge-packs/src/load/support.rs:80","crates/forge-guard/src/model.rs:8","crates/forge-packs/src/wire/tool.rs:9"])
f("INV1","packs-loading-model","wire value `true`","crates/forge-packs/src/model/values.rs:13",
  "The private wire module's `True` type is re-exported publicly through model::values, so a wire type leaves forge-packs (no downstream crate uses it: VIS too).",
  "pub use crate::wire::True;","smell",["crates/forge-packs/src/wire/mod.rs:85"])
f("INV1","documents-config","forge.yaml entry shape","crates/forge-app/src/pack/project.rs:33",
  "forge.yaml's wire shape (packs.add list, decisions mapping, the word `project`) is written by literal keys in forge-app, and forge_yaml.rs holds a second text editor of the same `decisions` mapping with its own spellings; the shape is owned by forge-packs' wire::project.",
  "let section = obj.entry(\"packs\")...; let add = section.entry(\"add\")...; decisions.entry(rule.id.to_string()).or_insert_with(|| json!(\"project\"));",
  "drift",["crates/forge-app/src/forge_yaml.rs:11","crates/forge-app/src/forge_yaml.rs:37","crates/forge-packs/src/wire/project.rs:1"])

# ---------- INV2
f("INV2","conditions-plan","run's tool download policy","crates/forge-app/src/hook/runtime/checks.rs:52",
  "The run policy owns downloads (RunPolicy.downloads, Forbidden after an edit, Allowed otherwise) but the NetPolicy that provisions the run's tools is chosen again in the session from the Asked kind; every forge-app command picks its own NetPolicy inline (check, exec, servers, apply, pack test). RunPolicy.downloads reaches only pack code (exec/action/code.rs:179). Copies agree today for the hook triggers; nothing ties them.",
  "let net = match ask.asked { Asked::AfterEdit(_) | Asked::Outside(_) => NetPolicy::CacheOnly(Offline::HotPath), Asked::TurnEnd => NetPolicy::Allowed, };",
  "drift",["crates/forge-check/src/policy.rs:300","crates/forge-check/src/policy.rs:323","crates/forge-app/src/check.rs:93","crates/forge-app/src/exec.rs:78","crates/forge-app/src/servers.rs:65","crates/forge-check/src/exec/action/code.rs:179"])
f("INV2","report-status","what a finding becomes","crates/forge-app/src/hook/runtime/checks.rs:106",
  "The session fills the advice ledger from a finding's severity instead of from its Disposition (Disposition::Advice is decided in forge-check settle.rs); the ledger then drives Disposition::AlreadySaid. Two readings of 'this finding is advice'.",
  "if f.severity == Severity::Advice { advice.add(f); }","drift",["crates/forge-check/src/settle.rs:51","crates/forge-check/src/settle.rs:201"])
f("DR7","report-status","why a rule was not enforced","crates/forge-app/src/hook/runtime/checks.rs:127",
  "Whether a rule that ran was enforced is decided by finding a note of kind ForgeFailure among its notes and taking its text: a decision made by matching a note kind and carrying its message text (DR7: never match on note kinds).",
  "RuleRun::Ran(_) => rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure).map(|n| n.text.clone()),","smell")
f("INV2","conditions-plan","whether a setup is off","crates/forge-app/src/project.rs:239",
  "setup_off reads the setup's own forge.yaml entry, while the decision owner Decisions::binding also walks the owning pack and its ancestors (entries()). The two answer differently for a setup whose pack (not the setup) is decided off.",
  "matches!(self.config.decisions.get(&id), Some(forge_packs::model::project::Decision::Off(_)))  vs  decisions.rs:126 out.push(Decidable::Pack(pack.clone())); out.extend(pack.ancestors()...)",
  "drift",["crates/forge-model/src/decisions.rs:124","crates/forge-model/src/decisions.rs:134"],
  "forge.yaml `decisions: {python: {off: x}}` and an include setup of pack python: binding says Off(by python), setup_off says false")
f("INV2","tool-resolution-provision","which binary runs a tool","crates/forge-app/src/exec.rs:27",
  "forge exec picks the binary outside ToolResolver when the tool does not resolve: the first executable of that name on PATH outside Forge's launchers (its own PATH walk and its own executable test).",
  "let argv = launched(ctx, tool, name, args).or_else(|| on_path(world, name).map(|exe| with(exe, args)));","smell",["crates/forge-tools/src/resolve.rs:264","crates/forge-app/src/exec.rs:112"])
f("DR2","conditions-plan","whether a run-time condition holds in a unit","crates/forge-app/src/wiring.rs:108",
  "A substitute's run-time condition is looked up in a map keyed by the condition's Debug text, filled ahead of time for substitutes only; any other condition (the trait's doc also names a reader's `when`) answers false. The verdict is re-keyed by text instead of held with the condition.",
  "fn holds(&self, when: &Condition<Run>) -> bool { self.holds.get(&format!(\"{when:?}\")).copied().unwrap_or(false) }",
  "smell",["crates/forge-app/src/wiring.rs:254","crates/forge-tools/src/unit.rs:61"])
f("DOC","docs-ci","owner of the condition evaluator and of turn snapshots","ARCHITECTURE.md:64",
  "Invariant 2 names `Condition::eval` as the one condition owner, but the evaluator is `Judge::eval` in forge-model (Condition has no eval). The crates table gives forge-check 'bases and turn snapshots', while the turn snapshot (write_base, copies under the store's bases/) is in forge-app hook/snapshot.rs.",
  "ARCHITECTURE: a condition (`Condition::eval`) / forge-check owns 'bases and turn snapshots'; code: pub fn eval<T: Time>(&self, condition: &'c Condition<T>, unit: UnitId) on Judge; pub(crate) fn write_base(...) in forge-app",
  "smell",["crates/forge-model/src/eval.rs:283","crates/forge-app/src/hook/snapshot.rs:97","ARCHITECTURE.md:52"])
f("DR7","apply-writing","record file refused or unreadable","crates/forge-apply/src/record.rs:380",
  "Whether a record is refused or unreadable is decided by the toml library's error message text.",
  "if message.starts_with(\"unknown field\") { RecordError::Refused {...} } else { RecordError::Unreadable {...} }","smell")

# ---------- INV3
pid_sites=["crates/forge-app/src/audit.rs:160","crates/forge-app/src/audit.rs:234","crates/forge-app/src/check.rs:97","crates/forge-app/src/pack/test.rs:56","crates/forge-app/src/hook/runtime/types.rs:205","crates/forge-model/src/ports.rs:111","crates/forge-check/src/run.rs:169","crates/forge-services/src/socket.rs:38","crates/forge-services/src/types/service/host.rs:64","crates/forge-sdk/src/lsp.rs:40"]
f("INV3","paths-files","this process's id","crates/forge-check/src/run.rs:169",
  "The process id is read with std::process::id() in 10 places across 5 library crates, outside the World; clippy.toml's disallowed-methods does not list it, so INV3's enforcement misses it.",
  "let run_id = format!(\"{}-{}\", std::process::id(), self.world.clock.since_epoch().as_nanos());","smell",pid_sites[:-0] if False else [s for s in pid_sites if s!="crates/forge-check/src/run.rs:169"]+["clippy.toml:3"])
f("INV3","hooks-session","the agent's process ancestry","crates/forge-app/src/hook/runtime/mod.rs:384",
  "The parent process id is read from std in forge-app (not a port), then `ps` is run per ancestor.",
  "let mut pid = std::os::unix::process::parent_id();","smell")
f("INV3","ecosystems","docker daemon ping","crates/forge-ecosystems/src/docker/socket.rs:87",
  "Pack code opens a Unix socket and writes an HTTP request itself, not through the World's Http port; forge-sdk's README grants it as resolution 82, so the invariant has an undocumented-in-ARCHITECTURE exception.",
  "let Ok(mut s) = std::os::unix::net::UnixStream::connect(socket) else {...}; s.write_all(b\"GET /_ping HTTP/1.0\\r\\nHost: docker\\r\\n\\r\\n\")",
  "smell",["crates/forge-sdk/README.md:53"])
f("INV3","git-change-turn","excluding paths from git's listing","crates/forge-app/src/pack/install.rs:41",
  "forge-app writes git's own file .git/info/exclude (git's layout) directly instead of through the Git port; it also assumes `.git` is a directory (a worktree's `.git` is a file) and reads an unreadable exclude as empty before rewriting it.",
  "let info = dir.join(\".git\").join(\"info\"); std::fs::create_dir_all(&info)?; let mut text = std::fs::read_to_string(&file).unwrap_or_default(); ... std::fs::write(file, text)?;","smell")
f("INV3","git-change-turn","repository root holding a directory","crates/forge-launcher/src/pin.rs:81",
  "The launcher decides where the repository ends by the existence of a `.git` entry, a second answer to the Git port's `toplevel` (git rev-parse --show-toplevel); they differ when GIT_DIR/GIT_WORK_TREE point elsewhere.",
  "if dir.join(\".git\").exists() { return found; }","smell",["crates/forge-core/src/world/git.rs:115","crates/forge-guard/src/decider/ephemeral.rs:118"],
  "")
f("INV3","state-cache","file system reads in a pure layer","crates/forge-model/src/ports.rs:51",
  "forge-model ('Pure: facts in, plan out') implements real I/O: WorkTree reads and stats the work tree, MemoryFile reads, writes and renames the memory file with its own write-aside-then-rename (a second atomic write beside forge_core::fs::write_atomic) and the process id.",
  "std::fs::read(self.root.join(path)).ok() ... let aside = dir.join(format!(\".memory.{}\", std::process::id())); ... std::fs::rename(&aside, &self.path)",
  "smell",["crates/forge-model/src/ports.rs:102","crates/forge-core/src/fs.rs:29"])
f("INV3","guard-commands","file system reads in a pure layer","crates/forge-guard/src/context.rs:25",
  "forge-guard (ARCHITECTURE: Pure) has default trait methods that read the file system (exists, metadata); is_executable re-implements forge_core::fs::is_executable.",
  "fn is_executable(&self, path: &Path) -> bool { use std::os::unix::fs::PermissionsExt as _; std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) }",
  "smell",["crates/forge-core/src/fs.rs:58"])
f("KNOB","docs-ci","disallowed types lint","Cargo.toml:1",
  "The workspace denies clippy::disallowed_types but clippy.toml lists no disallowed-types, so the lint checks nothing (an HTTP client or socket type in a library crate passes).",
  "disallowed_types = \"deny\"  (Cargo.toml [workspace.lints.clippy]); clippy.toml has only disallowed-methods","smell",["clippy.toml:3"])

# ---------- INV4
f("INV4","tool-run","config dialect of a named tool","crates/forge-packs/src/model/tool_config.rs:35",
  "The engine names a tool (ESLint) as a config dialect and decides by a hard-coded JS/TS extension list that a config module is an ESLint flat config; forge-tools implements EslintFlatDialect with JavaScript module syntax (module.exports, require).",
  "EslintFlat, ... matches!(ext, \"js\" | \"mjs\" | \"cjs\" | \"ts\" | \"mts\" | \"cts\").then_some(DialectKind::EslintFlat)",
  "drift",["crates/forge-packs/src/model/tool_config.rs:55","crates/forge-tools/src/config/dialect.rs:27","crates/forge-tools/src/config/dialect.rs:504","crates/forge-tools/src/config/dialect.rs:575"])
f("INV4","tool-run","operations lock-sync asks of a tool","crates/forge-check/src/functions/locks.rs:21",
  "The engine function lock-sync hard-codes two tool operation names that every pack tool file it names must define; the loader does not check them.",
  "const CHECK_OP: &str = \"lock-check\"; const WRITE_OP: &str = \"lock\";","smell")
f("INV4","tool-run","root package of an unresolved module","crates/forge-check/src/exec/action/tool.rs:144",
  "Python's dotted module syntax (first segment of `a.b.c` is the distribution's import root) is applied in an engine crate to every ecosystem's unresolved-import finding.",
  "let root = module.split('.').next().unwrap_or(&module);","smell")
f("INV4","tool-run","text fingerprint ignoring formatting","crates/forge-check/src/functions/tests.rs:89",
  "Language punctuation rules (semicolons, quote kinds, trailing commas) are written in the engine's test-edits function.",
  "t.replace(';', \"\").replace('\\'', \"\\\"\").replace(\",)\", \")\")...","smell")
f("INV4","tool-resolution-provision","version constraint of a dev package","crates/forge-app/src/pipeline.rs:281",
  "An ecosystem's version-constraint notation (`>=`) is written in forge-app for every ecosystem's dev package.",
  "let version = spec.oldest().map(|v| format!(\">={v}\")).unwrap_or_default();","smell")
f("INV4","cli-composition","Forge's own install channel","crates/forge-app/src/self_update.rs:60",
  "Tool names that packs define (uv, pipx) are literals in forge-app's self-update text.",
  "\"installed from PyPI; update it with: uv tool upgrade claude-forge (or pipx upgrade claude-forge)\"","smell",["crates/forge-app/src/self_update.rs:14"])
f("DR3","guard-commands","package-add judging an edit","crates/forge-guard/src/guard.rs:220",
  "The guard branches inline on the decider's name to give `package-add` its edit behaviour, instead of a property in the DECIDERS table.",
  "g.decider.as_ref().is_some_and(|d| d.decider.as_str() == \"package-add\")","smell",["crates/forge-guard/src/decider/mod.rs:51"])

# ---------- INV5
f("INV5","sdk","SDK contract types","crates/forge-sdk/src/types.rs:9",
  "forge-sdk re-exports forge-packs model types (TypesServer, ServedAsk, CodeKind, kind) to pack code, so the pack-code contract is the loader's (serde-derived) model: a change in forge-packs changes what pack code is written against.",
  "pub use forge_packs::model::tool_serve::TypesServer; pub use forge_packs::model::support::ServedAsk; (lib.rs:49) pub use forge_packs::CodeKind;",
  "smell",["crates/forge-sdk/src/types.rs:15","crates/forge-sdk/src/lib.rs:49","crates/forge-sdk/src/lib.rs:50"])

# ---------- INV6
f("INV6","apply-writing","writing forge.yaml's decisions","crates/forge-app/src/forge_yaml.rs:138",
  "forge apply writes forge.yaml and the personal file with std::fs::write (not atomic), outside the ChangeSet: no Change, no Ownership, no record, not shown by --dry-run's change set.",
  "std::fs::write(path, text).map_err(|e| AppError::io(path, e))?;","drift",["crates/forge-app/src/apply/mod.rs:183"])
f("INV6","apply-writing","pruning emptied directories","crates/forge-apply/src/write.rs:100",
  "The writer deletes directories under .forge/ that a deletion emptied, which are not Changes (and the record writes are not Changes either).",
  "fn prune_forge_dirs(bases: &Bases, deleted: &ArtifactPath) { ... if std::fs::remove_dir(&dir).is_err() { break; } }","smell",["crates/forge-apply/src/write.rs:114"])
f("DR11","apply-writing","what remove keeps","crates/forge-app/src/remove.rs:63",
  "remove has code of its own: after diff(Desired::empty) it releases changes for files another record lists (keep_shared, other_records walking the state root), a rule apply's path never applies (ChangeSet::release is used only here).",
  "let cs = keep_shared(world, &bases, cs);  fn keep_shared(...) { ... cs.release(|c: &Change| listed.contains(&bases.abs(&c.path))) }",
  "drift",["crates/forge-app/src/remove.rs:31","crates/forge-app/src/remove.rs:87","crates/forge-apply/src/change.rs:352"])
f("DUP","state-cache","machine record path","crates/forge-app/src/remove.rs:40",
  "remove re-spells the machine record's file name under each state directory instead of asking Home, which owns it.",
  "let record = d.path().join(\"record.toml\");","drift",["crates/forge-core/src/world/home.rs:250"])
f("INV6","apply-writing","files apply would write in a case project","crates/forge-app/src/pack/judge.rs:62",
  "pack test computes and writes apply's tool configs itself (write_files) instead of through apply's writer; it keeps only Shared-audience files and only Edited/Created include edits, so what a case sees can differ from what apply writes.",
  "let mut written: Files = desired.files.into_iter().filter(|f| f.audience == Audience::Shared)...; if let IncludeEdit::Edited(t) | IncludeEdit::Created(t) = i.edit {...} write_files(loaded.base(), &written)",
  "drift",["crates/forge-app/src/pack/files.rs:9","crates/forge-apply/src/write.rs:79"])

# ---------- INV7
f("INV7","hooks-session","Claude Code hook event names","crates/forge-app/src/hook/event.rs:18",
  "Claude Code's hook event names are spelled in hook/event.rs (strum props), outside the host module.",
  "#[strum(props(claude = \"SessionStart\"))] SessionStart, #[strum(props(claude = \"UserPromptSubmit\"))] ...","drift")
f("INV7","hooks-session","Claude Code entrypoints","crates/forge-app/src/hook/mod.rs:51",
  "CLAUDE_CODE_ENTRYPOINT values are known in two lists outside host: hook/mod.rs (print mode) and hook/review.rs (unattended), with \"sdk-cli\" in both.",
  "const PRINT_ENTRYPOINT: &str = \"sdk-cli\";  /  const UNATTENDED: &[&str] = &[\"sdk-cli\", \"sdk-ts\", \"sdk-py\", \"claude-code-github-action\"];",
  "drift",["crates/forge-app/src/hook/review.rs:95"])
f("INV7","hooks-session","Claude Code's worktree directory","crates/forge-app/src/hook/snapshot.rs:20",
  "Claude Code's `.claude/worktrees` is a literal in hook/snapshot.rs (twice), in pack code (condor) and `.claude` in forge-model's never-sources.",
  "path.starts_with(\".claude/worktrees/\") ... \":(exclude).claude/worktrees\"","drift",["crates/forge-app/src/hook/snapshot.rs:215","crates/forge-extensions/src/python/condor.rs:285","crates/forge-model/src/files.rs:15"])
f("INV7","apply-writing","Claude Code settings files and keys","crates/forge-apply/src/place.rs:215",
  "Claude Code's settings files (.claude/settings.json, settings.local.json, .mcp.json, ~/.claude/), its tool names and permission grammar (Edit(...), Bash(...), mcp__<server>), keys (permissions.allow, enabledPlugins) and rules directory are written in forge-apply, outside forge-app's host module.",
  "(Level::Project, SettingsFile::Settings) => \".claude/settings.json\", ... const USE_ALLOW: &str = \"Bash(claude-forge use *)\"; ... one(format!(\"mcp__{name}\"))",
  "drift",["crates/forge-apply/src/place.rs:11","crates/forge-apply/src/desired/mod.rs:116","crates/forge-apply/src/desired/mod.rs:119","crates/forge-apply/src/desired/mod.rs:334","crates/forge-apply/src/desired/mod.rs:344","crates/forge-apply/src/desired/norms.rs:11","crates/forge-apply/src/desired/mod.rs:31"])
f("INV7","apply-writing","Claude Code's MCP entry","crates/forge-app/src/servers.rs:416",
  "The shape of Claude Code's .mcp.json server entry (command/args/alwaysLoad) is built in forge-app's servers module, outside host.",
  "serde_json::json!({\"command\": \"sh\", \"args\": [\"-c\", command], \"alwaysLoad\": true})","drift")
f("INV7","cli-composition","Claude Code user settings","crates/forge-app/src/pipeline.rs:145",
  "Claude Code's user settings.json and its enabledPlugins key are read in pipeline.rs; an unreadable file gives no plugins.",
  "std::fs::read_to_string(claude.join(\"settings.json\")) ... tree.to_value().get(\"enabledPlugins\")","drift")
f("INV7","cli-composition","Claude Code's executable","crates/forge-app/src/apply/ask.rs:40",
  "Claude Code's executable name and version output are known in apply/ask.rs, outside host.",
  "world.env.path_dirs().into_iter().map(|d| d.join(\"claude\")).find(|p| p.is_file())","drift")
f("INV7","capabilities","Claude Code's injected prompt markers","crates/forge-capabilities/src/digest.rs:104",
  "Claude Code's own prompt markers (<system-reminder>, <command-name> ...) live in forge-capabilities; host imports them from there, and the embedded triggers.yaml names Claude Code events and tools (PostToolUse, TodoWrite).",
  "const CLAUDE_CODE_MESSAGES: &[&str] = &[\"<local-command\", \"<command-name>\", ... \"<system-reminder>\"];",
  "drift",["crates/forge-capabilities/data/triggers.yaml:31","crates/forge-capabilities/src/triggers.rs:255"])
f("INV7","capabilities","Claude Code file tool names","crates/forge-packs/src/model/items.rs:712",
  "FileTool enumerates Claude Code's tool names (Read, Edit, Write, MultiEdit, NotebookEdit, ...) in forge-packs, and forge-guard parses host tool names into it and knows the mcp__ `__` grammar. architecture.py's tool-name criterion counts only quoted literals, so enum variants pass it.",
  "pub enum FileTool { ... Edit, Write, MultiEdit, NotebookEdit, }","drift",["crates/forge-guard/src/permission.rs:139","crates/forge-packs/src/model/tool_serve.rs:513","scripts/ci/architecture.py:85"])
f("INV7","hooks-session","Claude Code environment variables","crates/forge-core/src/world/env.rs:139",
  "forge-core's Env port names Claude Code's variables (CLAUDE_CODE_ENTRYPOINT, CLAUDE_CODE_TMPDIR, CLAUDE_PROJECT_DIR, CLAUDE_CONFIG_DIR with its ~/.claude default, CLAUDE_ENV_FILE) outside host.",
  "self.get(\"CLAUDE_CODE_ENTRYPOINT\") ... self.absolute_path(\"CLAUDE_CONFIG_DIR\").or_else(|| self.home_dir().map(|h| h.join(\".claude\")))","smell",["crates/forge-core/src/world/env.rs:170"])
f("INV7","hooks-session","decision code reading the world","crates/forge-app/src/hook/decide/post.rs:50",
  "Decision code stats files itself (root.join(f).is_file()) instead of through a port.",
  "Ok(files) => files.into_iter().filter(|f| root.join(f).is_file()).collect(),","drift")
f("INV7","hooks-session","port questions that write","crates/forge-app/src/hook/decide/mod.rs:100",
  "The decision code's Ports trait includes questions that perform effects while decide runs: launch_dirs writes the launcher scripts (exec::write_launchers), snapshot writes the turn base's copies under bases/; they are not returned as Effects for the runtime to perform.",
  "/// The PATH directories of the exposed tools' launchers, written when missing (06.101, 09.26). fn launch_dirs(...)  /// Takes a turn snapshot (its copies are written under the store's `bases/`). fn snapshot(&self)",
  "drift",["crates/forge-app/src/hook/decide/mod.rs:48","crates/forge-app/src/hook/runtime/mod.rs:512"])

# ---------- INV8
f("INV8","tests","library crate tests","crates/forge-core/tests/core.rs:1",
  "Library crates carry test targets calling their APIs (forge-core 505 lines, forge-guard 637, forge-model 122, forge-packs 45, plus forge-cli/tests/refusals.rs 1360 lines importing forge_packs/forge_sdk/forge_check), against ADR 0007 and CONTRIBUTING ('Library crates have test = false ... never import a forge_* crate'). forge-guard and forge-packs do not set test = false.",
  "use forge_core::glob::{Dialect, Glob, Globs, Hidden}; ... proptest! { ... }","drift",
  ["crates/forge-guard/tests/guard.rs:1","crates/forge-model/tests/conditions.rs:1","crates/forge-packs/tests/schemas.rs:1","crates/forge-cli/tests/refusals.rs:1","crates/forge-guard/Cargo.toml:10","crates/forge-packs/Cargo.toml:11","design/adr/0007-tests-one-way-real-tools.md:12"])
f("INV8","tests","unit tests that never run","crates/forge-core/src/failure.rs:30",
  "#[cfg(test)] modules in library crates whose [lib] has test = false: they are never compiled nor run.",
  "#[cfg(test)] mod tests { use super::reason; #[test] fn declared_lines_win_wherever_they_are() ...","smell",["crates/forge-ecosystems/src/python/mod.rs:228","crates/forge-core/Cargo.toml:11","crates/forge-ecosystems/Cargo.toml:11"])
f("DUP","cli-composition","the registry of compiled code","crates/forge-cli/tests/refusals.rs:17",
  "The refusals test composes the registry by copying the binary's composition (code.rs) line for line; nothing keeps them equal.",
  "forge_ecosystems::register(&mut registry); forge_extensions::register(&mut registry); forge_check::register(&mut registry); registry.builtins(forge_guard::builtins());",
  "drift",["crates/forge-cli/src/code.rs:9"])

# ---------- DUP found while checking INV2 (which binary)
f("DUP","tool-resolution-provision","first executable of a name on PATH","crates/forge-app/src/apply/ask.rs:40",
  "Three PATH walks answer 'the first executable named X on PATH': Env::find_executable (exec bit), exec.rs on_path (own exec-bit test, launchers skipped) and apply/ask.rs (is_file, no exec bit). ask.rs answers differently.",
  "world.env.path_dirs().into_iter().map(|d| d.join(\"claude\")).find(|p| p.is_file())  vs  env.rs:129 .find(|p| is_executable(p))",
  "defect",["crates/forge-core/src/world/env.rs:128","crates/forge-app/src/exec.rs:112","crates/forge-app/src/exec.rs:123"],
  "PATH=/a:/b with /a/claude a non-executable regular file and /b/claude Claude Code >= 2.1.295: ask.rs runs /a/claude --version, the spawn fails, found is None and `forge apply` refuses with 'Claude Code not found'; find_executable (and the shell) would take /b/claude")

with open(D+'c10-inv.findings.jsonl','w') as o:
    for d in F: o.write(json.dumps(d)+"\n")
print(len(F))
