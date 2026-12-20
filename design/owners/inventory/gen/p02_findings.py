import json, sys

A = "crates/forge-app/src/"
L = []
def f(code, family, concept, at, others, what, evidence, severity, inp=""):
    d = {"code": code, "family": family, "concept": concept, "at": at, "others": others, "what": what,
         "evidence": evidence, "severity": severity}
    if inp:
        d["input"] = inp
    L.append(d)

# ---------------- defects ----------------
f("DUP", "guard-commands", "what the guard reads a call as", A+"pack/policy.rs:147",
  [A+"hook/decide/pre.rs:117"],
  "forge pack test builds the guard's Act itself and answers differently from the hook: a non-file tool gets its specifier as Act::Other(Some(arg)) where the hook always passes Act::Other(None); a server read/edit becomes Act::Other where the hook makes Act::Files; a file tool with no path becomes Act::Other(None) where the hook makes Act::Files(tool, []). A policy case can pass that the session never decides, and the reverse.",
  "(None, Some(p), Some(ft)) => Act::Files(ft, vec![p.as_str()]),\n_ => Act::Other(call.path.as_deref()),   // hook: _ => Act::Other(None)",
  "defect",
  "policy with permission `WebFetch(domain:example.com)` and matching case `WebFetch(domain:example.com)`: pack test says decided (Spec::Exact == Some(arg)); in a session pre.rs passes Act::Other(None), arg == Some(s) is false, the policy never decides")

f("DUP", "report-status", "name a capability is used by", A+"report/text.rs:176",
  ["crates/forge-capabilities/src/gates.rs:51", A+"catalogue.rs:26", "crates/forge-packs/src/load/migrations.rs:168"],
  "The Moves line tells the agent/person `claude-forge use <last id segment>` while the name `use` answers to is decided in Capabilities::gather: the last segment only when unique among active capabilities, else the full id. Re-implements CapabilityId::last() and ignores the uniqueness rule.",
  "let name = m.id.rsplit('/').next().unwrap_or(&m.id);\n... format!(\"{} → {} (claude-forge use {name})\", m.from, m.to)",
  "defect",
  "an active move python/migrate-uv plus a project capability .forge/capabilities/migrate-uv.md: gates names them python/migrate-uv and migrate-uv; status says `claude-forge use migrate-uv`, which prints the project's capability, not the move")

f("DOC", "report-status", "why an item is inactive (text)", A+"pack/judge.rs:43",
  ["crates/forge-model/src/plan.rs:51"],
  "pack test explains Inactivity::Condition as the pack's condition, but the variant is the item's own `when` holding in none of its pack's units.",
  "Placement::Inactive(Inactivity::Condition(_)) => Some(\"its pack's condition holds in no unit\".to_owned()),",
  "defect",
  "a rule whose own `when: {files: [never.flag]}` fails in the case project while its pack is active: FAIL line says 'its pack's condition holds in no unit'")

f("DUP", "report-status", "a section's entries about an item", A+"report/mod.rs:401",
  [A+"report/mod.rs:467", A+"pack/test.rs:42"],
  "Section::about keeps setup notes by bare prefix, without the `/` boundary every other 'about this id' test uses, so `forge explain <id>` shows notes of an item whose id merely starts with the same text.",
  "notes: keep(&s.notes, |x| x.starts_with(item)),   // vs is = |id| id == item || id.starts_with(&pack_prefix)",
  "defect",
  "setups python/ruff and python/ruff-include both declined: `forge explain python/ruff` lists python/ruff-include's config note")

# ---------------- duplicates / drift ----------------
f("DUP", "report-status", "why an item is inactive (text)", A+"pack/judge.rs:36",
  [A+"report/sources/rules.rs:239", A+"report/sources/machine.rs:94", A+"report/sources/mod.rs:131"],
  "Inactivity is turned into text in three places with different words (pack test, not_applicable, capabilities); the fallback 'its condition does not hold' is written four times. One Display for Inactivity in forge-model (or one renderer) would own it.",
  "judge: format!(\"its pack {p} is not active\")  rules.rs: format!(\"pack {pack} is not active\")  machine.rs: PackInactive => return None",
  "drift")

