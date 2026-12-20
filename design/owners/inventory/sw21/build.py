import json
C=[]
def f(code,family,concept,impls,what,evidence,severity,input=""):
    C.append(dict(code=code,family=family,concept=concept,at=impls[0],others=impls[1:],implementations=impls,what=what,evidence=evidence,severity=severity,input=input,verdict="confirmed",gap="G1"))

f("DUP","documents-config","format of a file by its name",
 ["crates/forge-packs/src/model/values.rs:315","crates/forge-packs/src/model/tool_config.rs:40","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-check/src/exec/files/sets.rs:254","crates/forge-packs/src/load/cond.rs:322","packs/code/data/config-formats.yaml:3"],
 "Three answers to 'what format is this file by its name': DataFormat::from_extension (`.json` strict Json, no json5), DialectKind::of_file (`.json`/`.jsonc` one JSONC dialect, no ini), and the config-formats pack data (`*.json: jsonc`, `*.json5: jsonc`) read by keys rules (format_of). Key conditions use from_extension, so they read `.json` strictly; files key_value patches Json->Jsonc locally.",
 "cond.rs:322 `k.format.or_else(|| DataFormat::from_extension(&file))`; values.rs:319 `\"json\" => DataFormat::Json`; sets.rs:256 `DataFormat::Json => DataFormat::Jsonc`; config-formats.yaml `\"*.json\": jsonc`",
 "defect","a key condition on `tsconfig.json` holding a `//` comment: the condition fails to parse it (strict JSON), while a keys rule on the same file reads it (jsonc from the data)")

f("DUP","pack-data","pack regular expression compiled at load",
 ["crates/forge-packs/src/model/values.rs:18","crates/forge-packs/src/model/command.rs:46","crates/forge-packs/src/model/guard.rs:49"],
 "Spec 03.61: every pack regular expression, command matchers included, is fancy-regex (look-around, backreferences). Pattern uses fancy_regex, but command models' `spec` (command.rs pattern -> regex::Regex) and guard arg patterns / last_arg / arg_regex (guard.rs regex(), `(?s)` prepended) compile with the `regex` crate. The same text compiles in one field and is refused in another, and `.` matches newlines only in guard patterns.",
 "values.rs:18 `pub struct Pattern(fancy_regex::Regex)`; command.rs:12 `use regex::Regex;` command.rs:48 `Regex::new(&s)`; guard.rs:50 `Regex::new(&format!(\"(?s){pattern}\"))`",
 "defect","a command matcher arg pattern `/^(?!-).*/` (look-ahead) is refused at load, while the same regex in a grep pattern loads")

f("DUP","packs-loading-model","placeholders of a `{name}` template",
 ["crates/forge-core/src/template.rs:45","crates/forge-packs/src/model/values.rs:240"],
 "forge_core::template is declared the one reading of `{name}`; forge-packs has its own scanner. They differ on `{{...}}` spans: core treats `{{files}}` as literal text, packs reports a placeholder `files`. Load (checks.rs:235 files_action, :117 companion, :174 fields_named, :275 `{op:}`, enforce.rs:92) uses the packs copy, run time (shell expand, ops fill) the core one.",
 "values.rs:245 `match after.find(['}', '{', ' ', '\\n', '\\t'])` with no `{{` skip; template.rs:21 `if template[s..].starts_with(\"{{\") { ... continue; }`",
 "defect","a shell action `run.sh {{files}}`: load decides the action receives files (files_action), the run leaves `{{files}}` literal and passes no files")

f("DUP","conditions-plan","lowest version a range allows",
 ["crates/forge-core/src/version.rs:117","crates/forge-check/src/exec/keys/ops/versions.rs:16","crates/forge-model/src/deps.rs:340","crates/forge-sdk/src/version.rs:30"],
 "The lowest version of a range is VersionRange::lowest; version-at-least wraps it and drops 0.0.0, the dependency facts (model deps lowest, sdk npm_lowest) keep it. Same range, two answers.",
 "versions.rs:17 `.lowest().filter(|v| v.to_string() != \"0.0.0\")`; deps.rs:342 `Declared::Range(r) => r.lowest().map_or(DepVersion::Unreadable, DepVersion::Known)`",
 "drift","range `>=0.0.0`: version-at-least reads no lower version (None); a dependency declared `>=0.0.0` has version 0.0.0")

