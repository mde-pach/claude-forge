A="crates/forge-apply/src/"
X=[]
def x(code,family,concept,at,others,what,evidence,severity,input=""):
    d=dict(code=code,family=family,concept=concept,at=at,others=list(others),what=what,evidence=evidence,severity=severity)
    if input: d["input"]=input
    X.append(d)
# ---- defects
x("DUP","apply-writing","norm texts a pack's written files hold",A+"desired/norms.rs:65",[A+"desired/norms.rs:93","crates/forge-app/src/hook/decide/norms.rs:19","crates/forge-app/src/hook/cache.rs:302"],
  "render joins a pack's norm texts with blank lines; texts_of reads them back by splitting on blank lines. A norm whose text holds a blank line comes back as two texts, neither equal to the holding text, so the session tells the agent the norm no longer applies.",
  "body.split(\"\\n\\n\").map(str::trim).filter(|t| !t.is_empty() && *t != DEFAULTS)",
  "defect","a pack norm `text: \"Use X.\\n\\nNever Y.\"`: after apply, every session reports `This no longer applies: Use X.` and `This no longer applies: Never Y.`")
x("DUP","apply-writing","norms of a plan by file",A+"desired/norms.rs:124",["crates/forge-app/src/hook/cache.rs:291"],
  "Two selections of a pack's holding norms. by_file drops a text already written for an earlier pack (`seen`); forge-app pack_norms keeps it in every pack. The session then sees the second pack's norm as holding but unwritten; spec 05.5 sides with by_file, so the forge-app copy is the wrong one.",
  "if text.is_empty() || !seen.insert(text.clone()) { continue; }",
  "defect","packs a and b both carry the norm text `Pin versions.`: b's files hold nothing, pack_norms(b).holding=[`Pin versions.`], so every session tells `This project now uses b: Pin versions.`")
x("DOC","apply-writing","failure text of an accepted setup",A+"setup/mod.rs:128",[A+"setup/propose.rs:349",A+"setup/propose.rs:246",A+"setup/mod.rs:97"],
  "SetupFailure.failed is documented as the failing action's text, and proposal-time failures use the failing action's text, but accept uses the proposal's `failed`, which is the FIRST action that has a failed text whatever fails.",
  "failed: setup.actions.iter().find_map(|a| a.failed.clone()),  /  failed: p.failed.clone().unwrap_or_else(|| p.what.join(\", \"))",
  "defect","setup with action A {what: add config, failed: could not add config} and action B {operation: lock, failed: lock failed}; B's command fails → `<title>: could not add config (...)`")
x("ERR","apply-writing","accepted setup put back on failure",A+"setup/mod.rs:149",[A+"setup/mod.rs:138",A+"setup/mod.rs:143",A+"write.rs:71"],
  "put_back discards perform_all's error, and snapshots files with read_to_string().ok(): a non-UTF-8 file reads as absent both before and after, so it is never restored, and when the undo's before (read_to_string) disagrees with write::current (lossy) the undo stops with Changed, silently. accept then reports only the original failure, claiming everything is back.",
  "let _ = perform_all(undo.iter(), bases);",
  "defect","a declared lock/manifest containing a Latin-1 byte changed by a failing setup operation stays changed while the error says it was put back")
x("DUP","apply-writing","keys a setup step's file lacks",A+"setup/edit.rs:153",[A+"setup/edit.rs:15",A+"setup/mod.rs:214"],
  "lacking checks only whether a top-level key of a TOML step exists; toml_add merges nested tables deeply. write_action returns Ok(None) without writing when lacking() is empty, so a nested key the step would add is never written (05.81 says deeply).",
  ".filter(|(k, _)| !table.is_some_and(|t| t.contains_key(k)))",
  "defect","toml step keys {tool: {a: 1}} on a file `[tool]\\nb = 2`: lacking → [] so write_action writes nothing; the overlay proposal (file_edit) adds `a = 1`")
