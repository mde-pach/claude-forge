import json
base='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
S="crates/forge-sdk/src/"; W="crates/forge-packs/src/wire/"
F=[]
def f(code,fam,concept,at,others,what,ev,sev,inp=""):
    F.append({"code":code,"family":fam,"concept":concept,"at":at,"others":others,"what":what,"evidence":ev,"severity":sev,"input":inp})

f("DUP","project-facts","dependency version of a text",S+"ecosystem.rs:250",["crates/forge-model/src/deps.rs:251","crates/forge-sdk/src/version.rs:22"],
 "A lock version is read by the lock-reader with DepVersion::coerce (exact semver first, so pre-releases are kept), sent to forge-model as text, and forge-model re-coerces that text with Version::coerce, which drops pre-release parts. The locked version the facts hold is not the one the lock resolves.",
 "ecosystem.rs:250 `Some(forge_model::ports::Locked { name: l.name, version: v.to_string() })`; deps.rs:251 `dep.version = Version::coerce(version).map_or(DepVersion::Unreadable, DepVersion::Known);`",
 "defect","a lock resolving `foo` at 2.0.0-rc.1 with a rule `dep: {name: foo, version: \">=2.0.0\"}`: the fact becomes 2.0.0 and the dep atom holds although the installed version is a pre-release below 2.0.0")
f("ERR","project-facts","packages a lock resolves",S+"ecosystem.rs:249",["crates/forge-sdk/src/version.rs:15","crates/forge-model/src/deps.rs:249"],
 "read_lock drops every Locked entry whose version is DepVersion::Unknown, so the dependency falls back to its declaration's lowest version instead of an unreadable one; the SDK documents Unknown as 'satisfies every range (03.26)'.",
 "`.filter_map(|l| match l.version { DepVersion::Known(v) => Some(...), DepVersion::Unknown => None })`",
 "defect","package-lock entry `\"version\": \"github:org/foo#abc\"` with package.json `\"foo\": \"^1.0.0\"`: facts take 1.0.0 (declaration) instead of an unreadable version")
f("DUP","ecosystems","a dependency's version",S+"version.rs:12",["crates/forge-model/src/deps.rs:21","crates/forge-model/src/deps.rs:30","crates/forge-model/src/deps.rs:38"],
 "Two DepVersion types with the same meaning: forge-sdk {Known, Unknown} and forge-model {Known, Unreadable}, each with an identical satisfies() and a Display that differ; adapter declared() maps between them.",
 "sdk: `DepVersion::Unknown => f.write_str(\"unknown\")`; model: `DepVersion::Unreadable => f.write_str(\"an unreadable version\")`",
 "drift")
f("DUP","tool-resolution-provision","settings a config place's text holds",S+"action.rs:259",["crates/forge-tools/src/config/mod.rs:54","crates/forge-tools/src/config/dialect.rs:432","crates/forge-packs/src/model/tool_config.rs:40"],
 "Whether/what a config location's table holds is decided twice. forge-tools reads the table in the file's dialect (TOML, JSON/JSONC, YAML via DialectKind::of_file); ConfigPlace::read reads `.toml` as TOML and every other file as strict JSON. Pack code is given None where the engine sees the tool configured.",
 "action.rs:265 `let doc = if self.file.ends_with(\".toml\") { forge_core::toml_doc::parse(text).ok()? } else { serde_json::from_str(text).ok()? };` vs config/mod.rs:57 `DialectKind::of_file(file).and_then(|k| k.dialect().read(text).ok())`",
 "defect","a tool location {file: tsconfig.json, table: compilerOptions} where tsconfig.json has a // comment, or any table location in a .yaml file: forge-tools says configured, ConfigPlace::read returns None")
f("DR4","tool-resolution-provision","place a tool reads settings from",S+"action.rs:244",["crates/forge-packs/src/model/tool_config.rs:62","crates/forge-tools/src/config/mod.rs:95"],
 "ConfigPlace re-flattens the model's Within enum (File | Table | Section) into two Options plus a bool; table and section both Some is representable (DR5). places() also leaves out the pre-range (06.159) locations location() considers.",
 "`pub table: Option<String>, pub section: Option<String>, pub always: bool` ; places(): `section: match &l.within { Within::Section(s) => Some(s.clone()), ... }`",
 "smell")