f("DUP","project-facts","dependency version known or unreadable",
 ["crates/forge-model/src/deps.rs:21","crates/forge-sdk/src/version.rs:12","crates/forge-model/src/ports.rs:193","crates/forge-sdk/src/ecosystem.rs:210"],
 "Two `DepVersion` enums with the same variants under different names (Known/Unreadable in forge-model, Known/Unknown in forge-sdk), each with an identical `satisfies` and a Display, plus model ports::Declared (Range/Exact/Unreadable); sdk/ecosystem.rs converts between them. Display differs: model says `an unreadable version`, sdk `unknown`.",
 "deps.rs:30 and version.rs:35 both `DepVersion::Known(v) => range.contains(v, Prerelease::Included), ... => true`; deps.rs:43 `\"an unreadable version\"` vs version.rs:48 `\"unknown\"`",
 "drift")

f("DUP","notes-text-output","Forge output types mirrored in the SDK",
 ["crates/forge-core/src/output.rs:17","crates/forge-sdk/src/action.rs:27","crates/forge-packs/src/model/items.rs:126","crates/forge-core/src/output.rs:191","crates/forge-sdk/src/action.rs:487","crates/forge-sdk/src/action.rs:503","crates/forge-tools/src/sdk.rs:219","crates/forge-tools/src/sdk.rs:157","crates/forge-check/src/exec/action/code.rs:171","crates/forge-check/src/exec/mod.rs:372"],
 "Severity exists three times (core output, sdk action, packs items with AdviceInTurn) and NoteKind twice (core, sdk) with the same variants; five hand-written match converters map them both ways (sdk From, tools sdk_note and severity, check code.rs). Pack-code crates depend on forge-core too, so the SDK copies are not needed for the boundary. A variant added to core NoteKind fails to compile in two converters but has no SDK counterpart by design check.",
 "action.rs:503 `NoteKind::MissingTool => output::NoteKind::MissingTool, ...`; tools/sdk.rs:221 `NoteKind::MissingTool => sdk::NoteKind::MissingTool, ...`",
 "drift")

f("DUP","tool-run","codes a tool run keeps",
 ["crates/forge-check/src/exec/mod.rs:301","crates/forge-tools/src/ops.rs:230"],
 "Two `Codes` enums (Every | Only(BTreeSet) in forge-check, Every | Only(Vec) in forge-tools), each with its own `keeps(code)`; same question, same answer today, no shared type.",
 "check exec/mod.rs:314 `Codes::Only(codes) => code.is_some_and(|c| codes.contains(c))`; tools ops.rs:242 `Codes::Only(codes) => code.is_some_and(|c| codes.iter().any(|k| k == c))`",
 "drift")

f("DUP","paths-files","identifier segment `[a-z][a-z0-9-]*`",
 ["crates/forge-core/src/ids.rs:93","crates/forge-packs/src/ids.rs:55","crates/forge-core/src/ids.rs:131","crates/forge-packs/src/ids.rs:62"],
 "is_segment is copied byte for byte in forge-core ids and forge-packs ids, each behind its own id macro (id_type with IdError, name_type with NameError).",
 "both: `!b.is_empty() && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')`",
 "drift")

f("DUP","packs-loading-model","one value or a list read as the list",
 ["crates/forge-packs/src/wire/mod.rs:38","crates/forge-packs/src/wire/mod.rs:54","crates/forge-packs/src/model/role_config.rs:187","crates/forge-packs/src/model/data.rs:154","crates/forge-sdk/src/types.rs:20"],
 "OneOrMany is declared in forge-packs wire and again in forge-sdk; its deserialize helper `one_or_many` is written three times in forge-packs. They differ on null: data.rs reads `~` as an empty list, wire and role_config refuse it.",
 "data.rs:155 `Option::<OneOrMany<String>>::deserialize(d).map(|o| o.map(OneOrMany::into_vec).unwrap_or_default())`; role_config.rs:188 `OneOrMany::deserialize(d).map(OneOrMany::into_vec)`",
 "drift","`unless: ~` in a data file loads (empty); a null role-config list field is refused")