x("DUP","apply-writing","setup action's value of each key",A+"setup/edit.rs:143",["crates/forge-check/src/exec/keys.rs:153"],
  "Two listings of a file-editing step's keys and values: forge-apply lacking covers toml, ini, json and yaml; forge-check setup_values covers toml, ini, json and returns nothing for yaml. A `keys` enforcement naming a yaml action gets no values from forge-check.",
  "SetupStep::Json(e) => BTreeMap::from([(e.key(), as_text(&e.value))]),\n        _ => BTreeMap::new(),",
  "defect","a keys enforcement whose setup action is `yaml: {key: x, value: 1}`: forge-check's expected values are empty while write_action reports `x = 1`")
x("DUP","notes-text-output","value as text",A+"setup/edit.rs:135",["crates/forge-core/src/keypath.rs:11","crates/forge-check/src/exec/keys.rs:166"],
  "Copies of 'a JSON value as text'. forge-core keypath::text renders null as \"\" and whole floats without fraction; setup/edit.rs shown and forge-check as_text render null as \"null\" and 1.0 as \"1.0\".",
  "Value::String(s) => s.clone(),\n        other => other.to_string(),",
  "drift","value null: shown → \"null\", keypath::text → \"\"; value 1.0: \"1.0\" vs \"1\"")
x("DUP","paths-files","repository path of a unit-relative path",A+"setup/mod.rs:103",["crates/forge-core/src/relpath.rs:84","crates/forge-model/src/files.rs:220","crates/forge-tools/src/config/mod.rs:37","crates/forge-app/src/pipeline.rs:291"],
  "Five joins of a directory and a relative path; forge-core relpath::join drops empty and `.` segments, this one does not.",
  "if dir.is_empty() { rel.to_owned() } else { format!(\"{dir}/{rel}\") }",
  "drift","join(\"pkg\", \"\") → \"pkg/\" here, \"pkg\" in forge-core; join(\"\", \"./a\") → \"./a\" vs \"a\"")
x("DUP","state-cache","whether a text is a sha256",A+"record.rs:237",["crates/forge-core/src/hash.rs:33"],
  "Second sha256 check; Sha256Hex::parse accepts uppercase (normalising), is_hash refuses it. The record keeps hashes as String instead of Sha256Hex.",
  "s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))",
  "drift","hash `ABC…` (64 uppercase hex): Sha256Hex::parse Ok, record refuses it")
x("DUP","apply-writing","current text of a file apply touches",A+"write.rs:71",[A+"actual.rs:39",A+"setup/mod.rs:138","crates/forge-app/src/apply/round.rs:232","crates/forge-app/src/hook/runtime/mod.rs:301"],
  "Several readers of 'the file as it is': Actual::text errors on non-UTF-8, write::current reads lossy, setup accept and forge-app is_stale read non-UTF-8 as absent.",
  "Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),",
  "drift","a file with bytes FF FE: Actual::text → Err, current → Some(\"\\u{FFFD}\\u{FFFD}\"), accept snapshot → None")
x("DUP","apply-writing","text as the project's formatter leaves it",A+"setup/propose.rs:52",[A+"diff/mod.rs:98"],
  "Overlay::changes repeats Differ::formatted (format bytes, fall back to the input on non-UTF-8 output).",
  "String::from_utf8(format.format(t.as_bytes(), rel)).unwrap_or_else(|_| t.clone())",
  "drift")
x("DUP","project-facts","files of a role in a unit",A+"setup/propose.rs:193",["crates/forge-model/src/facts.rs:209"],
  "role_files re-matches the role's patterns over the unit's files instead of asking ProjectFacts::role_files_in, which reads the role index (the deepest unit holding each file). An invalid role name silently gives no file.",
  "u.files().iter().map(|f| u.path_of(f)).filter(|p| r.matches(facts.files(), facts.units(), p)).collect()",
  "drift")
x("DUP","packs-loading-model","setup action by id",A+"setup/mod.rs:172",[A+"setup/mod.rs:205","crates/forge-check/src/exec/keys.rs:161","crates/forge-packs/src/load/items.rs:157"],
  "The lookup of a setup's action by id is written inline four times (twice in the same module); no Setup::action(id).",
  "setup.actions.iter().find(|a| a.id.as_ref() == Some(action))",
  "smell")
