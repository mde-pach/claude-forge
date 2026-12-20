exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/_f2b_build.py').read())
S=[l.strip() for l in open(B+'patches/f2-b.sites')]

# 0
setimpl(S[0],"whether a rule judges a path",{"crates/forge-check/src/run/plan.rs:93":"delegate"},
 "crates/forge-check/src/run/plan.rs:100-102 calls the owner: `ru.scope.contains(facts, ScopePath::Repository(p))` (UnitScope::contains, crates/forge-model/src/plan/scope.rs:132); it decides nothing of the scope itself, so it is a delegate, not a copy. The site stays owner of 'files of the coverage in a rule's scope in a unit' only; its copy in 'whether a finding's path is in its rule's scope' stays (it restates which unit an absolute path goes to: `ru.unit == UnitId::ROOT && ...Outside(p)` vs steps.rs:231 `pr.units.iter().any(...)`).")
# 1
merge(S[1],"unresolved imports of declared dependencies",["unresolved imports as machine state","root package of an unresolved module"],
 "crates/forge-check/src/exec/action/tool.rs:120-149 is one decision: `/// 08.45: a type check's unresolved import (06.82) of a module a declared dependency of its ecosystem provides is the machine's state: it is dropped`; the root package (`let root = module.split('.').next()...` line 144) is the key that matches the import to a declared dependency, and 'machine state' is the same drop. Three records for one decision; the site is owner of the merged concept only.")
# 2
none(S[2],"crates/forge-model/src/eval.rs:221 `pub enum Moment<'a> { Plan, Run(&'a dyn Machine) }` owns one concept ('findings of a rule independent of the machine', anchored on `Moment::Plan` 'run atoms are Truth::Unknown'); its copy in 'time a condition is judged at' is a real second type for the plan/run time beside EvalTime (crates/forge-packs/src/model/condition.rs:303). One owner, one copy: nothing to fix.")
# 3
none(S[3],"crates/forge-check/src/exec/shell.rs:123 `fn lines(job, text, is_file) -> Vec<Finding>` owns 'shell command output lines' and re-implements the plain location-line reading that crates/forge-tools/src/read/diagnostics.rs:38 owns (regex `location_line()` / `file_line()` at shell.rs:116-118): a true copy in 'findings of a tool's plain output'. One owner only.")
# 4
none(S[4],"crates/forge-services/src/server.rs:104 `Fingerprint::of` owns the server fingerprint; it hashes inline (`let mut h = Sha256::new(); ... hex(&h.finalize())`) instead of forge_core::hash, a true copy in 'sha256 checksum'. One owner only.")
# 5
setimpl(S[5],"first line a pattern matches in a file",{"crates/forge-model/src/files.rs:107":None},
 "crates/forge-model/src/files.rs:107 `pub fn text(&self, path) -> Option<Arc<str>>` reads a file's whole text and records the read; it matches no pattern. The first-line decision is `first_line` at files.rs:117 (`/// The first line of path's text that pattern matches (03.65)`). text() is no implementation of the first-line concept, so the site is removed from it and stays owner of 'text of a repository file' only.")
# 6
none(S[6],"crates/forge-check/src/run/jobs.rs:81 fix_job owns 'fix job of a rule in a unit' and decides due-ness again inline: line 98 `let due = !unit.files.is_empty() || matches!(coverage, Coverage::Whole(_));` — a true copy of 'whether a job is due' (owner run_mode jobs.rs:234). One owner only.")
# 7
none(S[7],"crates/forge-app/src/types.rs:14 `pub fn types(...)` owns the `forge types` command and builds its own client: `TypesClient::new(&socket, unit, WAITS)` after `Place::of(...)` — a copy in the no-owner 'type-service client for a unit'. One owner only.")
# 8
none(S[8],"crates/forge-check/src/exec/files/sets.rs:254 key_value owns 'key a file set compares'; it re-derives the format (`DataFormat::from_extension(name_of(path))` with `Json => Jsonc` override, line 255-258) and parses the key at run time (`KeyPath::parse(key)` line 260) — the two copy kinds match those records' framing (one format_of; parse once at load). One owner only.")
# 9
none(S[9],"crates/forge-packs/src/load/cond.rs:309 key_atom owns 'key atom with its file format'; `k.format.or_else(|| DataFormat::from_extension(&file))` (line 322) is a second reading of a file's format, the copy recorded in 'format of a file by its name'. One owner only.")
# 10
none(S[10],"crates/forge-check/src/run/added.rs:39 format_filters owns 'format_stdin filters whose scope holds a path'; it computes the covering formatter itself (`pr.units.iter().filter(|u| u.scope.contains(...))` line 45) — copy in 'formatter covering a path' — and iterates `pr.rule.enforce` without `in_effect()` (line 43), the recorded copy/difference in 'whether an enforcement is in effect in a unit'. One owner only.")
# 11,12,13: formatter scopes
merge(S[13],"formatter scopes left out of unformatted rules",["scope of unformatted files"],
 "Both records are spec 04.132: crates/forge-model/src/plan.rs:800 `/// 04.132: an unformatted rule's scope in a unit leaves out the files of each formatter rule` (leave_formatted) and plan/scope.rs:106 `/// Leaves out the files these formatter scopes hold (04.132)`. 'scope of unformatted files' (single impl plan.rs:802) and 'formatter scopes left out of unformatted rules' (owner scope.rs:107, copy plan.rs:802) are one concept.")
setimpl(S[11],"formatter scopes left out of unformatted rules",{
  "crates/forge-model/src/plan.rs:802":"owner","crates/forge-model/src/plan/scope.rs:107":"local",
  "crates/forge-apply/src/desired/formatters.rs:40":None,"crates/forge-tools/src/format.rs:39":None},
 "plan.rs:802 leave_formatted decides which formatter scopes an unformatted rule leaves out (`ru.scope.leave_formatted(formatters.get(&ru.unit)...)`); scope.rs:107 only stores them (`self.formatted = formatters;`), a local. crates/forge-apply/src/desired/formatters.rs:40 (`pub fn formatters(...) -> Vec<ActiveFormatter>`) and crates/forge-tools/src/format.rs:39 (`pub struct Covering { ... covers: Box<dyn Fn(&str) -> bool> }`) leave nothing out of any rule's scope: they are implementations of 'formatter covering a path' (where they are already owners), not of this concept. Each of those two sites is now owner of one concept.",
 fields={"status":"single","owner_now":"crates/forge-model/src/plan.rs:802","owner_should":"forge_model::plan (leave_formatted)"})
none(S[12],"crates/forge-tools/src/format.rs:39 `pub struct Covering` stays an owner of 'formatter covering a path' (multi-differ, owner_should forge-model Plan); its wrong entry in 'formatter scopes left out of unformatted rules' is removed by the set op on item crates/forge-apply/src/desired/formatters.rs:40 (it never leaves files out of a scope).")
# 14
setimpl(S[14],"gg project builder",{"crates/forge-tests/tests/forge/s05_norms_capabilities_setups/migrations.rs:18":"delegate"},
 "crates/forge-tests/tests/forge/s05_norms_capabilities_setups/migrations.rs:18-21 `fn tool(package) -> Value { let mut t = gg(); t[\"packages\"] = json!({\"npm\": package}); t }` calls the harness's gg() and only overrides `packages`: a delegate of the gg fixture, not a copy. The site stays owner of 'gg tool packaged on npm' only.")
# 15
none(S[15],"crates/forge-apply/src/desired/commit.rs:15 GIT_HOOK owns 'git pre-commit hook'; it spells `claude-forge` literally (`command -v claude-forge`, `exec claude-forge check --changed`) instead of forge_core::PROGRAM — a true copy in 'program name'. One owner only.")
# 16 repository merges
merge(S[16],"repository the working directory is in",["repository path of the hook's working directory","repository a command works in","starting directory of a command"],
 "One resolution written four times: crates/forge-app/src/project.rs:57 `world.env.claude_project_dir().or_else(|| world.env.cwd()...)` then `world.git.toplevel(&cwd)`; crates/forge-app/src/hook/scope.rs:108-115 `cwd.or_else(|| world.env.claude_project_dir()).or_else(|| world.env.cwd()...)` then `world.git.toplevel(&cwd)` and canonical forms; crates/forge-launcher/src/lib.rs:72 `match (world.env.claude_project_dir(), world.env.cwd())`. The four records (start directory, repository, repository path of the cwd, repository a command works in) are the parts of that one answer, and their owner_should already name one function (`forge_core ... workspace(env, git): start directory, toplevel, project root`).")
setimpl(S[16],"repository the working directory is in",{"crates/forge-app/src/hook/scope.rs:89":"local"},
 "crates/forge-app/src/hook/scope.rs:89 `pub(crate) fn root(&self) -> &Path { self.project.as_ref().map_or(&self.cwd, |p| &p.root) }` only reads the scope resolve_at (scope.rs:107) built; it was the sole 'owner' of the merged-in 'repository a command works in' but decides nothing.",
 fields={"owner_now":"none","owner_should":"forge_core (one workspace(env, git): start directory (CLAUDE_PROJECT_DIR joined to the cwd, else the cwd), toplevel and the start directory's repository path in canonical form) used by the launcher, the CLI and the hooks"})
none(S[16],"crates/forge-app/src/project.rs:55 stays owner of 'git required' (line 56 `world.git.executable().map_err(|_| AppError::NoGit)?`, 12.7) and 'project command outside git' (line 59 `.map_err(|_| AppError::NotInRepository)`, 11.36): two spec rules, each decided by its own line of this function, so the site truly decides both. Its repository resolution (lines 57-59) is a copy in the merged 'repository the working directory is in'.")
# 17
setimpl(S[17],"structural matching of enforcements",{"crates/forge-check/src/exec/astgrep.rs:19":None},
 "crates/forge-check/src/exec/astgrep.rs:19 is `const LINKED: [SupportLang; 4] = [...]`, the list of linked grammars (a copy of the Cargo features in 'grammars built into Forge'); it decides nothing about structural matching. The structural matcher is `pub(crate) fn compile(id, lang, rule) -> Result<RuleConfig<SupportLang>, String>` at astgrep.rs:27, which turns the rule object into an ast-grep rule (01.10: enforcements match code structurally).",
 add=[{"at":"crates/forge-check/src/exec/astgrep.rs:27","kind":"owner"}],
 fields={"owner_now":"crates/forge-check/src/exec/astgrep.rs:27"})
# 18
setimpl(S[18],"grep patterns rendered from a data table",{"crates/forge-packs/src/load/checks.rs:139":"local"},
 "crates/forge-packs/src/load/checks.rs:139 `fn grep(...)` only validates a table grep's shape and placeholders (`/// 04.33, 04.37, 04.41: a grep's shape, and its table's references.`; errors 'a grep gives table or records, not both', 'no record of {table} has the field'), which is 'table validation and content hash' (04.37). The rendering of 04.33 is crates/forge-check/src/exec/pattern.rs:34 `fn render(` (`/// One pattern ready to match: rendered for its record, compiled.`). The site keeps one owner (04.37).",
 add=[{"at":"crates/forge-check/src/exec/pattern.rs:34","kind":"owner"}],
 fields={"owner_now":"crates/forge-check/src/exec/pattern.rs:34","owner_should":"forge_check::exec::pattern (render)"})
# 19
setimpl(S[19],"placeholders of a table pattern",{},
 "Two answers to 'the placeholders of a table pattern': crates/forge-packs/src/load/checks.rs:173 `fields_named` drops regex quantifiers (`.filter(|n| !n.chars().all(|c| c.is_ascii_digit() || c == ','))`), crates/forge-packs/src/load/items/enforce.rs:92 `if table.is_some() && !crate::model::values::placeholders(text).is_empty() { continue; }` counts `{6}` as a placeholder and skips the load compile (the difference recorded in 'grep enforcement'). The record was single with one site; it is multi-differ. checks.rs:173 stays its owner and its copy in 'grep enforcement' stays (the loader validates grep twice).",
 add=[{"at":"crates/forge-packs/src/load/items/enforce.rs:92","kind":"copy"}],
 fields={"status":"multi-differ","differences":[{"input":"a table grep pattern `^\\d{6}(`","answers":["crates/forge-packs/src/load/checks.rs:173 fields_named: no placeholder (quantifier excluded)","crates/forge-packs/src/load/items/enforce.rs:92 values::placeholders: placeholder `6`, compile skipped"]}]})