f("DUP","servers","what a server is told when a file changed on disk",S+"lsp.rs:309",["crates/forge-ecosystems/src/type_server.rs:296"],
 "Two implementations of TypeServer::changed answer differently for a document that was shown and is now deleted: the SDK closes it (didClose), forge-ecosystems leaves it open with its last text.",
 "sdk: `(true, false) => self.close(path),`; ecosystems: `if self.server.is_open(file) { if file.exists() { let _ = self.sync(file); } return; }`",
 "defect","the type service showed src/a.py, then the agent deletes it: a language with type-service code keeps a.py open in the server, which still resolves imports/types from the deleted file")
f("DUP","servers","byte offset of an LSP position",S+"lsp.rs:253",["crates/forge-services/src/types/service/docs.rs:83","crates/forge-ecosystems/src/lsp.rs:213"],
 "The byte offset of an LSP (line, character) is computed three times. They differ: a missing line/character makes the SDK refuse the whole edit list (None) while docs.rs uses 0; docs.rs honours a server's utf-8 position encoding (relay.rs:93 reads it) while the SDK assumes UTF-16 because Lsp::start offers only utf-16.",
 "lsp.rs:254 `let line = usize::try_from(p[\"line\"].as_u64()?).ok()?;` vs docs.rs:84 `pos[\"line\"].as_u64()...unwrap_or(0)`; docs.rs `if utf8 {...}`",
 "drift")
f("DUP","servers","text with LSP edits applied",S+"lsp.rs:276",["crates/forge-services/src/types/service/docs.rs:65"],
 "edited() applies TextEdits from the last start backwards with a stable sort; edits inserting at the same position keep array order and are then applied in that order at one offset, so the later one lands before the earlier one. LSP says same-position inserts apply in array order.",
 "`spans.sort_by(|a, b| b.0.cmp(&a.0));` then `out.replace_range(from..to, new)` per span",
 "defect","formatting answer [{range 0:0-0:0, newText \"a\"}, {range 0:0-0:0, newText \"b\"}] on text \"x\": LSP gives \"abx\", edited() gives \"bax\"")
f("DUP","servers","JSON value as a list",S+"lsp.rs:356",["crates/forge-ecosystems/src/lsp.rs:307"],
 "forge_sdk::lsp::list and forge-ecosystems as_array are the same function; list is pub but only used inside forge-sdk (VIS).",
 "both: `Value::Array(a) => a.clone(), Value::Null => Vec::new(), other => vec![other.clone()]`",
 "drift")
f("DUP","servers","each file's pulled diagnostics",S+"lsp.rs:207",["crates/forge-ecosystems/src/lsp.rs:82"],
 "The textDocument/diagnostic request for a file is built in the SDK Lsp::asked and again in forge-ecosystems Lsp::report over the same SDK connection.",
 "`self.request(\"textDocument/diagnostic\", json!({\"textDocument\": {\"uri\": uri(f)}}))` in both",
 "smell")
f("DR4","servers","what a served operation asks",S+"types.rs:345",["crates/forge-sdk/src/lsp.rs:329","crates/forge-ecosystems/src/type_server.rs:372","crates/forge-tools/src/served.rs:76"],
 "Asked.ask is Option<ServedAsk> with None meaning WorkspaceDiagnostic (itself a variant); the only producer always sets Some, and both consumers re-decide the default.",
 "`pub ask: Option<ServedAsk>`; `asked.ask.unwrap_or(ServedAsk::WorkspaceDiagnostic)` twice; served.rs:76 `Asked { ask: Some(served.ask), ... }`",
 "drift")
f("DR4","servers","framing of messages to a server",S+"types.rs:451",["crates/forge-services/src/rpc.rs:116"],
 "Wire::lines() returns a bool for a framing choice that forge-services turns into its Framing enum.",
 "`fn lines(&self) -> bool { false }`; rpc.rs `writes: if wire.lines() { Framing::Line } else { Framing::Frame }`",
 "smell")
