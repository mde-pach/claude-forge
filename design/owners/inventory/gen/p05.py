import csv, json, sys

BASE = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
C = "crates/forge-check/src/"
E = C + "exec/"
A = E + "action/"
F = E + "files/"
K = E + "keys/"
O = K + "ops/"
FN = C + "functions/"

rows = {}
with open(f"{BASE}/lists/p05.tsv") as fh:
    for r in csv.DictReader(fh, delimiter="\t"):
        rows[int(r["id"])] = r

def e(i, concept, family, kind, same_as=(), rules=(), note=""):
    assert i not in ENT, i
    ENT[i] = dict(concept=concept, family=family, kind=kind, same_as=list(same_as), rules=list(rules), note=note)

ENT = {}
# ---------------- exec/action.rs
e(990, "readings of the groups of one operation added up", "tool-run", "local", note="first non-Read ending wins; exit status of first failing group kept")
e(991, "performed action that ended before running", "tool-run", "local")
e(992, "action dispatched to its executor (tool, shell, function, extension)", "tool-run", "owner",
  note="budget timeout computed before the shared-run branch; the shared branch recomputes it in the leader's perform")
e(993, "findings of a shared tool run kept per unit", "tool-run", "owner",
  same_as=[A + "tool.rs:152", A + "tool.rs:84"], rules=["DUP"],
  note="keep-mask retain over findings and keyed keys, and 'status=0 when all findings dropped', both repeated in drop_uninstalled/tool_op")
e(994, "forge-failure note about a rule", "notes-text-output", "owner",
  same_as=[E + "shell.rs:96"], rules=["DUP"], note="shell.rs builds the same Note(ForgeFailure).about(Rule) inline instead of calling it")
e(995, "repository path of a path a tool printed", "paths-files", "copy",
  same_as=["crates/forge-tools/src/read/mod.rs:240", "crates/forge-core/src/relpath.rs:7", E + "shell.rs:134"], rules=["DUP"],
  note="no lexical normalisation (relative_to does); ignores copies dirs (reader's repo_path strips them); shell.rs does not use it at all")
e(996, "value of a data entry <data>.<key>", "documents-config", "copy",
  same_as=["crates/forge-tools/src/sdk.rs:199", "crates/forge-packs/src/load/mod.rs:169"], rules=["DUP", "DR1", "ERR"],
  note="loader validated the entry yet the Catalog keeps a String re-split here; missing data becomes Null silently; forge-tools sdk has the same function over the request")
e(997, "codes a reader's keep entry names", "documents-config", "copy",
  same_as=["crates/forge-tools/src/sdk.rs:206"], rules=["DUP"], note="identical array-of-strings extraction in kept_codes")
e(998, "command line as the person runs it from the unit", "notes-text-output", "owner")
e(999, "bytes of files before an action", "tool-run", "local", same_as=[A + "fix.rs:16"], note="fix.rs calls it")
e(1000, "files an action changed (bytes differ from the snapshot)", "tool-run", "owner",
  same_as=[A + "fix.rs:19"], rules=["DUP"], note="fix.rs re-implements the same filter inline instead of calling changed()")
e(1001, "files an action rewrote put back", "tool-run", "owner", rules=["ERR", "DOC"],
  note="write error swallowed (let _); a file the action created (before None) is reported but never removed though doc says 'puts back every file'")
e(1002, "paths of files an action changed", "tool-run", "delegate", note="delegates to changed()")
# ---------------- action/check.rs
e(1003, "excerpt of a process output", "notes-text-output", "owner",
  same_as=["crates/forge-core/src/failure.rs:11"], rules=["DUP"],
  note="first N non-empty lines, '(it printed nothing)'; failure::reason takes the last 5 and says 'it printed nothing' without parentheses")
e(1004, "rule run of a run enforcement's action (restores, formatted, endings)", "tool-run", "owner",
  note="decides restore/keep from policy.rewrites and voice; 42 lines")
e(1005, "candidate about a run as a whole", "report-status", "local", same_as=[E + "mod.rs:147"],
  note="WholeProject/Unlocated choice parallels Exec::self_origin (WholeProject/SelfAttributed)")
e(1006, "candidate for a file a formatter rewrote and the run restored", "report-status", "local", note="text literal message")
e(1007, "candidate for an action past its own timeout", "report-status", "local", rules=["LIT"], note="message text literal in engine")
e(1008, "origin of a run finding by attribution and phase traits", "report-status", "owner")
e(1009, "rule run of an action that read its output (unread failure, only warnings, Forge files)", "report-status", "owner",
  note="'ok: only warnings' note text literal")
e(1010, "base comparison of keyed candidates (06.83)", "git-change-turn", "owner", same_as=[E + "mod.rs:413"], note="delegates matching to drop_seen")
e(1011, "whether a finding is about a file Forge owns", "paths-files", "delegate", same_as=["crates/forge-model/src/files.rs"], note="forge_model::is_forges_own")
# ---------------- action/code.rs
e(1012, "engine function run as an action", "sdk", "owner", rules=["ERR"],
  note="with.tool parsed at run time, a bad id silently gives no tool (DR1: should be typed at load)")
e(1013, "pack extension run as an action (panic caught)", "extensions", "owner",
  note="runs-at filtering decided here (08.66)")
e(1014, "trigger as a check entry's runs word", "sdk", "owner")
e(1015, "SDK tool port for one action call", "tool-resolution-provision", "glue", same_as=[A + "code.rs:121"], rules=["DUP"],
  note="resolves every declared tool a second time (request() already resolved them); ToolId parsed back from the request's strings")
e(1016, "action request of a function or extension", "sdk", "owner", same_as=[A + "tool.rs:95"], rules=["SIZE", "ERR", "DUP"],
  note="85 code lines; scratch dir name rule-unit built like call_dir; create_dir_all error swallowed")
e(1017, "action response read as findings", "sdk", "owner")
# ---------------- action/fix.rs
e(1018, "rule's fix applied and its rewrites said as advice", "tool-run", "owner", same_as=[E + "action.rs:225"], rules=["DUP"],
  note="re-implements changed() inline (lines 19-23)")
e(1019, "codes a fix run fixed, from the tool's fix summary", "tool-run", "delegate", rules=["LIT"],
  note="'safe fixes' literal twice; delegates to diagnostics.fixed")
# ---------------- action/once.rs
e(1020, "one run of a bound operation (unit or each-dir, copies, shared outcome)", "tool-run", "copy",
  same_as=["crates/forge-tools/src/sdk.rs:71"], rules=["DUP", "DR6"],
  note="PackTools::run is the same pipeline: copies only when neutralise non-empty there, no timeout there; Instant::now read again here to cut the timeout")
e(1021, "reader's reading of an output, hits kept by keep, codes and once", "tool-run", "copy",
  same_as=["crates/forge-tools/src/sdk.rs:141"], rules=["DUP", "ERR"],
  note="sdk.rs filters by kept codes and bound.keeps the same way; report read error -> None silently; status -1 when no code")
