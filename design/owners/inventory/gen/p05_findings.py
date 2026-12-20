import json

BASE = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
C = "crates/forge-check/src/"
E = C + "exec/"
A = E + "action/"
F = E + "files/"
K = E + "keys/"
O = K + "ops/"
FN = C + "functions/"
OUT = []

def f(code, family, concept, at, others, what, evidence, severity, input_=""):
    OUT.append({"code": code, "family": family, "concept": concept, "at": at, "others": others, "what": what,
                "evidence": evidence, "severity": severity, "input": input_})

# ---------------------------------------------------------------- defects
f("INV2", "conditions-plan", "codes a rule's tool enforcements switch on", A + "tool.rs:210",
  ["crates/forge-model/src/plan.rs:205", "crates/forge-model/src/plan.rs:745"],
  "rule_codes re-decides which codes are on from the raw enforcement; the plan owns it (codes_on: SomeCodes removes codes an active pack's tool_off switches off). The reader's `writes` (per-code text) are filled with switched-off codes.",
  ".filter_map(|e| e.tool_check().filter(|t| &t.tool == tool).map(|t| t.codes.clone()))",
  "defect",
  "rule with a `run` enforcement of ruff and a `tool` enforcement codes [E501, F401]; an active pack has tool_off {tool: ruff, code: E501}: codes_on = [F401] but the run writes E501 and F401 into the reader's codes file")
f("DUP", "paths-files", "repository path of a path a tool printed", E + "shell.rs:134",
  [E + "action.rs:179", "crates/forge-tools/src/read/mod.rs:240"],
  "Shell output paths go through UnitData::repo_path, which keeps absolute paths; function/extension responses and plain diagnostics go through action::repo_path, which strips the tree/repository root. An absolute path printed by a shell action stays absolute, so origin_by_file never sees it as changed.",
  "let location = Location { path: job.unit.repo_path(path.trim_start_matches(\"./\")), position: None };",
  "defect",
  "shell action printing \"$PWD/src/a.py:3: bad\" for a changed src/a.py: finding path is /abs/repo/src/a.py, origin InUnchangedFile instead of InChangedFile")
f("INV2", "units-placement", "whether a path is in a tests-marked role", FN + "tests.rs:238",
  ["crates/forge-model/src/facts.rs:324", "crates/forge-model/src/roles.rs:145", "crates/forge-app/src/hook/runtime/mod.rs:320"],
  "test-edits re-decides role membership from the role's default globs (r.files) or the declared roles of the request; forge-model's is_marked owns it (project `set`, config parts, units). The hook's test-edit ask uses is_marked, so the two disagree.",
  "request.roles.get(r.name.as_str()).is_some_and(|fs| fs.iter().any(|f| f == path)) || r.files.is_match(path)",
  "defect",
  "forge.yaml sets role tests to [spec/**]; a turn edits tests/helpers_test.py which matches the role's default glob: test-edits reports it as an unapproved test edit, the hook (is_marked) does not ask")
f("DUP", "documents-config", "format of a file by its name", F + "sets.rs:254",
  [K + "tree.rs:102", "crates/forge-packs/src/model/values.rs:315", "crates/forge-packs/src/load/checks.rs:211"],
  "pair `key` needs read files with DataFormat::from_extension (a hard-coded table); keys enforcements read the config-formats data. Files the data names (.npmrc kv-lines, *.json5) have no format here, so the need always holds.",
  "let format = match DataFormat::from_extension(name_of(path))? {",
  "defect",
  "pair need {files: [.npmrc], key: registry}: key_value gives None on both sides, need() returns (true, None), the pair never reports")
f("DUP", "notes-text-output", "{file} placeholder of files forms", F + "forbidden.rs:111",
  [F + "immutable.rs:26", F + "pair.rs:154", F + "pair.rs:200", F + "related.rs:168"],
  "{file} is the repository path in forbidden and related, but the unit-relative path in immutable, pair report:each and companion (whose {companion} is a repository path in the same message).",
  "let mut vars = vec![(\"file\", self.tree.repo(f))];  vs  fill(says, &[(\"file\", f), (\"what\", what)])",
  "defect",
  "rule placed in unit web: immutable says '{file} was {what}' -> 'a.ts was modified'; forbidden says '{file} ...' -> 'web/a.ts ...'")