# 20
merge(S[20],"grep rule fixture with match and no_match cases",["grep rule over .txt files with a grep entry"],
 "Same test fixture: crates/forge-tests/src/fixtures.rs:87 `grep_rule_at` builds `{description, scope: {files}, enforce: [{grep: {pattern}}], tests: {match, no_match}}`; crates/forge-tests/tests/forge/s04_rules/rules/patterns.rs:20 `grep_entry_rule` builds `{description, scope: {files: [\"**/*.txt\"]}, enforce: [{grep: grep}], tests: {match: [...]}}` and crates/forge-cli/tests/refusals.rs:975 writes the same function again. One grep-rule fixture taking a whole grep entry would serve all three.")
setimpl(S[20],"grep rule fixture with match and no_match cases",{"crates/forge-tests/tests/forge/s04_rules/rules/patterns.rs:20":"copy"},
 "After the merge patterns.rs:20 is a copy of the harness fixture (its own `json!` body), not a second owner; owner stays crates/forge-tests/src/fixtures.rs:87.")
# 21
merge(S[21],"guard fixture denying shipit",["test shipit reason"],
 "crates/forge-tests/src/fixtures.rs:286 `pub const SHIPIT_REASON: &str = \"Shipping is done by the release pipeline, not by hand.\";` restates line 280 of SHIPIT_DENY (`reason: Shipping is done by the release pipeline, not by hand.`): the reason is part of that guard fixture, written twice.")
setimpl(S[21],"guard fixture denying shipit",{"crates/forge-tests/src/fixtures.rs:286":"copy"},
 "After the merge fixtures.rs:286 is the copy of the reason line held by SHIPIT_DENY (fixtures.rs:275, owner).")
setimpl(S[21],"product texts restated in tests",{"crates/forge-tests/src/fixtures.rs:286":None},
 "fixtures.rs:286 SHIPIT_REASON restates a test fixture's own text (SHIPIT_DENY line 280), not a product text; the restatement is already the DUP finding of 'rule fixture of the test suite' (`TODO_MSG, NOTE_MSG and SHIPIT_REASON copy text out of TODO_RULE, NOTE_RULE and SHIPIT_DENY`).")
# 22
setimpl(S[22],"policy fixture denying rm",{"crates/forge-tests/tests/forge/s04_rules/policies.rs:17":None},
 "crates/forge-tests/tests/forge/s04_rules/policies.rs:17 `fn guard(description, decision, command)` builds a policy with any decision on any command and tests `deploy prod` (line 21); it denies no `rm`. It is the owner of 'guard policy item of a test' only.")
# 23
none(S[23],"docs/src/content/docs/guide/user-level.mdx:1 owns the user-level guide page; its sentence 'it holds no pack ... Every pack, safety included, is a project's' (lines 7-8) restates which level packs belong to: a doc copy in 'pack level'. One owner only.")
# 24
merge(S[24],"launcher PATH for exposed tools",["how the session's commands reach exposed tools and personal layers"],
 "The umbrella record is the doc line of crates/forge-app/src/hook/decide/events.rs:58-60 `/// How the session's commands reach the exposed tools and the personal layers (09.26, 09.27)` fn session_env; its parts already have records: 09.26 'launcher PATH for exposed tools' (line 62 `export PATH={}:$PATH`), 09.27 'personal layers given to the session' (events.rs:60 delegate, lines 70-73), 09.28 'variables without claude_env_file'. Folded into the launcher record.")
merge(S[24],"state writes performed while a hook decides",["hook decisions performing state writes"],
 "Same concept: 'hook decisions performing state writes' (copies events.rs:60/148, runtime/mod.rs:274/506; INV7 finding 'two ports the decision code calls write files (launchers under the cache, base copies in the session store)') and 'state writes performed while a hook decides' (def 'state written by port questions during decision instead of returned as effects', locals at the same events.rs:148/62 and runtime/mod.rs:274/506). events.rs:62 is `ctx.ports.launch_dirs(&plan.exposed)` which writes launchers.")
none(S[24],"After the merges crates/forge-app/src/hook/decide/events.rs:60 is owner of 'launcher PATH for exposed tools' (09.26, line 62) and 'variables without claude_env_file' (09.28, `EnvFile::Absent => join([options, Some(format!(\"Run commands with:\\n{}\", ...))])` line 82): two spec rules decided by different branches of one function, so it truly decides both. Its quoting `format!(\"export {var}='{}'\", path.display())` (line 72) stays a copy of 'shell quoting of a word'.")
# 25
none(S[25],"crates/forge-app/src/hook/decide/pre.rs:54 touched() owns 'how a call touches a path'; its Shell arm re-derives the file words (`.filter(|(i, _)| !c.positions.contains(i))` plus `c.redirects.iter().filter(|r| r.writes_file())`, lines 69-76) — a copy of SimpleCommand file words (crates/forge-guard/src/behaviour.rs:99). One owner only.")
# 26
none(S[26],"crates/forge-app/src/hook/decide/pre.rs:117 act() owns 'what the guard reads a call as'; its Server arm reclassifies server tools as read/edit (`ServerTool::Read => Act::Files(FileTool::Read, ctx.server_paths(call))`) exactly as touched() does at pre.rs:58-60: a true copy in 'how a call touches a path'. One owner only.")
# 27
none(S[27],"crates/forge-app/src/check.rs:43 `pub struct CheckFlags { scope, rules, json: bool }` owns 'what forge check was asked'; `json: bool` restates the report form status.rs:21 owns (the record's own note). One owner only.")
# 28
none(S[28],"docs/src/content/docs/contributing/rules.mdx:1 owns the rules how-to; its statements about rule tests restate 04 (a doc copy in 'tests required of a rule'). One owner only.")
# 29
setimpl(S[29],"identifier character of a type-service language",{"crates/forge-ecosystems/src/lsp.rs:294":"delegate"},
 "crates/forge-ecosystems/src/lsp.rs:294 last_word calls the identifier predicates: `while s > 0 && is_word(b[s - 1], dollar)` and `!is_word_start(b[s], dollar)` (defined at lsp.rs:259/264). It restates no character rule, so it is a delegate; the site stays owner of 'last name of an expression' only.")
# 30-32 identity
merge(S[30],"identity of a kept file answer",["whether two paths are the same file"],
 "Every difference and finding of 'whether two paths are the same file' is about file identity for kept answers, not about two paths naming one file: 'uv.lock rewritten twice within one second ... memory Identity changed', 'versions Identity unchanged (old version kept)', DUP 'Three file identities: launch uses mtime with nanoseconds; Identity::of and the environment ask inputs use whole seconds'. Its owners are crates/forge-model/src/memory.rs:20 `pub struct Identity { len, modified_ns, changed_ns, inode, mode }`, ports.rs:56 `fn identity(&self, path) -> Option<crate::Identity>`, crates/forge-tools/src/versions.rs:22 `pub struct Identity(String)` — the very sites of 'identity of a kept file answer'.")
setimpl(S[30],"identity of a kept file answer",{
  "crates/forge-model/src/memory.rs:20":"owner","crates/forge-model/src/ports.rs:56":"local","crates/forge-tools/src/versions.rs:22":"copy",
  "crates/forge-ecosystems/src/lsp.rs:245":None,"crates/forge-tools/src/config/mod.rs:195":None},
 "memory.rs:20 Identity (03.65: size, mtime ns, ctime, inode, mode, racy window) is the owner; ports.rs:56 fills it from metadata for the WorkTree port (`let m = std::fs::metadata(...)`, `(changed, m.ino(), m.mode())`), a local; versions.rs:22 `Identity(format!(\"{}|{}|{}|...\", path.display(), link.size(), link.mtime(), ...))` is a second identity (06.12, whole seconds), a copy. lsp.rs:245 `fn same_file(a, b)` (canonicalize equality) and config/mod.rs:195 `fn same_path(a, b)` (`a.trim_start_matches(\"./\") == b.trim_start_matches(\"./\")`) are not file identities; they go to the new record 'whether two paths name the same file'.",
 fields={"status":"multi-differ","owner_now":"crates/forge-model/src/memory.rs:20","owner_should":"forge_core (one file Identity with its racy window, used by forge-model memory, forge-tools versions and launch, forge-app environments and forge-ecosystems reach)"})
ops.append({"op":"drop_finding","concept":"identity of a kept file answer","match":{"code":"VIS","at":"crates/forge-tools/src/config/mod.rs:195"},"why":"The VIS finding is about `pub fn same_path` (crates/forge-tools/src/config/mod.rs:195), which moves to the new record 'whether two paths name the same file' with the finding.","item":S[30]})
vis=find("whether two paths are the same file","VIS","crates/forge-tools/src/config/mod.rs:195")
vis=dict(vis); vis['concept']="whether two paths name the same file"
ops.append({"op":"add_record","record":{"concept":"whether two paths name the same file","definition":"whether two paths (written or on disk) name the same file","family":"paths-files",
 "implementations":[{"at":"crates/forge-ecosystems/src/lsp.rs:245","kind":"owner"},{"at":"crates/forge-tools/src/config/mod.rs:195","kind":"copy"}],
 "owner_now":"crates/forge-ecosystems/src/lsp.rs:245","owner_should":"forge_core::relpath (one same-file answer: lexical form, then the physical one)","status":"multi-differ",
 "differences":[{"input":"`./sub/../a.toml` against `a.toml` (an existing file)","answers":["crates/forge-ecosystems/src/lsp.rs:245 same_file: canonicalize both, same","crates/forge-tools/src/config/mod.rs:195 same_path: strips only `./`, not the same"]}],
 "findings":[vis],"enforce":"one function in forge_core::relpath answers whether two paths name one file; a grep for canonicalize-equality or `trim_start_matches(\"./\") ==` outside it is a finding","sources":["f2-split-b"]},
 "why":"Split out of 'whether two paths are the same file' (merged into 'identity of a kept file answer'): crates/forge-ecosystems/src/lsp.rs:245 `pub(crate) fn same_file(a, b) -> bool { a == b || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) ... }` and crates/forge-tools/src/config/mod.rs:195 `pub fn same_path(a: &str, b: &str) -> bool { a.trim_start_matches(\"./\") == b.trim_start_matches(\"./\") }` answer 'same file?' and disagree on `sub/../a.toml` vs `a.toml`.","item":S[30]})
none(S[31],"crates/forge-model/src/ports.rs:56 (WorkTree::identity) after the merge into 'identity of a kept file answer' is a local there (it fills forge-model's Identity from metadata) and no longer owner of a second concept; see the set op on item crates/forge-model/src/memory.rs:20.")
none(S[32],"crates/forge-tools/src/versions.rs:22 `pub struct Identity(String)` after the merge is the copy in 'identity of a kept file answer' (06.12 identity, whole-second mtime, no racy window) and owner of nothing else; see the set op on item crates/forge-model/src/memory.rs:20.")
# 33
none(S[33],"crates/forge-extensions/src/python/import_linter.rs:121 `pub(crate) fn check(call)` owns the import-linter extension; its whole-project run (`lint(call, RunDir::Unit(String::new()))`, base handling, `role_dirs(call, &[TOOL_CACHES...])`) is the recorded copy of 'whole-project Python checks support'. One owner only.")
# 34,35
none(S[34],"crates/forge-extensions/src/python/pytest_settings/file.rs:1 owns 'tool's settings file' (module doc: 'its text with settings added (to an INI section, or a TOML table natively ...)'); it edits TOML text itself instead of forge_core::toml_doc — a true copy of 'in-place TOML edit'. One owner only.")
none(S[35],"crates/forge-extensions/src/typescript/test_runners/edit.rs:1 owns 'planned edit of a runner's config' (module doc: 'JSON (in the text...), TOML, or code'); its TOML edit is a copy of 'in-place TOML edit' (owner crates/forge-core/src/toml_doc.rs:1). One owner only.")
# 36
setimpl(S[36],"include line and created config",{"crates/forge-tools/src/config/mod.rs:113":"delegate","crates/forge-tools/src/config/mod.rs:449":"owner"},
 "crates/forge-tools/src/config/mod.rs:113 `pub fn configured(spec, root, dir) -> bool` decides only whether a tool counts as configured (06.58/06.61: `spec.config...is_none_or(|c| c.locations.is_empty()) || location(...).is_some() || (forge_runs_layer(&spec) && own_layer(&spec)...is_file())`); it reads whether Forge's layer exists. The include line and the created config are made by `pub fn include_edits(` at config/mod.rs:449 (`/// The include line for each config location (06.61, 06.62): ... the edit the dialect makes ..., or the file created where there is none`). configured() keeps one owned concept, 'tool configured where it runs'.",
 fields={"owner_now":"crates/forge-tools/src/config/mod.rs:449"})