f("DUP", "hooks-session", "Claude Code event of a hook word", A+"host/hooks.rs:51",
  [A+"hook/event.rs:29", A+"hook/event.rs:16"],
  "Hook words and their Claude Code events are written twice: ROWS (string literals) and EventName's strum `claude` props. They already disagree: post-tool-types is registered at PostToolBatch but EventName says PostToolUse, which wire::parse uses when hook_event_name is absent. No effect today only because post-tool-types answers with Wake (stderr).",
  "Row { extra: Extra::AsyncRewake, ..row(\"PostToolBatch\", Matcher::None, \"post-tool-types\", ...) }\n#[strum(props(claude = \"PostToolUse\"))] PostToolTypes,",
  "drift")

f("DR3", "hooks-session", "spinner text of a hook event", A+"host/hooks.rs:139",
  [A+"host/hooks.rs:127"],
  "Per-hook behaviour decided by matching hook word strings inline (spinner text, the not-installed message only for session-start) instead of a Row/EventName table cell.",
  "\"session-start\" => Some(\"forge: preparing the session\"),\n...\nlet missing = if hook == \"session-start\" {",
  "smell")

f("DUP", "hooks-session", "shell wrapper running Forge when installed", A+"host/hooks.rs:135",
  ["crates/forge-apply/src/desired/commit.rs:12", "crates/forge-apply/src/desired/commit.rs:18"],
  "The 'command -v forge || exit 0; exec forge …' wrapper is built here from PROGRAM and hand-written in forge-apply with the literal claude-forge; renaming the program changes one and not the other.",
  "format!(\"sh -c 'command -v {PROGRAM} >/dev/null 2>&1 || {missing}; exec {PROGRAM} {call}'\")\npub const CHECK: &str = \"sh -c '... command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge check --changed'\";",
  "drift")

f("DUP", "hooks-session", "MCP tool name of a server tool", A+"host/hooks.rs:95",
  [A+"host/wire.rs:75", "crates/forge-apply/src/desired/mod.rs:334", "crates/forge-guard/src/permission.rs:139"],
  "The `mcp__<server>__<tool>` naming is composed in host/hooks.rs, parsed in host/wire.rs, and also composed (mcp__<server>) in forge-apply and parsed (prefix + __) in forge-guard: INV7 says Claude Code's tool names are known only in host.",
  "format!(\"mcp__{}__{t}\", s.server)   |   one(format!(\"mcp__{name}\"))   |   tool.strip_prefix(rt.as_str()).is_some_and(|r| r.starts_with(\"__\"))",
  "drift")

f("INV7", "hooks-session", "Claude Code knowledge outside host", A+"host/mod.rs:1",
  ["crates/forge-capabilities/src/digest.rs:103", A+"hook/statusline.rs:18", "crates/forge-apply/src/desired/mod.rs:119", "crates/forge-apply/src/desired/mod.rs:122", A+"hook/review.rs:182", A+"hook/event.rs:18"],
  "The module doc claims host is the one module knowing Claude Code; Claude Code's own prompt markers live in forge-capabilities (host calls is_claude_code_message), statusline parses Claude Code's status-line JSON, forge-apply writes `Bash(claude-forge use *)` and agents/quality-reviewer.md, review texts name the Agent tool and subagent_type, EventName carries Claude event names.",
  "const CLAUDE_CODE_MESSAGES: &[&str] = &[\"<local-command\", ...];  let cwd = v[\"workspace\"][\"current_dir\"]  const USE_ALLOW: &str = \"Bash(claude-forge use *)\";",
  "drift")

f("DUP", "hooks-session", "whether a prompt is the person's", A+"host/transcript.rs:15",
  [A+"host/wire.rs:179"],
  "The person's prompt is decided twice in host: the hook says any non-marker prompt is the person's, the transcript reader also requires non-blank text and no tool_result block.",
  "(!text.trim().is_empty() && !is_claude_code_message(&text)).then_some(text)\nSome(p) => HookEvent::Prompt(Prompt::Person(p.clone())),",
  "drift")