e(1022, "output read as plain diagnostics", "tool-run", "delegate", same_as=["crates/forge-tools/src/read/diagnostics.rs:38"])
e(1023, "run failure as an ending (budget spent vs own timeout)", "tool-run", "owner",
  same_as=[E + "shell.rs:58"], rules=["DUP"], note="shell.rs repeats TimedOut&&timeout<own -> BudgetSpent else TimedOut")
e(1024, "whether the rule and the operation keep a code", "tool-run", "delegate", same_as=["crates/forge-tools/src/sdk.rs:148", E + "mod.rs:311"])
e(1025, "hit as the rule's finding, code spelled for the tool's version", "tool-run", "owner",
  note="resolves the tool again for every finding")
e(1026, "attribution key of a finding (06.83)", "report-status", "owner")
# ---------------- action/tool.rs
e(1027, "tool operation run for an action (bind, placeholders, writes, groups, readings)", "tool-run", "copy",
  same_as=["crates/forge-tools/src/sdk.rs:71"], rules=["DUP", "SIZE", "INV4"],
  note="64 lines; placeholder names 'scratch','dir','report','state_dir' as literals; sdk sets 'report' only when the reader has a report file, here always")
e(1028, "scratch work directory of a call", "paths-files", "owner",
  same_as=[A + "code.rs:140", "crates/forge-tools/src/sdk.rs:74"], rules=["DUP"],
  note="three name schemes for the same calls/ directory")
e(1029, "groups an operation runs on (each)", "tool-run", "owner", same_as=["crates/forge-core/src/relpath.rs:69"],
  note="dir computed with rsplit_once instead of relpath::dir_of")
e(1030, "unresolved imports of declared dependencies dropped (08.45)", "ecosystems", "owner", same_as=[E + "action.rs:152"], rules=["DUP", "INV4"],
  note="module root by '.' is Python's module syntax in engine; keep-mask retain copy of shared_run")
e(1031, "files a reader's operation gets (names, cannot)", "tool-run", "owner", same_as=[F + "sets.rs:17"], rules=["ERR", "DUP"],
  note="invalid globs -> empty Globs silently (drops every file); file name closure re-implements name_of")
e(1032, "codes a rule's tool enforcements switch on", "conditions-plan", "copy",
  same_as=["crates/forge-model/src/plan.rs:745", "crates/forge-check/src/run/plan.rs:76"], rules=["DUP", "INV2"],
  note="raw t.codes; the plan's Effect::SomeCodes removes codes an active pack's tool_off switches off")
e(1033, "files a reader writes for its run", "tool-run", "copy", same_as=["crates/forge-tools/src/sdk.rs:168"], rules=["DUP", "ERR"],
  note="sdk.rs write_files is the same match on WrittenFrom (Blocks refused there); unreadable Blocks files -> empty text")
e(1034, "top-level YAML blocks kept by key", "documents-config", "owner", rules=["DR8"],
  note="hand line-scan of YAML instead of forge-core yaml; quoted/flow keys approximated")
# ---------------- astgrep.rs
e(1035, "linked grammar by name", "other", "owner", rules=["INV4"], note="LINKED names languages in engine (build features)")
e(1036, "ast-grep rule compiled for a grammar", "other", "owner")
e(1037, "names of the linked grammars", "other", "owner")
e(1038, "load-time check of an ast-grep rule", "other", "delegate", same_as=[E + "astgrep.rs:113"], note="same 'this Forge has no grammar' message as compiled()")
e(1039, "matches of an ast-grep rule in a source", "other", "owner", same_as=[FN + "tests.rs:151"],
  note="test blocks use root.find_all directly (no CombinedScan, no suppression); 1-based line clamp copy")
e(1040, "where test as the type service's question", "servers", "owner")
e(1041, "rule compiled for the job's grammar", "other", "delegate", same_as=[E + "astgrep.rs:51"], note="duplicate error text")
e(1042, "ast-grep enforcement run", "other", "owner")
e(1043, "forbid-with-where matches confirmed by the type service", "servers", "owner", same_as=[E + "pattern.rs:173"], rules=["SIZE", "DUP", "ERR"],
  note="66 lines; reads files with its own read+is_binary closure (copy of pattern::run read); unreadable file skipped silently")
# ---------------- files.rs
e(1044, "files tree of a job", "paths-files", "glue")
e(1045, "unit-relative path of a repository path", "paths-files", "copy",
  same_as=[E + "mod.rs:180", "crates/forge-sdk/src/action.rs:171", C + "run/jobs.rs:275", A + "once.rs:39", "crates/forge-app/src/hook/runtime/mod.rs:307"],
  rules=["DUP"], note="returns None outside the unit / absolute; UnitData::relative returns the path unchanged for the same inputs")
e(1046, "repository path of a unit-relative path", "paths-files", "delegate", same_as=[E + "mod.rs:188"])
e(1047, "absolute path of a unit-relative path", "paths-files", "local")
e(1048, "whether the run judges the whole project", "git-change-turn", "copy", same_as=[E + "mod.rs:131", K + "tree.rs:68"], rules=["DUP"],
  note="change.is_none() vs matches!(Coverage::Whole)")
e(1049, "whether a file exists now", "paths-files", "local", same_as=[FN + "mod.rs:104"])
e(1050, "text of a file now", "paths-files", "delegate", same_as=[C + "change.rs:147"])
e(1051, "text of a file at the base", "git-change-turn", "delegate", same_as=[C + "change.rs:184"])
e(1052, "whether the change holds a path", "git-change-turn", "delegate", same_as=[C + "change.rs:178"])
e(1053, "whether the base had a file", "git-change-turn", "delegate", same_as=[C + "change.rs:192"])
e(1054, "whether the change created a file", "git-change-turn", "delegate", same_as=[C + "change.rs:200"])
e(1055, "changed paths in the unit", "git-change-turn", "local")
e(1056, "changed files there now", "git-change-turn", "copy", same_as=["crates/forge-sdk/src/action.rs:164", C + "change.rs:166"], rules=["DUP"],
  note="re-derives from disk (is_file) what Change.existing already records")
e(1057, "unit's files with the change's files", "paths-files", "local")
e(1058, "job's files in scope", "paths-files", "local")
e(1059, "whether a file is in scope", "paths-files", "local")
e(1060, "whether a role's patterns name something here", "units-placement", "delegate")
e(1061, "a role's files in the unit", "units-placement", "local")
e(1062, "entries of a data name", "documents-config", "delegate")
e(1063, "a fact of the unit", "project-facts", "local")
e(1064, "git repository handle of the tree", "git-change-turn", "glue")
e(1065, "whether git ignores a path", "git-change-turn", "owner", rules=["ERR", "DR6"],
  note="raw git args built in forge-check instead of a GitRepo port method; a git failure reads as 'not ignored'")
e(1066, "git attribute values of paths", "git-change-turn", "owner", rules=["ERR", "LIT", "DR6"],
  note="chunks(200) bare number; a failing chunk is skipped (continue); git parsing outside forge-core")
e(1067, "files enforcement run", "units-placement", "owner", rules=["DR3"],
  note="inline branch on form (only Forbidden runs in the full report) instead of a property of the form")