# 37
merge(S[37],"lifecycle of an install",["install state of a pin"],
 "crates/forge-tools/src/provision.rs:96-98 `/// The state of one pin in the tool cache (spec 06 \"Install state\"). pub enum InstallState { Absent, Incomplete, Installed {..}, ... }` is the state type of the install lifecycle; `pub fn state(&self, pin) -> InstallState` (provision.rs:442) reads it. The lifecycle record's findings are about exactly this enum (DR10 'InstallState is recomputed from disk ... with no transition function'; DUP 'the launcher's release download and pack test's project install each decide completeness again'). One concept.")
setimpl(S[37],"lifecycle of an install",{"crates/forge-tools/src/provision.rs:98":"owner","crates/forge-tools/src/provision.rs:442":"owner"},
 "provision.rs:98 (the state enum) and :442 (state()) are the one owner pair; the launcher (download.rs:103 `if is_executable(&dest)`) and pack install stay copies. The launcher depends only on forge-core (crates/forge-launcher/Cargo.toml: `forge-core.workspace = true`), so one lifecycle shared by all three must live in forge-core beside the release install it already owns.",
 fields={"owner_now":"crates/forge-tools/src/provision.rs:98","owner_should":"forge_core::release (one install lifecycle: state type and transitions, read by forge-tools provision, the launcher and pack install)"})
# 38
none(S[38],"crates/forge-app/src/hook/decide/pre.rs:41 absolute() owns 'internals path matching' (09.45: `~, $HOME and ${HOME} expanded, made absolute from the call's directory, normalised` via forge_core::relpath::resolve); it is the hook's resolution of a written path, a copy in 'paths a tool call names' whose owner_should is one resolution in forge_guard::context. One owner only.")
# 39
none(S[39],"crates/forge-tests/src/uv.rs:129 python312 owns 'interpreter of the managed Python 3.12'; it asserts its own commands (`cmd.output().ok().filter(|o| o.status.success())`) and sets UV_PYTHON_INSTALL_DIR/UV_CACHE_DIR itself — the recorded copies of 'run that must succeed' and 'uv environment of a harness uv run'. One owner only.")
# 40
none(S[40],"crates/forge-app/src/pack/mod.rs:79 dump owns `forge pack dump`; it lists the item kinds itself (the copy recorded in 'item kinds listed', twin of status.rs:116). One owner only.")
# 41
merge(S[41],"whether a run-time condition holds in a unit",["whether a deferred condition holds on this machine"],
 "Same decision: crates/forge-check/src/run/plan.rs:150-155 `match &ru.gate { Gate::Holds => None, Gate::Deferred(_) if judge.eval(&rule.when, ru.unit).holds() => None, ...}` and crates/forge-app/src/report/sources/rules.rs:257-259 `r.units.iter().filter(|ru| matches!(ru.gate, Gate::Deferred(_)))... judge.eval(&r.rule.when, ru.unit)).find(|v| !v.holds())` (judge = `self.plan.judge_at_run(self.machine)`). Both records name plan.rs:151 as owner and rules.rs:222 as copy.")
# 42,43
none(S[42],"crates/forge-check/src/run/jobs.rs:209 files_job owns the files kind's job (one owner of 'job of an enforcement in a unit', one per kind); it decides due-ness again: `((files.is_empty() && at.coverage.change().is_some()) || one_edit).then(|| Done::of(RuleRun::NotDue))` (lines 213-214), a true copy of 'whether a job is due'. One owner only.")
none(S[43],"crates/forge-check/src/run/jobs.rs:296 keys_job owns the keys kind's job; `(unit.files.is_empty() && coverage.change().is_some()).then(|| Done::of(RuleRun::NotDue))` (line 297) restates the due test: a true copy of 'whether a job is due'. One owner only.")
# 44
none(S[44],"crates/forge-apply/src/change.rs:92 `impl fmt::Display for Edit` owns the report wording; `key.segments().join(\".\")` (lines 96-97) restates KeyPath display (owner place.rs:134): a true copy. One owner only.")
# 45,46
none(S[45],"crates/forge-check/src/exec/keys/ops/requirements.rs:142 set_names owns 'names of an in-set set'; `KeyPath::parse(&k.key)` at run time (line 144) is the copy the 'key path parsed from text' record targets (owner_should: parsed once at load). One owner only.")
none(S[46],"crates/forge-check/src/exec/keys/ops.rs:132 has_any owns 'precondition on a document'; it parses the key at run time (`KeyPath::parse(&c.key)`, line 133) and builds the texts of a value itself (`Value::Array(a) => a.iter().map(text).collect(), Value::Object(o) => o.keys()...`) — the recorded copies. One owner only.")
# 47
merge(S[47],"kind of a server's tool",["server as the hooks see it"],
 "crates/forge-apply/src/desired/mod.rs:42-44 `/// A server's tools by kind, from its tool's serve.mcp.tools (09.3). pub struct ServerTools { server, read, edit }` and crates/forge-app/src/hook/cache.rs:73-75 `/// A tool's server, as the hooks see it: its tools by kind and its refusals (serve.mcp.tools). pub(crate) struct Server { tool, server, read, edit, ... }` are the server's tools split by kind; both records have owner_should forge_packs::model::tool_serve and share cache.rs:75.")
setimpl(S[47],"kind of a server's tool",{"crates/forge-apply/src/desired/mod.rs:44":"copy"},
 "After the merge desired/mod.rs:44 ServerTools is one more copy of the read/edit split (owner none, owner_should forge_packs::model::tool_serve), not a separate owner.")
# 48
setimpl(S[48],"launcher decision",{"crates/forge-launcher/src/lib.rs:70":"local"},
 "crates/forge-launcher/src/lib.rs:70 `Situation::read` only gathers the inputs (`/// Everything the decision depends on, read once.` lib.rs:40); the decision is `pub fn decide(s: Situation) -> Decision` at lib.rs:153 (`/// The decision of spec 12.20–12.40, from the situation alone.`).")
setimpl(S[48],"launcher outside a project",{"crates/forge-launcher/src/lib.rs:70":"delegate"},
 "Outside a project is decided by crates/forge-launcher/src/pin.rs:64 read_lock_state / find_lock: `if dir.join(\".git\").exists() { return found; }` ... `None => LockState::Unpinned` (`/// The walk stops at the git root; outside a git repository nothing is pinned.`). lib.rs:70 calls it (`(_, Some(dir)) => read_lock_state(&dir)`), a delegate; lib.rs:153 decide maps `LockState::Unpinned => return Decision::RunHere` (delegate, unchanged).",
 add=[{"at":"crates/forge-launcher/src/pin.rs:64","kind":"owner"}],
 fields={"owner_now":"crates/forge-launcher/src/pin.rs:64"})
setimpl(S[48],"user commands run the installed Forge",{"crates/forge-launcher/src/lib.rs:153":"delegate","crates/forge-launcher/src/lib.rs:70":"local","crates/forge-cli/src/cli.rs:276":"owner"},
 "12.51 ('A --user command and a user-level hook run the installed Forge, never a project's pin') is decided before the launcher runs: crates/forge-cli/src/cli.rs:275-276 `/// Whether it works at the user level (12.51: the installed Forge runs it, never a project's pin). pub(crate) fn at_user_level(&self) -> bool` and crates/forge-cli/src/main.rs:129-130 `let launched = if at_user_level { Outcome::Run } else { forge_launcher::launch(world, args) };`. The launcher itself never sees a user command (crates/forge-launcher/src/command.rs:41 classifies by the first non-flag word only): lib.rs:70 Situation::read reads only the repository lock (12.30, a local part) and lib.rs:153 decide maps `LockState::Unpinned => return Decision::RunHere` for every unpinned case (a delegate).",
 fields={"owner_now":"crates/forge-cli/src/cli.rs:276"})
none(S[48],"After the sets crates/forge-launcher/src/lib.rs:70 Situation::read is owner of 'repository found by the launcher' only (12.20, lines 72-76 `match (world.env.claude_project_dir(), world.env.cwd()) { (Some(dir), Some(cwd)) => Some(cwd.join(dir)), ...}`); it is local in 'launcher decision' and 'user commands run the installed Forge', delegate in 'launcher outside a project', and its start-directory resolution is a copy in the merged 'repository the working directory is in'.")
# 49
none(S[49],"crates/forge-core/src/relpath.rs:16 normalize_rel owns 'lexical normal form of a path'; `\"..\" => { parts.pop()?; }` returns None when the path climbs above its start — a containment check that crates/forge-sdk/src/files.rs:46 owns, so the copy in 'relative path contained under a root' is real. One owner only.")
# 50
none(S[50],"crates/forge-launcher/src/download.rs:103 fill owns 'release download and check' (one of that record's owners) and 'release asset name and checksum line': the asset name exists only here, `let asset = format!(\"{}-{pin}-{}.tar.gz\", forge_core::PROGRAM, platform.forge_triple());` (line 113), with `sum_for(...)` against SHA256SUMS (line 114); the site truly decides both (the name is inline in the download). `if is_executable(&dest) { return Ok(dest); }` (line 104) is its completeness test, the copy in 'lifecycle of an install'.")
# 51
none(S[51],"docs/src/content/docs/lifecycle/stop.mdx:1 owns the Stop lifecycle page; 'It may download pinned tools and has a 300-second budget.' (line 11) restates the run policy table: a doc copy. One owner only.")
# 52
setimpl(S[52],"package-add detail text (it adds a, b and c)",{"crates/forge-guard/src/decider/package.rs:152":"local"},
 "crates/forge-guard/src/decider/package.rs:152 `pub(crate) fn list(names: &[&str]) -> String { ... [init @ .., last] => format!(\"{} and {last}\", init.join(\", \")) }` is the generic and-list (its copy in 'list of names for a person (a, b and c)'), not package-add text; the package-add text is `package_add` at line 161 (`.map(|i| format!(\"it adds {}\", list(&i.packages)))`). The site is no longer a second owner of the package-add record.")
# 53
none(S[53],"crates/forge-model/src/ports.rs:225 `pub struct Locked { name, version }` owns the naming record 'name `Locked` across crates' (beside crates/forge-sdk/src/ecosystem.rs:41); as the lock entry it restates the locked version type, the copy in 'locked version of a dependency'. One owner only.")
# 54,55
setimpl(S[55],"value of a fact in a unit",{"crates/forge-model/src/facts.rs:302":"local"},
 "The value of a fact in a unit at a moment is decided by crates/forge-model/src/eval.rs:339 Judge::fact (`match (decl.time, self.moment) { (EvalTime::Plan, _) => self.facts.repo_fact(fact, unit), (EvalTime::Run, Moment::Plan) => FactValue::Unknown, ...}`); crates/forge-model/src/facts.rs:302 repo_fact is the plan-time arm it calls (`/// A repo fact's value in a unit (the same at plan and run time, 03.33)`), a local part. facts.rs:302 stays owner of 'repo fact stable across times' (03.33) only.")