f("DEAD","cli-composition","registry problems against the catalog",S+"registry.rs:243",["crates/forge-cli/src/code.rs:7","crates/forge-sdk/src/lib.rs:20","crates/forge-sdk/src/registry.rs:1"],
 "Registry::check (and entry_issues) is called nowhere; the crate docs say the composition root checks the registry and reports issues as a forge-failure. Duplicate registrations, data schema conflicts, unbound functions and undeclared data reads are recorded and never surfaced; a duplicate silently keeps the first function.",
 "lib.rs:20 `checks it against the [forge_packs::Catalog] ([Registry::check])`; code.rs registry() returns without check; add(): `Entry::Occupied(_) => { self.issues.push(RegistryIssue::Duplicate {..}) }`",
 "defect","two pack-code crates both `add::<kind::Check>(\"x\", ...)`: the second is ignored with no message")
f("DEAD","sdk","JSON schemas of the action request and response",S+"action.rs:567",["crates/forge-app/src/pack/mod.rs:67","crates/forge-packs/src/schemas.rs:12"],
 "forge_sdk::action::schemas() has no caller; the schemas the module doc and 08.56 promise are never emitted (forge-app's schemas() returns only forge_packs::schemas).",
 "`pub fn schemas() -> Vec<(&'static str, Value)> { vec![(\"action-request\", ...), (\"action-response\", ...)] }`",
 "drift")
f("DEAD","sdk","unit files a glob matches",S+"action.rs:404",[S+"action.rs:342"],
 "ActionRequest::listed and UnitRequest::fact have no caller in any crate.",
 "`pub fn listed(&self, glob: &str)`; `pub fn fact(&self, name: &str)`",
 "smell")
f("DEAD","ecosystems","modules installed distributions provide",S+"ecosystem.rs:100",["crates/forge-app/src/environments.rs:192","crates/forge-ecosystems/src/python/modules.rs:11","crates/forge-packs/src/load/eco.rs:334","crates/forge-sdk/src/ecosystem.rs:67"],
 "ModulesCode.installed and .guess are never called (only .holding is); with them ImportNames, InstalledModules and the ecosystem's import_names (loaded into the model) are unused. NamesCode.wildcard / NamesCode::wildcard and NamesCode.layout / InstallLayout are set by typescript and never read.",
 "environments.rs:192 `let held = (code.holding)(&dirs);` is the only use of ModulesCode; grep finds no `.guess`, `.installed)(`, `.wildcard(`, `.layout` reader",
 "drift")
f("DUP","sdk","core severity / note kind of an SDK one",S+"action.rs:34",["crates/forge-check/src/exec/action/code.rs:170","crates/forge-tools/src/sdk.rs:156","crates/forge-tools/src/sdk.rs:219","crates/forge-core/src/output.rs:17","crates/forge-core/src/output.rs:191"],
 "sdk::Severity and sdk::NoteKind mirror forge-core's output enums (NoteKind already serialises identically); SDK->core conversions are From impls here, core->SDK conversions are written inline in forge-check and forge-tools.",
 "code.rs:171 `Severity::Error => forge_sdk::action::Severity::Error,`; sdk.rs:221 `NoteKind::MissingTool => sdk::NoteKind::MissingTool,`",
 "drift")
f("DUP","sdk","forge-failure response of a code",S+"action.rs:554",["crates/forge-check/src/functions/mod.rs:144"],
 "Engine functions build their own forge-failure response instead of ActionResponse::failure, with another attribution.",
 "sdk: `ActionResponse::ran(Vec::new(), Attribution::ByFile).with_note(...)`; functions: `ActionResponse::ran(Vec::new(), forge_sdk::action::Attribution::SelfAttributed).with_note(...)`",
 "smell")
f("LIT","report-status","short form of a commit id",S+"action.rs:118",["crates/forge-app/src/hook/snapshot.rs:144"],
 "A commit is shortened to 12 characters in base labels and to 7 in the snapshot's detached-HEAD text; both bare numbers.",
 "`rev.get(..12).unwrap_or(rev)` vs `h.chars().take(7)`",
 "smell")
f("DUP","git-change-turn","a repository path as a unit's code sees it",S+"action.rs:171",["crates/forge-check/src/exec/mod.rs:180"],
 "Change::in_unit's rel closure and forge-check UnitData::relative decide the same mapping (empty unit or absolute path as is, else strip `<dir>/`, else as is).",
 "sdk: `Some(r) if !dir.is_empty() && !p.starts_with('/') => r.to_owned(), _ => p.clone()`; check: `if self.dir.is_empty() || Path::new(path).is_absolute() { return path.to_owned(); } path.strip_prefix(...)`",
 "drift")