e(1068, "finding of a files form placed at its path", "report-status", "copy", same_as=[E + "mod.rs:361"], rules=["DUP"],
  note="same Location::line/file choice as finding_at")
e(1069, "self-attributed candidates of a form", "report-status", "local")
# ---------------- files/forbidden.rs
e(1070, "forbidden files placed once (04.62, 04.66)", "units-placement", "owner")
e(1071, "whether a path is in the forbidden set", "units-placement", "delegate")
e(1072, "domain of a forbidden set (incl. depends_on)", "units-placement", "owner", same_as=["crates/forge-core/src/relpath.rs:84"],
  note="dir prefix with '/' built by hand")
e(1073, "whether a domain file is a forbidden candidate", "units-placement", "local")
e(1074, "size_over test of a forbidden file", "units-placement", "owner", rules=["ERR"], note="metadata error -> not over")
e(1075, "message values of a forbidden file ({file}, {original})", "notes-text-output", "local",
  same_as=[F + "immutable.rs:26", F + "pair.rs:154"], rules=["DUP"],
  note="{file} is the repository path here; immutable and pair Each fill {file} with the unit-relative path")
e(1076, "placement of a forbidden finding", "units-placement", "owner")
e(1077, "git attribute test spec (name, name=value, !)", "git-change-turn", "owner")
e(1078, "ancestors of a path", "paths-files", "copy", same_as=["crates/forge-core/src/relpath.rs:74"], rules=["DUP"],
  note="shallowest first, without '' and the path itself; relpath::ancestors is deepest first with ''")
# ---------------- immutable.rs
e(1079, "files the base had that the change modified or deleted", "units-placement", "owner", same_as=[F + "sets.rs:221"], rules=["DUP"],
  note="its 'same' closure re-implements Sel::differs; {file} unit-relative")
# ---------------- pair.rs
e(1080, "pair: changed files come with their needs", "units-placement", "owner")
e(1081, "whether a need's roles hold nothing here", "units-placement", "local")
e(1082, "groups of changed files by nearest marker", "units-placement", "local")
e(1083, "whether every need holds for a group", "units-placement", "local")
e(1084, "whether one need holds for a group", "units-placement", "owner", same_as=[F + "sets.rs:254"])
e(1085, "nearest directory holding a marker", "paths-files", "copy",
  same_as=["crates/forge-core/src/relpath.rs:74", K + "tree.rs:142", F + "related.rs:19"], rules=["DUP"],
  note="hand loop over dir_of instead of relpath::ancestors")
e(1086, "preconditions of a pair and the {if} value", "units-placement", "local")
e(1087, "findings of groups missing a need (report)", "notes-text-output", "local",
  note="'unset' literal; {file} unit-relative in Each but repository paths in Once")
e(1088, "path template as a glob", "paths-files", "local")
e(1089, "pair of a file and its companion", "units-placement", "owner")
# ---------------- related.rs
e(1090, "file name without its last extension", "paths-files", "local", same_as=[K + "tree.rs:104"], note="ext split repeated in keys format_of")
e(1091, "module path below package markers", "paths-files", "owner", note="walks dir_of by hand")
e(1092, "path template filled from a path", "paths-files", "owner", same_as=[F + "related.rs:192"], rules=["DUP"],
  note="files_via fills the same {file},{dir},{name},{stem} itself (without {module})")
e(1093, "whether a name is a whole word of a text", "notes-text-output", "copy", same_as=["crates/forge-extensions/src/support/text.rs:20"], rules=["DUP"],
  note="'$' is a word char there, not here: text '$foo' name 'foo' -> true here, false there")
e(1094, "related: names a changed file declares named in related files", "units-placement", "owner")
e(1095, "related template filled for a path", "paths-files", "delegate")
e(1096, "whether the related check judges a file", "units-placement", "local")
e(1097, "related file text without comment lines", "paths-files", "delegate")
e(1098, "related files of a file", "units-placement", "owner")
e(1099, "mention of a file in its related files", "units-placement", "owner")
e(1100, "whether a mention is established", "units-placement", "local")
e(1101, "every name in each related file", "units-placement", "local")
e(1102, "message of a related finding", "notes-text-output", "local")
e(1103, "run's files mapped through related rules (04.129)", "paths-files", "owner", same_as=[F + "related.rs:34"], rules=["DUP", "ERR"],
  note="template fill copy; a bad wildcard Glob is skipped silently")
# ---------------- sets.rs
e(1104, "file name of a path", "paths-files", "copy",
  same_as=["crates/forge-guard/src/line/mod.rs:250", A + "tool.rs:189", K + "tree.rs:103", FN + "tests.rs:137", FN + "locks.rs:183", "crates/forge-packs/src/model/data.rs:261", "crates/forge-model/src/plan/scope.rs:140"],
  rules=["DUP"], note="no forge-core owner (relpath has dir_of/join but no name_of); ~15 inline rsplit copies")
e(1105, "glob list with @roles, /anchors and ! exclusions", "paths-files", "owner", same_as=[C + "run/jobs.rs:274"], rules=["DR1"],
  note="'!','@','/' prefixes parsed at run time; FilePatterns of the model parse anchors at load")
e(1106, "whether an entry matches a path", "paths-files", "local")
e(1107, "whether a glob list can hold anything here", "paths-files", "local")
e(1108, "whether a path matches a glob list", "paths-files", "owner")
e(1109, "comments engine data for a comparison", "documents-config", "glue")
e(1110, "comment prefixes of a path", "documents-config", "delegate", same_as=["crates/forge-packs/src/model/data.rs:260"])
e(1111, "text without its comment-only lines", "documents-config", "owner", same_as=[F + "sets.rs:122"], rules=["DUP"],
  note="Lines::read re-implements the same comment-line test")
e(1112, "compare reading of a file", "documents-config", "glue")
e(1113, "lines of a file that count for compare", "documents-config", "owner")
e(1114, "whether a line is inside an open block", "documents-config", "local")
e(1115, "file set ready to judge", "units-placement", "glue")
e(1116, "file set of files and content test", "units-placement", "local")
e(1117, "whether a set's globs hold anything", "units-placement", "delegate")
e(1118, "whether a path is in a set", "units-placement", "owner")
e(1119, "content test of a set on a text", "units-placement", "delegate")
e(1120, "whether a changed file's change counts (compare)", "units-placement", "owner", same_as=[F + "immutable.rs:12"])
e(1121, "list shortened for the agent (N then 'and M more')", "notes-text-output", "copy",
  same_as=[C + "settle.rs:216", "crates/forge-model/src/plan.rs:161", "crates/forge-extensions/src/docs/mentions.rs:113", "crates/forge-app/src/hook/decide/events.rs:104"],
  rules=["DUP", "LIT"], note="bare 3; each copy words the tail differently")
e(1122, "{data[fact].key} placeholders filled", "notes-text-output", "owner")
e(1123, "value at a key path of a file, format by its extension", "documents-config", "copy",
  same_as=[K + "tree.rs:102", "crates/forge-packs/src/model/values.rs:315"], rules=["DUP"],
  note="uses DataFormat::from_extension; keys use config-formats data: '.npmrc' (kv-lines) and '*.json5' unknown here")