none(S[54],"crates/forge-model/src/eval.rs:339 Judge::fact is owner of 'value of a fact in a unit' and of 'machine fact at plan time' (03.32): the second is its own match arm `(EvalTime::Run, Moment::Plan) => FactValue::Unknown` (line 345), so the site truly decides both (the 03.32 arm cannot be separated from the value function). `facts.rs:302` was made a local of the value record (see item crates/forge-model/src/facts.rs:302). Its copy in 'machine fact marking' stays (FactOrigin::ThisMachine at line 350).")
none(S[55],"crates/forge-model/src/facts.rs:302 repo_fact: after the set op it is owner of 'repo fact stable across times' only; its copy in 'machine fact marking' (`let machine = ...is_none_or(|f| f.time == EvalTime::Run)` line 307) stays.")
# 56 + 139
merge(S[56],"this machine's other records",["records of this machine"],
 "crates/forge-app/src/remove.rs:40 (`let record = d.path().join(\"record.toml\");` over `std::fs::read_dir(world.home.state_root())`) is a line inside `fn other_records(world, bases)` at remove.rs:31 (`/// The records of this machine other than bases' own: the user record, and every repository's machine record.`): one function, one concept, two records.")
setimpl(S[56],"this machine's other records",{"crates/forge-app/src/remove.rs:40":"local"},
 "remove.rs:40 is the state-root scan line of other_records (remove.rs:31, owner); its literal `\"record.toml\"` stays the copy in 'machine record path of a repository'.")
none(S[139],"crates/forge-app/src/remove.rs:31 other_records owns \"this machine's other records\" (with 'records of this machine' merged into it, see item crates/forge-app/src/remove.rs:40); `d.path().join(\"record.toml\")` restates the machine record file name — the copy in \"this machine's record file\". One owner only.")
# 57
none(S[57],"crates/forge-check/src/exec/files/related.rs:167 say() owns the related finding's message; it fills `file`, `dir`, `stem`, `related` itself (`let vars = [(\"file\", file.as_str()), (\"dir\", &dir), ...]`) — the copy in '{file} placeholder of files forms'. One owner only.")
# 58
setimpl(S[58],"snapshot of a directory tree",{"crates/forge-tests/src/files.rs:76":"delegate"},
 "crates/forge-tests/src/files.rs:76 mtimes calls the snapshot: `tree(dir, skip).into_keys().filter_map(|rel| { let t = fs::symlink_metadata(dir.join(&rel)).and_then(|m| m.modified()).ok()?; ...})` — it re-walks nothing, so it is a delegate; the site stays owner of 'modification times of every file below a directory' only.")
# 59
none(S[59],"crates/forge-check/src/exec/files/related.rs:19 module_of owns 'module path below package markers'; it walks up while each directory holds a marker (`while !d.is_empty() && markers.iter().any(|k| tree.exists(&format!(\"{d}/{k}\")))`), its own ancestor walk — the copy in 'nearest directory at or above holding a file of a set'. One owner only.")
# 60
none(S[60],"crates/forge-apply/src/desired/norms.rs:21 stem() owns the norms file name (`format!(\"forge-{}\", pack.replace('/', \"-\"))`, 05.3); the `/`→`-` replacement is a copy in 'name used as a path component' (owner forge_core::ids:377). One owner only.")
# 61
none(S[61],"crates/forge-app/src/status.rs:29 `pub(crate) const READ_ONLY: NetPolicy = NetPolicy::CacheOnly(Offline::HotPath);` owns the read-only command's network policy, one entry of the command-class table the 'whether an invocation may download' record wants in one place: a copy there. One owner only.")
# 62,114: tour rules
merge(S[114],"rules stage of apply's tour",["rules listed under a pack in the tour"],
 "10.81 ('Space on a pack lists its rules under it in the sidebar') is the content of the Rules stage: crates/forge-app/src/apply/tour.rs:50-52 `/// 10.80, 10.81: the Rules stage's packs, a parent before its children` fn rules_stage builds each TourPack with its rules, and crates/forge-app/src/port.rs:115-117 `/// A rule of a TourPack (10.81). pub struct TourRule`. The 10.81 record's 'owner' crates/forge-app/src/apply/ask.rs:119 is the non-tour path (`/// 10.77, 10.78: ... listed once (the tour marks them instead, 10.81)`).")
setimpl(S[62],"rules stage of apply's tour",{"crates/forge-app/src/apply/ask.rs:119":None,"crates/forge-app/src/apply/tour.rs:52":"owner"},
 "crates/forge-app/src/apply/ask.rs:119 review_new_rules prints the new rules when there is no tour (`/// ... listed once (the tour marks them instead, 10.81)`); it is not the tour's rules stage. It keeps one owned concept, 'new rules listed not asked' (10.77/10.78); its is-new test stays the copy in 'rules and policies new since the last apply'.")
none(S[114],"crates/forge-app/src/apply/tour.rs:52 rules_stage is owner of \"rules stage of apply's tour\" only (10.81 merged in); its `is_new` closure (`recorded.is_some_and(|r| !r.contains_key(id.as_str())) && matches!(by(says), Some(Decidable::Pack(_)))`) stays the copy in 'rules and policies new since the last apply'.")
# 63
none(S[63],"crates/forge-apply/src/desired/norms.rs:46 texts_of owns 'norms files as written in a repository'; it parses the file name format again (`name.strip_suffix(\".md\").and_then(|n| n.strip_prefix(&stem))` with `h.len() == SET_HASH && h.chars().all(|c| c.is_ascii_hexdigit())`) — the copy in 'norms file name and placement'. One owner only.")
# 64
merge(S[64],"note",["note for the person"],
 "crates/forge-sdk/src/action.rs:515-517 `/// A note for the person. pub struct Note { kind: NoteKind, text: String }` is the SDK's second Note type; the 'note' record (owner crates/forge-core/src/output.rs:273) already holds action.rs:517 as copy and its owner_should is 'forge_core::output (Note; forge_sdk re-exports it)'. 'note for the person' is that same type seen from the SDK.")
setimpl(S[64],"note",{"crates/forge-sdk/src/action.rs:517":"copy"},
 "After the merge forge-sdk's Note (action.rs:517) is the copy of forge_core::output::Note, not a second owner; owner_should stays forge_core::output with forge_sdk re-exporting it.")
# 65,66
none(S[65],"crates/forge-app/src/hook/decide/events.rs:93 session_line owns 'session line' (11.42); its waiting filter and count (`.filter(|n| n.kind != NoteKind::NotApplicable)`, `waiting.len() - 2`) are one of the two copies of 'notes the person is told are waiting' (the other is the status line). Different surfaces of one summary: one owner only here.")
none(S[66],"crates/forge-app/src/hook/statusline.rs:16 statusline owns 'status line segment'; it computes the waiting notes summary again — the second copy of 'notes the person is told are waiting'. One owner only.")
# 67
none(S[67],"crates/forge-extensions/src/openapi/specs.rs:121 breaking() owns the oasdiff candidates; it builds its own base tree (`let base_tree = call.req.tmp.join(\"openapi-base\");`) — the copy in 'whole-project Python checks support' (owner_should: the base tree offered to extensions). One owner only.")
# 68
setimpl(S[68],"operation call",{"crates/forge-sdk/src/tools.rs:143":"local"},
 "crates/forge-sdk/src/tools.rs:141-143 `/// What a tool call gave. pub enum ToolAnswer { Read(..), Passed(..), Skipped(Note) }` is the answer type of the call API, not a second `{tool, op, args}` call (owner tools.rs:46): a local of the call record. The site stays owner of 'operation outcome as a note or result' only.")
# 69
merge(S[69],"optional user configuration file (absent means default)",["optional user YAML configuration file"],
 "Both records describe crates/forge-capabilities/src/config.rs:67-75 `match std::fs::read_to_string(file) { Ok(text) => ..., Err(e) if e.kind() == std::io::ErrorKind::NotFound => SelectorConfig::shipped(), Err(source) => Err(ConfigError::Read {..}) }` and share its copies (crates/forge-capabilities/src/triggers.rs:170, crates/forge-core/src/world/http.rs:154); both owner_should name one forge-core optional read.")
setf(S[69],"optional user configuration file (absent means default)",{"owner_should":"forge_core::fs (one read_optional: absent -> None, other errors typed; read_optional_yaml::<T> on top: strict YAML into a typed shape)"},
 "Union of the two merged owner_should texts ('forge_core::fs (one read_optional ...)' and 'forge-core (read_optional_yaml::<T>(path) -> Result<Option<T>, ConfigError>: strict YAML, typed shape ...)').")
merge(S[69],"selector configuration in effect",["selector configuration override"],
 "crates/forge-capabilities/src/config.rs:65-67 `/// The configuration at file (the config root's selector.yaml), else the shipped one when there is no such file or no config root (05.47, 12.49). pub fn load(file)` is both: the override rule (05.47) is the definition of the configuration in effect ('shipped default, the person's file'). One concept, one owner.")
# 70
merge(S[70],"step of a check run",["order of the steps of a run"],
 "The order is declared once in crates/forge-packs/src/model/items.rs:561-572 `/// Every step, in run order (08.19). pub const ORDER: [Step; 8] = [Step::Ratchets, Step::Patterns, Step::Phase(Phase::Format), ...]` (with `#[derive(..., PartialOrd, Ord)] pub enum Step` at 552); forge-check only runs it (crates/forge-check/src/run/steps.rs:24 `/// Runs the steps in order`) and ranks by it (crates/forge-check/src/run/jobs.rs:96 `.min_by_key(|st| Step::ORDER.iter().position(|o| o == st))`). 'order of the steps of a run' marked the declaration a copy of its users.")
setimpl(S[70],"step of a check run",{"crates/forge-packs/src/model/items.rs:552":"owner","crates/forge-packs/src/model/items.rs:561":"owner",
  "crates/forge-check/src/run/steps.rs:27":"delegate","crates/forge-check/src/run/steps.rs:63":"delegate","crates/forge-check/src/run/steps.rs:104":"delegate",
  "crates/forge-check/src/run/jobs.rs:96":"delegate"},
 "items.rs:552/561 declare the steps and their order (owner); steps.rs:27/63/104 run steps in the declared order and jobs.rs:96 ranks by `Step::ORDER` (delegates). The DUP finding (Step::ORDER vs the derived Ord of Step) stays: both are at the owner.",
 fields={"status":"multi-same","owner_now":"crates/forge-packs/src/model/items.rs:561","owner_should":"forge_packs::model::items (Step::ORDER the one order; the derived Ord follows it)"})
# 71
merge(S[71],"version read from a written text",["version coerced from a text","version a partial text names","version in a tool's --version text"],
 "Four records for one reading, all anchored on crates/forge-core/src/version.rs:31-33 `/// The first N[.N[.N]] in text as a version (v1.2 → 1.2.0, ruff 0.4.1 → 0.4.1) ... pub fn coerce(text) -> Option<Version>`: 'coerced from a text' (Version::coerce itself), 'a partial text names' (missing parts filled), 'in a tool's --version text' (crates/forge-tools/src/versions.rs:149-150 `/// The first x.y or x.y.z in text ... pub fn version_in` — the same first-number reading, done again with a regex), 'read from a written text' (exact semver else coerced). Their differences are one family (`v2.16`, `22`, `1.2.3-rc.1`, `Claude Code 2.1`, `ruff 0.4`) and their owner_should all name forge_core::version constructors.")