f("DR5","git-change-turn","a change as a unit reads it",S+"action.rs:170",["crates/forge-extensions/src/support/mod.rs:138","crates/forge-extensions/src/support/mod.rs:149"],
 "A changed path outside the unit is kept repository-relative inside a unit-relative change, so it cannot be told from a unit path of the same text; base_copies is re-rooted at the unit, so its base copy is looked up under the unit.",
 "`Some(r) if ... => r.to_owned(), _ => p.clone()` and `base_copies: self.base_copies.join(dir)`",
 "defect","unit `app`, change holds root file `lib/a.py`, unit has unchanged `app/lib/a.py`: an extension's is_changed(\"lib/a.py\") is true and before(\"lib/a.py\") reads base_copies/app/lib/a.py (absent) -> None, so the unit file reads as newly created")
f("DUP","git-change-turn","base copy path of a changed path",S+"action.rs:154",["crates/forge-check/src/functions/mod.rs:109","crates/forge-check/src/change.rs:109"],
 "Engine functions re-decide the base copy path without trimming a leading '/', so an absolute (outside-repository) path joins to itself and the 'base' is the current file.",
 "sdk: `self.base_copies.join(path.trim_start_matches('/'))`; functions: `read(&c.base_copies.join(path))`",
 "drift","an engine function judging an outside-repository change with path /tmp/x.py: base() returns /tmp/x.py's current text")
f("DR5","git-change-turn","whether a change holds a path",S+"action.rs:160",["crates/forge-check/src/functions/mod.rs:124","crates/forge-check/src/functions/mod.rs:115"],
 "is_changed binary-searches `changed`, a pub Vec documented as sorted that nothing enforces; engine functions re-decide membership with linear scans.",
 "`self.changed.binary_search_by(|p| p.as_str().cmp(path)).is_ok()` vs `c.changed.iter().any(|p| p == path)`",
 "drift")
f("DUP","packs-loading-model","one-or-many field read as a list",W+"mod.rs:54",["crates/forge-packs/src/model/data.rs:154","crates/forge-packs/src/model/role_config.rs:187"],
 "The one-or-many deserializer exists three times. wire::one_or_many and role_config's refuse null; data.rs's reads null as []. The Option<OneOrMany> schema these fields declare admits null, so the schema passes and serde fails on the wire copy.",
 "wire: `OneOrMany::deserialize(d).map(OneOrMany::into_vec)`; data.rs: `Option::<OneOrMany<String>>::deserialize(d).map(|o| o.map(OneOrMany::into_vec).unwrap_or_default())`",
 "drift","rule `where: {$X: {type: {package: null}}}` is refused with an untagged-enum serde error at the file root, while a data entry `unless: null` is accepted as empty")
f("DUP","packs-loading-model","marker field read as a bool",W+"mod.rs:60",["crates/forge-packs/src/model/command.rs:38"],
 "Two marker deserializers: wire::marker refuses null (True::deserialize wants a bool), command.rs's reads Option<True> so null is false; both fields declare an Option<True> schema that admits null.",
 "wire: `True::deserialize(d).map(|_| true)`; command.rs: `Option::<True>::deserialize(d).map(|t| t.is_some())`",
 "drift","operation `formats: null` in a tool file is refused by serde; `executable: null` in a command model is read as false")
f("DUP","conditions-plan","when a condition atom is judged",  "crates/forge-packs/src/load/eco.rs:59",["crates/forge-packs/src/model/condition.rs:304"],
 "Whether a fact's signal reads the machine is decided on the wire condition (env or local_file) instead of from Atom::time, which also counts `environment` as run time. A fact whose signal reads an environment is classed a plan fact.",
 "eco.rs: `self.reads_machine |= c.env.is_some() || c.local_file.is_some();` vs condition.rs: `Atom::Env { .. } | Atom::LocalFile { .. } | Atom::Environment(_) => EvalTime::Run`",
 "defect","a signal `{rank: 1, value: venv, when: {environment: python}}`: machine_facts() leaves the fact out, so it is treated as a plan-time fact though its value depends on this machine")