f("DUP", "units-placement", "whether a path is in the unit", K + "tree.rs:97",
  [E + "mod.rs:292", "crates/forge-model/src/units.rs:119", "crates/forge-tools/src/launch.rs:172"],
  "keys Tree::in_unit is a bare prefix test, so deleted files of a nested workspace unit are candidates of the outer unit's glob places; the units model gives them to the nested unit.",
  "self.job.unit.dir.is_empty() || path.starts_with(&format!(\"{}/\", self.job.unit.dir))",
  "defect",
  "root unit rule keys files ['**/package.json'], change deletes packages/a/package.json (member unit packages/a): the root unit's job loads it on both sides")
f("DUP", "tool-run", "shell invocation of an action", E + "filter.rs:36",
  [E + "shell.rs:46"],
  "format_copy builds its own `sh -c` invocation and leaves out exec.env (the base tree copy's environments) that shell::run folds in; format_copy runs on base copies (08.13).",
  "let inv = Invocation::new(\"sh\").arg(\"-c\").arg(&line).cwd(...).env(\"PATH\", path_var).stdin(text.to_vec()).timeout(timeout);",
  "drift",
  "format_stdin shell filter that needs the copy's VIRTUAL_ENV: the shell action sees it, the filter does not, so the added-lines comparison falls back to plain")
f("DUP", "documents-config", "a tool's config places and where its config is", K + "../keys.rs:130".replace("keys/../", ""),
  ["crates/forge-tools/src/config/mod.rs:95", "crates/forge-tools/src/config/mod.rs:66"],
  "keys::config_places folds ends_search into `always` and Section into `table`; forge-tools' places keeps always=l.always and section apart, and location() treats ends_search as 'stop, no config'. pick: first then reads a file the tool says is no config.",
  "always: l.always || l.ends_search,",
  "drift",
  "tool location with ends_search: true and a table, file present without the table: keys pick:first holds() it (always), config::location returns None")
f("DUP", "tool-run", "location form path:line[:column] message", E + "shell.rs:107",
  ["crates/forge-tools/src/read/diagnostics.rs:13"],
  "Two regexes for the same location form: shell's allows any path without dot or with spaces; diagnostics' requires `name.ext` and no spaces.",
  "(?P<path>[^:\\s][^:]*?):(?P<line>[0-9]+)  vs  (?P<path>[^\\s:]+\\.[^\\s:]+):(?P<line>[0-9]+)",
  "drift", "'Makefile:12: missing separator' is a finding at Makefile:12 from a shell action, an unread line from a tool without a reader")
f("DUP", "documents-config", "lowest version a range names", O + "versions.rs:16",
  ["crates/forge-sdk/src/version.rs:30", "crates/forge-core/src/version.rs:117", "crates/forge-model/src/deps.rs:340"],
  "Three wrappers over VersionRange::lowest; this one drops 0.0.0 by string compare, the SDK's npm_lowest keeps it.",
  "VersionRange::parse(range.trim()).ok()?.lowest().filter(|v| v.to_string() != \"0.0.0\")",
  "drift", "range '*' or '<5': None here, DepVersion::Known(0.0.0) from npm_lowest")
f("DUP", "notes-text-output", "whether a name is a whole word of a text", F + "related.rs:44",
  ["crates/forge-extensions/src/support/text.rs:20", "crates/forge-packs/src/load/items/catalogue.rs:18"],
  "Word-boundary test written three times with different word characters.",
  "let word = |c: char| c.is_ascii_alphanumeric() || c == '_';", "drift", "text '$foo' name 'foo': true here, false in extensions")
# ---------------------------------------------------------------- big duplicates
f("DUP", "tool-run", "run of a bound tool operation with its reader (writes, copies, report, keep)", A + "tool.rs:21",
  [A + "once.rs:36", A + "once.rs:92", "crates/forge-tools/src/sdk.rs:71", "crates/forge-tools/src/sdk.rs:168", "crates/forge-tools/src/sdk.rs:199", "crates/forge-tools/src/sdk.rs:206"],
  "The operation pipeline (work dir, placeholders, reader writes, copies, report file, read, keep codes, bound.keeps) is implemented twice: in forge-check for actions and in forge-tools' PackTools for pack code. They already differ: report placeholder always set here vs only when the reader has one; copies whenever declared here vs only with neutralise there; timeout cut to budget here vs none there; Blocks written here vs refused there.",
  "WrittenFrom::Data(entry) => match data_entry(exec, entry) { serde_json::Value::String(s) => s, other => other.to_string() }  (same arm in forge-tools/src/sdk.rs:181)",
  "drift")