f("DUP", "hooks-session", "what a tool call names", A+"host/transcript.rs:7",
  [A+"host/wire.rs:89", A+"host/wire.rs:85"],
  "The transcript reader classifies a call by name == SHELL and takes the first path even when empty; the hook classifies by kind_of and drops empty paths.",
  "super::paths(input).first().map(|p| RawTarget::Path((*p).to_owned()))   vs   crate::host::paths(input).into_iter().filter(|p| !p.is_empty())",
  "drift")

f("DUP", "hooks-session", "reviewer agent name", A+"host/mod.rs:81",
  ["crates/forge-apply/src/desired/mod.rs:122"],
  "The reviewer's agent type is REVIEWER here and restated inside forge-apply's REVIEWER_FILE path.",
  "pub(crate) const REVIEWER: &str = \"quality-reviewer\";\npub const REVIEWER_FILE: &str = \"agents/quality-reviewer.md\";",
  "drift")

f("DR5", "hooks-session", "Forge tool of a Claude Code call", A+"host/wire.rs:110",
  [],
  "Catch-all arm for pairs that cannot occur: kind_of never yields ServerOther, and Read/Edit kinds come only from a FileTool parse that just succeeded.",
  "(ToolKind::Read | ToolKind::Edit | ToolKind::ServerOther, _) => Tool::Other,",
  "smell")

f("DR5", "hooks-session", "matcher tool names of a tool kind", A+"host/hooks.rs:93",
  [],
  "`_ => Vec::new()` swallows every other kind; a new server-facing kind would silently get no server tools.",
  "ToolKind::ServerOther => vec![\".*\".to_owned()],\n_ => Vec::new(),",
  "smell")

f("DR8", "hooks-session", "whether a trigger entry is answered by a row", A+"host/hooks.rs:196",
  [],
  "Re-parses its own joined matcher text to decide whether a row covers a trigger's tools, instead of comparing the name lists before joining.",
  "let names: Vec<&str> = m.split('|').collect();",
  "smell")

f("COMPAT", "hooks-session", "Forge tool of a Claude Code call", A+"host/wire.rs:107",
  [A+"host/mod.rs:39"],
  "Alternate input keys (message|result, to|recipient) and the old `Task` tool name are kept beside `Agent`: host-version compatibility reads. Decide whether they are required by the current host or are compat (INV8).",
  "text(input, \"message\").or_else(|| text(input, \"result\"))  ...  (\"Task\", ToolKind::Agent),",
  "smell")

f("LIT", "hooks-session", "safe path component of a host id", A+"host/wire.rs:61",
  ["crates/forge-core/src/ids.rs:324"],
  "Bare 120-char cap and character set decided in host while SessionId's component rules live in forge-core.",
  "s.chars().take(120).map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })",
  "smell")

f("SIZE", "hooks-session", "hook output of a response", A+"host/wire.rs:253", [],
  "51-line match building JSON by hand with two nested object-merge helpers.", "pub(crate) fn render(response: &Response, claude_event: &str) -> Emitted {", "smell")

f("DUP", "packs-loading-model", "packs a pack command loads", A+"pack/mod.rs:30",
  [A+"project.rs:108", A+"capability.rs:30", A+"status.rs:132"],
  "Building Inputs (with_project / bundled_only, io error at .forge) and Catalog::load is done here and in project::catalog; they differ: catalog() adds .trusting_bundled(), and here NoGit counts as 'outside a repository' while capability/status treat only NotInRepository so.",
  "Err(AppError::NotInRepository | AppError::NoGit) => Ok((Inputs::bundled_only(), None)),\n... .trusting_bundled();",
  "drift")

f("DEAD", "packs-loading-model", "published pack JSON schemas", A+"pack/mod.rs:67",
  ["crates/forge-packs/src/schemas.rs:12", A+"lib.rs:15"],
  "No caller anywhere (forge-cli has no schemas command); the doc names a `forge pack schemas` command that does not exist.",
  "/// `forge pack schemas`: the published JSON Schemas ...\npub fn schemas() -> Vec<(String, Value)> {",
  "smell")

f("ERR", "packs-loading-model", "provenance file as JSON", A+"pack/mod.rs:72",
  [A+"status.rs:135"],
  "An unreadable or unparsable item file is dumped as null with no note.",
  "let text = p.file.read(root).unwrap_or_default();\nlet value = forge_core::yaml::parse_strict(&text).unwrap_or(Value::Null);",
  "smell")