x("DUP","documents-config","segments of a JSON pointer",A+"setup/edit.rs:38",["crates/forge-packs/src/model/support.rs:544","crates/forge-tools/src/config/mod.rs:306","crates/forge-packs/src/model/setup.rs:43"],
  "Three copies of RFC 6901 decoding; JsonEdit::key shows the same pointer without decoding.",
  "KeyPath::new(pointer.split('/').skip(1).map(|p| p.replace(\"~1\", \"/\").replace(\"~0\", \"~\")))",
  "drift","pointer `/a~1b`: pointer_path → [\"a/b\"], JsonEdit::key → \"a~1b\" in the advice")
x("DUP","tool-resolution-provision","Forge's layer path of an include tool",A+"desired/tools.rs:157",["crates/forge-tools/src/config/mod.rs:160","crates/forge-tools/src/config/mod.rs:459"],
  "forge-apply rebuilds `{FORGE_LAYERS}/{file}` and the include value from it instead of forge-tools' forge_layer; forge-tools itself rebuilds it in include_edits.",
  "let layer = format!(\"{}/{}\", config::FORGE_LAYERS, inc.file);",
  "drift")
x("DUP","tool-resolution-provision","key path under the table a config is found in",A+"desired/tools.rs:108",["crates/forge-packs/src/model/tool_config.rs:73","crates/forge-tools/src/config/mod.rs:402"],
  "under() looks the location up again from the written file's directory and re-matches Within's variants, though Within::table() exists and forge-tools' targets() had the within of each ConfigWrite.",
  "Within::Table(t) => t,\n            Within::File | Within::Section(_) => Vec::new(),",
  "drift")
x("DUP","tool-resolution-provision","codes of an enforcement in effect",A+"desired/tools.rs:50",["crates/forge-model/src/plan.rs:206"],
  "layer_entry re-decides EnforcementHere::codes_on (all codes when in effect, `on` for some codes) with an extra not-configured arm.",
  "Effect::InEffect => t.codes.iter().map(String::as_str).collect(),\n        Effect::SomeCodes { on, .. } => on.clone(),",
  "drift")
x("DUP","tool-resolution-provision","owned-key level as written",A+"desired/tools.rs:351",["crates/forge-tools/src/config/mod.rs:490"],
  "forge-apply re-decides how forge-tools' dialect writes a string level (as a TOML value) to record and compare it; a TOML parse failure falls back to the raw string.",
  "Value::String(s) => forge_core::toml_doc::parse(&format!(\"v = {s}\"))",
  "drift")
x("DUP","packs-loading-model","tool operations an enforcement's actions call",A+"desired/formatters.rs:30",["crates/forge-app/src/report/sources/tools.rs:50","crates/forge-packs/src/model/items.rs:333"],
  "The (tool, op) calls of an enforcement are re-extracted with the same filter_map in forge-apply and forge-app; forge-packs offers tools() only.",
  "Action::Tool { tool, op, .. } => Some((tool, op)),",
  "smell")
x("DUP","project-facts","role's effective patterns as globs",A+"desired/meta.rs:71",["crates/forge-model/src/plan/scope.rs:76"],
  "Two renderings of a role's patterns as globs with '!' for exclusion.",
  "Polarity::Exclude => format!(\"!{}\", x.glob),",
  "drift")
x("DR2","apply-writing","whether a plan item is active",A+"desired/meta.rs:21",[A+"desired/mod.rs:262",A+"desired/mod.rs:311",A+"desired/meta.rs:41","crates/forge-model/src/plan.rs:265"],
  "forge-apply re-derives activity as `placement.at().is_some()` while RulePlan/PolicyPlan::is_active() exist (and meta.rs uses is_active() for policies two lines below).",
  "plan.rules().filter(|r| r.placement.at().is_some() && r.binding.audience() == Binds::Everyone)",
  "smell")