f("DUP", "git-change-turn", "lines changed between two texts", FN + "locks.rs:109",
  ["crates/forge-core/src/lines.rs:10", "crates/forge-core/src/lines.rs:18"],
  "Myers diff with line postprocessing re-implemented on imara_diff; forge-core's lines::hunks is 'the one diff' (its module doc).",
  "let mut diff = LineDiff::compute(Algorithm::Myers, &input); diff.postprocess_lines(&input);", "drift")
f("DUP", "sdk", "the change as an action request reads it (now, base, existed, changed)", FN + "mod.rs:77",
  ["crates/forge-extensions/src/support/mod.rs:100", "crates/forge-sdk/src/action.rs:154", "crates/forge-sdk/src/files.rs:55", C + "change.rs:184", C + "change.rs:192"],
  "Moments re-implements the request view the extensions' Call has and the SDK half-provides (base_copy, is_changed, FileView). Moments::base gives None for an unchanged file where Call::before and Coverage::text_at_base give its text; Moments::changed scans linearly instead of Change::is_changed.",
  "c.in_base.iter().any(|p| p == path).then(|| read(&c.base_copies.join(path))).flatten()",
  "drift", "base of an unchanged file: None from Moments::base, its text from Call::before")
f("DUP", "paths-files", "file text read lossily", FN + "mod.rs:129", [C + "change.rs:147"],
  "Identical body to change::text.", "std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())", "drift")
f("DUP", "sdk", "forge-failure answer", FN + "mod.rs:144", ["crates/forge-sdk/src/action.rs:554"],
  "ActionResponse::failure exists; this copy differs only in attribution.", "ActionResponse::ran(Vec::new(), ...SelfAttributed).with_note(Note { kind: NoteKind::ForgeFailure, text })", "smell")
f("DUP", "sdk", "candidate about a file as a whole", FN + "mod.rs:134", ["crates/forge-extensions/src/support/mod.rs:235"],
  "Same Candidate builder in extensions' support.", "Candidate { location: Location::File { file: file.to_owned() }, message, code: None, severity }", "smell")
f("DUP", "paths-files", "unit-relative path of a repository path", E + "mod.rs:180",
  [E + "files.rs:52", A + "once.rs:39", C + "run/jobs.rs:275", "crates/forge-sdk/src/action.rs:171", "crates/forge-app/src/hook/runtime/mod.rs:307", "crates/forge-model/src/units.rs:190"],
  "Seven implementations; files::Tree::rel_of answers None for a path outside the unit or absolute, UnitData::relative and the SDK's in_unit keep the path.",
  "path.strip_prefix(&format!(\"{}/\", self.dir)).map_or_else(|| path.to_owned(), str::to_owned)  vs  path.strip_prefix(&format!(\"{dir}/\")).map(str::to_owned)",
  "drift", "dir 'pkg', path 'other/a.py': 'other/a.py' from relative, None from rel_of")
f("DUP", "paths-files", "repository path of a unit-relative path", FN + "tests.rs:243", [E + "mod.rs:188"],
  "test-edits rebuilds the repository path with its own closure.", "if request.unit.is_empty() { p.to_owned() } else { format!(\"{}/{p}\", request.unit) }", "smell")
f("DUP", "units-placement", "unit holding a path (deepest)", E + "mod.rs:292",
  ["crates/forge-model/src/units.rs:119", "crates/forge-tools/src/launch.rs:172", "crates/forge-app/src/hook/cache.rs:50", "crates/forge-tools/src/served.rs:153"],
  "Deepest-prefix unit lookup written again (forge-model's Units::of_path owns it).",
  "let deepest = self.units.iter().chain(&self.apart).filter(under).max_by_key(|u| u.len())?;", "drift")
f("DUP", "git-change-turn", "whether the run judges the whole project", E + "files.rs:72", [E + "mod.rs:131", K + "tree.rs:68"],
  "Three predicates for one question (change.is_none(), matches!(Coverage::Whole) twice).", "self.change.is_none()", "smell")