f("DR3", "packs-loading-model", "items of a pack by kind", A+"pack/mod.rs:95",
  [A+"status.rs:116"],
  "Item kinds are listed by hand in dump, and again (a different subset: no tools/roles/commands) in status provenance(); a new kind needs both edits.",
  "\"rules\": of(catalog.rules()...), \"policies\": ..., \"commands\": of(catalog.commands()...)",
  "smell")

f("DUP", "packs-loading-model", "whether an id names an item or its pack", A+"pack/test.rs:42",
  [A+"report/mod.rs:467", A+"report/mod.rs:387"],
  "Same 'id equals or is under pack n/' test written in pack test and Report::about; no id method owns it.",
  "ids.iter().any(|n| id == n || id.starts_with(&format!(\"{n}/\")))\nlet is = |id: &str| id == item || id.starts_with(&pack_prefix);",
  "drift")

f("DUP", "guard-commands", "tool and specifier of a Tool(specifier) text", A+"pack/policy.rs:73",
  ["crates/forge-guard/src/permission.rs:80"],
  "Policy cases parse `Tool(specifier)` with a narrower tool alphabet than PermissionRule::parse; a case naming an MCP tool with '-' is read as a shell command.",
  "tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')   vs   matches!(c, '_' | '-' | '*')",
  "drift",
  "")

f("DEAD", "guard-commands", "whether a role is empty, for a guard", A+"pack/policy.rs:46",
  [A+"hook/runtime/mod.rs:200"],
  "`|| !self.root.exists()` is never true: write_case created the directory just before.",
  "self.facts.role_is_empty(role) || !self.root.exists()",
  "smell")

f("NAME", "guard-commands", "behaviour state of a policy in a case", A+"pack/policy.rs:50", [],
  "NoCounts holds and serves the case's accumulated behaviour states.", "struct NoCounts<'a>(&'a BTreeMap<String, BehaviourState>);", "smell")

f("LIT", "guard-commands", "what the guard reads a call as", A+"pack/policy.rs:142", [],
  "Bare start moment 1_000_000 ms.", "let mut now = Moment(1_000_000);", "smell")

f("INV1", "documents-config", "a case project's forge.yaml", A+"pack/project.rs:33",
  [A+"forge_yaml.rs:35", A+"forge_yaml.rs:54"],
  "forge.yaml's wire shape (packs.add, decisions, the word project) is written by literal keys in forge-app, beside forge_yaml.rs's own editor of the same file.",
  "let section = obj.entry(\"packs\")...; let add = section.entry(\"add\")...; decisions.entry(rule.id.to_string()).or_insert_with(|| json!(\"project\"));",
  "drift")

f("DUP", "documents-config", "placeholder filled in a test file text", A+"pack/project.rs:57",
  ["crates/forge-core/src/template.rs:83", A+"pack/project.rs:165"],
  "Placeholders {requirements}, {name}, {version} filled with str::replace instead of forge_core::template.",
  "t.replace(\"{requirements}\", &self.requirements)\nrequirement.replace(\"{name}\", &p.name).replace(\"{version}\", &p.version)",
  "drift")

f("DUP", "tool-run", "tools a rule's enforcements run", A+"pack/project.rs:75",
  ["crates/forge-packs/src/model/items.rs:499", A+"report/sources/rules.rs:77", "crates/forge-check/src/exec/shell.rs:210", "crates/forge-packs/src/load/checks.rs:275"],
  "pack test counts extension code tools and {op:tool/op} tools; Enforcement::tools (used by the report's why_not_in) counts neither. {op:} is re-parsed from script text in three crates instead of once at load (DR1).",
  "script.split(\"{op:\").skip(1).filter_map(|s| s.split_once('/').and_then(|(t, _)| ToolId::parse(t).ok()))",
  "drift",
  "")

f("DUP", "servers", "tools whose type service a rule needs", A+"pack/project.rs:130",
  ["crates/forge-model/src/plan.rs:239"],
  "type_project takes only the language's types tool; plan.type_tools also counts tools a served operation calls, so a rule asking only a served operation gets no serve.types.tests project.",
  "let asks = rule.enforce.iter().any(|e| e.asks_types(true));\nlet Some((tool, _)) = language.and_then(|l| l.types.as_ref()).filter(|_| asks) else {",
  "drift")