f("DUP","packs-loading-model","marker field read as a bool",
 ["crates/forge-packs/src/wire/mod.rs:60","crates/forge-packs/src/model/tool_reader.rs:18","crates/forge-packs/src/model/command.rs:38"],
 "`flag` (tool_reader) is a byte copy of wire::marker; command.rs has a third `marker` that accepts null as absent where the other two refuse it.",
 "tool_reader.rs:19 `True::deserialize(d).map(|_| true)` == wire/mod.rs:61; command.rs:39 `Option::<True>::deserialize(d).map(|t| t.is_some())`",
 "drift","a marker written `x: ~` loads as false in a command model and is refused in a reader or wire item")

f("DUP","packs-loading-model","pack regex deserialised into a Pattern",
 ["crates/forge-packs/src/model/values.rs:51","crates/forge-packs/src/model/tool_reader.rs:23","crates/forge-packs/src/model/tool_reader.rs:28","crates/forge-packs/src/model/tool_reader.rs:33"],
 "Pattern implements Deserialize; `pattern`, `patterns` and `pattern_opt` deserialize_with helpers repeat that body for Pattern, Vec<Pattern> and Option<Pattern>, which the impl already covers (11 + 1 + 2 fields use them).",
 "values.rs:52 and tool_reader.rs:24 both `Pattern::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)`",
 "smell")

f("DUP","packs-loading-model","list of file globs deserialised",
 ["crates/forge-packs/src/model/files.rs:97","crates/forge-packs/src/model/data.rs:53"],
 "Matching's Deserialize and data.rs `globs` compile a string list into FILES-dialect globs with the same body; one yields Matching, the other Vec<Glob>.",
 "both `Vec::<String>::deserialize(d)?.iter().map(|g| Glob::new(g, Dialect::FILES).map_err(serde::de::Error::custom))`",
 "smell")

f("DUP","state-cache","text of a file at the change's base",
 ["crates/forge-check/src/change.rs:184","crates/forge-check/src/exec/files.rs:86","crates/forge-check/src/functions/mod.rs:109","crates/forge-extensions/src/support/mod.rs:149","crates/forge-sdk/src/action.rs:154"],
 "Coverage::text_at_base (an unchanged file: its text now), engine functions' Moments::base (an unchanged file: None; joins base_copies with the path untrimmed) and extensions' Call::before (an unchanged file: its text now) answer the same question; Change::base_copy trims a leading `/`, Moments::base does not. Moments::existed also re-does Coverage::existed.",
 "functions/mod.rs:109 `c.in_base.iter().any(|p| p == path).then(|| read(&c.base_copies.join(path)))`; change.rs:188 `Some(c) if c.is_changed(path) => ..., _ => text(&root.join(path))`; action.rs:153 `self.base_copies.join(path.trim_start_matches('/'))`",
 "drift","an unchanged file `a.py` in a change: Moments::base gives None, Coverage::text_at_base and Call::before give its text; a path `/x` outside the repo: Moments::base reads `/x` itself, base_copy reads `<copies>/x`")

f("DUP","paths-files","text of a file read lossily, absent as None",
 ["crates/forge-check/src/change.rs:147","crates/forge-check/src/functions/mod.rs:129","crates/forge-ecosystems/src/lsp.rs:254","crates/forge-sdk/src/files.rs:55","crates/forge-model/src/files.rs:186"],
 "Three byte-identical `std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())` helpers (change::text, functions::read, ecosystems read_text). The SDK's FileView::read_text, which extensions read through, uses read_to_string instead: a file that is not UTF-8 is an error for pack code and text for the engine.",
 "change.rs:148 == functions/mod.rs:130 == lsp.rs:255; sdk files.rs:57 `match std::fs::read_to_string(&path)`",
 "drift","a Latin-1 encoded file: engine functions read it lossily; an extension reading it through FileView gets SdkError::Io (InvalidData)")