f("DUP", "git-change-turn", "changed files there now", E + "files.rs:110", [C + "change.rs:166", "crates/forge-sdk/src/action.rs:164"],
  "Recomputed from disk (is_file) instead of Change.existing, which the change records.", "self.changed.iter().filter(|p| self.exists(p)).cloned().collect()", "drift")
f("DUP", "paths-files", "ancestors of a path / nearest directory holding a file", F + "forbidden.rs:161",
  ["crates/forge-core/src/relpath.rs:74", F + "pair.rs:112", F + "related.rs:19", K + "tree.rs:142"],
  "Four hand-written walks up the directory tree; forge-core has relpath::ancestors.", "(1..parts.len()).map(|n| parts[..n].join(\"/\")).collect()", "smell")
f("DUP", "paths-files", "file name of a path", F + "sets.rs:17",
  [A + "tool.rs:189", K + "tree.rs:103", FN + "tests.rs:137", FN + "locks.rs:183", "crates/forge-guard/src/line/mod.rs:250", "crates/forge-packs/src/model/data.rs:261", "crates/forge-model/src/plan/scope.rs:140"],
  "No owner in forge-core::relpath; name_of exists here yet sibling modules inline rsplit('/').", "p.rsplit_once('/').map_or(p, |(_, n)| n)", "smell")
f("DUP", "paths-files", "path joined to a directory", K + "tree.rs:136", ["crates/forge-core/src/relpath.rs:84", FN + "locks.rs:187", K + "tree.rs:145"],
  "Hand `if d.is_empty() {x} else {format!(\"{d}/{x}\")}` where relpath::join is imported by sibling modules.", "if d.is_empty() { set.file.clone() } else { format!(\"{d}/{}\", set.file) }", "smell")
f("DUP", "tool-run", "launcher script running a tool's argv", E + "shell.rs:243",
  ["crates/forge-tools/src/provision.rs:591", "crates/forge-app/src/exec.rs:92"],
  "Three writers of the same '#!/bin/sh exec ... \"$@\"' launcher; forge-app writes atomically via forge_core::fs and re-implements quoting, this one writes non-atomically.",
  "let text = format!(\"#!/bin/sh\\nexec {} \\\"$@\\\"\\n\", forge_core::shell::join(argv));", "drift")
f("DUP", "notes-text-output", "shell quoting of a list of words", E + "shell.rs:168", ["crates/forge-core/src/shell.rs:14"],
  "quoted_list is forge_core::shell::join.", "items.into_iter().map(|i| quote(&i)).collect::<Vec<_>>().join(\" \")", "smell")
f("DUP", "tool-run", "an operation's resolved command line", E + "shell.rs:223", [A + "once.rs:69"],
  "{op:} builds the command line from argv+words; the run's message uses bound.invocation().display(): two renderings of one invocation.",
  "let words: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();", "drift")
f("DUP", "tool-run", "run failure as an ending (budget spent vs own timeout)", E + "shell.rs:59", [A + "once.rs:153"],
  "Same TimedOut-before-own-timeout => BudgetSpent rule in two executors.", "ExitStatus::TimedOut if timeout < own => Ended::Skipped(Skip::BudgetSpent(exec.policy.budget)),", "smell")
f("DUP", "tool-run", "timeout of one action cut to the budget", A + "once.rs:63", [E + "mod.rs:121"],
  "The timeout was already cut by Exec::timeout in perform; once.rs cuts it again with a second clock read, giving a zero timeout instead of Skip::BudgetSpent.",
  "timeout: Some(self.timeout.min(exec.deadline.saturating_duration_since(std::time::Instant::now()))),", "drift")
f("DUP", "tool-run", "files an action changed", A + "fix.rs:19", [E + "action.rs:225"],
  "fix re-implements action::changed inline.", ".filter(|(path, bytes)| std::fs::read(exec.root.join(path)).ok() != *bytes)", "smell")
f("DUP", "tool-run", "findings and keys filtered by a keep mask; exit cleared when all dropped", E + "action.rs:158", [A + "tool.rs:152", A + "tool.rs:84", E + "action.rs:166"],
  "Parallel retain over findings and keyed keys, and 'status = 0 when every finding was dropped', written twice.",
  "let mut it = keep.iter(); r.findings.retain(|_| *it.next().unwrap_or(&false));", "smell")