x("DR2","apply-writing","whether an item binds the project",A+"desired/formatters.rs:43",[A+"desired/meta.rs:21",A+"desired/meta.rs:26",A+"desired/meta.rs:41","crates/forge-model/src/decisions.rs:73"],
  "Binding::binds_project() exists; forge-apply compares audience() with Everyone itself in four places.",
  "plan.rules().filter(|r| r.binding.audience() == Binds::Everyone)",
  "smell")
x("DUP","apply-writing","settings file of an audience at a level",A+"record.rs:277",[A+"desired/mod.rs:189",A+"desired/mod.rs:198",A+"desired/mod.rs:330",A+"desired/mod.rs:343"],
  "The record reader re-states which settings files hold which audience; the builder decides it in shared_target/machine_target/servers. Nothing keeps them in step.",
  "(Level::Project, Audience::Shared) => {\n                vec![self.bases.settings(SettingsFile::Settings), self.bases.settings(SettingsFile::Mcp)]",
  "drift")
x("DUP","apply-writing","settings file of this machine's entries",A+"desired/mod.rs:198",[A+"desired/mod.rs:189"],
  "machine_target repeats shared_target's user arm and differs only by Local at project level.",
  "Level::User => (self.bases.settings(SettingsFile::Settings), Audience::Machine),",
  "smell")
x("DUP","state-cache","places Forge writes owned files",A+"record.rs:289",[A+"desired/mod.rs:336",A+"desired/commit.rs:81",A+"desired/norms.rs:11"],
  "The record refuses an owned file outside a dot directory, a commit hook or Claude's directory; the builder writes server files at any repository path the pack's serve.mcp `files` names. A pack server file not under a dot directory is written, recorded, then the record is refused.",
  "let in_dot_dir = rel.starts_with('.') && rel.contains('/');",
  "drift","a serve.mcp facet with files {serena.yml: …}: apply writes and records it; the next read fails `serena.yml: Forge writes no owned file there`")
x("DUP","apply-writing","git commit hook name",A+"desired/commit.rs:81",[A+"record.rs:235"],
  "\"pre-commit\" is spelled in the builder and again as record.rs COMMIT_HOOK.",
  "path: ArtifactPath::base(&format!(\"{dir}/pre-commit\")).ok()?,",
  "drift")
x("DUP","apply-writing","command the commit-time check runs",A+"diff/blocks.rs:10",[A+"desired/commit.rs:12",A+"desired/commit.rs:19","crates/forge-core/src/lib.rs:38","crates/forge-app/src/apply/round.rs:87","crates/forge-app/src/apply/tour.rs:151"],
  "The check command and the program name are literals in four forge-apply places and two forge-app messages; forge-core PROGRAM is unused for them. CHECK_COMMAND must stay a substring of CHECK by hand.",
  "const CHECK_COMMAND: &str = \"claude-forge check\";",
  "drift")
x("LIT","capabilities","permission for the use command",A+"desired/mod.rs:119",["crates/forge-core/src/lib.rs:38"],
  "The program name and Claude Code's Bash tool name are hard-coded in the permission rule.",
  "const USE_ALLOW: &str = \"Bash(claude-forge use *)\";",
  "smell")
x("DUP","apply-writing","Forge's own file names",A+"desired/mod.rs:116",[A+"place.rs:225","crates/forge-app/src/project.rs:24",A+"write.rs:114",A+"desired/norms.rs:21",A+"desired/norms.rs:11"],
  "PROJECT_ASKS re-spells forge.yaml, forge.lock (SHARED_RECORD), .forge (FORGE_DIR) and the norms glob (RULES_DIR + stem) as literals.",
  "&[\"Edit(forge.yaml)\", \"Edit(forge.lock)\", \"Edit(.forge/**)\", \"Edit(.claude/rules/forge-*.md)\"];",
  "drift")