# ---------------- filter.rs
e(1124, "text formatted by a format_stdin filter", "tool-run", "owner", same_as=[E + "shell.rs:46"], rules=["DUP"],
  note="builds its own sh -c Invocation without exec.env (base tree copy environments) that shell::run folds in")
# ---------------- keys.rs
e(1125, "whether an assertion's if holds on a document", "documents-config", "delegate")
e(1126, "keys enforcement run", "documents-config", "owner", note="parses key paths at run time (DR1) and refuses bad ones; ops::paths drops them instead")
e(1127, "places of a keys enforcement", "documents-config", "local")
e(1128, "places of the rule's earlier keys enforcements", "documents-config", "local")
e(1129, "a tool's config places", "documents-config", "copy", same_as=["crates/forge-tools/src/config/mod.rs:95", "crates/forge-tools/src/config/mod.rs:66"], rules=["DUP"],
  note="folds ends_search into always and a Section into table; config::places keeps always=l.always and section apart")
e(1130, "setup action's value of each key it writes", "documents-config", "owner",
  same_as=[A + "tool.rs:234", "crates/forge-tools/src/sdk.rs:181", "crates/forge-apply/src/setup/edit.rs:135", "crates/forge-core/src/keypath.rs:11"],
  rules=["DR5", "DUP"], note="'_ =>' catch-all over SetupStep; as_text closure is a copy of the value-as-text helpers")
e(1131, "files a keys enforcement reads", "documents-config", "owner")
e(1132, "file pick: first reads on a side", "documents-config", "copy", same_as=["crates/forge-tools/src/config/mod.rs:66"], rules=["DUP"],
  note="the tool's config search re-done over places (no ends_search stop, unit dir only)")
e(1133, "changed file that no longer parses, said once", "documents-config", "local", same_as=[E + "mod.rs:361"], note="Location built inline")
e(1134, "finding of a keys hit", "documents-config", "owner", same_as=[O.replace("ops/", "") + "ops.rs:35", K + "require.rs:114", E + "mod.rs:361"], rules=["DUP"],
  note="first alternative of the first key computed inline (copy of Assertion::first_key); Location built inline")
# ---------------- keys/compare.rs
e(1135, "comparison of changed files with their base copy", "documents-config", "owner")
e(1136, "changed files a comparison reads", "documents-config", "local")
e(1137, "both sides' settings of a compared file", "documents-config", "local")
e(1138, "no-removed-entries comparison", "documents-config", "owner")
e(1139, "comparison dispatch with preconditions", "documents-config", "owner")
# ---------------- keys/doc.rs
e(1140, "table holding the settings at a dotted path", "documents-config", "owner", same_as=[E + "shell.rs:187"], rules=["DUP", "VIS"],
  note="shell setting.<key> walks dots the same way; pub(crate) used only in keys")
e(1141, "value as the agent reads it", "notes-text-output", "owner", same_as=["crates/forge-core/src/keypath.rs:11"], rules=["VIS"])
e(1142, "number from a value or a text", "documents-config", "local", rules=["VIS"])
e(1143, "whether a value reads as on", "documents-config", "copy", same_as=["crates/forge-extensions/src/python/pytest_settings/file.rs:75"], rules=["DUP", "VIS"],
  note="same true/1/yes/on list")
e(1144, "line of a key in a config text", "documents-config", "owner", rules=["ERR", "VIS"], note="regex build failure -> None")
# ---------------- keys/ops.rs
e(1145, "first alternative of the first key path", "documents-config", "owner", same_as=[K.replace("keys/", "") + "keys.rs:234", K + "require.rs:114"], rules=["DUP"])
e(1146, "hit of a key match", "documents-config", "local", rules=["VIS"])
e(1147, "hit of a named unset key", "documents-config", "local")
e(1148, "hit with one more variable", "documents-config", "local")
e(1149, "hit of an entry", "documents-config", "local")
e(1150, "key paths parsed from pack data", "documents-config", "copy", same_as=[K.replace("keys/", "") + "keys.rs:64"], rules=["DR1", "ERR", "DUP"],
  note="drops unparsable paths silently; keys::run refuses them (DoesNotCompile)")
e(1151, "every match of key paths in a document", "documents-config", "local")
e(1152, "value read at the assertion's object_key", "documents-config", "local")
e(1153, "matches of both sides paired by path and wildcards", "documents-config", "local")
e(1154, "whether a key holds one of the if values", "documents-config", "owner", same_as=[O.replace("ops/", "") + "ops.rs:162", O + "requirements.rs:161"], rules=["ERR", "DR1", "DUP"],
  note="bad key -> false; texts of a value: Object->keys here, Object->none in names_of, Object->JSON in fill")
e(1155, "says with its placeholders filled", "notes-text-output", "owner", rules=["VIS"])
e(1156, "value of one placeholder of says", "notes-text-output", "local")
# ---------------- ops/entries.rs
e(1157, "text as an entry", "documents-config", "local")
e(1158, "words of a text with value flags kept with their value", "documents-config", "local")
e(1159, "text split as the assertion splits", "documents-config", "local")
e(1160, "entries a value holds as written", "documents-config", "local")
e(1161, "entries patterns capture (first group else match)", "documents-config", "owner",
  same_as=[O + "versions.rs:35", K + "require.rs:122", "crates/forge-packs/src/model/role_config.rs:155"], rules=["DUP"])
e(1162, "entry as matching keeps it", "documents-config", "local")
e(1163, "text entry split on each", "documents-config", "local")
e(1164, "entries of a value as the assertion reads them", "documents-config", "owner")
e(1165, "whether an assertion compares matches", "documents-config", "local")
e(1166, "whether an entry counts (by)", "documents-config", "local")
e(1167, "hit of a new or removed match", "documents-config", "local", note="'unset' literal")
e(1168, "entries one side has and the other has not", "documents-config", "owner")
e(1169, "coverage-by-prefix comparison", "documents-config", "owner")
# ---------------- ops/requirements.rs
e(1170, "duration in words", "notes-text-output", "owner", rules=["LIT"], note="86_400/3600 inline")
e(1171, "duration text in seconds", "documents-config", "owner", same_as=["crates/forge-packs/src/model/keys.rs:143"], rules=["LIT"],
  note="unit seconds repeated inline (also in DurationUnit::seconds); three regexes compiled on every call")