f("DUP", "documents-config", "first alternative of the first key path", E + "keys.rs:234", [O + "../ops.rs:35".replace("ops/../", ""), K + "require.rs:114"],
  "Assertion::first_key exists; keys.rs and require.rs inline the same split('|').", "a.keys.first().and_then(|k| self.setup.get(k.split('|').next().unwrap_or(k)))", "smell")
f("DUP", "documents-config", "capture of a pattern (first group else match, trimmed)", O + "versions.rs:35",
  [O + "entries.rs:77", K + "require.rs:122", "crates/forge-packs/src/model/role_config.rs:155"],
  "Same capture idiom four times.", "c.get(1).or_else(|| c.get(0)).map_or(t.clone(), |x| x.as_str().trim().to_owned())", "smell")
f("DUP", "documents-config", "texts of a value", K + "ops.rs:137", [K + "ops.rs:165", O + "requirements.rs:165"],
  "A value's texts are taken three ways: Object -> its keys (has_any), -> nothing (names_of), -> its JSON (fill).",
  "Value::Object(o) => o.keys().cloned().collect(),  vs  Value::Null | Value::Object(_) => Vec::new(),", "drift")
f("DUP", "notes-text-output", "JSON value as text", E + "keys.rs:166",
  [A + "tool.rs:234", "crates/forge-tools/src/sdk.rs:181", "crates/forge-apply/src/setup/edit.rs:135", "crates/forge-core/src/keypath.rs:11", E + "shell.rs:188", E + "pattern.rs:24", "crates/forge-tools/src/read/json.rs:28"],
  "keypath::text is the owner; local closures and scalar() re-do it with different number and null handling.", "Value::String(s) => s.clone(), other => other.to_string(),", "drift",
  "Value 3.0: keypath::text '3', as_text '3.0'")
f("DUP", "documents-config", "table/setting at a dotted path", E + "shell.rs:187", [K + "doc.rs:15", "crates/forge-core/src/keypath.rs"],
  "Dotted walk written twice beside the one key-path language.", "key.split('.').try_fold(s, |v, k| v.get(k))", "smell")
f("DUP", "documents-config", "whether a file holds a config place", K + "tree.rs:158", ["crates/forge-tools/src/config/mod.rs:79"],
  "keys `pick: first` re-implements the tool's config search (holds a table or always) over parsed docs.", "l.text.is_some() && (place.always || place.table.is_none() || l.doc.as_ref().is_some_and(|d| !d.is_null()))", "drift")
f("DUP", "documents-config", "text without comment-only lines", F + "sets.rs:94", [F + "sets.rs:122"],
  "Comment-line test written twice in one file.", "let t = l.trim_start(); prefixes.iter().any(|p| t.starts_with(p.as_str()))", "smell")
f("DUP", "units-placement", "whether a changed file's change counts (compare)", F + "immutable.rs:12", [F + "sets.rs:221"],
  "immutable's `same` closure is Sel::differs over texts.", "Some(l) => l.read(f, Some(was)) == l.read(f, Some(now)),", "smell")
f("DUP", "paths-files", "path template filled from a path", F + "related.rs:192", [F + "related.rs:34"],
  "files_via fills {file},{dir},{name},{stem} itself instead of template(); {module} missing there.", "&[(\"file\", rel.as_str()), (\"dir\", dir_of(&rel)), (\"name\", name_of(&rel)), (\"stem\", stem_of(&rel))]", "drift")
f("DUP", "report-status", "finding at a path and line", E + "files.rs:219", [E + "mod.rs:361", E + "keys.rs:239", E + "keys.rs:223"],
  "Location::line/file choice re-done instead of finding_at.", "(Some(p), Some(l)) => f.at(Location::line(tree.repo(&p), l)),", "smell")
f("DUP", "notes-text-output", "list shortened for the reader", F + "sets.rs:230",
  [C + "settle.rs:216", "crates/forge-model/src/plan.rs:161", "crates/forge-extensions/src/docs/mentions.rs:113", "crates/forge-app/src/hook/decide/events.rs:104"],
  "Five 'and N more' truncations with different counts and wording.", "let mut s = items.iter().take(3)...; s.push_str(&format!(\" and {} more\", items.len() - 3));", "smell")