f("DUP","conditions-plan","packs a condition names outside a not",W+"condition.rs:78",["crates/forge-app/src/pack/project.rs:27","crates/forge-packs/src/model/condition.rs:100"],
 "The packs a condition names positively are found on the wire tree (packs_named, for composition) and again on the compiled tree in forge-app (affirmed_atoms + Atom::Packs, for rule-test configs). packs_named also takes `positive: bool` (DR4).",
 "wire: `.filter(|(_, under_not)| !(positive && *under_not)).flat_map(|(c, _)| c.packs.iter().flatten())`; app: `w.affirmed_atoms()).filter_map(|a| match a { Atom::Packs(named) => ...`",
 "drift")
f("DR4","packs-loading-model","whether bundled files skip the load-issue checks",W+"mod.rs:225",["crates/forge-packs/src/load/mod.rs:209","crates/forge-packs/src/load/mod.rs:97"],
 "Reader keeps `trust_bundled: bool` built from the BundledChecks enum and hands the bool back to load/mod.rs.",
 "`let mut reader = Reader::new(inputs.bundled_checks == BundledChecks::Trusted);`",
 "smell")
f("ERR","packs-loading-model","a parsed value as its wire type, schema-checked",W+"mod.rs:320",["crates/forge-packs/src/load/data.rs:97","crates/forge-packs/src/model/project.rs:227"],
 "A schema that does not compile silently disables validation in Reader::value and in data files; forge.yaml settings report the same failure as an issue.",
 "`jsonschema::validator_for(&kind.schema()).ok()`; data.rs `schema.and_then(|s| jsonschema::validator_for(&s).ok()) else { return }`; project.rs `Err(e) => ... \"the pack's settings shape does not compile\"`",
 "drift")
f("NAME","packs-loading-model","message of an undefined field",W+"mod.rs:212",["crates/forge-packs/src/model/project.rs:237","crates/forge-packs/src/load/data.rs:99"],
 "schema_errors is also used for pack settings sections and data files, where 'not a field of this file kind' is wrong.",
 "`format!(\"{key} is not a field of this file kind (02.49)\")`",
 "smell")
f("INV1","packs-loading-model","only-true marker / model types as wire types",W+"mod.rs:85",["crates/forge-packs/src/model/values.rs:13","crates/forge-packs/src/wire/mod.rs:146","crates/forge-packs/src/load/support.rs:80"],
 "Wire types leak: True is `pub` and re-exported by the pub model::values though only used in-crate (VIS); the command file kind is read straight into the pub model type crate::model::command::Command, and many wire structs embed model types that derive Deserialize/JsonSchema (Environment, Way, Behaviour, KeyAssert parts, setup edits...), so domain types are wire types.",
 "`pub struct True;` / `pub use crate::wire::True;` / `Kind::Command => of::<crate::model::command::Command>()`",
 "drift")
f("DUP","packs-loading-model","kind of a pack file",W+"mod.rs:116",["crates/forge-packs/src/load/layout.rs:19","crates/forge-packs/src/load/items.rs:170"],
 "File kinds are named by three enums: wire::Kind (schema), layout::ItemKind (directory), items::ItemClass; callers pass pairs like (Kind::Rule, ItemClass::Rule).",
 "items.rs:65 `read::<wr::RuleFile, RuleId>(found.rules, (Kind::Rule, ItemClass::Rule), ...)`",
 "smell")
f("LIT","packs-loading-model","schema pattern of one-line text and of an id segment",W+"pack.rs:15",["crates/forge-packs/src/ids.rs:55","crates/forge-core/src/ids.rs:93","crates/forge-packs/src/wire/policy.rs:35","crates/forge-packs/src/wire/setup.rs:43","crates/forge-packs/src/model/guard.rs:290"],
 "The one-line pattern r\"^[^\\n\\t]+$\" is written 29 times (24 in wire/); the id-segment grammar is a schema regex literal in 4 places and code in two is_segment functions.",
 "`#[schemars(regex(pattern = r\"^[^\\n\\t]+$\"))]` x29; `#[schemars(regex(pattern = r\"^[a-z][a-z0-9-]*$\"))]` x4",
 "drift")