f("DUP","paths-files","missing file read as None",
 ["crates/forge-app/src/project.rs:252","crates/forge-capabilities/src/store.rs:128","crates/forge-sdk/src/files.rs:55"],
 "Read-a-file-NotFound-is-None is written three times with three error types.",
 "project.rs:253 and store.rs:129 `Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None)`",
 "smell")

f("DUP","paths-files","directory of a repository path",
 ["crates/forge-core/src/relpath.rs:69","crates/forge-check/src/catalogue.rs:67","crates/forge-check/src/exec/action/tool.rs:111","crates/forge-check/src/exec/keys/tree.rs:152","crates/forge-tools/src/config/mod.rs:49","crates/forge-apply/src/desired/tools.rs:109","crates/forge-apply/src/setup/propose.rs:117"],
 "relpath::dir_of is the owner; forge-check catalogue has a public dir_of that does not trim a trailing `/` (used by forge-app catalogue and hook catalogues), and five more sites inline `rsplit_once('/').map_or(\"\", ...)`.",
 "relpath.rs:70 `path.trim_end_matches('/').rsplit_once('/')`; catalogue.rs:68 `path.rsplit_once('/').map_or(\"\", |(d, _)| d)`",
 "drift","`docs/api/`: relpath::dir_of gives `docs`, catalogue::dir_of gives `docs/api`")

f("DUP","paths-files","repository path joined from a directory and a name",
 ["crates/forge-core/src/relpath.rs:84","crates/forge-model/src/files.rs:220","crates/forge-tools/src/config/mod.rs:37","crates/forge-apply/src/setup/mod.rs:103","crates/forge-check/src/exec/mod.rs:188"],
 "Five joins of a directory and a relative path. relpath::join drops empty and `.` segments; model files::join and tools config join only special-case empties; setup join and UnitData::repo_path special-case only an empty directory.",
 "relpath.rs:85 `.filter(|s| !s.is_empty() && *s != \".\")`; setup/mod.rs:104 `if dir.is_empty() { rel.to_owned() } else { format!(\"{dir}/{rel}\") }`",
 "drift","join(`pkg`, `./a.py`): relpath gives `pkg/a.py`, model/tools/setup give `pkg/./a.py`; join(`pkg`, ``): setup gives `pkg/`")

f("DUP","units-placement","unit-relative path of a repository path",
 ["crates/forge-check/src/exec/mod.rs:180","crates/forge-check/src/exec/files.rs:52","crates/forge-sdk/src/action.rs:171","crates/forge-check/src/run/jobs.rs:275","crates/forge-check/src/exec/action/once.rs:39","crates/forge-check/src/exec/keys/tree.rs:97","crates/forge-model/src/units.rs:84"],
 "UnitData::relative (outside: unchanged), Tree::rel_of (outside: None), Change::in_unit's closure, jobs.rs and once.rs inline strip_prefix(format!(\"{dir}/\")), keys Tree::in_unit; the reverse is Unit::path_of (model join) and UnitData::repo_path.",
 "exec/mod.rs:184 `path.strip_prefix(&format!(\"{}/\", self.dir)).map_or_else(|| path.to_owned(), ...)`; files.rs:59 `path.strip_prefix(&format!(\"{dir}/\")).map(str::to_owned)`",
 "drift","path `other/x.py` outside unit `pkg`: UnitData::relative gives `other/x.py`, Tree::rel_of gives None")

f("DUP","paths-files","ancestor directories of a path",
 ["crates/forge-core/src/relpath.rs:74","crates/forge-model/src/units.rs:242","crates/forge-check/src/exec/files/forbidden.rs:161"],
 "Three ancestor walks over the same `/`-separated path with different members and order.",
 "relpath.rs:74 yields dir itself then parents then \"\"; units.rs:243 `dir.match_indices('/')...rev().chain(once(\"\"))`; forbidden.rs:163 `(1..parts.len()).map(|n| parts[..n].join(\"/\"))`",
 "drift","`a/b/c`: relpath gives a/b/c, a/b, a, \"\"; units gives a/b, a, \"\"; forbidden gives a, a/b")