f("DUP", "notes-text-output", "regex escaping of a text", E + "pattern.rs:52", [K + "doc.rs:51"],
  "Hand-written escaper beside fancy_regex::escape.", "if \"\\\\.+*?()|[]{}^$#&-~\".contains(c) { out.push('\\\\'); }", "smell")
f("DUP", "notes-text-output", "scalar value as text", E + "pattern.rs:24", ["crates/forge-tools/src/read/json.rs:28"],
  "Identical function in forge-tools.", "Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()),", "smell")
f("DUP", "documents-config", "whether a value reads as on", K + "doc.rs:38", ["crates/forge-extensions/src/python/pytest_settings/file.rs:75"],
  "Same truthy word list in an extension.", "matches!(s.trim().to_lowercase().as_str(), \"true\" | \"1\" | \"yes\" | \"on\")", "smell")
f("DUP", "notes-text-output", "excerpt of a process output", A + "check.rs:15", ["crates/forge-core/src/failure.rs:11"],
  "Two policies for 'what a process printed' (first N lines vs last 5, '(it printed nothing)' vs 'it printed nothing').", "if kept.is_empty() { \"(it printed nothing)\".to_owned() }", "smell")
f("DUP", "paths-files", "scratch work directory of a call", A + "tool.rs:95", [A + "code.rs:140", "crates/forge-tools/src/sdk.rs:74"],
  "Three name schemes for calls/ directories.", "let name = format!(\"{owner}-{}-{}-{}\", job.unit.dir.replace('/', \"-\"), call.tool, call.op);", "smell")
f("DUP", "tool-resolution-provision", "resolution of an action's declared tools", A + "code.rs:79", [A + "code.rs:121"],
  "Each declared tool is resolved twice per call (request slots, then the SDK port), ToolId re-parsed from strings.", ".filter_map(|t| ToolId::parse(t).ok()).filter_map(|t| exec.tools.resolve(&job.unit.dir, &t).ok())", "smell")
f("DUP", "tool-run", "shared memo of a per-run result", E + "mod.rs:94", [E + "mod.rs:85"],
  "outcome() and performed() are the same lock+OnceLock body over two maps.", "let mut map = self.performed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);", "smell")
f("DUP", "project-facts", "language of a file", FN + "tests.rs:136", ["crates/forge-model/src/plan/scope.rs:140"],
  "First language whose globs match the name, decided outside the model.", ".filter(|(_, l)| l.files.is_match(name)).find_map(|(id, _)| self.rules.get(id.as_str()))", "drift")
f("DUP", "pack-data", "release cooldown", E + "keys.rs:31",
  ["packs/supply-chain/rules/new-npm-dep-exists.yaml:6", "packs/supply-chain/rules/new-pypi-dep-exists.yaml:6", "packs/python/uv/rules/exclude-newer.yaml:16"],
  "The cooldown is an engine constant for `at_least: cooldown` and pack data (cooldown_seconds: 259200) for new-deps; nothing keeps them equal.", "const COOLDOWN_SECONDS: u64 = 3 * 86_400;", "drift")
f("DUP", "documents-config", "duration units in seconds", O + "requirements.rs:29", ["crates/forge-packs/src/model/keys.rs:143", O + "requirements.rs:16"],
  "Seconds per unit written three times in one file and again in DurationUnit::seconds.", "\"d\" => 86_400.0, _ => 604_800.0,", "smell")
# ---------------------------------------------------------------- DR1 / parse at load
f("DR1", "documents-config", "key paths of keys assertions", K + "ops.rs:97", [E + "keys.rs:64", O + "requirements.rs:144", K + "ops.rs:133"],
  "Key paths stay strings in the Catalog and are parsed per run; keys::run refuses a bad one (DoesNotCompile) while ops::paths, has_any and set_names drop it silently.",
  "keys.iter().filter_map(|k| KeyPath::parse(k).ok()).collect()", "drift", "coverage-by-prefix with by: ['a..b'] (unparsable): no entries covered, every base entry reported")