f("SIZE", "servers", "type service test project of a case", A+"pack/project.rs:123", [],
  "58 lines mixing selection, package defaults and file filling.", "pub(super) fn type_project(", "smell")

f("INV6", "apply-writing", "tool configs apply writes, written in a case project", A+"pack/judge.rs:62",
  ["crates/forge-apply/src/write.rs:168"],
  "pack test writes the desired tool configs and include edits itself with write_files, not through apply's one writer; whatever the writer adds (modes, record) is not what the case runs against.",
  "write_files(loaded.base(), &written).map_err(|e| e.to_string())?;",
  "drift")

f("DUP", "report-status", "text of a skipped rule run", A+"pack/judge.rs:237",
  ["crates/forge-check/src/outcome.rs:59"],
  "Skip::note returns None for Unmet(None) and pack test writes that case's text itself.",
  "s.note(rule).map_or_else(|| \"skipped: its condition does not hold\".to_owned(), |n| n.text)",
  "smell")

f("DR5", "packs-loading-model", "verdict of a rule case", A+"pack/judge.rs:287", [],
  "Expect::Fails returns early above, yet is matched again; and a missing `says` defaults to \"\", which every text contains, so the case would pass on anything.",
  "Expect::NoMatch | Expect::Fails => {   ...   .map_or(\"\", |(_, s)| s.as_str());",
  "smell")

f("LIT", "servers", "wait while a case's type service loads", A+"pack/judge.rs:100",
  ["crates/forge-services/src/policy.rs:55"],
  "Poll interval, load wait and retry count are bare numbers in forge-app, outside forge_services::policy::WAITS (DR13).",
  "std::thread::sleep(Duration::from_millis(500));  const TYPES_LOADED_WAIT: Duration = Duration::from_secs(180);  for _ in 0..2 {",
  "smell")

f("LIT", "git-change-turn", "case head commit", A+"pack/judge.rs:51", [],
  "Commit identity and message inline.", "vec![\"-c\", \"user.name=forge\", \"-c\", \"user.email=forge@localhost\", \"commit\", \"-q\"]", "smell")

f("DR9", "state-cache", "case packages installed once per manifest set", A+"pack/install.rs:133",
  [],
  "The marker's existence alone means 'installed'; its key is written but never compared.",
  "if !marker.is_file() { ... std::fs::write(&marker, key).map_err(io)?; }",
  "smell")

f("ERR", "tool-resolution-provision", "case packages installed once per manifest set", A+"pack/install.rs:131", [],
  "A poisoned install-lock map turns into no lock at all (two cases may install the same project at once); remove_dir_all error ignored.",
  "let lock = self.installs.lock().map(|mut m| m.entry(name.to_string()).or_default().clone()).ok();",
  "smell")

f("SIZE", "tool-resolution-provision", "case packages installed once per manifest set", A+"pack/install.rs:106", [],
  "57 lines; the same error text written twice for two let-else arms.",
  "\"the ecosystem {id} gives no install and environment: the case's tests.deps cannot be installed\"  (x2)", "smell")

f("LIT", "tool-run", "timeout of a case package install", A+"pack/install.rs:21", [],
  "Bare 600 s policy number in forge-app.", "const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);", "smell")

f("INV3", "paths-files", "installed environments linked into a case repository", A+"pack/install.rs:41", [],
  "Writes .git/info/exclude directly (git's layout outside the Git port); an unreadable exclude is read as empty and overwritten.",
  "let info = dir.join(\".git\").join(\"info\"); ... let mut text = std::fs::read_to_string(&file).unwrap_or_default();",
  "smell")

f("DR9", "state-cache", "case repository and run state cleared", A+"pack/files.rs:67",
  [A+"pack/rules.rs:132", "crates/forge-services/src/server.rs:31"],
  "pack test knows the per-repository state directory's layout (which entries are the type service's, by TYPES_STEM prefix) and deletes in it directly; the state dir's owner is forge-core/forge-services.",
  "entries.filter(|e| !e.file_name().to_string_lossy().starts_with(forge_services::server::TYPES_STEM))",
  "smell")