x("DUP","paths-files","Forge's directory in a repository",A+"write.rs:114",["crates/forge-model/src/files.rs:15","crates/forge-app/src/hook/cache.rs:372","crates/forge-app/src/pack/mod.rs:35",A+"desired/tools.rs:347","crates/forge-tools/src/config/mod.rs:19","crates/forge-tools/src/config/mod.rs:21","crates/forge-app/src/project.rs:24"],
  "`.forge` and `.forge/personal` are spelled in at least four crates; no single owner of the layout.",
  "const FORGE_DIR: &str = \".forge\";  /  const PERSONAL_IGNORE: &str = \".forge/personal/.gitignore\";",
  "drift")
x("INV7","servers","MCP tool name of a server",A+"desired/mod.rs:334",["crates/forge-app/src/host/hooks.rs:95","crates/forge-app/src/host/wire.rs:75","crates/forge-guard/src/permission.rs:5"],
  "Claude Code's MCP tool naming is built in forge-apply; INV7 keeps Claude Code tool names in forge-app's host module, which already builds `mcp__{server}__{tool}`.",
  "one(format!(\"mcp__{name}\"))",
  "drift")
x("INV7","apply-writing","reviewer definition path",A+"desired/mod.rs:122",["crates/forge-app/src/host/mod.rs:81"],
  "The reviewer agent's name is spelled in forge-apply as a path and in host as REVIEWER; Claude Code agent files are host knowledge.",
  "pub const REVIEWER_FILE: &str = \"agents/quality-reviewer.md\";",
  "drift")
x("INV7","apply-writing","Claude Code settings layout",A+"desired/mod.rs:304",[A+"place.rs:213","crates/forge-app/src/pipeline.rs:145","crates/forge-app/src/host/hooks.rs:170"],
  "Claude Code's settings files and keys (hooks.<event>, permissions.*, sandbox.*, mcpServers, enabledMcpjsonServers, enabledPlugins) are written in forge-apply, and forge-app re-reads `settings.json`/enabledPlugins outside both host and Bases::settings.",
  "self.entry(target.clone(), KeyPath::new([\"hooks\", event.as_str()]), Value::Array(vec![group.clone()]));",
  "smell")
x("DUP","apply-writing","user settings file",A+"place.rs:215",["crates/forge-app/src/pipeline.rs:145"],
  "forge-app joins `settings.json` to Claude's directory to read user plugins instead of asking Bases::settings.",
  "(Level::User, _) => \"settings.json\",",
  "drift")
x("DUP","state-cache","shared record path of a level",A+"place.rs:200",["crates/forge-app/src/hook/scope.rs:117","crates/forge-app/src/hook/cache.rs:368","crates/forge-app/src/remove.rs:40"],
  "forge-app joins SHARED_RECORD to the root itself, re-spells the machine record's `record.toml`, and decides 'applied' from the file's existence (DR9).",
  "let applied = if root.join(SHARED_RECORD).is_file() || world.home.machine_record(&repo).is_file() {",
  "drift")
x("DUP","documents-config","YAML block of a key",A+"edit/block.rs:75",["crates/forge-app/src/forge_yaml.rs:77","crates/forge-app/src/forge_yaml.rs:101"],
  "Two hand-written YAML line editors: block.rs (block_end/key_line/child_indent/indent_of) and forge-app forge_yaml.rs walk a key's block, its children's indentation and trailing blanks with their own loops.",
  "let inside = t.is_empty() || t.starts_with('#') || indent_of(l) > own || (own == 0 && t.starts_with(\"- \"));",
  "drift")
x("DUP","paths-files","whether a path is at or under a directory",A+"place.rs:74",["crates/forge-app/src/hook/cache.rs:50","crates/forge-check/src/exec/mod.rs:293","crates/forge-tools/src/launch.rs:175","crates/forge-tools/src/served.rs:153",A+"setup/propose.rs:324"],
  "The 'at or under' test is written in at least six places across crates; forge-core relpath has no owner for it.",
  "self.rel == dir || self.rel.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))",
  "smell")