setimpl(S[71],"version read from a written text",{"crates/forge-core/src/version.rs:33":"owner","crates/forge-tools/src/versions.rs:150":"copy","crates/forge-core/src/version.rs:160":None},
 "version.rs:33 coerce is the owner; crates/forge-tools/src/versions.rs:150 version_in (regex `(\\d+)\\.(\\d+)(?:\\.(\\d+))?`, needs two parts) is a copy that disagrees with coerce on `22`. crates/forge-core/src/version.rs:160 `pub fn compare_dotted(a, b) -> Ordering` orders two texts and reads no version; it belongs to 'order of two version texts' only.",
 fields={"status":"multi-differ","owner_now":"crates/forge-core/src/version.rs:33","definition":"a version read from a text (a tool file, a dependency, a lock, a tool's --version output): exact semver, else the first dotted or partial version, missing parts filled","owner_should":"forge_core::version (named constructors per reading: exact, first-in-text, partial with a typed fill Lowest/Newest; forge-tools, forge-packs, forge-check, forge-sdk, forge-app and the harness call them)"})
setimpl(S[71],"order of two version texts",{"crates/forge-core/src/version.rs:33":None,"crates/forge-core/src/version.rs:160":"owner"},
 "The order of two version texts is crates/forge-core/src/version.rs:158-160 `/// Compares two dotted version texts on their first three numbers ... pub fn compare_dotted(a, b) -> Ordering` (the record's own definition cites version.rs:160); Version::coerce at version.rs:33 orders nothing. version.rs:33 now owns one concept ('version read from a written text').",
 fields={"owner_now":"crates/forge-core/src/version.rs:160"})
# 72
none(S[72],"crates/forge-apply/src/setup/propose.rs:50 changes() owns 'overlay edits as changes'; it formats each text itself (`String::from_utf8(format.format(t.as_bytes(), rel)).unwrap_or_else(|_| t.clone())`) instead of the diff's formatter step (crates/forge-apply/src/diff/mod.rs:98) — the copy in \"text as the project's formatter leaves it\". One owner only.")
# 73
setimpl(S[73],"owned keys layering",{"crates/forge-app/src/pack/judge.rs:62":"delegate","crates/forge-tools/src/config/mod.rs:479":"owner"},
 "Owned keys (06.64) are written by crates/forge-tools/src/config/mod.rs:478-479 `/// Owned keys (06.64): each code at level under table in the project's config location for each directory. pub fn owned_key_edits(` (`let Some(Layering::OwnedKeys(owned)) = &cfg.layering`, `dialect.set(&text, &table, &keys)`). crates/forge-app/src/pack/judge.rs:62 tool_configs only calls `forge_apply::desired::tool_configs(&plan, rule, &specs, ...)` and writes the result into the case project: a delegate. judge.rs:62 keeps its copy in 'tool configs written in a case project' (it writes files itself with `write_files(loaded.base(), &written)`).",
 fields={"owner_now":"crates/forge-tools/src/config/mod.rs:479","owner_should":"forge_tools::config (owned_key_edits)"})
# 74
none(S[74],"crates/forge-model/src/deps.rs:191 manifests() owns 'parsed manifests of a source in a unit' and \"whether a name is one of a source's manifests\": the second is decided inline (`source.files.iter().flat_map(|f| if has_wildcard(f) { glob_hits(f) } else { vec![f.clone()] })`, line 200) as the input of the first, so the site truly decides both (deps.rs:283 is that predicate's copy). Its glob matching (`self.files.hits(&glob, unit.dir(), r)`) stays the copy in 'repository files a glob reaches'.")
# 75
setimpl(S[75],"where git runs hooks",{"crates/forge-apply/src/desired/commit.rs:25":"local"},
 "Where git runs hooks is computed by crates/forge-app/src/pipeline.rs:130-131 `/// Where git runs hooks: git rev-parse --git-path hooks ... fn hooks_dir(world, root) -> HooksDir`; crates/forge-apply/src/desired/commit.rs:22-25 `pub enum HooksDir { Inside(String), Outside }` is only the answer's type: a local.")
# 76,77
none(S[76],"crates/forge-check/src/writes.rs:19 patch_path owns the unstaged patch's path; it resolves the git dir itself (`git.run(&[\"rev-parse\", \"--git-dir\"])`, then `dir.join(PATCH)`) — the copy in 'path inside the git directory'. One owner only.")
none(S[77],"crates/forge-check/src/writes.rs:26 left_behind owns 'unstaged edits put back' (the left-behind error); its text hard-codes the location `.git/{PATCH}` (`\"unstaged edits are kept in .git/{PATCH}; put them back with git apply .git/{PATCH}\"`), a second statement of the git-dir path that is wrong for worktrees, where patch_path uses rev-parse: a real copy. One owner only.")
# 78,117
merge(S[78],"permission entries in settings",["settings entries of policies"],
 "'settings entries of policies' ('the settings entries permission and sandbox policies give') is the union of 'permission entries in settings' (10.22) and 'sandbox entries' (10.23), both at crates/forge-apply/src/desired/mod.rs:258-259 `/// Permission and sandbox policies (10.22, 10.23, 10.25). fn policies(&mut self)`; its sandbox half already has its record. Folded into the permission record.")
setimpl(S[78],"permission entries in settings",{"crates/forge-apply/src/desired/mod.rs:259":"owner","crates/forge-apply/src/desired/mod.rs:285":None},
 "mod.rs:259 writes the permission entries (`for perm in permissions.iter().filter(|x| x.via == Via::Settings) { ... self.entry(target.clone(), KeyPath::new([\"permissions\", list]), one(&perm.rule)); }`); mod.rs:285 sandbox_entry writes no permission entry and belongs to 'sandbox entries' only.",
 fields={"owner_now":"crates/forge-apply/src/desired/mod.rs:259"})
setimpl(S[117],"sandbox entries",{"crates/forge-apply/src/desired/mod.rs:259":"local"},
 "The sandbox entry is written and merged by crates/forge-apply/src/desired/mod.rs:284-285 `/// A sandbox entry of policy, in this machine's settings, unless a deeper pack's policy set the scalar key. fn sandbox_entry` (`self.machine_target()`, `if value.is_array() || !self.out.entries.iter().any(...)`). policies() at mod.rs:259 only selects the entries for this OS and calls it (`self.sandbox_entry(&p.policy.id, s)`): a local. Each site now owns one of the two records; both stay copies in 'two sandbox entries at one depth conflict' (259 orders by depth, 285 keeps the first scalar).",
 fields={"owner_now":"crates/forge-apply/src/desired/mod.rs:285"})
none(S[117],"crates/forge-apply/src/desired/mod.rs:285 sandbox_entry: owner of 'sandbox entries' only after 'settings entries of policies' was folded into 'permission entries in settings' (item crates/forge-apply/src/desired/mod.rs:259).")
# 79,80
none(S[79],"crates/forge-packs/src/model/items.rs:750 `pub struct Permission` owns 'permission rule'; its schema regex `#[schemars(regex(pattern = r\"^[A-Za-z][A-Za-z0-9_*-]*(\\(.+\\))?$\"))]` restates the Tool(specifier) syntax forge-guard parses (permission.rs:78): a real copy. One owner only.")
none(S[80],"crates/forge-packs/src/load/items/policy.rs:74 controls() owns a policy's permissions, guards and sandbox; `p.rule.split_once('(').map_or(p.rule.as_str(), |(t, _)| t)` (line 78) parses the Tool(specifier) syntax again: a real copy in 'permission rule syntax'. One owner only.")
# 81
none(S[81],"crates/forge-tools/src/config/mod.rs:21 `pub const PERSONAL_LAYERS: &str = \".forge/personal/tools\";` owns 'personal layers directory'; the `.forge/personal` prefix restates the personal directory: the copy in 'personal directory and file path'. One owner only.")
# 82
setimpl(S[82],"where a file outside the repository is",{"crates/forge-app/src/hook/decide/mod.rs:82":"local"},
 "crates/forge-app/src/hook/decide/mod.rs:81-82 is the port declaration `/// Where a file outside the repository is: ... (09.60). fn outside_area(&self, path: &Path) -> OutsideArea;` with no body; the answer is computed by crates/forge-app/src/hook/runtime/mod.rs:404 outside_area (`if env.temp_dirs().iter().any(under) { OutsideArea::Scratch } else { OutsideArea::Elsewhere }`). Its canonicalize logic stays the copy in 'physical form of a path'.",
 fields={"owner_now":"crates/forge-app/src/hook/runtime/mod.rs:404"})
# 83
merge(S[83],"what a path is to Forge's internals",["whether a path is inside Forge's roots"],
 "crates/forge-core/src/world/home.rs:156-157 `/// Whether path (absolute) is inside the cache or the state root, lexically or once symbolic links are resolved. pub fn contains(&self, path)` is the Root part of the internals classification, and the internals record's owner_should is literally 'forge_core::world::home (Home::contains, physical, with the PATH and launch roots as Home locations)'. One concept.")
none(S[83],"crates/forge-core/src/world/home.rs:157 Home::contains after the merge is one owner of \"what a path is to Forge's internals\" (multi-differ with the hook's classification) and nothing else; `physically(&lexical)` stays the copy in 'physical form of a path'.")
# 84
none(S[84],"crates/forge-launcher/src/download.rs:76 download() is one owner of 'release download and check'; it locks and fills its own stage (`let (dest, lock) = open(world, pin)?; lock.lock()...; fill(world, pin, dest)`) instead of forge_core::release: the copy in 'pinned release installed into the tool cache'. One owner only.")
# 85,86
setimpl(S[85],"words of a template value word",{"crates/forge-tools/src/ops.rs:332":"local"},
 "crates/forge-tools/src/ops.rs:332 fill() substitutes placeholders inside a word (`template::render(word, |name| match name { ... \"args\" => ..., \"file\" => ..., \"files\" => ..., \"base\" => ...})`); the whole-word value expansion `{name}` / `{name:flag}` is value_words at ops.rs:319 (`let inner = word.strip_prefix('{')?.strip_suffix('}')?; ... Some(f) => items.into_iter().flat_map(|i| [f.to_owned(), i])`). fill is a sibling step, a local; it stays a copy in 'placeholders an operation template may name' (its own name list).")
none(S[86],"crates/forge-tools/src/ops.rs:319 value_words owns 'words of a template value word'; its name test (`!name.starts_with(\"environment.\") && !self.spec.provided.contains_key(name)`) restates which placeholders name values: the copy in 'placeholders an operation template may name'. One owner only.")
# 87
none(S[87],"crates/forge-model/src/plan.rs:868 within_codes owns 06.52 (codes newer than the tool); it takes units out of the placement itself (`let Placement::Active { at, .. } = placement`), like within_spans: the copy in 'units where a tool is outside its span'. One owner only.")
# 88
merge(S[88],"this machine's operating system",["this machine's OS as policies name it"],
 "Same concept, same text: \"this machine's operating system\" is defined 'this machine's OS, as policies name it' and lists crates/forge-app/src/pipeline.rs:108 as copy; \"this machine's OS as policies name it\" is that site (`/// This machine's OS, as policies name it. fn this_os() -> Os { match Platform::current().map(|p| p.os) { Some(PlatformOs::Darwin) => Os::Macos, _ => Os::Linux } }`). Both owner_should 'forge_core::platform (one Os enum policies name)'.")
setimpl(S[88],"this machine's operating system",{"crates/forge-app/src/pipeline.rs:108":"copy"},
 "pipeline.rs:108 maps forge_core's platform to the policy Os itself (`_ => Os::Linux`): a copy of forge_core::platform's answer, not a second owner.")
# 89
merge(S[89],"where an item applies",["policy activation and decision","rule activation by pack and when","rule activation from a plan-time judgement"],
 "All four records are one function, crates/forge-model/src/plan.rs:639-641 `/// An item's placement: its owner's units where its condition is not false (03.9; holding at the root counts for every unit, 03.3). fn place<T: Time>(&self, owner, when, judge) -> Placement`: the pack part (`let pack_at = match self.owner_at(owner)`, 04.11/04.88), the when part (`judge.eval_units(when, ...)`, 03.9), for rules and policies alike. Each of the three spec records has this single site.")