f("ERR", "packs-loading-model", "rule cases run on a pool", A+"pack/rules.rs:68", [],
  "A poisoned lock drops prepared cases silently: they are neither run nor counted as failed.",
  "if let Ok(mut v) = prepared.lock() { v.push(p); }  ...  prepared.into_inner().unwrap_or_default()",
  "smell")

f("LIT", "packs-loading-model", "rule cases run on a pool", A+"pack/rules.rs:61", [],
  "Chunk size 16 bare (CASES_PER_REPOSITORY is named, this is not).", "all.chunks(16)", "smell")

# ---------------- report ----------------
f("DUP", "report-status", "whether the capability selector is on here", A+"report/sources/machine.rs:62",
  [A+"hook/runtime/mod.rs:149", A+"apply/ask.rs:82"],
  "Selector state is derived three times: an unreadable selector configuration shows its error in status but is treated as NoConsent by the hook; the FORGE_CAPABILITIES switch is checked separately in each.",
  "Err(e) => e.to_string(),   vs   _ => SelectorHere::Off(OffReason::NoConsent),",
  "drift")

f("ERR", "report-status", "capabilities section", A+"report/sources/machine.rs:74", [],
  "An unreadable capability log shows zero counts; an unreadable catalogue counts zero entries.",
  "CapabilityLog::new(&world.home, &self.loaded.repo).counts().unwrap_or_default();  here.count(c.catalogue, &read).unwrap_or(0)",
  "smell")

f("SIZE", "report-status", "capabilities section", A+"report/sources/machine.rs:59", [],
  "52 lines: selector state, counts and inactive reasons in one function.", "pub(super) fn capabilities(&self) -> CapabilitiesSection {", "smell")

f("DUP", "report-status", "open include setup (text)", A+"report/sources/machine.rs:120",
  [A+"apply/round.rs:91"],
  "\"add forge's include to {path}\" written in the report and in apply's question.",
  "why: format!(\"add forge's include to {}\", c.path)", "drift")

f("DUP", "servers", "label of a server", A+"report/sources/machine.rs:187",
  ["crates/forge-services/src/mcp/mod.rs:35"],
  "status invents 'the {m} MCP server' while forge-services names the server by its tool's serve.mcp.label; the server's records and notes use the pack label.",
  "names.push((ServerName::Mcp { server }, format!(\"the {m} MCP server\")));",
  "drift")

f("DR9", "report-status", "whether the commit check is installed", A+"report/sources/machine.rs:217", [],
  "Any recorded file that the desired state writes executable counts as the commit check; meaning inferred from a file mode instead of a typed record.",
  "Recorded::File { path, .. } if desired.files.iter().any(|f| &f.path == path && f.mode == FileMode::Executable)",
  "smell")

f("ERR", "report-status", "CI command lines", A+"report/sources/machine.rs:246",
  ["crates/forge-check/src/change.rs:296"],
  "A git error and 'no default branch' both become main; forge check says 'there is no default branch' for the same repository.",
  "default_branch().ok().flatten().unwrap_or_else(|| \"main\".to_owned())",
  "smell")

f("LIT", "report-status", "program name in report text", A+"report/sources/machine.rs:248",
  [A+"report/text.rs:178", "crates/forge-core/src/lib.rs:38"],
  "claude-forge written as a literal where forge_core::PROGRAM exists.",
  "vec![format!(\"claude-forge check --since origin/{branch}\"), \"claude-forge check --all\".to_owned()]",
  "smell")

f("DR2", "report-status", "named progress states", A+"report/sources/mod.rs:274", [],
  "Progress counts by matching the text of other lines' state fields; MoveLine.state and AuditLine.status are &'static str, not enums (DR4/DR7).",
  "moves.iter().filter(|m| m.state == \"open\")  audits.iter().filter(|a| a.status == \"unsatisfied\")",
  "smell")

f("SIZE", "report-status", "report of one level", A+"report/sources/mod.rs:198", [],
  "64 lines.", "pub(crate) fn build(s: Sources<'_, '_, '_>) -> Report {", "smell")