f("DUP","paths-files","last segment of a pack or item id",
 ["crates/forge-core/src/ids.rs:202","crates/forge-app/src/hook/decide/norms.rs:9","crates/forge-app/src/report/text.rs:176","crates/forge-app/src/apply/tour.rs:158"],
 "Ids have `last()`/`stem()`; three forge-app sites take the id as text and redo `rsplit('/').next()`.",
 "norms.rs:10 `pack.rsplit('/').next().unwrap_or(pack)`; tour.rs:158 `setup.as_str().rsplit('/').next()`",
 "smell")

f("DUP","paths-files","absolute path of a path written in a command or tool call",
 ["crates/forge-app/src/hook/decide/pre.rs:41","crates/forge-guard/src/context.rs:74","crates/forge-app/src/hook/decide/events.rs:169"],
 "pre.rs absolute and guard Context::absolute are the same body (relpath::resolve with cwd and home, else normalised cwd join); events::absolute_path is the fallback written a third time.",
 "pre.rs:42 `forge_core::relpath::resolve(written, Some(&ctx.scope.cwd), home).unwrap_or_else(|| super::events::absolute_path(ctx, written))`; context.rs:75 `forge_core::relpath::resolve(path, Some(self.cwd), self.home).unwrap_or_else(|| normalize_lexically(&self.cwd.join(path)))`",
 "drift")

f("DUP","tool-resolution-provision","first executable of a name on the search path",
 ["crates/forge-core/src/world/env.rs:128","crates/forge-tools/src/runner.rs:36","crates/forge-app/src/exec.rs:112","crates/forge-core/src/fs.rs:58","crates/forge-app/src/exec.rs:123","crates/forge-guard/src/context.rs:30"],
 "Env::find_executable, SearchPath::find and forge-app exec on_path each scan PATH; is_executable (core fs) is copied in forge-app exec.rs and guard's Surroundings default. find refuses a name with `/`, find_executable does not; on_path also skips Forge's launch root.",
 "app exec.rs:124 and guard context.rs:32 both `std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)` == core fs.rs:59; runner.rs:37 `if name.contains('/') { return None; }`",
 "drift","name `bin/tool`: SearchPath::find gives None, Env::find_executable joins it to every PATH dir")

f("DUP","tool-run","`path:line[:col] message` location form of tool output",
 ["crates/forge-check/src/exec/shell.rs:107","crates/forge-tools/src/read/diagnostics.rs:13"],
 "Spec 04.74 (shell actions) and 06.80 (operations without a reader) name the same form; two regexes read it differently: the tools one requires a dot in the path and no spaces.",
 "shell.rs:110 `^(?P<path>[^:\\s][^:]*?):(?P<line>[0-9]+)...`; diagnostics.rs:16 `^(?P<path>[^\\s:]+\\.[^\\s:]+):(?P<line>[0-9]+)...`",
 "drift","`Makefile:12: missing tab`: a shell action reads a finding at Makefile line 12; an operation without a reader reads no location")

f("DUP","documents-config","JSON scalar as text",
 ["crates/forge-check/src/exec/pattern.rs:24","crates/forge-tools/src/read/json.rs:26","crates/forge-core/src/keypath.rs:11"],
 "pattern::scalar and read::json::text are byte copies (string, number, bool as text; else None); forge_core::keypath::text is a third text-of-a-value.",
 "pattern.rs:25 == json.rs:27 `Value::String(s) => Some(s.clone()), Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()), _ => None`",
 "smell")

f("DUP","servers","JSON value as a list",
 ["crates/forge-sdk/src/lsp.rs:356","crates/forge-ecosystems/src/lsp.rs:307"],
 "ecosystems as_array is a byte copy of the SDK's public lsp::list, in a crate that already imports from forge_sdk::lsp.",
 "both `Value::Array(a) => a.clone(), Value::Null => Vec::new(), other => vec![other.clone()]`",
 "smell")