f("DR4","packs-loading-model","meaning carried by booleans and nested options in wire",W+"ecosystem.rs:74",[W+"ecosystem.rs:75",W+"rule.rs:95",W+"tool.rs:36",W+"tool.rs:149",W+"tool.rs:174"],
 "Markers are Option<True> elsewhere but DepSource.strict/replaces and Grep.ignore_case are Option<bool>; usage is Option<Option<Usage>> (absent/null/value); Range.ops uses null for 'cannot'; Codes flattens codes beside reserved keys list/renames (a code named `list` cannot be declared).",
 "`pub(crate) strict: Option<bool>`; `pub(crate) usage: Option<Option<Usage>>`; `#[serde(flatten)] pub(crate) since: IndexMap<String, CodeSince>`",
 "smell")
f("LIT","servers","formatting options of a served formatting ask",S+"lsp.rs:218",[S+"lsp.rs:147",S+"types.rs:218",S+"types.rs:496"],
 "Bare literals in logic: formatting options tabSize 4 / insertSpaces true decided by code for every server; FileChangeType 2/3; binding text cut at 40 chars in verdicts; JSON-RPC -32603.",
 "`json!({\"tabSize\": 4, \"insertSpaces\": true})`; `if file.exists() { 2 } else { 3 }`; `.chars().take(40)`",
 "smell")
f("INV3","servers","started, initialized language server",S+"lsp.rs:40",[],
 "Lsp::start reads the process id from std directly instead of a forge-core port.",
 "`\"processId\": std::process::id(),`",
 "smell")
f("ERR","servers","stopped language server",S+"lsp.rs:96",[],
 "The shutdown request's Pending is dropped unawaited and exit is sent at once; LSP wants exit after the shutdown answer.",
 "`let _ = self.request(\"shutdown\", Value::Null); self.conn.notify(\"exit\", Value::Null);`",
 "smell")
f("ERR","ecosystems","package name as an ecosystem compares it",S+"ecosystem.rs:257",["crates/forge-model/src/deps.rs:258"],
 "A names code that is not registered silently compares names as written.",
 "`self.get(names).map_or_else(|_| name.to_owned(), |code| code.normalise(name))`",
 "smell")
f("DOC","servers","documented roles that the code does not have",S+"lsp.rs:25",[S+"ecosystem.rs:207",S+"types.rs:376"],
 "Lsp.root is documented as 'the workspace folder's' URI but holds the repository's (launch.root, not launch.folder); the ecosystem port section says 'no adapter in between' above an adapter that converts types; Servers::served's doc names parameters `by` and `slot` that do not exist.",
 "`/// The repository, and its URI (the workspace folder's).` with `let root = uri(&launch.root);`",
 "smell")
f("DUP","sdk","environment variable, empty as unset",S+"ports.rs:35",["crates/forge-core/src/world/env.rs:97","crates/forge-app/src/environments.rs:246"],
 "Env::get already returns None for an empty value; Ports::var and environments.rs re-apply the same filter.",
 "env.rs: `.filter(|v| !v.is_empty())`; ports.rs: `self.env.get(name).filter(|v| !v.is_empty())`",
 "smell")
f("DUP","servers","name and version of a server",S+"lsp.rs:82",["crates/forge-ecosystems/src/typescript/tsserver.rs:68"],
 "The server's short name (entry name's first word) and the `{name} did not start: {e}` failure are written in both Lsp::start/describe and TsServer::start.",
 "`self.name.split(' ').next().unwrap_or(\"\")` / `server.name.split(' ').next().unwrap_or(\"\")`",
 "smell")
f("DR5","sdk","question a where asks",S+"types.rs:54",["crates/forge-packs/src/model/items.rs:184","crates/forge-packs/src/model/items.rs:203","crates/forge-check/src/exec/astgrep.rs:99"],
 "SDK Spec/Question mirror the model's TypeSpec/TypeTest; the SDK's OneOrMany::One is never built (the engine always builds Many) and Question::Deprecated(bool) is only built true.",
 "astgrep.rs:107 `TypeTest::Deprecated => Question::Deprecated(true)`; astgrep.rs:99 `OneOrMany::Many(v.to_vec())`",
 "smell")