x("DUP","report-status","stopped write message",A+"write.rs:36",["crates/forge-app/src/writing.rs:93"],
  "WriteError::Stopped's text is re-spelled by forge-app instead of rendering the error.",
  "#[error(\"forge: stopped. Re-run with --force to overwrite, or move the files away.\")]",
  "drift")
x("DUP","apply-writing","what apply writes for a rule's tool configs",A+"desired/mod.rs:173",["crates/forge-app/src/pack/judge.rs:76"],
  "forge-app pack judge turns tool_configs' includes into texts itself (Edited/Created only, no formatter) and writes them with its own write_files, beside the one writer.",
  "if let IncludeEdit::Edited(t) | IncludeEdit::Created(t) = i.edit {",
  "smell")
x("DUP","apply-writing","whether the commit check is git's hook",A+"artifact.rs:67",["crates/forge-app/src/report/sources/machine.rs:221"],
  "forge-app recognises git's hook by FileMode::Executable instead of Consent::Proposal(GitHook) or a typed field: any future executable owned file would read as the commit check.",
  "f.mode == forge_apply::artifact::FileMode::Executable",
  "drift")
# ---- DEAD
x("DEAD","apply-writing","whether a drift makes its change stuck",A+"change.rs:198",[A+"diff/files.rs:53",A+"diff/blocks.rs:58"],"Drift::is_stuck has no caller; the diff decides stuck inline.","pub fn is_stuck(&self) -> bool {","smell")
x("DEAD","state-cache","whether a record lists no artifact",A+"record.rs:439",[],"Record::is_empty has no caller in any crate.","pub fn is_empty(&self) -> bool {","smell")
x("DEAD","apply-writing","files a setup proposal changes",A+"setup/mod.rs:86",["crates/forge-app/src/apply/round.rs:222"],"SetupProposal::files has no caller; forge-app collects accept()'s returned paths.","pub fn files(&self) -> Vec<&ArtifactPath> {","smell")
# ---- DR / ERR / misc
x("DR7","state-cache","one record store read",A+"record.rs:380",[],
  "Refused vs Unreadable is decided by matching the TOML error message text.",
  "if message.starts_with(\"unknown field\") {",
  "drift","a toml release rewording `unknown field` turns a refused record into `unreadable`")
x("DOC","state-cache","records of a level",A+"record.rs:405",[],
  "The doc points to [`Record::stores`], which does not exist; the stores come back in the tuple.",
  "/// missing record reads as empty; [`Record::stores`] says which exist.",
  "smell")
x("ERR","state-cache","record store from its wire",A+"record.rs:356",[],
  "A shared record with `forge` but no `claude_code_min`/`plan` is accepted with empty strings instead of refused (render always writes them).",
  "claude_code_min: w.claude_code_min.unwrap_or_default(),\n            plan: w.plan.unwrap_or_default(),",
  "smell")
x("DUP","state-cache","record meta on the wire",A+"record.rs:474",[A+"record.rs:354"],
  "Meta↔Wire is copied field by field in render_store and in Reader::read; adding a key needs both.",
  "w.forge = Some(m.forge.clone());\n        w.claude_code_min = Some(m.claude_code_min.clone());",
  "smell")
x("ERR","state-cache","JSON value of a recorded value",A+"record.rs:59",[],
  "A recorded JSON text that does not parse becomes null; RecValue keeps text rather than the parsed value (DR1).",
  "RecValue::Json(j) => serde_json::from_str(j).unwrap_or(Value::Null),",
  "smell")
x("ERR","apply-writing","change of one tool config for includes",A+"diff/includes.rs:53",[A+"diff/entries.rs:53"],
  "With edits pending but the resulting text equal to the original, includes_of returns without settling the record ops; entries_of settles them in the same situation.",
  "(false, Some(t)) if Some(&t) == c.text.as_ref() => return Ok(()),",
  "drift","a dialect remove_include returning the same text as Removal::Text: the recorded include is never removed from the record")