f("DUP","notes-text-output","whole-word occurrence of a name in a text",
 ["crates/forge-check/src/exec/files/related.rs:44","crates/forge-extensions/src/support/text.rs:20","crates/forge-extensions/src/support/text.rs:6","crates/forge-ecosystems/src/lsp.rs:264"],
 "Word boundaries are defined three times: related-files has_word (alnum and `_`), extensions text (alnum, `_`, `$`), ecosystems is_word (`$` by flag).",
 "related.rs:45 `|c: char| c.is_ascii_alphanumeric() || c == '_'`; text.rs:7 `c.is_ascii_alphanumeric() || c == '_' || c == '$'`",
 "drift","name `foo` in text `$foo`: related-files finds the word, extensions do not")

f("DUP","notes-text-output","line number of a byte offset",
 ["crates/forge-check/src/exec/keys/doc.rs:69","crates/forge-extensions/src/typescript/public_api.rs:292","crates/forge-extensions/src/python/alembic/fk_index.rs:37","crates/forge-ecosystems/src/lsp.rs:206","crates/forge-check/src/exec/records.rs:55"],
 "Five offset-to-line computations by counting newlines, some 0-based (public_api, lsp), some 1-based (doc.rs +1, fk_index via line_no), records via a table.",
 "doc.rs:69 `text[..at].matches('\\n').count() + 1`; public_api.rs:293 `text[..index].matches('\\n').count()`",
 "smell")

f("DUP","tool-run","quoted list of words for a shell",
 ["crates/forge-core/src/shell.rs:14","crates/forge-check/src/exec/shell.rs:168","crates/forge-app/src/activate.rs:171","crates/forge-app/src/exec.rs:93","crates/forge-app/src/servers.rs:441"],
 "forge_core::shell::{quote, join} own shell quoting; shell.rs quoted_list re-does join; activate.rs quoted, exec.rs's quoted closure always single-quote; servers.rs shell_word has another safe set (no `%`).",
 "shell.rs:169 `items.into_iter().map(|i| quote(&i)).collect::<Vec<_>>().join(\" \")` == core shell.rs:15; exec.rs:93 `|s: &str| format!(\"'{}'\", s.replace('\\'', r\"'\\''\"))`",
 "drift","word `50%`: core quote leaves it bare, servers.rs shell_word quotes it")

f("DUP","notes-text-output","JSON string literal of a text",
 ["crates/forge-app/src/check.rs:427","crates/forge-extensions/src/typescript/test_runners/edit.rs:220"],
 "Two byte-identical `quoted` helpers.",
 "both `serde_json::to_string(s).unwrap_or_default()`",
 "smell")

f("DUP","documents-config","JSON pointer segment escaped and unescaped",
 ["crates/forge-packs/src/issues.rs:173","crates/forge-tools/src/config/mod.rs:353","crates/forge-packs/src/model/support.rs:544","crates/forge-tools/src/config/mod.rs:306","crates/forge-apply/src/setup/edit.rs:38"],
 "RFC 6901 escaping (`~0`, `~1`) is written twice and its decoding three times across forge-packs, forge-tools and forge-apply.",
 "support.rs:544, config/mod.rs:306, edit.rs:38 `p.split('/').skip(1).map(|s| s.replace(\"~1\", \"/\").replace(\"~0\", \"~\"))`; issues.rs:173 and config/mod.rs:353 `replace('~', \"~0\").replace('/', \"~1\")`",
 "smell")

f("DUP","documents-config","key path into a structured file",
 ["crates/forge-core/src/keypath.rs:56","crates/forge-packs/src/model/values.rs:259","crates/forge-apply/src/place.rs:112","crates/forge-packs/src/model/tool_config.rs:14"],
 "Three KeyPath types: core's parsed path (alternatives, wildcards), packs' string kept as written (parsed again at every use with KeyPath::parse(..).ok(), 9 sites), apply's segment list; tool_config splits dotted keys a fourth way.",
 "values.rs:259 `pub struct KeyPath(String);` (\"kept as written\"); keys/ops.rs:98 `keys.iter().filter_map(|k| KeyPath::parse(k).ok())`; tool_config.rs:19 `dotted.split('.').filter(|s| !s.is_empty())`",
 "drift")