e(1172, "at-least requirement on a duration", "documents-config", "owner", note="'cooldown' literal word; cooldown passed from COOLDOWN_SECONDS")
e(1173, "contains-any requirement", "documents-config", "owner")
e(1174, "present requirement (required/forbidden)", "documents-config", "owner", rules=["DR4"], note="required: bool for Presence")
e(1175, "names of an in-set set", "documents-config", "owner", rules=["ERR", "DR1"], note="bad set key paths dropped")
e(1176, "names a match of a set key gives", "documents-config", "local", same_as=[O.replace("ops/", "") + "ops.rs:136"])
e(1177, "in-set requirement", "documents-config", "owner")
# ---------------- ops/values.rs
e(1178, "whether a value is on (switch)", "documents-config", "local")
e(1179, "stays-on / stays-off comparison", "documents-config", "owner")
e(1180, "unchanged comparison", "documents-config", "owner")
e(1181, "rank of a value on loosen levels", "documents-config", "local")
e(1182, "no-loosen comparison", "documents-config", "owner", rules=["LIT"], note="'ignore' word compared as a string literal (DR3: a variant)")
# ---------------- ops/versions.rs
e(1183, "lowest version a range names", "documents-config", "copy",
  same_as=["crates/forge-core/src/version.rs:117", "crates/forge-sdk/src/version.rs:30", "crates/forge-model/src/deps.rs:340"], rules=["DUP"],
  note="filters 0.0.0 by string compare: '*' or '<5' -> None here, Known(0.0.0) in DepVersion::npm_lowest")
e(1184, "version-at-least requirement", "documents-config", "owner", same_as=[O + "entries.rs:77"], rules=["DUP"],
  note="compares via compare_dotted on to_string() (prerelease lost); capture idiom copy")
e(1185, "version from a partial text (newest of its line)", "documents-config", "local", same_as=["crates/forge-sdk/src/version.rs:22"], rules=["LIT"],
  note="fills missing parts with 9999; DepVersion::coerce fills 0")
e(1186, "satisfies requirement", "documents-config", "owner")
e(1187, "same-major requirement with with", "documents-config", "owner", same_as=[O + "versions.rs:152"], rules=["DUP"],
  note="same six-variable Hit built in among()")
e(1188, "same-major among the key's matches", "documents-config", "owner", same_as=[O + "versions.rs:104"], rules=["DUP"])
# ---------------- keys/require.rs
e(1189, "requirement asked now and at base", "documents-config", "owner")
e(1190, "what fails on a side", "documents-config", "owner")
e(1191, "requirement dispatch", "documents-config", "owner")
e(1192, "finding about two files placed where the change touched", "documents-config", "local")
e(1193, "version a version-at-least holds values to", "documents-config", "owner",
  same_as=[O.replace("ops/", "") + "ops.rs:35", O + "entries.rs:77"], rules=["DUP"],
  note="first-key alternative and first-group capture re-done inline")
# ---------------- keys/tree.rs
e(1194, "place of a keys files entry", "documents-config", "local")
e(1195, "whether a place is a literal path", "documents-config", "delegate")
e(1196, "whether a place matches a unit-relative path", "documents-config", "local", rules=["ERR", "DR1"], note="glob compiled per call, error -> false")
e(1197, "what {table} says for a place", "notes-text-output", "local")
e(1198, "whether the run judges the whole project", "git-change-turn", "copy", same_as=[E + "mod.rs:131", E + "files.rs:72"], rules=["DUP"])
e(1199, "repository path of a unit-relative path", "paths-files", "delegate")
e(1200, "text of a file on a side", "git-change-turn", "delegate")
e(1201, "files a glob place may match", "documents-config", "local")
e(1202, "whether a path is in the unit", "units-placement", "copy",
  same_as=[E + "mod.rs:292", "crates/forge-tools/src/served.rs:153", "crates/forge-app/src/hook/cache.rs:50", "crates/forge-model/src/units.rs:119"], rules=["DUP"],
  note="prefix test only: a file of a nested unit counts as in the outer unit (of_path says the nested one)")
e(1203, "format of a file by the config-formats data", "documents-config", "owner",
  same_as=["crates/forge-packs/src/load/checks.rs:211", F + "sets.rs:254"], rules=["DUP"],
  note="loader re-implements the same name/ext lookup; key_value uses DataFormat::from_extension instead")
e(1204, "file of a place read on a side", "documents-config", "owner")
e(1205, "whole unit-relative file parsed on a side", "documents-config", "delegate")
e(1206, "whole repository file parsed on a side", "documents-config", "local", rules=["ERR"], note="parse error -> None")
e(1207, "documents an in-set set reads", "documents-config", "owner", same_as=["crates/forge-core/src/relpath.rs:84"], note="join by hand")
e(1208, "nearest file at or above the unit", "paths-files", "copy", same_as=["crates/forge-core/src/relpath.rs:74", F + "pair.rs:112"], rules=["DUP"],
  note="walks rsplit_once by hand")
e(1209, "whether a file holds a place for pick: first", "documents-config", "copy", same_as=["crates/forge-tools/src/config/mod.rs:79"], rules=["DUP"],
  note="config::location decides holds via holds_part on the text; here via the parsed table")
# ---------------- exec/mod.rs
e(1210, "shared operation outcome memoised per run", "tool-run", "owner", same_as=[E + "mod.rs:94"], rules=["DUP"], note="twin of performed()")
e(1211, "shared tool run memoised per run", "tool-run", "copy", same_as=[E + "mod.rs:85"], rules=["DUP"], note="same lock+OnceLock body; one generic memo would do")
e(1212, "time left in the run's budget", "tool-run", "owner", same_as=[A + "once.rs:63"], rules=["DR6"], note="Instant::now read in a library crate")
e(1213, "timeout of one action cut to the budget", "tool-run", "owner", same_as=[A + "once.rs:63"], rules=["DUP"],
  note="once.rs cuts the timeout again with its own Instant::now (zero instead of BudgetSpent)")
e(1214, "unit directory in the tree", "paths-files", "owner", same_as=["crates/forge-sdk/src/action.rs:323"])
e(1215, "whether the run judges the whole project", "git-change-turn", "owner", same_as=[E + "files.rs:72", K + "tree.rs:68"])
e(1216, "origin of a candidate by its file", "report-status", "owner")
e(1217, "origin of a self-attributed candidate", "report-status", "owner")
e(1218, "unit-relative path of a repository path", "paths-files", "owner",
  same_as=["crates/forge-sdk/src/action.rs:171", C + "run/jobs.rs:275", E + "files.rs:52", A + "once.rs:39", "crates/forge-app/src/hook/runtime/mod.rs:307", "crates/forge-model/src/units.rs:190"],
  rules=["DUP"], note="six implementations; files.rs gives None outside, this keeps the path")
e(1219, "repository path of a unit-relative path", "paths-files", "owner", same_as=[FN + "tests.rs:243"], rules=["DUP"])
e(1220, "action a run job of a mode runs", "tool-run", "local")
e(1221, "unit holding a path (deepest)", "units-placement", "copy",
  same_as=["crates/forge-model/src/units.rs:119", "crates/forge-tools/src/launch.rs:172"], rules=["DUP"],
  note="same deepest-prefix rule; adds 'apart' units")
e(1222, "whether a diagnostic code is a candidate", "tool-run", "owner")
e(1223, "done of a rule run", "report-status", "local")
e(1224, "done of a skip", "report-status", "local")
e(1225, "finding at a path and line", "report-status", "owner", same_as=[E + "files.rs:219", E + "keys.rs:239", E + "keys.rs:225"])
e(1226, "severity of a rule's match before the run policy", "report-status", "owner", same_as=[C + "settle.rs:189", A + "code.rs:170"],
  note="AdviceInTurn read as Error here, weighed again in settle")