f("DR1", "documents-config", "data entry <data>.<key>", E + "action.rs:204", ["crates/forge-packs/src/load/mod.rs:169", "crates/forge-packs/src/model/tool_reader.rs:589"],
  "The loader validates `<data>.<key>` into (DataName, key) and throws it away; Reader.keep / WrittenFrom::Data stay String and are re-split at run time.", "let (name, key) = entry.split_once('.').unwrap_or((entry, \"\"));", "smell")
f("DR1", "paths-files", "glob list prefixes", F + "sets.rs:40", [C + "run/jobs.rs:274"],
  "'!', '@role' and '/anchor' are parsed on every job; FilePatterns parse anchors at load.", "let (exclude, p) = match p.strip_prefix('!') {", "smell")
f("DR1", "other", "grep patterns", E + "pattern.rs:68", [],
  "Patterns (and per-record renderings) compiled on every job; a pattern that does not compile is found at run time (Skip::DoesNotCompile) rather than at load.", "out.push(Compiled { regex: compile(p, g.ignore_case)?, says: None, record: None, unless: None });", "smell")
# ---------------------------------------------------------------- ERR
f("ERR", "tool-run", "files an action rewrote put back", E + "action.rs:238", [],
  "A failed restore is swallowed; and a file the action created (before None) is listed as restored but left in place.", "let _ = std::fs::write(root.join(path), b);", "smell")
f("ERR", "tool-run", "files a reader's operation gets", A + "tool.rs:190", [],
  "An invalid `names`/`cannot` glob becomes an empty Globs: with names set, every file is dropped and the run reads nothing.", "let globs = |pats: &[String]| Globs::new(pats, Dialect::FILES).unwrap_or_default();", "smell")
f("ERR", "git-change-turn", "git attribute values / ignored paths", E + "files.rs:167", [E + "files.rs:156"],
  "A failing git check-attr chunk is skipped; a failing check-ignore reads as 'not ignored'.", "let Ok(bytes) = git.run(&args) else { continue };", "smell")
f("ERR", "sdk", "action request scratch directory", A + "code.rs:146", [],
  "create_dir_all error swallowed.", "let _ = std::fs::create_dir_all(&tmp);", "smell")
f("ERR", "other", "pattern driver file reading", E + "pattern.rs:173", [E + "astgrep.rs:147"],
  "An unreadable judged file is silently not judged (no note).", "std::fs::read(path).ok().filter(|b| !super::is_binary(b))", "smell")
# ---------------------------------------------------------------- DR3/DR4/DR5/INV4/LIT/SIZE/VIS/NAME/DOC
f("DR3", "guard-commands", "what the data says of an install", E + "records.rs:174", [E + "records.rs:194"],
  "Kinds of install messages are string keys ('requirements','sync','packages','instead','option') into a map instead of a typed table.", "says(i, \"requirements\", command, &[])", "smell")
f("DR3", "units-placement", "files enforcement in the full report", E + "files.rs:192", [],
  "Inline branch on the form for whole-project runs.", "if exec.whole() && !matches!(check.form, FilesForm::Forbidden(_)) {", "smell")
f("DR4", "documents-config", "present requirement", O + "requirements.rs:127", [K + "require.rs:73"],
  "Presence enum turned into `required: bool`.", "ops::presence(a, *p == Presence::Required, doc, l)", "smell")
f("DR5", "documents-config", "setup action's value of each key", E + "keys.rs:174", [],
  "Catch-all arm over SetupStep kinds.", "_ => BTreeMap::new(),", "smell")
f("DR5", "other", "ratchet direction", E + "pattern.rs:217", [],
  "Forbid arm that cannot be there (ratchet only runs for NoIncrease/NoDecrease).", "PatternMode::Forbid => false,", "smell")
f("INV4", "pack-data", "lock-sync operations", FN + "locks.rs:22", [],
  "Tool operation names hard-coded in an engine crate.", "const CHECK_OP: &str = \"lock-check\";", "smell")
f("INV4", "ecosystems", "module root of an unresolved import", A + "tool.rs:144", [],
  "Python's dotted module syntax in the engine.", "let root = module.split('.').next().unwrap_or(&module);", "smell")
f("INV4", "other", "block text without formatting", FN + "tests.rs:89", [],
  "Language punctuation rules (semicolons, quotes, trailing commas) in engine code.", "t.replace(';', \"\").replace('\\'', \"\\\"\").replace(\",)\", \")\")", "smell")