f("DUP","tool-resolution-provision","whether a tool is configured in a unit",
 ["crates/forge-tools/src/config/mod.rs:113","crates/forge-app/src/wiring.rs:377","crates/forge-app/src/hook/runtime/planning.rs:252","crates/forge-check/src/tools.rs:104"],
 "Two ToolsConfigured structs (wiring.rs, planning.rs) implement the same port with the same `configured` and `project_configures` bodies; forge-check's ToolBench::configured asks the same question with arguments swapped and the opposite default for a tool it has no spec of.",
 "wiring.rs:378 `self.specs.get(tool).is_none_or(|s| ...configured(...))`; tools.rs:105 `self.spec(tool).is_some_and(|s| forge_tools::config::configured(s, self.root, unit))`",
 "drift","a tool id with no spec: activation's port answers configured (true), the check's ToolBench answers not configured (false)")

f("DUP","conditions-plan","`<data>.<key>` entry read",
 ["crates/forge-packs/src/load/mod.rs:169","crates/forge-check/src/exec/action.rs:204","crates/forge-tools/src/sdk.rs:199"],
 "The `<data>.<key>` split is parsed at load (validated), then again at run in forge-check and forge-tools with their own fallback (no `.`: whole name, key \"\").",
 "action.rs:205 and sdk.rs:200 `let (name, key) = entry.split_once('.').unwrap_or((entry, \"\"));`",
 "drift")

f("DUP","capabilities","whether a capability trigger listens to a hook call",
 ["crates/forge-capabilities/src/triggers.rs:221","crates/forge-app/src/hook/runtime/mod.rs:420"],
 "forge-app's runtime re-implements the private Trigger::listens_to as a closure to decide whether to compute capabilities.",
 "runtime/mod.rs:421 `t.event == call.event && (t.tools.is_empty() || call.tool.is_some_and(|x| t.tools.iter().any(|y| y == x)))` == triggers.rs:222",
 "drift")

f("DUP","documents-config","table a config location is within",
 ["crates/forge-packs/src/model/tool_config.rs:73","crates/forge-apply/src/desired/tools.rs:108"],
 "Within::table() exists; desired/tools.rs under re-matches Within inline.",
 "tools.rs:112 `Within::Table(t) => t, Within::File | Within::Section(_) => Vec::new()` == tool_config.rs:75",
 "smell")

f("DUP","servers","JSON template filled with values",
 ["crates/forge-tools/src/served.rs:247","crates/forge-services/src/types/config.rs:200","crates/forge-services/src/types/config.rs:230"],
 "Two recursive walkers fill `{name}` placeholders in a JSON value, each with its own lone-placeholder test, outside forge_core::template. served.rs turns a lone numeric value into a number and splices `{diagnostics}`; config.rs drops a key whose value is missing and splices list values.",
 "served.rs:250 `s.strip_prefix('{').and_then(|r| r.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))` == config.rs:231",
 "drift","template `{\"n\": \"{port}\"}` with port `8080`: served.rs gives number 8080, config.rs gives string \"8080\"")

f("DUP","servers","Lsp protocol wrapper methods",
 ["crates/forge-ecosystems/src/lsp.rs:60","crates/forge-sdk/src/lsp.rs:20","crates/forge-ecosystems/src/lsp.rs:83","crates/forge-sdk/src/lsp.rs:207"],
 "ecosystems::lsp::Lsp wraps forge_sdk::lsp::Lsp and forwards describe/alive/stop/show/is_open/served one by one; its `report` builds the textDocument/diagnostic request the SDK Lsp also builds.",
 "ecosystems lsp.rs:84 `self.request(\"textDocument/diagnostic\", json!({\"textDocument\": {\"uri\": uri(file)}}))`",
 "smell")