f("INV2", "report-status", "whether a deferred condition holds on this machine", A+"report/sources/rules.rs:259",
  ["crates/forge-check/src/run/plan.rs:154", A+"report/sources/rules.rs:172"],
  "The report recomputes the run's gate (Deferred and not holds) instead of reading one owner; rules.rs judges the same atoms twice (deferred() and not_applicable()).",
  "if let Some(v) = deferred.map(|ru| judge.eval(&r.rule.when, ru.unit)).find(|v| !v.holds())",
  "drift")

f("DUP", "report-status", "why an enforcement is not enforced", A+"report/sources/rules.rs:105", [],
  "For an unsatisfied audit the reason is read from the tool spec's audit text instead of AuditStatus::Unsatisfied's own reason; if the spec has none it falls to 'not active here'.",
  "why = self.specs.get(&t.tool).and_then(|s| s.audit.as_ref()).map(|a| a.unsatisfied.clone());",
  "smell")

f("LIT", "report-status", "audit status text of a rule's tool", A+"report/sources/rules.rs:197", [],
  "Satisfied's text is hand-written while the other statuses use Into<&str>.",
  "Some(AuditStatus::Satisfied) => (\"satisfied\", None),", "smell")

f("DUP", "report-status", "what keeps a release from an operation (text)", A+"report/sources/tools.rs:78",
  ["crates/forge-tools/src/ops.rs:98", "crates/forge-tools/src/resolve.rs:207", A+"report/sources/tools.rs:96"],
  "The Cannot and NotCovered sentences are the Display of Refusal/Unavailable minus the 'not enforced:' prefix, written again here.",
  "Some(format!(\"{tool} {version} cannot {op}{need}\"))  /  format!(\"{tool} {version}: no Forge tool file covers it (Forge drives {tool} {o} and later)\")",
  "drift")

f("DUP", "report-status", "a change as forge diff shows it", A+"report/sources/mod.rs:183",
  [A+"apply/round.rs:140"],
  "change_lines marks machine-only changes in the diff header; apply's setup preview calls unified() directly without the marker.",
  "path.push_str(\" (this machine, not committed)\");  vs  crate::report::unified::unified(&c.path.to_string(), ...)",
  "drift")

f("ERR", "report-status", "a section's entries about an item", A+"report/mod.rs:409", [A+"report/mod.rs:441"],
  "Emptiness is decided by serialising the section and a serialisation error becomes Null; Report::json drops a section that fails to serialise.",
  "let json = serde_json::to_value(&s).unwrap_or_default();   if let Ok(Value::Object(m)) = serde_json::to_value(s) {",
  "smell")

f("VIS", "report-status", "report model", A+"report/mod.rs:17", [A+"lib.rs:43"],
  "report is `pub mod` and every line type/method is pub, but nothing outside forge-app uses them (forge-cli does not).",
  "pub mod report;  pub struct ForgeLine { pub version: String, ...", "smell")

f("DR4", "report-status", "report line fields", A+"report/mod.rs:58", [],
  "Meaning in bools and strings: PackLine::Inactive.explain_only bool, ForgeLine.level/RuleLine.kind/origin as &'static str beside existing enums.",
  "explain_only: bool,  pub level: &'static str,  pub kind: &'static str,", "smell")

f("SIZE", "report-status", "a section as text", A+"report/text.rs:155", [],
  "76-line match.", "pub(super) fn text(&self, out: &mut String) {", "smell")

f("NAME", "report-status", "kind text of an enforcement", A+"report/sources/rules.rs:34",
  [A+"host/mod.rs:50"],
  "kind_of here is an enforcement's label; host::kind_of is a tool's ToolKind.", "fn kind_of(e: &Enforcement) -> String {", "smell")

f("NAME", "packs-loading-model", "rule case made ready to run", A+"pack/mod.rs:155",
  [A+"pipeline.rs:158"],
  "pack::Prepared (a rule case) and pipeline::Prepared (a level's prepared changes) share a name in one crate; pack::Shared collides with Audience::Shared/SettingsTarget::Shared.",
  "struct Prepared<'r> {   /   pub(crate) struct Prepared {", "smell")

with open(sys.argv[1], "w") as out:
    for d in L:
        out.write(json.dumps(d, ensure_ascii=False) + "\n")
print(len(L))