none(S[89],"crates/forge-model/src/plan.rs:641 place() after the merge owns 'where an item applies' only; `judge.eval_units(when, &Where::Units(judged))` stays its copy in 'units where a condition places something'.")
# 90
merge(S[90],"session store permissions and atomic writes",["private directory created"],
 "'private directory created' (single, its only site crates/forge-app/src/hook/store.rs:133 marked copy) is the first half of 'session store permissions and atomic writes' (09.104): store.rs:132-133 `/// Creates dir and its missing parents readable by the user only (09.104). pub(crate) fn private_dir` with `DirBuilder::new().recursive(true).mode(PRIVATE_DIR)`.")
setimpl(S[90],"session store permissions and atomic writes",{"crates/forge-app/src/hook/store.rs:133":"owner"},
 "After the merge store.rs:133 private_dir is an owner (directories 0700) next to store.rs:139 write_json (atomic private files).")
# 91
setimpl(S[91],"product texts restated in tests",{"crates/forge-tests/src/fixtures.rs:173":None},
 "crates/forge-tests/src/fixtures.rs:172-173 `/// The rule id the gg rules get in pack t. pub const RULE: &str = \"t/no-todo\";` is a test id, not a product text; the record's owner_now is the product constants. Its real defect (RULE restates gg_project's \"t\" and \"no-todo\") is the DUP finding of 'rule fixture of the test suite', where it stays a copy.")
# 92
setimpl(S[92],"project facts, decisions and plan of a level",{"crates/forge-model/src/ports.rs:130":"local"},
 "crates/forge-model/src/ports.rs:128-130 `/// A plan built without the tool table (examples, the user level): every tool counts as configured. pub struct EveryToolConfigured;` is one ToolConfigs implementation (`fn configured(..) -> bool { true }`), like crates/forge-app/src/wiring.rs:364 and hook/runtime/planning.rs:244 in the record's difference; it does not load facts, decisions and plan. The record keeps its copies (forge-app project.rs Loaded vs hook planning.rs) and has no owner yet.",
 fields={"owner_now":"none"})
# 93
setimpl(S[93],"test fixtures several chapters share",{"crates/forge-tests/src/uv.rs:88":"local"},
 "crates/forge-tests/src/uv.rs:88 six_project is one shared fixture, a member of the fixtures module concept (owner crates/forge-tests/src/fixtures.rs:1), not its owner. It stays owner of 'project running ty typecheck (served) over files'.")
setimpl(S[93],"whether the project type-checks with ty",{"crates/forge-tests/src/uv.rs:88":"delegate"},
 "uv.rs:88 takes the shared ty rule: `p.pack(&crate::Pack::new(pack).rule(\"types\", crate::fixtures::ty_rule()));` (ty_rule at crates/forge-tests/src/fixtures.rs:328, the owner): a delegate.")
# 94
none(S[94],"crates/forge-tests/tests/forge/s06_tools/config.rs:17 ty_rule_project owns its fixture and writes its own ty rule (`\"enforce\": [{\"tool\": {\"tool\": \"ty\", \"codes\": [\"unresolved-reference\"]}}]`) instead of fixtures::ty_rule: the copy in 'whether the project type-checks with ty'. One owner only.")
# 95
none(S[95],"docs/src/content/docs/lifecycle/commit-ci.mdx:50 owns the ratchets table of the full report; its `| budget | 300 s | 1800 s |` row restates the run policy: a doc copy. One owner only.")
# 96
merge(S[96],"run of a bound tool operation with its reader",["reading of a tool operation run"],
 "Same concept: 'reading of a tool operation run' ('how an operation's run is read for a reader or pack code (placeholders, writes, report, keep)', owner_should 'forge_tools (one reader-run builder ...)') and 'run of a bound tool operation with its reader' ('... placeholders, files written, copies, report, then its reader's reading and the codes kept', owner_should 'forge-tools: one OpRun ... used by forge-check's actions and by PackTools'); they share crates/forge-check/src/exec/action/once.rs:36/92 and tool.rs:21.")
none(S[96],"crates/forge-check/src/exec/action/tool.rs:21 tool_op after the merge owns 'whole-unit operation leaves ignored files' (06.161) only and is one copy of 'run of a bound tool operation with its reader' (`exec.tools.bind(&job.unit.dir, call)`, `spec.readers.get(&call.op)`, its own work dir).")
# 97,98
none(S[97],"crates/forge-ecosystems/src/python/requirements.rs:13 pep440_lowest owns the PEP 440 pin reading; `static PEP440: LazyLock<Regex> = LazyLock::new(|| Regex::new(...).expect(\"a valid regex\"))` is the copy in 'regex compiled once'. One owner only.")
none(S[98],"crates/forge-ecosystems/src/typescript/mod.rs:73 read_pin owns the npm spec reading; `static SPEC: LazyLock<Regex> = ...expect(\"a valid regex\")` is the copy in 'regex compiled once'. One owner only.")
# 99
setimpl(S[99],"whether a files action can receive files",{"crates/forge-packs/src/load/checks.rs:227":"owner","crates/forge-packs/src/load/items/enforce.rs:216":"local","crates/forge-packs/src/model/items.rs:288":"local"},
 "04.69 is decided by crates/forge-packs/src/load/checks.rs:226-227 `/// 04.69: a files action can receive files. fn files_action(` (`let receives = match action { Function | Extension => true, Shell(sh) => placeholders(&sh.shell).contains(&\"files\"), Tool(t) => ...}`). crates/forge-packs/src/load/items/enforce.rs:216 files_via only loads the files_via value (and checks `files_via: tool needs a tool operation (resolution 68)`), and crates/forge-packs/src/model/items.rs:288 is the FilesVia type: locals. enforce.rs:216 keeps its copy in 'related-file rules of files_via data' (it parses the related rules again, DUP enforce.rs:235).",
 fields={"owner_now":"crates/forge-packs/src/load/checks.rs:227","owner_should":"forge_packs::load::checks (files_action)"})
# 100-105
none(S[100],"crates/forge-check/src/exec/keys.rs:31 `const COOLDOWN_SECONDS: u64 = 3 * 86_400;` owns the cooldown value (owner_should: pack data); `86_400` is the copy in 'seconds per day'. One owner only.")
for i,m in [(101,"npm (.npmrc min-release-age, unit: days)"),(102,"bun (bunfig.toml install.minimumReleaseAge, unit: seconds)"),(103,"pnpm (pnpm-workspace.yaml minimumReleaseAge, unit: minutes)"),(104,"yarn (.yarnrc.yml npmMinimalAgeGate, unit: minutes)"),(105,"uv ([tool.uv] exclude-newer)")]:
    none(S[i],f"{S[i]} is the {m} rule: one owner of 'release cooldown enforced by the package manager' (one rule per manager by design, record multi-same). It names the cooldown by reference (`at_least: cooldown`) but restates its value in its description ('at least 3 days ago') and tests: the copy in 'release cooldown'. One owner only.")
# 106
merge(S[106],"short id of a physical path",["repo id of a repository root"],
 "'repo id of a repository root' is defined as 'at crates/forge-core/src/world/home.rs:28 owner RepoId::of_root' and 'short id of a physical path' lists home.rs:24/28/33 as owners: crates/forge-core/src/world/home.rs:28-35 `pub fn of_root(root) -> io::Result<RepoId> { Ok(RepoId::of_physical_path(&root.canonicalize()?)) }` and `pub fn of_physical_path(path) -> RepoId { let digest = Sha256::digest(...); RepoId(hex(&digest[..8])) }`. One id, one concept; the harness copies (crates/forge-tests/src/state.rs:16/25, s12 roots.rs:82) join it.")
setimpl(S[106],"short id of a physical path",{"crates/forge-core/src/world/home.rs:28":"owner"},
 "After the merge home.rs:28 RepoId::of_root is an owner (the root's physical form hashed by of_physical_path), not also a copy.")
# 107
none(S[107],"crates/forge-app/src/report/mod.rs:465 about() owns the report entries about an item; `let is = |id: &str| id == item || id.starts_with(&pack_prefix);` restates 'an id is a pack or inside it' (owner crates/forge-core/src/ids.rs:253): a real copy. One owner only.")
# 108
none(S[108],"crates/forge-app/src/hook/scope.rs:89 Scope::root: 'repository a command works in' was merged into 'repository the working directory is in' and this accessor (`self.project.as_ref().map_or(&self.cwd, |p| &p.root)`) set to local there (item crates/forge-app/src/project.rs:55). It owns nothing now.")
# 109
merge(S[109],"repository files",["repository files of the whole project"],
 "crates/forge-model/src/files.rs:26-28 `/// The repository's files, read once per command: tracked files and untracked files git does not ignore (03.14) ... pub struct RepoFiles` is the one list 'repository files' defines ('the one list of repository files every site matches, read once per command'); 'repository files of the whole project' names the same struct.")
setimpl(S[109],"repository files",{"crates/forge-model/src/files.rs:28":"owner"},
 "After the merge files.rs:28 (the struct) is an owner beside files.rs:56, not a copy.")
# 110
none(S[110],"crates/forge-app/src/hook/scope.rs:107 resolve_at owns 'scope of a hook process'; its resolution (`cwd.or_else(|| world.env.claude_project_dir()).or_else(|| world.env.cwd()...)`, `world.git.toplevel(&cwd)`, canonical forms) is a copy in the merged 'repository the working directory is in' (start directory, repository path and repository merged there, item crates/forge-app/src/project.rs:55). One owner only.")
# 111,116
merge(S[111],"what a job of a unit is handed",["request about a unit"],
 "Same concept: 'request about a unit' ('what a request holds about its unit, handed to pack code (UnitRequest)', owner_should 'one builder of UnitRequest from the plan, a unit and a code entry') and 'what a job of a unit is handed' (owner crates/forge-check/src/run/unit_data.rs:16 `/// What the job of a unit is handed: its listing, facts and roles when the rule reads them`, owner_should 'forge_model::plan (one UnitRequest builder ...)'); they share crates/forge-app/src/pipeline.rs:299 and unit_data.rs:16.")
setimpl(S[111],"what a job of a unit is handed",{"crates/forge-check/src/run/unit_data.rs:16":"owner"},
 "After the merge unit_data.rs:16 is one entry, owner.")
setimpl(S[116],"run enforcement due",{"crates/forge-check/src/run/plan.rs:22":"delegate","crates/forge-check/src/run/jobs.rs:234":"owner"},
 "08.22 is decided by crates/forge-check/src/run/jobs.rs:232-234 `/// Which action a due run enforcement runs, how its output is taken, its files, and whether it is due (08.22, 08.23, 08.24) fn run_mode(` (returns `(ActionMode, Voice, Vec<String>, bool)`). prepare() (plan.rs:22) only takes the answer (`done: (!due).then(|| Done::of(RuleRun::NotDue))`, jobs.rs:201).",
 fields={"owner_now":"crates/forge-check/src/run/jobs.rs:234"})
setimpl(S[116],"what every job of a run shares",{"crates/forge-check/src/run/plan.rs:22":"local"},
 "What every job shares is the Exec value at crates/forge-check/src/exec/mod.rs:43 (owner); prepare (plan.rs:22, `/// Every job of the run, in rule-id order`) builds the jobs, not the shared view: a local.")
setimpl(S[116],"what a job of a unit is handed",{"crates/forge-check/src/run/plan.rs:22":"delegate"},
 "prepare gets each unit's data by calling `self.unit_data(&mut listings, rule, unit)` (crates/forge-check/src/run/unit_data.rs:16, owner) with the shared `listings` map declared at plan.rs:30: a delegate.")
# 112
merge(S[112],"rule fixture running a shell command",["rule running one shell command as its whole action"],
 "'rule running one shell command as its whole action' is defined by crates/forge-tests/src/gg.rs:147 shell_rule and its twin crates/forge-tests/tests/forge/s04_rules/rules/files_run.rs:18 shell_rule; 'rule fixture running a shell command' is the same gg.rs:147 (`/// A rule running a shell action in phase ... \"enforce\": [{\"run\": {\"phase\": phase, \"whole\": {\"shell\": shell}}}]`).")