f("DUP","state-cache","identity of a file without reading it",
 ["crates/forge-model/src/memory.rs:20","crates/forge-tools/src/versions.rs:22","crates/forge-services/src/socket.rs:45"],
 "Two `Identity` types decide a file is unchanged from its metadata: model memory (size, mtime ns, ctime, inode, mode, racy-window hash check) and the tool version cache (path, size, mtime in seconds, of link and target); socket.rs has a third (dev, ino).",
 "versions.rs:33 `link.mtime()` (seconds) vs memory.rs:24 `modified_ns`",
 "drift","a tool binary replaced within the same second by one of the same size: the version cache keeps the old version; repository memory would see the change")

f("DUP","state-cache","short hash of a path",
 ["crates/forge-core/src/world/home.rs:33","crates/forge-services/src/socket.rs:22"],
 "RepoId::of_physical_path and socket address hash a path's bytes with SHA-256 and keep 8 bytes of hex, twice.",
 "both `Sha256::digest(path.as_os_str().as_encoded_bytes())` then `hex(&digest[..8])`",
 "smell")

f("DUP","servers","server place of a name",
 ["crates/forge-services/src/serve.rs:83","crates/forge-app/src/servers.rs:117"],
 "ServeWorld::place exists; forge-app servers.rs ensure_types builds Place::of with the same arguments inline.",
 "servers.rs:117 `Place::of(&self.world.home, self.root, &ServerName::Types, &self.world.env.tmpdir())` == serve.rs:84",
 "smell")

f("DUP","sdk","candidate about a whole file",
 ["crates/forge-check/src/functions/mod.rs:134","crates/forge-extensions/src/support/mod.rs:235"],
 "Engine functions (forge-check functions) and pack extensions (forge-extensions support::Call) answer to the same contract (08.56) with two helper layers: at_file, nowhere/candidate, failed, the change, read, base/before, existed, changed.",
 "functions/mod.rs:135 `Candidate { location: Location::File { file: file.to_owned() }, message, code: None, severity }`; support/mod.rs:236 `candidate(Location::File { file: file.to_owned() }, message, self.severity())`",
 "smell")

f("DUP","paths-files","path of a file URL",
 ["crates/forge-core/src/file_uri.rs:19","crates/forge-ecosystems/src/python/modules.rs:53","crates/forge-ecosystems/src/python/modules.rs:61"],
 "modules.rs strips `file://` and decodes `%XX` itself into a lossy String instead of forge_core::file_uri::path_of (bytes into an OsString).",
 "modules.rs:53 `.strip_prefix(\"file://\").map(unescape)`",
 "drift")

f("DUP","test-harness","load refusal assertions",
 ["crates/forge-cli/tests/refusals.rs:78","crates/forge-tests/src/state.rs:119","crates/forge-cli/tests/refusals.rs:94","crates/forge-tests/src/state.rs:127"],
 "refusals.rs Load copies forge-tests Project's load_errors/assert_loads/assert_refused/assert_refused_at/assert_refused_saying bodies (the predicates over file, pointer, message are identical).",
 "refusals.rs:97 and state.rs:130 `issues.iter().any(|i| i[\"file\"].as_str().is_some_and(|f| f.ends_with(file)) && i[\"message\"]...contains(message))`",
 "drift")

f("DUP","cli-composition","registry of the code this Forge is built with",
 ["crates/forge-cli/src/code.rs:7","crates/forge-cli/tests/refusals.rs:17"],
 "The registry composition (ecosystems, extensions, check, guard builtins) is copied into the refusals test; code added to code.rs does not reach those tests.",
 "refusals.rs:18-23 == code.rs:8-13 `forge_ecosystems::register(&mut registry); forge_extensions::register(&mut registry); forge_check::register(&mut registry); registry.builtins(forge_guard::builtins());`",
 "drift")

out={"modality":"names-and-bodies","candidates":C}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r2-1.json','w'),indent=1)
print(len(C))