e(1227, "whether bytes read as binary", "paths-files", "owner")
e(1228, "job dispatched to its executor", "tool-run", "glue")
e(1229, "candidates of findings with an origin", "report-status", "glue")
e(1230, "base comparison one for one by key", "git-change-turn", "owner")
# ---------------- pattern.rs
e(1231, "scalar of a record field as text", "notes-text-output", "copy", same_as=["crates/forge-tools/src/read/json.rs:28"], rules=["DUP"], note="identical match")
e(1232, "record placeholders rendered in a pattern or message", "notes-text-output", "local")
e(1233, "regex escaping of a text", "notes-text-output", "copy", same_as=[K + "doc.rs:51", "crates/forge-core/src/glob.rs:346"], rules=["DUP"],
  note="fancy_regex::escape used elsewhere; this also escapes #&-~")
e(1234, "pattern compiled with case option", "other", "local")
e(1235, "patterns of a grep enforcement per record", "other", "owner", rules=["DR1"], note="patterns compiled at run time, not at load")
e(1236, "message of a match", "notes-text-output", "owner")
e(1237, "whether a match is dropped by unless", "other", "owner")
e(1238, "findings in one text per line, distinct messages", "other", "owner", same_as=["crates/forge-extensions/src/support/text.rs:25"], note="1-based line clamp idiom repeated")
e(1239, "grep enforcement run", "other", "owner")
e(1240, "pattern driver: forbid per match, ratchet by counts", "other", "owner", same_as=[E + "astgrep.rs:147", C + "change.rs:147"], rules=["DUP", "ERR"],
  note="file read+binary skip closure copied in astgrep::typed; unreadable file silently not judged")
e(1241, "ratchet over per-file counts", "other", "owner", note="Forbid arm 'false' is a can't-happen arm (DR5)")
# ---------------- records.rs
e(1242, "logical records of a file", "guard-commands", "owner")
e(1243, "file line of an offset in a record", "guard-commands", "local")
e(1244, "findings of a records grep", "guard-commands", "owner")
e(1245, "matches and installs in a record body", "guard-commands", "local")
for i, what in [(1246, "fact"), (1247, "existence of a path"), (1248, "executability of a path"), (1249, "turn changes"), (1250, "role membership"), (1251, "role emptiness")]:
    e(i, f"{what} for a detached record (nothing known)", "guard-commands", "local")
e(1252, "installs of a record's commands", "guard-commands", "owner", note="cursor search of the word text can land on an earlier occurrence")
e(1253, "what the data says of an install it reports", "guard-commands", "owner", rules=["DR3", "LIT"],
  note="says kinds 'requirements','sync','packages' as string literals instead of a typed key")
e(1254, "install that may not take the lock as it is", "guard-commands", "owner", rules=["LIT"], note="'instead','option' literals")
e(1255, "data's says of a kind for an install", "notes-text-output", "local")
# ---------------- shell.rs
e(1256, "shell action run", "tool-run", "owner", same_as=[A + "once.rs:153", E + "filter.rs:36"], rules=["SIZE", "DUP", "NAME"],
  note="73 lines; Signalled(status) reported as 'exited'; ForgeFailure note built inline (copy of action::failure)")
e(1257, "location form path:line[:column] message", "tool-run", "copy", same_as=["crates/forge-tools/src/read/diagnostics.rs:13"], rules=["DUP"],
  note="diagnostics requires a dot and no space in path: 'Makefile:12: x' is a location here, not there")
e(1258, "path: message line form", "tool-run", "local")
e(1259, "findings of a shell command's output", "tool-run", "copy", same_as=["crates/forge-tools/src/read/diagnostics.rs:38", E + "action.rs:179"], rules=["DUP"],
  note="absolute paths kept absolute (unit.repo_path), not made repository-relative like action::repo_path")
e(1260, "script with placeholders expanded and quoted", "tool-run", "owner")
e(1261, "shell quoting of a list of words", "notes-text-output", "copy", same_as=["crates/forge-core/src/shell.rs:14"], rules=["DUP"], note="identical to shell::join")
e(1262, "value of a shell placeholder", "tool-run", "owner", same_as=[K + "doc.rs:10", K.replace("keys/", "") + "keys.rs:166"], rules=["DUP", "INV4"],
  note="placeholder names as literals; setting key walk and value-as-text re-done")
e(1263, "rule's state directory, created", "state-cache", "owner")
e(1264, "an operation's resolved command line", "tool-run", "copy", same_as=[A + "once.rs:69"], rules=["DUP"],
  note="argv+words joined here; once.rs uses bound.invocation().display()")
e(1265, "PATH of a shell action with tool launchers", "tool-resolution-provision", "owner")
e(1266, "launcher script running a tool's argv", "tool-resolution-provision", "copy",
  same_as=["crates/forge-tools/src/provision.rs:591", "crates/forge-app/src/exec.rs:92"], rules=["DUP"],
  note="three writers of '#!/bin/sh exec … \"$@\"'; app writes atomically via forge_core::fs, here plain write+chmod")
# ---------------- functions/locks.rs
e(1267, "severity of the request's rule", "sdk", "local", same_as=["crates/forge-extensions/src/support/mod.rs:220"], note="one-line wrapper")
e(1268, "what a failed tool answer says", "sdk", "local")
e(1269, "whether a tool answer succeeded", "sdk", "local")
e(1270, "lock-sync engine function", "ecosystems", "owner", rules=["INV4"], note="operation names lock-check/lock hard-coded")
e(1271, "lines changed between two texts", "git-change-turn", "copy", same_as=["crates/forge-core/src/lines.rs:10"], rules=["DUP"],
  note="imara_diff Myers+postprocess re-implemented; forge_core::lines::hunks/removed exist")
e(1272, "lock-updated engine function", "ecosystems", "owner", rules=["LIT"], note="take(5) bare")
e(1273, "lock of a manifest with its path", "ecosystems", "owner", same_as=[F + "sets.rs:17", "crates/forge-core/src/relpath.rs:84"], rules=["DUP"],
  note="name_of and join by hand")
e(1274, "dependencies changed that no changed lock line names", "ecosystems", "owner")
# ---------------- functions/mod.rs
e(1275, "debug form of the engine functions", "other", "local")
e(1276, "engine functions constructed", "cli-composition", "glue")
e(1277, "manifests reader of the engine", "ecosystems", "glue")
e(1278, "engine functions registered with the pack code", "cli-composition", "glue")
e(1279, "function or extension called by name", "sdk", "owner")
e(1280, "moments of a request", "sdk", "glue")
e(1281, "change of a request", "sdk", "copy", same_as=["crates/forge-extensions/src/support/mod.rs:126"], rules=["DUP"])
e(1282, "path in the unit now", "sdk", "local")
e(1283, "text of a unit file now", "sdk", "copy", same_as=["crates/forge-extensions/src/support/mod.rs:139", "crates/forge-sdk/src/files.rs:55"], rules=["DUP"])
e(1284, "whether a unit file exists now", "sdk", "copy", same_as=["crates/forge-sdk/src/files.rs:65"], rules=["DUP"])
e(1285, "text of a file at the base", "sdk", "copy",
  same_as=["crates/forge-sdk/src/action.rs:154", "crates/forge-extensions/src/support/mod.rs:146", C + "change.rs:184"], rules=["DUP"],
  note="unchanged file -> None here; Call::before and Coverage::text_at_base give its text now")