x("ERR","apply-writing","commit-time check artifact of a repository",A+"desired/commit.rs:76",[A+"desired/commit.rs:51"],
  "An unreadable manager file, or a manager YAML that does not parse, returns None from artifact(): no block, no git hook and no word to the person.",
  "let text = actual.text(&path).ok()?;\n        let (form, lines) = block_of(&m.block, text.as_deref())?;",
  "defect","a repository with a `.pre-commit-config.yaml` holding a YAML syntax error: apply proposes no commit check and says nothing")
x("ERR","apply-writing","tool config artifacts of a plan",A+"desired/tools.rs:277",[],
  "code_on_release's error is dropped and a code without a `since` shows an empty bound in the warning.",
  "Err(_) => {\n                    let since = spec.codes.since.get(code).map(ToString::to_string).unwrap_or_default();",
  "smell","a code unknown to the release and absent from codes.since: warning reads `E999 ≥ `")
x("ERR","apply-writing","norms files as written in a repository",A+"desired/norms.rs:31",[],
  "read_dir and read errors drop files silently; an unreadable norms file looks like no norms (the session then tells the norms as new).",
  ".then(|| std::fs::read_to_string(e.path()).ok().map(|t| (name, t)))",
  "smell")
x("ERR","apply-writing","INI with the keys a section lacks",A+"setup/edit.rs:100",[A+"setup/edit.rs:46",A+"setup/edit.rs:55"],
  "An INI file that does not parse gets every key appended; TOML and YAML steps refuse an unparsable file.",
  "let ini = forge_core::ini::Ini::parse(text).ok();",
  "smell")
x("NAME","apply-writing","edit of a file-editing setup step",A+"setup/edit.rs:55",[A+"setup/edit.rs:46"],
  "yaml_add returns None when the list is missing or not a list of mappings, and toml_edit_text when a table path crosses a non-table; both are reported as the file not being YAML/TOML.",
  ".ok_or_else(|| \"it is not YAML\".to_owned())",
  "defect","yaml step with list `repos` on a valid YAML file without `repos`: the setup fails with `<file>: it is not YAML`")
x("ERR","apply-writing","one setup step on the overlay",A+"setup/propose.rs:155",[],
  "A template's bytes go through from_utf8_lossy: a binary template is written corrupted.",
  "Some(String::from_utf8_lossy(content.as_bytes()).into_owned())",
  "smell")
x("DR7","apply-writing","one setup action's file edit written now",A+"setup/mod.rs:204",[A+"setup/mod.rs:39",A+"desired/mod.rs:74"],
  "Setup errors cross the crate boundary as String (write_action, SetupRunner::operation, SandboxValues::find) instead of a thiserror enum.",
  ") -> Result<Option<ActionWritten>, String> {",
  "smell")
x("INV6","apply-writing","emptied .forge directories removed",A+"write.rs:100",[],
  "The writer deletes directories that are not Changes (and record writes are not Changes either); INV6 says every file apply touches is a Change.",
  "if std::fs::remove_dir(&dir).is_err() {\n            break;",
  "smell")
x("LIT","apply-writing","one change's after performed",A+"write.rs:84",[A+"artifact.rs:67"],
  "The executable mode is a bare literal in the writer; FileMode documents it separately.",
  "write_atomic_mode(abs, text.as_bytes(), Mode::Set(0o755))",
  "smell")
x("LIT","apply-writing","text with the block added",A+"edit/block.rs:123",[A+"edit/block.rs:138",A+"edit/block.rs:144"],
  "YAML child indentation 2 is a bare literal in three places.",
  "let indent = child_indent(&all, at, end).unwrap_or(2);",
  "smell")
x("LIT","apply-writing","whether a written text is formatted",A+"diff/mod.rs:107",[],
  "Shared JSON is recognised by extension literals in engine code.",
  "matches!(path.name().rsplit_once('.'), Some((_, \"json\" | \"jsonc\")))",
  "smell")
x("DR5","apply-writing","removal of an unwanted recorded artifact",A+"diff/files.rs:72",[A+"diff/blocks.rs:78",A+"diff/entries.rs:123",A+"diff/includes.rs:121"],
  "Each stale_* takes a Recorded and returns Ok for kinds its caller already filtered out: the impossible case is representable.",
  "let Recorded::File { path, hash } = &r else {\n            return Ok(());",
  "smell")