f("COMPAT","sdk","what a request holds about its unit",S+"action.rs:299",[S+"action.rs:309",S+"action.rs:315"],
 "#[serde(default)] on request fields the engine always writes (dependencies, config, active_packs) only tolerates older requests.",
 "`#[serde(default)] pub dependencies: ...`, `#[serde(default)] pub config: ...`, `#[serde(default)] pub active_packs: ...`",
 "smell")
f("ERR","sdk","verdict of each type-question match",S+"types.rs:227",[],
 "A question the server left unanswered counts as holding, so the match stands silently.",
 "`found.get(&(n, v.clone())).is_none_or(|f| holds(f, q, sep))`",
 "smell")
f("DUP","servers","JSON-RPC message of a result or notification",S+"types.rs:501",["crates/forge-services/src/types/service/relay.rs:48","crates/forge-services/src/types/service/relay.rs:84","crates/forge-services/src/types/service/relay.rs:112","crates/forge-services/src/types/service/relay.rs:140"],
 "JsonRpc owns JSON-RPC messages (message, error, incoming's result) but relay.rs builds notification and result messages inline four times.",
 "relay.rs `json!({\"jsonrpc\": \"2.0\", \"id\": id, \"result\": result})`",
 "smell")
f("NAME","sdk","request part read as a type",S+"action.rs:338",[S+"action.rs:412",S+"setup.rs:34"],
 "SdkError::DataShape ('the data {name} does not have the shape') is reused for settings, with and value, which are not declared data.",
 "`SdkError::DataShape { name: \"with\".to_owned(), ... }`",
 "smell")
f("DUP","servers","identity hash of a text",S+"lsp.rs:288",["crates/forge-core/src/hash.rs:51"],
 "lsp.rs hashes texts with std DefaultHasher; forge-core owns hashing utilities.",
 "`let mut h = std::collections::hash_map::DefaultHasher::new();`",
 "smell")
f("DUP","paths-files","text of a file",S+"lsp.rs:132",[S+"lsp.rs:238",S+"files.rs:55","crates/forge-ecosystems/src/lsp.rs:254"],
 "Within lsp.rs a file is read lossily for sync and strictly for formatting; FileView reads strictly; forge-ecosystems reads lossily.",
 "sync: `String::from_utf8_lossy(&bytes)`; formatted: `std::fs::read_to_string(f)`",
 "smell","a file with one invalid UTF-8 byte: diagnostics asks show it (lossy), a formatting ask fails with an io error")
f("DUP","packs-loading-model","a tool operation or extension call as written",W+"rule.rs:234",[W+"setup.rs:84",W+"rule.rs:249",W+"setup.rs:92"],
 "Rules and setups spell the same calls differently: rule ToolAction {tool, op, args} vs setup Operation {tool, op, creates}; rule ExtensionAction {extension, with} vs setup Extension {name, value}.",
 "`pub(crate) struct ExtensionAction { extension, with }` / `pub(crate) struct Extension { name, value }`",
 "smell")
f("DUP","git-change-turn","what a run judges",S+"action.rs:196",["crates/forge-check/src/change.rs:153"],
 "Two Coverage enums (SDK: Whole | Change; forge-check: Whole(files) | Change) for one concept, converted in exec/action/code.rs.",
 "code.rs:138 `Coverage::Change(c) => ReqCoverage::Change(c.in_unit(&unit.dir))`",
 "smell")
f("DUP","paths-files","path of a relative path under a root, refused when it escapes",S+"files.rs:46",["crates/forge-apply/src/place.rs:43","crates/forge-core/src/relpath.rs:16"],
 "Containment of a relative path is decided differently: FileView accepts './a' and 'a//b', forge-apply refuses '.', empty segments and backslashes.",
 "files.rs `!matches!(c, Component::Normal(_) | Component::CurDir)`; place.rs `rel.split('/').any(|s| s.is_empty() || s == \".\" || s == \"..\")`",
 "smell")
f("NAME","tool-run","why a passed-through tool run failed",S+"tools.rs:136",[],
 "Passed::failure() returns the pub field `reason` under another name.",
 "`pub fn failure(&self) -> &str { &self.reason }`",
 "smell")
with open(base+'/p1/p14.findings.jsonl','w') as o:
    for x in F: o.write(json.dumps(x)+"\n")
print(len(F))