none(S[112],"crates/forge-tests/src/gg.rs:147 shell_rule after the merge is owner of 'rule fixture running a shell command' only; its `json!` body with one enforcement and one match case stays a copy of the generic 'rule item with one enforcement and a match case'.")
# 113
merge(S[113],"rule item with one enforcement and a match case",["rule item with one files enforcement and a match case"],
 "crates/forge-tests/tests/forge/s04_rules/rules/files_run.rs:9 `fn files_rule(description, files) -> Value { json!({\"description\": .., \"enforce\": [{\"files\": files}], \"tests\": {\"match\": [..]}}) }` is the generic one-enforcement rule fixture with the kind fixed to files; both records list crates/forge-cli/tests/refusals.rs:795 as copy. One concept (no owner yet, owner_should forge_tests::fixtures).")
setimpl(S[113],"rule item with one enforcement and a match case",{"crates/forge-tests/tests/forge/s04_rules/rules/files_run.rs:9":"copy"},
 "After the merge files_run.rs:9 is one more copy of the no-owner fixture concept, not its owner.")
# 115
merge(S[115],"whether a rule run counts as checked",["rules that did not run"],
 "crates/forge-app/src/check.rs:285-286 `/// The rules whose enforcements ran (11.27). fn ran(r) -> BTreeSet<&RuleId> { r.rule_runs.iter().filter(|x| matches!(x.run, RuleRun::Ran(_)))... }` restates which rule runs count as checked (owner crates/forge-check/src/outcome.rs:114); both records have owner_should 'forge_check (RunResult.checked)'.")
setimpl(S[115],"whether a rule run counts as checked",{"crates/forge-app/src/check.rs:286":"copy"},
 "After the merge check.rs:286 is the copy (its own `matches!(x.run, RuleRun::Ran(_))`), not an owner.")
# 118
none(S[118],"crates/forge-apply/src/desired/mod.rs:71 `pub trait SandboxValues { fn find(&self, code) -> Result<Vec<String>, String>; }` owns this machine's sandbox values port; its result type restates the SDK's sandbox value contract as `Result<Vec<String>, String>` (owner crates/forge-sdk/src/sandbox.rs:12): a real copy. One owner only.")
# 119
none(S[119],"crates/forge-check/src/exec/keys/ops/versions.rs:73 satisfies() owns the satisfies requirement and reads its versions with its own fill (`c.get(i).map_or(\"9999\", ...)` at line 68 before it) instead of VersionRange::contains alone: the copy in 'whether a version is in a range'. One owner only.")
# 120
none(S[120],"crates/forge-core/src/ids.rs:93 is_segment owns 'whether a text is one id segment' (`b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')`); the published schema writes the same segment rule as a regex, so this is a copy in 'schema pattern of one-line text and of an id segment'. One owner only.")
# 121
none(S[121],"crates/forge-capabilities/src/config.rs:15 `const SHIPPED: &str = include_str!(\"../data/selector.yaml\");` is one owner of 'shipped selector configuration'; `const SHIPPED_NAME: &str = \"selector.yaml\";` restates the file name: the copy in 'selector configuration file'. One owner only.")
# 122
merge(S[122],"whether a rule calls a served operation",["tools whose server answers an enforcement's operations"],
 "crates/forge-packs/src/model/items.rs:482-484 `/// The tools of catalog whose server answers an operation it runs (06.155) ... pub fn served_tools(&self, catalog)` is the one place an enforcement's served operations are found; whether a rule calls one is that set being non-empty. 'tools whose server answers...' has only this site; both records have owner_should forge_packs::model::items.")
none(S[122],"crates/forge-packs/src/model/items.rs:484 served_tools after the merge owns 'whether a rule calls a served operation' only; `t.operations.get(op).is_some_and(|o| o.served.is_some())` stays its copy in 'served operation' (owner_should Operation::is_served).")
# 123,124
none(S[123],"crates/forge-services/src/types/service/mod.rs:214 supervise() owns stepping a slot's supervisor; it returns the refusal as its own text (`-> Option<String>`) instead of the service error of crates/forge-services/src/error.rs:87: the copy in 'service error of a lifecycle refusal'. One owner only.")
none(S[124],"crates/forge-services/src/types/service/mod.rs:72 Slot::failure owns why a slot has no server (`(None, State::Failed { why, .. } | State::GaveUp { why }) => Some(why)`), a text that again stands for the lifecycle refusal: the copy in 'service error of a lifecycle refusal'. One owner only.")
# 125
merge(S[125],"session id as a path component",["session id"],
 "crates/forge-core/src/ids.rs:322-326 `id_type!(/// A Claude Code session id, safe as a directory name (spec 12: no .). SessionId, IdKind::Session, |s| check_component(IdKind::Session, s, false))` is the session id and its path-component safety in one type; 'session id' (its only owner) and 'session id as a path component' (copy there, beside crates/forge-app/src/host/wire.rs:59) are one concept.")
setimpl(S[125],"session id as a path component",{"crates/forge-core/src/ids.rs:324":"owner"},
 "ids.rs:324 SessionId validates the id as a path component (check_component) and is the type every consumer holds: the owner; crates/forge-app/src/host/wire.rs:59 (the host input's own sanitising) stays the copy.",
 fields={"owner_now":"crates/forge-core/src/ids.rs:324","owner_should":"forge_core::ids (SessionId; the host wire parses through it)"})
# 126
none(S[126],"crates/forge-app/src/hook/cache.rs:205 SessionPlan::of is one owner of 'session plan summary'; `p.placement.at().map(...)` (line 211) asks the placement directly instead of PlannedPolicy::is_active (crates/forge-model/src/plan.rs:265): the copy in 'whether an item is active somewhere'. One owner only.")
# 127
setimpl(S[127],"session run",{"crates/forge-app/src/hook/runtime/checks.rs:19":"local"},
 "crates/forge-app/src/hook/runtime/checks.rs:18-19 `/// What a run is asked. pub(crate) enum Asked { AfterEdit(&[String]), Outside(&Outside), TurnEnd }` is the trigger part of a session run's request, a type the run (checks.rs:39 owner) takes: a local. It stays the copy in 'trigger of a run' (a third trigger-kind enum).")
# 128
merge(S[128],"settings a config place's text holds",["whether a file holds a config location's part"],
 "crates/forge-tools/src/config/mod.rs:52-54 `/// Whether text, the content of file, holds the part of it a location names: a table read in the file's own dialect ... fn holds_part(` is the owner of both records; the settings record's DUP finding is this very question ('Whether/what a config location's table holds is decided twice. forge-tools reads the table in the file's dialect ...; ConfigPlace::read reads .toml as TOML and every other file as strict JSON').")
none(S[128],"crates/forge-tools/src/config/mod.rs:54 holds_part after the merge owns \"settings a config place's text holds\" only; `t.iter().try_fold(&v, |at, k| at.get(k))` stays its copy in 'value at a key path of a document'.")
# 129
none(S[129],"crates/forge-app/src/apply/round.rs:47 setup() owns 05.70-05.77 without a terminal or --yes ('the project's {title} setup is incomplete; re-run with --yes'); it asks the decline reason itself (`ctx.prompt.ask(&Question::Line(\"Why decline it? ...\"))`): the copy in 'whether the person accepts at the terminal' (owner crates/forge-app/src/writing.rs:31). One owner only.")
# 130
merge(S[130],"socket of a server",["type service socket of a repository"],
 "'socket of a server' is defined 'the socket path of a server or the type service of a repository'; 'type service socket of a repository' is its second half, with the same owner crates/forge-services/src/socket.rs:22 `pub fn address(path, tmpdir) -> PathBuf` and the same harness copy crates/forge-tests/src/state.rs:83.")
none(S[130],"crates/forge-services/src/socket.rs:22 address() after the merge owns 'socket of a server' only; `Sha256::digest(path.as_os_str().as_encoded_bytes())` with `hex(&digest[..8])` stays its copy in 'sha256 checksum'.")
# 131
setimpl(S[131],"shared memo of a per-run result",{"crates/forge-check/src/run/steps.rs:151":None,"crates/forge-check/src/run/steps.rs:259":None,"crates/forge-check/src/exec/mod.rs:274":None},
 "The memo is crates/forge-check/src/exec/mod.rs:74-97 `pub(crate) struct SharedRuns { outcomes, performed }` with outcome()/performed() (`cell.get_or_init(run).clone()`). crates/forge-check/src/run/steps.rs:151 share_runs (`/// 08.67: a rule's whole tool or extension runs in a unit and the units under it are one run when they would run the same`), steps.rs:259 runs_as (the run identity) and exec/mod.rs:274 `pub(crate) struct SharedRun { dir, units, apart, leader, files, .. }` plan which units share one run: they are 'one whole run shared by nested units' (08.67), not the memo.")
ops.append({"op":"drop_finding","concept":"shared memo of a per-run result","match":{"code":"DR8","at":"crates/forge-check/src/run/steps.rs:263"},"why":"crates/forge-check/src/run/steps.rs:263 is runs_as' identity string (`format!(\"{}\\0{config:?}\", serde_json::to_string(&resolved).ok()?)`), part of 08.67 share planning; the finding moves to 'one whole run shared by nested units'.","item":S[131]})
ops.append({"op":"drop_finding","concept":"shared memo of a per-run result","match":{"code":"SIZE","at":"crates/forge-check/src/run/steps.rs:151"},"why":"The SIZE finding is about share_runs (crates/forge-check/src/run/steps.rs:151, 08.67); it moves to 'one whole run shared by nested units'.","item":S[131]})
for code,at in [("DR8","crates/forge-check/src/run/steps.rs:263"),("SIZE","crates/forge-check/src/run/steps.rs:151")]:
    f=dict(find("shared memo of a per-run result",code,at)); f['concept']="one whole run shared by nested units"
    ops.append({"op":"add_finding","concept":"one whole run shared by nested units","finding":f,"why":f"Moved from 'shared memo of a per-run result': {at} is share planning for 08.67 (share_runs / runs_as), the decision of this record.","item":S[131]})
setimpl(S[131],"one whole run shared by nested units",{"crates/forge-check/src/exec/mod.rs:274":"local"},
 "08.67 is decided by crates/forge-check/src/run/steps.rs:148-151 share_runs (groups the whole tool runs of a unit and the units under it by runs_as, steps.rs:259); exec/mod.rs:274 `pub(crate) struct SharedRun` only carries the decision: a local.",
 add=[{"at":"crates/forge-check/src/run/steps.rs:151","kind":"owner"},{"at":"crates/forge-check/src/run/steps.rs:259","kind":"local"}],
 fields={"owner_now":"crates/forge-check/src/run/steps.rs:151","owner_should":"forge_check::run::steps (share_runs)"})
none(S[131],"crates/forge-check/src/run/steps.rs:151 share_runs is now owner of 'one whole run shared by nested units' only; its unit test `let under = |top: &str, d: &str| d != top && (top.is_empty() || d.starts_with(&format!(\"{top}/\")));` stays the copy in 'unit holding a path'.")
# 132
setimpl(S[132],"shell quoting of a word",{"crates/forge-guard/src/line/walk/run.rs:227":None},
 "crates/forge-guard/src/line/walk/run.rs:227 `fn join_texts(ws: &[Word]) -> String { ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(\" \") }` builds the nested command text of `Runs::Arguments` (run.rs:133 `Nested::Text(join_texts(&words[e + 1..]))`), which is re-read as a command line the way `eval`/`sh -c` join their arguments with spaces. It writes no word for a shell to read back as one word, so it is no implementation of shell quoting; it stays owner of 'words joined by spaces' only.")
# 133,134
merge(S[133],"starting the type service under its lifecycle",["starting a server detached under its lock"],
 "crates/forge-services/src/start.rs:162-163 `/// Starts the server under the start lock (06.115) and waits for its ready check: the event that ends starting. fn spawn(` is the start step of the lifecycle whose owner is start.rs:119 ensure (`/// Makes sure name answers on its socket with fingerprint, starting it (or replacing a stale one) when needed.`); the hook's copy crates/forge-app/src/hook/runtime/types.rs:91 repeats exactly that step (`StartLock::take(&service.place.lock, until, &HOOK_WAITS)`, `world.proc.spawn_detached(&inv)`).")