e(1286, "whether the base had a file", "sdk", "copy", same_as=[C + "change.rs:192"], rules=["DUP"], note="same three-way rule over the SDK change")
e(1287, "whether the change changed a path", "sdk", "copy", same_as=["crates/forge-sdk/src/action.rs:159", "crates/forge-extensions/src/support/mod.rs:134"], rules=["DUP"],
  note="linear scan instead of Change::is_changed")
e(1288, "file text read lossily", "paths-files", "copy", same_as=[C + "change.rs:147"], rules=["DUP"], note="identical body")
e(1289, "candidate about a file as a whole", "sdk", "copy", same_as=["crates/forge-extensions/src/support/mod.rs:235"], rules=["DUP"])
e(1290, "candidate about no file", "sdk", "local")
e(1291, "forge-failure answer", "sdk", "copy", same_as=["crates/forge-sdk/src/action.rs:554"], rules=["DUP"],
  note="ActionResponse::failure exists (ByFile); this one SelfAttributed")
# ---------------- functions/tests.rs
e(1292, "no approved test edits", "hooks-session", "local", note="same as Default")
e(1293, "test edit approved", "hooks-session", "owner")
e(1294, "whether a test edit was approved", "hooks-session", "owner")
e(1295, "debug form of test blocks", "other", "local")
e(1296, "block text without formatting", "other", "owner", rules=["INV4"], note="';', quote and trailing-comma rules are language syntax in engine")
e(1297, "text without surrounding quotes", "notes-text-output", "local", same_as=["crates/forge-extensions/src/typescript/prisma_drops.rs:199"])
e(1298, "test blocks compiled from the catalog", "other", "owner", note="recompiled on every test-edits call and hook ask")
e(1299, "language of a file by its name", "project-facts", "copy", same_as=["crates/forge-model/src/plan/scope.rs:140"], rules=["DUP"],
  note="first language whose globs match the name; no model owner for 'language of a path'")
e(1300, "whether a path's language has test blocks", "other", "delegate")
e(1301, "test and support blocks of a source", "other", "owner", rules=["LIT"], note="52 lines; take(40) bare")
e(1302, "blocks a change edited or removed", "other", "owner")
e(1303, "test-edits engine function", "hooks-session", "owner",
  same_as=["crates/forge-model/src/facts.rs:324", "crates/forge-app/src/hook/runtime/mod.rs:320", E + "mod.rs:188"], rules=["DUP", "INV2", "LIT"],
  note="tests-role membership re-decided from role default globs (model's is_marked owns it); repo_path closure copy; advice texts literal")
e(1304, "candidates followed by advice", "notes-text-output", "local")