x("DR5","apply-writing","change of one settings file",A+"diff/entries.rs:43",[],
  "A default audience for a file with neither wanted nor recorded entries, which files_of never yields.",
  ".unwrap_or(Audience::Shared);",
  "smell")
x("DR4","apply-writing","stuck change and created flags",A+"change.rs:132",[A+"record.rs:83",A+"record.rs:92",A+"record.rs:107",A+"artifact.rs:168"],
  "Meaning carried by bools and Options: Change.stuck, Recorded file_created/created, Desired.meta None for the empty state.",
  "pub stuck: bool,",
  "smell")
x("DR3","apply-writing","settings entries of a value",A+"desired/mod.rs:215",[],
  "The entry form is chosen by an inline `if` on the value's JSON shape: arrays are always appended item by item, so a whole array cannot be set if absent.",
  "let form = if value.is_array() { EntryForm::Append } else { EntryForm::SetIfAbsent };",
  "smell")
x("DR1","apply-writing","sandbox setting entry of a policy",A+"desired/mod.rs:287",[A+"place.rs:110"],
  "The pack's dotted sandbox key is split at use, though KeyPath says it is never parsed from the dotted form; a segment holding a dot cannot be expressed.",
  "KeyPath::new(std::iter::once(\"sandbox\").chain(s.key.split('.')))",
  "smell")
x("DR1","apply-writing","Claude Code minimum version",A+"desired/mod.rs:31",["crates/forge-app/src/apply/ask.rs:37"],
  "A version constant kept as text and parsed at use with an error branch.",
  "pub const CLAUDE_CODE_MIN: &str = \"2.1.295\";",
  "smell")
x("SIZE","apply-writing","tool config artifacts of a plan",A+"desired/tools.rs:229",[],
  "104 code lines with five closures (creates, counts, project_config, rename, before) and nested matches.",
  "pub(crate) fn artifacts<'s>(",
  "smell")
x("SIZE","apply-writing","setup proposals of a plan",A+"setup/propose.rs:298",[A+"desired/meta.rs:18",A+"record.rs:469"],
  "proposals (54), render_store (52) and meta (51) exceed ~50 lines.",
  "fn proposals(by: &Proposer<'_, '_, '_>, actual: &Actual, only: Option<&SetupId>)",
  "smell")
x("NAME","apply-writing","two types named Written",A+"desired/norms.rs:26",[A+"write.rs:25",A+"place.rs:112","crates/forge-core/src/keypath.rs:56","crates/forge-packs/src/model/values.rs:259",A+"artifact.rs:14"],
  "Two pub types named Written in one crate (norms files vs a write's result), three crates each with a KeyPath meaning different things, and forge-apply's Audience shadowing forge_model::Audience.",
  "pub struct Written(Vec<(String, String)>);",
  "smell")
x("INV1","state-cache","record store as TOML holds it",A+"record.rs:160",[],
  "A serde wire type outside forge-packs; INV1 says wire types live only there (the record is apply's own format, private here).",
  "struct Wire {",
  "smell")
x("VIS","apply-writing","pub items used only in forge-apply",A+"actual.rs:69",[A+"actual.rs:34",A+"actual.rs:59",A+"actual.rs:64",A+"place.rs:64",A+"place.rs:74",A+"place.rs:79",A+"place.rs:121",A+"place.rs:126",A+"place.rs:190",A+"record.rs:48",A+"record.rs:445",A+"change.rs:291",A+"change.rs:316",A+"change.rs:330",A+"change.rs:340",A+"desired/commit.rs:12",A+"desired/norms.rs:11",A+"desired/mod.rs:122",A+"place.rs:11",A+"edit/block.rs:9",A+"record.rs:16"],
  "pub API with no caller outside the crate; pub(crate) suffices (unreachable_pub).",
  "pub fn read_rel(&self, rel: &str) -> Option<String> {",
  "smell")