setimpl(S[133],"starting the type service under its lifecycle",{"crates/forge-services/src/start.rs:163":"local"},
 "After the merge spawn (start.rs:163) is a step of ensure (start.rs:119, owner), a local; its wait (`let until = Instant::now() + self.supervision.start_wait;`) stays the copy in 'waiting until a deadline'.")
none(S[134],"crates/forge-app/src/hook/runtime/types.rs:91 start() owns 'type service registration at SessionStart' (09.29); it takes the start lock and spawns the server itself (`StartLock::take(...)`, `world.proc.spawn_detached(&inv)`) and waits with its own deadline (`let until = std::time::Instant::now() + live.budgets.types_start;`): real copies in 'starting the type service under its lifecycle' and 'waiting until a deadline'. One owner only.")
# 135
merge(S[135],"test edits of a file",["tests a change of a test file edits"],
 "Both records are crates/forge-app/src/hook/runtime/mod.rs:312 `fn test_edits(&self, path, text, base) -> Result<Option<TestEdits>, HookError>`; the port doc crates/forge-app/src/hook/decide/mod.rs:61-64 ('The tests of a repository file that existed at the turn's base ... None when no active rule running test-edits judges the file (09.50, 09.51)') is the definition of 'tests a change of a test file edits' and the TestEdits struct (decide/mod.rs:190 `/// The test edits of one file, and the rule that judges them.`) that of 'test edits of a file'.")
setimpl(S[135],"test edits of a file",{"crates/forge-app/src/hook/decide/mod.rs:190":"local","crates/forge-app/src/hook/runtime/mod.rs:312":"owner"},
 "decide/mod.rs:190 is the answer type (`pub(crate) struct TestEdits { rule, review, ... }`), a local; runtime/mod.rs:312 computes it, the owner. Its marker test (`if !facts.is_marked(RoleMarker::Tests, path)`) stays a copy in 'test file a test-edits rule judges' / delegate-shaped use of 'whether a path is a file of a marked role' as recorded.",
 fields={"owner_now":"crates/forge-app/src/hook/runtime/mod.rs:312"})
# 136
none(S[136],"crates/forge-extensions/src/docker/compose/advice.rs:29 check() owns the testcontainers advice; it gathers the services from the @compose role and dedups by name (`if !services.iter().any(|x| x.name == s.name)`), unlike setup.rs — the recorded copy/difference in 'third-party services of a compose file'. One owner only.")
# 137
none(S[137],"crates/forge-sdk/src/lsp.rs:217 formatted() owns the text a server formats a file to; it applies the edits 'to the text it was shown (overlay's, else the disk's)' itself: the copy in 'text of a file a server is shown'. One owner only.")
# 138
merge(S[138],"text of a refusal or an unavailable tool",["what keeps a tool release from an operation (text)"],
 "Both records are owned by crates/forge-tools/src/ops.rs:95 and want the same fix ('Display plus a head() without the not enforced:/skipped: prefix' vs 'one Display and a prefix-free reason() for the report'); they share the copies crates/forge-app/src/report/sources/tools.rs:70/90.")
none(S[138],"crates/forge-tools/src/resolve.rs:682 version_lines owns 06.42's lines; it words an unavailable tool itself (`Err(Unavailable::VersionUnreadable { tool }) => out.push(format!(\"{tool}: its version could not be read\"))`): the copy in the merged 'text of a refusal or an unavailable tool'. One owner only.")
# 140,141,142
merge(S[140],"trigger of a run",["trigger a check extension runs at"],
 "crates/forge-packs/src/model/code.rs:161-165 `/// A trigger a check entry's runs names (spec 08 \"Triggers\"). pub enum RunsAt { AfterEdit, TurnEnd, Commit, PullRequest, FullReport }` and crates/forge-sdk/src/action.rs:67-70 `/// What the run is started for (spec 08 Definitions). pub enum Trigger { AfterEdit { area }, TurnEnd, Commit, ...}` are the same trigger kinds; 'trigger of a run' already names RunsAt the one enum ('Trigger carries its area beside it'), and both records hold both sites.")
setimpl(S[140],"trigger of a run",{"crates/forge-packs/src/model/code.rs:165":"owner","crates/forge-sdk/src/action.rs:70":"copy"},
 "After the merge RunsAt (code.rs:165) is the owner and the SDK's Trigger (action.rs:70) a copy (same kinds plus the area), as the record's owner_should states.")
none(S[141],"crates/forge-sdk/src/action.rs:70 Trigger: after the merge of 'trigger a check extension runs at' into 'trigger of a run' it is one copy there and owns nothing (item crates/forge-packs/src/model/code.rs:165).")
none(S[142],"crates/forge-app/src/check.rs:32 `pub enum Scope { Changed, Since(String), All }` owns what forge check runs on; it restates the commit / pull request / full report trigger kinds: the copy in 'trigger of a run'. One owner only.")
# 143
none(S[143],"crates/forge-packs/src/load/support/versions.rs:15 version() owns 'two-part tool version' (`let dotted = s.split('.').all(...)`, then `Version::coerce(s)` only for dotted texts); it is a reading of a written version, the copy recorded in the merged 'version read from a written text' and in 'version of a dependency'. One owner only.")
# 144
none(S[144],"crates/forge-model/src/units.rs:128 of_dir owns 'unit whose directory is a directory' (`self.units.iter().find(|u| u.dir == dir)`); it is the exact-directory lookup that Units::owning (units.rs:133) and others use where of_path is meant — the recorded difference ('path packages/a equal to a unit dir ... Units::owning: packages/a' vs 'of_path: root') in 'unit holding a path'. One owner only.")
# 145
none(S[145],"crates/forge-extensions/src/support/mod.rs:190 listed_where owns a unit's files outside skipped directories; `f.starts_with(&format!(\"{d}/\"))` is the copy in 'whether a path is at or under a directory'. One owner only.")
# 146
setimpl(S[146],"units where a condition places something",{"crates/forge-model/src/units.rs:304":"local"},
 "crates/forge-model/src/units.rs:303-304 `/// The units a condition held in: everywhere when the root is one of them (03.3), None when there is none. pub fn of_units(units) -> Option<Where>` evaluates no condition: it is the constructor the condition placement (owner crates/forge-model/src/eval.rs:405) builds its answer with. A local; the site stays owner of 'where something applies' only.")
# 147
setimpl(S[147],"version span of a tool",{"crates/forge-model/src/plan.rs:834":"delegate"},
 "crates/forge-model/src/plan.rs:834 outside_span reads the spans the tool file declares (`let spans = &spec.versions.as_ref()?.spans; let (first, last) = (spans.first()?, spans.last()?);`) — the spans are declared and checked in forge-packs (load/support/versions.rs:57/77/118, model/support.rs): a delegate.")
setimpl(S[147],"units where a tool is outside its span",{"crates/forge-model/src/plan.rs:834":"owner","crates/forge-model/src/plan.rs:817":"local"},
 "Whether a unit's version is outside the span (06.158) is decided by plan.rs:831-834 `/// The unit's version of tool when its tool file's span does not cover it (06.158) ... fn outside_span(` (`(!dep.may_be(&span)).then(|| SpanMiss {..})`); within_spans (plan.rs:817) only removes those units from the placement (`at.minus(&out, facts.units())`): a local.",
 fields={"owner_now":"crates/forge-model/src/plan.rs:834"})
# 148
none(S[148],"crates/forge-guard/src/line/mod.rs:239 is_assignment owns 'whether a word is NAME=value'; it re-detects assignments textually for env-prefix words (used at crates/forge-guard/src/line/walk/run.rs:205) while the parser reads `variable_assignment` nodes (crates/forge-guard/src/line/walk.rs:224): the copy in 'variables a declaration command sets'. One owner only.")
# 149
none(S[149],"crates/forge-services/src/control.rs:61 wait_gone owns waiting for a socket to go away; `while addr.exists() && std::time::Instant::now() < until { std::thread::sleep(poll); }` is its own poll loop: the copy in 'waiting until a deadline'. One owner only.")
# 150
setimpl(S[150],"whether a path has a role",{"crates/forge-guard/src/context.rs:39":"local"},
 "crates/forge-guard/src/context.rs:38-39 `/// Whether the repository-relative path has role here. fn has_role(&self, path: &str, role: &RoleName) -> bool;` is a port declaration without a body; the answer is computed by crates/forge-model/src/facts.rs:191 has_role (`match self.at(path).and_then(|at| self.index.has(at, role)) { Some(has) => has, None => self.roles.get(role).is_some_and(|r| r.matches(...)) }`) with crates/forge-model/src/roles.rs:96 matching.",
 fields={"owner_now":"crates/forge-model/src/facts.rs:191","owner_should":"forge_model::facts (has_role; forge_guard asks it through its context port)"})
none(S[150],"crates/forge-model/src/facts.rs:191 has_role owns 'whether a path has a role'; its index-else-match fallback is written again by is_marked (facts.rs:324) for markers, so its entry in 'whether a path is a file of a marked role' stays a copy. One owner only.")
# 151
merge(S[151],"whether a path matches a glob list",["whether a path matches a file-pattern list"],
 "One include/exclude rule over a pattern list, decided several ways: the two records share the sites crates/forge-check/src/run/jobs.rs:274 (matches_patterns, 'last match wins'), crates/forge-model/src/plan/scope.rs:132/146, crates/forge-model/src/facts.rs:356/363, crates/forge-model/src/roles.rs:96/100, crates/forge-model/src/eval/atoms.rs:25/28, and crates/forge-core/src/glob.rs:224 `pub fn is_match(&self, path) -> bool { hit(Polarity::Include) && !hit(Polarity::Exclude) }`; their differences are the same polarity disagreement (`when_changed ['!gen/**','gen/**']` vs `[\"!a/*\", \"a/b\"]`).")
setimpl(S[151],"whether a path matches a glob list",{"crates/forge-core/src/glob.rs:224":"owner","crates/forge-model/src/eval/atoms.rs:25":"copy"},
 "After the merge glob.rs:224 Globs::is_match is the owner of the polarity rule (one entry), and atoms.rs:25 (the role-aware file-pattern match, 'owner' in the merged record) is a copy of it.",
 fields={"owner_now":"crates/forge-core/src/glob.rs:224","owner_should":"forge_core::glob (one polarity rule: include and no exclude, or last match wins, decided once); forge_model wraps it with unit anchoring, roles and reach"})

# fix-ups found by the simulation
setimpl(S[30],"kept observations of a repository file",{"crates/forge-model/src/memory.rs:20":"local"},
 "crates/forge-model/src/memory.rs:20 is `pub struct Identity` (owner of 'identity of a kept file answer'); the kept observations are the store crates/forge-model/src/memory.rs:95 `pub(crate) struct Memory` (module doc lines 1-4: 'What Forge observed of the repository's files, kept between commands (03.64, 03.65): each file's identity and hash, the answers its text gave ... and the files' roles'). Identity is what each kept entry carries: a local here.",
 add=[{"at":"crates/forge-model/src/memory.rs:95","kind":"owner"}],
 fields={"owner_now":"crates/forge-model/src/memory.rs:95"})
setimpl(S[96],"run of a bound tool operation with its reader",{"crates/forge-check/src/exec/action/tool.rs:21":"copy"},
 "The merge leaves crates/forge-check/src/exec/action/tool.rs:21 twice (once from each record); one copy entry is kept.")
setimpl(S[138],"text of a refusal or an unavailable tool",{"crates/forge-tools/src/resolve.rs:682":"copy"},
 "The merge leaves crates/forge-tools/src/resolve.rs:682 twice (once from each record); one copy entry is kept.")

with open(B+'patches/f2-split-b.jsonl','w') as f:
    for o in ops: f.write(json.dumps(o,ensure_ascii=False)+'\n')
print(len(ops))