TYPES = [
 ("EngineFunctions", E + "mod.rs", 36, "engine function call contract", "sdk", "owner", [], ""),
 ("Exec", E + "mod.rs", 43, "what every job of a run shares", "tool-run", "owner", [], "overlay Option carries meaning (DR4)"),
 ("SharedRuns", E + "mod.rs", 77, "shared operation outcomes memoised per run", "tool-run", "owner", [], ""),
 ("Reads", E + "mod.rs", 106, "whether a job reports its reader's once findings", "tool-run", "owner", [], ""),
 ("UnitData", E + "mod.rs", 154, "what an action needs of its unit", "units-placement", "owner", ["crates/forge-sdk/src/action.rs"], "settings Option<Value>"),
 ("ActionMode", E + "mod.rs", 199, "which action a run job runs", "tool-run", "owner", [], ""),
 ("Voice", E + "mod.rs", 218, "how a run job's output is taken", "tool-run", "owner", [], ""),
 ("Work", E + "mod.rs", 227, "what a job does", "tool-run", "owner", [], "AstGrep tuple with Option for 'no type service'"),
 ("Job", E + "mod.rs", 254, "one unit of work", "tool-run", "owner", [], ""),
 ("SharedRun", E + "mod.rs", 274, "tool run shared by several units", "tool-run", "owner", [], ""),
 ("Codes", E + "mod.rs", 301, "which diagnostics of a run are candidates", "tool-run", "owner", [], ""),
 ("Done", E + "mod.rs", 321, "what a job gave", "report-status", "owner", [], ""),
 ("Rerun", E + "mod.rs", 336, "attribution keys of a run's candidates", "report-status", "owner", [E + "action.rs:84"], "near-twin of Keyed (Vec<Option<String>> vs Vec<String>)"),
 ("Rewrite", E + "mod.rs", 343, "file a fix rewrote with its bytes before", "apply-writing", "owner", [], ""),
 ("Ended", E + "action.rs", 26, "how an action ended", "tool-run", "owner", [], ""),
 ("Readout", E + "action.rs", 67, "what an action that ran gave", "tool-run", "owner", [], ""),
 ("Keyed", E + "action.rs", 84, "attribution keys of a reader's findings", "report-status", "copy", [E + "mod.rs:336"], "same fields as Rerun"),
 ("Reading", E + "action.rs", 91, "who read an action's output", "tool-run", "owner", [], ""),
 ("Performed", E + "action.rs", 100, "one performed action", "tool-run", "owner", [], ""),
 ("Budget", E + "action.rs", 194, "what an action is given and how long it may take", "tool-run", "owner", [], ""),
 ("Judge", A + "check.rs", 69, "judging of a run enforcement's output", "report-status", "local", [], ""),
 ("Declared", A + "code.rs", 90, "what an action's code entry declared", "sdk", "local", [], ""),
 ("One", A + "once.rs", 22, "one run of a bound operation", "tool-run", "copy", ["crates/forge-tools/src/sdk.rs:24"], "PackTools is the SDK-side twin"),
 ("Group", A + "tool.rs", 19, "files of one run and its each placeholder", "tool-run", "local", [], "'file'/'dir' as &'static str literals instead of an enum"),
 ("LINKED", E + "astgrep.rs", 19, "grammars this build links", "other", "owner", [], "language names in engine"),
 ("AstGrammars", E + "astgrep.rs", 43, "grammars port given to the loader", "other", "owner", [], ""),
 ("Hit", E + "astgrep.rs", 61, "one ast-grep match", "other", "local", [O.replace("ops/", "") + "ops.rs:56", FN + "tests.rs:100", "crates/forge-tools/src/read/mod.rs"], "NAME: four unrelated types named Hit"),
 ("Tree", E + "files.rs", 25, "change read by a files job", "paths-files", "owner", [K + "tree.rs:60"], "NAME: two Tree types in sibling modules"),
 ("Said", E + "files.rs", 184, "finding of a files form", "report-status", "local", [], ""),
 ("Check", F + "forbidden.rs", 45, "one forbidden check", "units-placement", "local", [], ""),
 ("Missing", F + "pair.rs", 12, "group missing a need", "units-placement", "local", [], ""),
 ("Check", F + "related.rs", 82, "one related check", "units-placement", "local", [], ""),
 ("Entry", F + "sets.rs", 23, "one entry of a glob list", "paths-files", "local", [], "Role(BTreeSet,bool) bool for meaning (DR4)"),
 ("Globs", F + "sets.rs", 34, "glob list with roles, anchors and exclusions", "paths-files", "owner", ["crates/forge-core/src/glob.rs"], ""),
 ("Comments", F + "sets.rs", 81, "comments engine data when read", "documents-config", "local", [], "Option for 'not read'"),
 ("Lines", F + "sets.rs", 108, "what counts as a change of a file", "documents-config", "owner", [], ""),
 ("Sel", F + "sets.rs", 166, "file set ready to judge", "units-placement", "owner", [], ""),
 ("Entries", F + "sets.rs", 267, "data entries by key", "documents-config", "local", [], ""),
 ("COOLDOWN_SECONDS", E + "keys.rs", 31, "release cooldown", "pack-data", "copy", ["packs/supply-chain/rules/new-npm-dep-exists.yaml:6", "packs/supply-chain/rules/new-pypi-dep-exists.yaml:6"], "engine constant 3 days; packs give cooldown_seconds: 259200 themselves"),
 ("Out", E + "keys.rs", 40, "what judging keys gave", "documents-config", "local", [], ""),
 ("Eval", E + "keys.rs", 50, "one keys enforcement run", "documents-config", "local", [], ""),
 ("Compared", K + "compare.rs", 11, "changed file compared with both settings", "documents-config", "local", [], ""),
 ("Assertion", O.replace("ops/", "") + "ops.rs", 24, "assertion ready to judge", "documents-config", "owner", [], "keys as strings and parsed paths both kept"),
 ("Loaded", O.replace("ops/", "") + "ops.rs", 42, "file read on one side", "documents-config", "owner", [], "doc/error/text Options encode states (DR4)"),
 ("Hit", O.replace("ops/", "") + "ops.rs", 56, "keys finding before it is written", "documents-config", "local", [E + "astgrep.rs:61"], "NAME collision"),
 ("Failing", O.replace("ops/", "") + "ops.rs", 95, "what a requirement found failing", "documents-config", "local", [], "tuple type"),
 ("Pair", O.replace("ops/", "") + "ops.rs", 115, "matches of both sides paired", "documents-config", "local", [], ""),
 ("Entry", O + "entries.rs", 15, "entry of a value", "documents-config", "local", [F + "sets.rs:23"], "NAME collision with sets::Entry"),
 ("Raw", O + "entries.rs", 22, "raw entry text and value", "documents-config", "local", [], ""),
 ("Way", O + "values.rs", 30, "direction of stays-on/stays-off", "documents-config", "owner", [], ""),
 ("Place", K + "tree.rs", 18, "place of settings", "documents-config", "owner", ["crates/forge-sdk/src/action.rs"], "ConfigPlace is the SDK twin"),
 ("Side", K + "tree.rs", 54, "side of a change a file is read on", "git-change-turn", "owner", [], ""),
 ("Tree", K + "tree.rs", 60, "files keys assertions read", "documents-config", "owner", [E + "files.rs:25"], "NAME collision"),
 ("Compiled", E + "pattern.rs", 15, "pattern ready to match", "other", "owner", [], ""),
 ("Record", E + "records.rs", 47, "logical record", "guard-commands", "local", [], ""),
 ("Asks", E + "records.rs", 61, "what a records grep asks", "guard-commands", "local", [], ""),
 ("Detached", E + "records.rs", 120, "surroundings with nothing known", "guard-commands", "local", ["crates/forge-app/src/pack/policy.rs:29", "crates/forge-app/src/hook/runtime/mod.rs:187"], ""),
 ("Script", E + "shell.rs", 20, "shell action as written", "tool-run", "local", [], ""),
 ("SKIP_STATUS", E + "shell.rs", 26, "exit status that skips", "tool-run", "owner", [], ""),
 ("FOUND_STATUS", E + "shell.rs", 28, "exit status that reports", "tool-run", "owner", [], ""),
 ("CHECK_OP", FN + "locks.rs", 22, "lock check operation name", "pack-data", "owner", [], "INV4: tool operation name literal in engine"),
 ("WRITE_OP", FN + "locks.rs", 23, "lock write operation name", "pack-data", "owner", [], "INV4"),
 ("SyncWith", FN + "locks.rs", 27, "lock-sync with", "sdk", "local", [], "tool as String, parsed later (DR1)"),
 ("Engine", FN + "mod.rs", 26, "engine functions and pack checks by name", "sdk", "owner", [], ""),
 ("Function", FN + "mod.rs", 50, "engine function signature", "sdk", "local", [], ""),
 ("FUNCTIONS", FN + "mod.rs", 53, "engine function table", "sdk", "owner", [], ""),
 ("Moments", FN + "mod.rs", 77, "what a function reads of the change", "sdk", "copy", ["crates/forge-extensions/src/support/mod.rs:100"], "extensions' Call is the same view over the request"),
 ("NAME", FN + "tests.rs", 20, "metavariable naming a block", "other", "owner", [], ""),
 ("ApprovedTests", FN + "tests.rs", 24, "test edits approved this turn", "hooks-session", "owner", [], ""),
 ("TestEditKind", FN + "tests.rs", 46, "what became of a test block", "other", "owner", [], ""),
 ("TestEdit", FN + "tests.rs", 55, "one edited test block", "other", "owner", [], "support: bool (DR4)"),
 ("Block", FN + "tests.rs", 67, "block of a test file", "other", "local", [], "support: bool"),
 ("Rules", FN + "tests.rs", 74, "language grammar and compiled test block rules", "other", "local", [], ""),
 ("TestBlocks", FN + "tests.rs", 77, "test blocks per language", "other", "owner", [], ""),
 ("Hit", FN + "tests.rs", 100, "one block rule match", "other", "local", [E + "astgrep.rs:61"], "NAME collision"),
]

missing = sorted(set(rows) - set(ENT))
extra = sorted(set(ENT) - set(rows))
if missing or extra:
    print("missing", missing, "extra", extra); sys.exit(1)

with open(f"{BASE}/p1/p05.jsonl", "w") as out:
    for i in sorted(rows):
        r = rows[i]; d = ENT[i]
        rec = {"id": i, "label": r["label"], "file": r["file"], "line": int(r["line"]), **d}
        out.write(json.dumps(rec, ensure_ascii=False) + "\n")
    for (name, f, line, concept, fam, kind, same, note) in TYPES:
        out.write(json.dumps({"type": name, "file": f, "line": line, "concept": concept, "family": fam, "kind": kind, "same_as": same, "note": note}, ensure_ascii=False) + "\n")
print("ok", len(rows), len(TYPES))