f("INV4", "other", "linked grammars", E + "astgrep.rs:19", [],
  "Language names in an engine crate.", "const LINKED: [SupportLang; 4] = [SupportLang::Python, SupportLang::Tsx, SupportLang::TypeScript, SupportLang::Yaml];", "smell")
f("LIT", "notes-text-output", "advice texts of test-edits", FN + "tests.rs:264", [],
  "Agent-facing advice paragraphs as literals in engine code.", "\"These tests existed before this turn and were changed without approval. Restore them. ...\"", "smell")
f("LIT", "git-change-turn", "git check-attr batch size", E + "files.rs:163", [], "Bare 200.", "for chunk in paths.chunks(200) {", "smell")
f("LIT", "ecosystems", "lock-updated dependencies shown", FN + "locks.rs:164", [], "Bare 5.", "missing.iter().take(5)", "smell")
f("LIT", "other", "support block name length", FN + "tests.rs:182", [], "Bare 40.", "h.text.chars().take(40).collect()", "smell")
f("LIT", "documents-config", "partial version newest part", O + "versions.rs:68", [], "Bare 9999 standing for 'newest of its line'.", "c.get(i).map_or(\"9999\", |x| x.as_str())", "smell")
f("DR6", "tool-run", "clock reads in the executors", E + "mod.rs:117", [A + "once.rs:63"],
  "Instant::now read in a library crate (DR6 names the clock); not listed in clippy.toml so the lint does not catch it.", "self.deadline.checked_duration_since(std::time::Instant::now())", "smell")
f("DR6", "git-change-turn", "git commands outside the Git port", E + "files.rs:156", [E + "files.rs:165"],
  "Raw git argument vectors built in forge-check rather than port operations of GitRepo.", "self.git().run(&[\"check-ignore\", \"-q\", \"--no-index\", \"--\", &self.repo(rel)])", "smell")
f("DR8", "documents-config", "top-level YAML blocks kept by key", A + "tool.rs:253", [],
  "A project's YAML parsed by line scanning in engine code.", "let top = !line.starts_with([' ', '\\t', '#', '\\n', '\\r']) && !line.trim().is_empty();", "smell")
f("SIZE", "sdk", "action request of a function or extension", A + "code.rs:98", [], "85 code lines, nested closures.", "fn request(", "smell")
f("SIZE", "tool-run", "shell action run", E + "shell.rs:31", [], "73 code lines.", "pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, script: Script<'_>, budget: Budget<'_>) -> Performed {", "smell")
f("SIZE", "servers", "forbid-with-where matches", E + "astgrep.rs:136", [], "66 code lines.", "fn typed(", "smell")
f("SIZE", "tool-run", "tool operation run for an action", A + "tool.rs:21", [], "64 code lines.", "pub(super) fn tool_op(", "smell")
f("VIS", "documents-config", "keys doc helpers", K + "doc.rs:10", [K + "ops.rs:65", K + "ops.rs:150"],
  "pub(crate) on helpers used only inside exec::keys.", "pub(crate) fn table<'v>(", "smell")
f("NAME", "tool-run", "shell exit by signal", E + "shell.rs:92", [],
  "A signalled process is reported as 'exited {status}'.", "ExitStatus::Exited(status) | ExitStatus::Signalled(status) => ... \"the shell command exited {status}\"", "smell")
f("NAME", "other", "four types named Hit, two named Tree, two Entry, two Check", E + "astgrep.rs:61",
  [K + "ops.rs:56", FN + "tests.rs:100", E + "files.rs:25", K + "tree.rs:60", F + "sets.rs:23", O + "entries.rs:15"],
  "Same names for unrelated types in sibling modules (plus forge_tools::read::Hit imported in once.rs).", "pub(crate) struct Hit {", "smell")
f("DOC", "tool-run", "files an action rewrote put back", E + "action.rs:232", [],
  "Doc says every changed file is put back; a file that did not exist before is left in place.", "/// Puts back every file an action changed; the paths it put back (08.35).", "smell")

with open(f"{BASE}/p1/p05.findings.jsonl", "w") as out:
    for x in OUT:
        out.write(json.dumps(x, ensure_ascii=False) + "\n")
print(len(OUT))
