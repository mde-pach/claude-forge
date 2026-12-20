import json
C=[]
F=[]
def add(concept, impls, what, sev, code, family, at, others, evidence, inp=""):
    C.append({"concept":concept,"implementations":impls,"what":f"[{code}/{family}] "+what,"severity":sev})
    f={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":sev,"verdict":"confirmed","gap":"G1"}
    if inp: f["input"]=inp
    F.append(f)

add("format a config file's name implies",
 ["packs/code/data/config-formats.yaml:3","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-packs/src/load/checks.rs:209","crates/forge-packs/src/model/values.rs:315","crates/forge-packs/src/load/cond.rs:322","crates/forge-check/src/exec/files/sets.rs:254","crates/forge-packs/src/model/tool_config.rs:40","crates/forge-sdk/src/action.rs:265","crates/forge-apply/src/diff/mod.rs:107","crates/forge-extensions/src/typescript/test_runners/edit.rs:57"],
 "The extension->format decision has a pack-data owner (code/data/config-formats.yaml, read by keys/tree.rs format_of and checked at load by checks.rs keys_formats: *.json->jsonc, *.json5->jsonc) and engine copies with literal extension tables that answer differently: DataFormat::from_extension (json->strict Json, no json5) used by condition key atoms (load/cond.rs:322) and patched back to Jsonc in files/sets.rs:256; DialectKind::of_file (json|jsonc->Json, no ini/cfg); forge-sdk ConfigPlace::read (.toml else serde_json strict, so .yaml/.jsonc tables read as None); apply diff (json|jsonc only); test_runners edit (.json/.toml else code).",
 "defect","DUP","documents-config","crates/forge-packs/src/model/values.rs:315",
 ["packs/code/data/config-formats.yaml:3","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-packs/src/load/cond.rs:322","crates/forge-check/src/exec/files/sets.rs:254","crates/forge-packs/src/model/tool_config.rs:40","crates/forge-sdk/src/action.rs:265","crates/forge-apply/src/diff/mod.rs:107","crates/forge-extensions/src/typescript/test_runners/edit.rs:57"],
 "\"json\" => DataFormat::Json, ... vs config-formats.yaml \"*.json\": jsonc; sets.rs: DataFormat::Json => DataFormat::Jsonc",
 "condition `key: {file: tsconfig.json, at: compilerOptions.strict, is: true}` on a tsconfig.json holding a `//` comment: the condition parses strict JSON and fails, while a keys enforcement on the same file reads it as jsonc and passes; a condition key on `x.json5` is refused at load ('format not implied') though config-formats gives jsonc")

add("tools an action or enforcement runs",
 ["crates/forge-packs/src/model/items.rs:334","crates/forge-packs/src/model/items.rs:499","crates/forge-app/src/pack/project.rs:75","crates/forge-check/src/run/steps.rs:270","crates/forge-check/src/exec/action/code.rs:81"],
 "Action::tools/Enforcement::tools (the model's answer) give a tool action's tool and a shell action's declared tools, never the tools of an extension's code entry nor a shell script's {op:<tool>/<op>} tools; pack/project.rs tools_run adds both, steps.rs adds the code entry's tools to the cache key, code.rs resolves them at run. Every consumer of Enforcement::tools (apply provision 06.98 apply/mod.rs:210, pipeline tool_table pipeline.rs:222, report why_not_in rules.rs:77, hook cache) misses them.",
 "defect","DUP","packs-loading-model","crates/forge-packs/src/model/items.rs:499",
 ["crates/forge-packs/src/model/items.rs:334","crates/forge-app/src/pack/project.rs:75","crates/forge-check/src/run/steps.rs:270","crates/forge-app/src/report/sources/rules.rs:77","crates/forge-app/src/apply/mod.rs:210","crates/forge-app/src/pipeline.rs:222"],
 "Action::Function { .. } | Action::Extension { .. } => &[]  vs  Action::Extension { code, .. } => tools.extend(self.catalog.code_entry(...).flat_map(|c| c.tools.clone()))",
 "python/import-linter/contracts (whole: {extension: import-linter}, code entry tools: [lint-imports]) in a unit where lint-imports is not installed: `forge status` shows the enforcement enforced (why_not_in sees no tool) and apply's tool table/provisioning never resolve lint-imports, while `forge pack test` (tools_run) counts it")

add("tools a shell script names by {op:<tool>/<op>}",
 ["crates/forge-packs/src/load/checks.rs:275","crates/forge-app/src/pack/project.rs:89","crates/forge-check/src/exec/shell.rs:210"],
 "The `{op:}` references of a shell action stay unparsed text in the model (Action::Shell{script:String}); three readers parse them: load checks via template::placeholders, pack/project.rs by `split(\"{op:\")`, and shell.rs at run time (ToolId::parse/OpName::parse, DR1 parse at use). project.rs's split ignores template rules ({{...}} literal spans).",
 "defect","DR1","tool-run","crates/forge-check/src/exec/shell.rs:210",
 ["crates/forge-packs/src/load/checks.rs:275","crates/forge-app/src/pack/project.rs:89"],
 "script.split(\"{op:\").skip(1).filter_map(|s| s.split_once('/')...)  vs  placeholders(&sh.shell).into_iter().filter_map(|n| n.strip_prefix(\"op:\"))",
 "shell `echo '{{op:ruff/check}}'` (a Go-template literal, kept by forge_core::template): pack/project.rs counts ruff as run by the rule; load checks and shell.rs see no {op:} at all; a malformed `{op:Bad/x}` is only reported at run time (Skip::DoesNotCompile), never at load")

add("filling a {name} template",
 ["crates/forge-core/src/template.rs:56","crates/forge-tools/src/config/mod.rs:354","crates/forge-apply/src/setup/propose.rs:118","crates/forge-apply/src/setup/propose.rs:186","crates/forge-apply/src/setup/propose.rs:212","crates/forge-check/src/exec/files/pair.rs:173","crates/forge-apply/src/desired/commit.rs:45","crates/forge-app/src/audit.rs:299","crates/forge-app/src/servers.rs:405","crates/forge-app/src/servers.rs:435","crates/forge-app/src/environments.rs:340","crates/forge-app/src/pack/project.rs:57","crates/forge-app/src/pack/project.rs:165"],
 "forge_core::template declares itself 'the one reading and filling of every {name} a pack writes' (one pass, {{...}} literal, values never re-read); 12 sites fill pack-written templates with chained str::replace instead, which re-reads substituted values and substitutes inside {{...}}.",
 "defect","DUP","notes-text-output","crates/forge-core/src/template.rs:56",
 ["crates/forge-tools/src/config/mod.rs:354","crates/forge-apply/src/setup/propose.rs:118","crates/forge-apply/src/setup/propose.rs:186","crates/forge-apply/src/setup/propose.rs:212","crates/forge-check/src/exec/files/pair.rs:173","crates/forge-apply/src/desired/commit.rs:45","crates/forge-app/src/audit.rs:299","crates/forge-app/src/servers.rs:405","crates/forge-app/src/servers.rs:435","crates/forge-app/src/environments.rs:340","crates/forge-app/src/pack/project.rs:57","crates/forge-app/src/pack/project.rs:165"],
 "t.replace(\"{path}\", path).replace(\"{dir}\", &dir)  vs  template.rs: 'a value is never read for placeholders again'",
 "setup propose.rs:118 with a changed path `a/{dir}/x.py`: replace fills the `{dir}` inside the path value; template::render would leave the value as given; servers.rs:405 fills `{{runtime}}` inside a Go-template literal that template keeps")

add("whether a string is one lone {name} placeholder",
 ["crates/forge-services/src/types/config.rs:230","crates/forge-tools/src/served.rs:249","crates/forge-tools/src/ops.rs:320","crates/forge-tools/src/launch.rs:114","crates/forge-packs/src/load/items/policy.rs:135","crates/forge-app/src/servers.rs:408","crates/forge-app/src/pack/project.rs:62","crates/forge-tools/src/ops.rs:277"],
 "Five strip_prefix('{')/strip_suffix('}') copies decide whether a word is a whole placeholder, outside forge_core::template (which has no such helper and whose placeholder grammar forbids whitespace); ops.rs names() tests with contains(\"{name}\") rather than template::placeholders.",
 "drift","DUP","notes-text-output","crates/forge-services/src/types/config.rs:230",
 ["crates/forge-tools/src/served.rs:249","crates/forge-tools/src/ops.rs:320","crates/forge-tools/src/launch.rs:114","crates/forge-packs/src/load/items/policy.rs:135","crates/forge-tools/src/ops.rs:277"],
 "s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))",
 "word `{a b}`: lone_placeholder/served.rs accept name `a b`, template::parts says it is no placeholder; ops.rs names(\"state_dir\") is true for `{{state_dir}}`")

add("whether a placeholder names a provided or environment value",
 ["crates/forge-tools/src/ops.rs:322","crates/forge-tools/src/launch.rs:117","crates/forge-packs/src/load/support/versions.rs:190"],
 "The rule 'a name starting environment. or in the tool's provided values is always declared' is written three times (bind-time words, launch flags, load-time template check); the prefix literal `environment.` is also built in resolve.rs:551.",
 "drift","DUP","tool-resolution-provision","crates/forge-tools/src/ops.rs:322",
 ["crates/forge-tools/src/launch.rs:117","crates/forge-packs/src/load/support/versions.rs:190","crates/forge-tools/src/resolve.rs:551"],
 "if !name.starts_with(\"environment.\") && !self.spec.provided.contains_key(name) { return None; }")

add("whether a type server watches a changed file",
 ["crates/forge-services/src/types/service/mod.rs:410","crates/forge-check/src/run/base.rs:201","crates/forge-tools/src/served.rs:51"],
 "serve.types.watch is documented 'empty: any' (tool_serve.rs:195); the service honours it, but base.rs (served base comparison shown) and served.rs (which files a served op reads) copy the extension test without the empty case, so an empty watch means 'none'.",
 "defect","DUP","servers","crates/forge-services/src/types/service/mod.rs:410",
 ["crates/forge-check/src/run/base.rs:201","crates/forge-tools/src/served.rs:51","crates/forge-packs/src/model/tool_serve.rs:195"],
 "watch.is_empty() || ext.is_some_and(...)  vs  .is_some_and(|e| types.watch.iter().any(|w| w == e))",
 "a tool file with serve.types and no `watch` (defaults to []): the service re-sends every changed file, while served.rs treats no file as the server's language (stdin op on a file -> not watched) and base.rs counts no changed file as watched")

add("extensions a language's type server re-reads",
 ["packs/python/ecosystem.yaml:129","packs/typescript/ecosystem.yaml:94","packs/typescript/ecosystem.yaml:102","crates/forge-packs/src/load/eco.rs:457","packs/python/tools/ty.yaml:102","packs/typescript/tools/typescript-native.yaml:23"],
 "languages.<l>.types.edits is loaded into Language.types.1 and never read (every reader destructures `(tool, _)`); the live answer is the tool's serve.types.watch, and the two lists disagree for TypeScript.",
 "drift","DEAD","pack-data","crates/forge-packs/src/load/eco.rs:459",
 ["packs/python/ecosystem.yaml:129","packs/typescript/ecosystem.yaml:94","packs/typescript/tools/typescript-native.yaml:23","crates/forge-model/src/plan.rs:240","crates/forge-check/src/run/jobs.rs:157"],
 "Some((tool, t.edits.clone()))  /  types: {tool: tsc, edits: [tsx]} vs watch: [ts, tsx, mts, cts, js, jsx, mjs, cjs]")

add("language a type-service tool serves",
 ["crates/forge-app/src/hook/runtime/types.rs:131","crates/forge-check/src/run/jobs.rs:157"],
 "The chain language.types -> catalog.tool -> serve.types.language is written inline in jobs.rs and as service_language in the hook runtime; no catalog accessor owns it.",
 "drift","DUP","servers","crates/forge-app/src/hook/runtime/types.rs:131",["crates/forge-check/src/run/jobs.rs:157"],
 "Some(catalog.tool(tool)?.serve.as_ref()?.types.as_ref()?.language.clone())")

add("whether a rule is a formatter",
 ["crates/forge-model/src/plan.rs:802","crates/forge-apply/src/desired/formatters.rs:40"],
 "Two definitions: the plan's 04.132 leave_formatted counts a rule with a `phase: format` run in effect; apply's active formatters (10.13) count a rule calling a tool op marked `formats: true`. A format-phase rule whose tool has no formats op is a formatter for unformatted rules but never formats Forge's writes.",
 "drift","DUP","units-placement","crates/forge-model/src/plan.rs:802",["crates/forge-apply/src/desired/formatters.rs:40"],
 "Enforcement::Run(r) if r.phase == Phase::Format  vs  specs.get(tool).and_then(|s| format_op(s)) == Some(op)",
 "terraform project with git/editorconfig (unformatted: true): terraform/fmt (phase: format, no `formats: true` op in terraform.yaml) removes **/*.tf from editorconfig's scope, yet apply has no active formatter for .tf")

add("how a server tool call touches files",
 ["crates/forge-app/src/hook/decide/pre.rs:54","crates/forge-app/src/hook/decide/pre.rs:117","crates/forge-app/src/hook/decide/agents.rs:93","crates/forge-app/src/hook/decide/mod.rs:424"],
 "For a server tool that is neither read nor edit (ServerTool::Other) the hook answers three ways: touched() (internals refusal) treats it as changing its path fields, act() (the policy guard) as touching no file, agents.rs (reviewer) as a change, snapshotted() as not changing the tree.",
 "defect","DUP","hooks-session","crates/forge-app/src/hook/decide/pre.rs:58",
 ["crates/forge-app/src/hook/decide/pre.rs:122","crates/forge-app/src/hook/decide/agents.rs:93","crates/forge-app/src/hook/decide/mod.rs:424"],
 "let how = if ctx.server_tool(call) == ServerTool::Read { Touch::Reads } else { Touch::Changes };  vs  _ => Act::Other(None)",
 "MCP server with paths: [path] and tool `move_file` in neither its read nor edit list, called with path `.env`: internals refusal treats .env as changed, a permission `Edit(.env)` deny never sees the file, and no bash snapshot is taken")

add("whether a rule was checked here",
 ["crates/forge-check/src/outcome.rs:114","crates/forge-app/src/check.rs:286","crates/forge-app/src/hook/runtime/checks.rs:118","crates/forge-app/src/hook/statusline.rs:33"],
 "RuleRun::counts_as_checked (08.32) is the owner; check.rs ran() copies it, the hook's enforced() (09.63) re-derives it from Skip variants plus a ForgeFailure note, and the statusline from MissingTool|NotEnforced note kinds; they disagree on Skip::ByAction (note NotEnforced) and Skip::BudgetSpent (note ForgeFailure).",
 "defect","DUP","report-status","crates/forge-app/src/hook/runtime/checks.rs:118",
 ["crates/forge-check/src/outcome.rs:114","crates/forge-app/src/check.rs:286","crates/forge-app/src/hook/statusline.rs:33"],
 "RuleRun::Skipped(Skip::ByAction(_) | Skip::BudgetSpent(_) | ...) => continue  vs  .filter(|n| matches!(n.kind, NoteKind::MissingTool | NoteKind::NotEnforced))",
 "a stop run where a rule is skipped by its action (Skip::ByAction): the hook's enforced map counts it enforced, while its NotEnforced note makes the statusline show 'forge ◐ 1 not checked here'")

add("branching on a note's kind",
 ["crates/forge-app/src/hook/statusline.rs:35","crates/forge-app/src/hook/statusline.rs:41","crates/forge-app/src/hook/runtime/checks.rs:127","crates/forge-app/src/hook/decide/events.rs:95"],
 "DR7 forbids matching on note kinds; four decisions branch on NoteKind values (statusline state, rule enforced, session line filter).",
 "drift","DR7","report-status","crates/forge-app/src/hook/statusline.rs:35",
 ["crates/forge-app/src/hook/statusline.rs:41","crates/forge-app/src/hook/runtime/checks.rs:127","crates/forge-app/src/hook/decide/events.rs:95"],
 "rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure)")

add("progress states of the report",
 ["crates/forge-app/src/report/sources/mod.rs:274","crates/forge-app/src/report/sources/rules.rs:195","crates/forge-app/src/report/sources/machine.rs:50"],
 "Typed AuditStatus and ProjectSays are rendered to &'static str words ('unsatisfied', 'open', 'declined') and progress() then counts by comparing those words: a branch on rendered text.",
 "drift","DR7","report-status","crates/forge-app/src/report/sources/mod.rs:274",
 ["crates/forge-app/src/report/sources/rules.rs:195","crates/forge-app/src/report/sources/machine.rs:50"],
 "moves.iter().filter(|m| m.state == \"open\").count(); audits.iter().filter(|a| a.status == \"unsatisfied\")")

add("decider that judges edits adding packages",
 ["crates/forge-guard/src/guard.rs:220","crates/forge-guard/src/decider/mod.rs:47"],
 "The deciders' table is 'the one list the registry and the guard read', yet the guard branches on the decider name literal `package-add` to let it judge file edits (04.111) instead of a table cell.",
 "drift","DR3","guard-commands","crates/forge-guard/src/guard.rs:220",["crates/forge-guard/src/decider/mod.rs:47"],
 "g.decider.as_ref().is_some_and(|d| d.decider.as_str() == \"package-add\")")

add("hook event word of a hook entry",
 ["crates/forge-app/src/hook/event.rs:16","crates/forge-app/src/host/hooks.rs:52","crates/forge-app/src/host/hooks.rs:127","crates/forge-app/src/host/hooks.rs:139","crates/forge-launcher/src/command.rs:7"],
 "EventName (strum kebab-case + claude prop) owns hook words and their Claude Code event; the hook-entry table ROWS repeats both as strings, and wrapper()/spinner() discriminate on those strings; the launcher repeats `session-start`.",
 "drift","DUP","hooks-session","crates/forge-app/src/host/hooks.rs:52",
 ["crates/forge-app/src/hook/event.rs:16","crates/forge-app/src/host/hooks.rs:139","crates/forge-launcher/src/command.rs:7"],
 "row(\"SessionStart\", ..., \"session-start\", ...); match hook { \"session-start\" => ..., \"pre-tool\" => ... }")

add("which forge command an argument list names",
 ["crates/forge-cli/src/cli.rs:25","crates/forge-cli/src/main.rs:48","crates/forge-launcher/src/command.rs:38","crates/forge-app/src/check.rs:53","crates/forge-app/src/check.rs:64"],
 "The subcommand of argv is decided by clap's Command enum and again by first-word string tests: main.rs is_hook, the launcher's classify (exec|internal|serve|types|self|hook|apply), AGENT_COMMANDS and the `statusline` literal; nothing ties the lists to the enum.",
 "drift","DUP","cli-composition","crates/forge-launcher/src/command.rs:41",
 ["crates/forge-cli/src/main.rs:48","crates/forge-app/src/check.rs:53","crates/forge-app/src/check.rs:64","crates/forge-cli/src/cli.rs:25"],
 "Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\") => Command::Exempt  /  const AGENT_COMMANDS: &[&str] = &[\"activate\", \"exec\", \"hook\", ...]")

add("Claude Code tool and event names",
 ["crates/forge-app/src/host/mod.rs:36","crates/forge-packs/src/model/items.rs:712","crates/forge-capabilities/data/triggers.yaml:7"],
 "INV7 puts Claude Code's tool names, events and hook JSON only in forge-app's host module; forge-packs' FileTool holds the file tool names, and forge-capabilities' triggers.yaml discriminates hook events (UserPromptSubmit, PostToolUse), tool names (TaskUpdate, TodoWrite) and hook-input JSON paths, matched by string in triggers.rs:222.",
 "drift","INV7","capabilities","crates/forge-capabilities/data/triggers.yaml:7",
 ["crates/forge-capabilities/src/triggers.rs:222","crates/forge-packs/src/model/items.rs:712","crates/forge-app/src/host/mod.rs:36"],
 "event: PostToolUse / tools: [TodoWrite] / each: tool_input.todos; self.event == call.event")

add("Kubernetes manifest among YAML files",
 ["packs/kubernetes/pack.yaml:5","crates/forge-extensions/src/kubernetes/manifests.rs:83"],
 "The pack's `when` deliberately counts only Kubernetes kinds or API groups ('not any YAML with apiVersion and kind: Backstage, Tekton or Argo files are not Kubernetes workloads'); the kube-manifests extension's is_manifest takes any YAML whose first document has top-level apiVersion and kind.",
 "defect","DUP","extensions","crates/forge-extensions/src/kubernetes/manifests.rs:83",["packs/kubernetes/pack.yaml:5"],
 "api |= l.starts_with(\"apiVersion:\"); kind |= l.starts_with(\"kind:\"); Ok(api && kind)",
 "catalog-info.yaml with `apiVersion: backstage.io/v1alpha1` / `kind: Component` next to a Deployment: the pack says it is no manifest, the extension hands it to kube-linter")

add("whether a unit publishes a Python library",
 ["packs/python/ecosystem.yaml:101","crates/forge-model/src/facts.rs:279","crates/forge-extensions/src/python/condor.rs:334"],
 "The python ecosystem's `libraries` entry (evaluated by ProjectFacts::library, Atom::Library) owns it; condor.rs re-implements it in Rust with other answers: any **/manage.py vs only a top-level one, and 'published: pypi OR non-empty classifiers' vs classifiers required.",
 "defect","DUP","extensions","crates/forge-extensions/src/python/condor.rs:334",["packs/python/ecosystem.yaml:101","crates/forge-model/src/facts.rs:279"],
 "let public = !classifiers.is_empty() && ...; published = ... && !unit.is_file(\"manage.py\")",
 "pyproject with name, build-system, no scripts, no classifiers and a CI workflow running twine upload: the ecosystem says library, condor judges it an Application; a Django site with src/manage.py: the ecosystem says no library, condor says Library")

add("files of a Python module name",
 ["crates/forge-extensions/src/python/import_linter.rs:236","crates/forge-extensions/src/python/drf_permissions.rs:137","crates/forge-ecosystems/src/python/reach.rs:148"],
 "module -> {m.py, m/__init__.py} is written three times; drf_permissions matches absolute imports with ends_with without a '/' boundary, import_linter requires one.",
 "defect","DUP","ecosystems","crates/forge-extensions/src/python/drf_permissions.rs:159",
 ["crates/forge-extensions/src/python/import_linter.rs:236","crates/forge-ecosystems/src/python/reach.rs:148"],
 "files.iter().filter(|c| ends.iter().any(|e| c.ends_with(e.as_str())))  vs  *f == n || f.ends_with(&format!(\"/{n}\"))",
 "files [app/mysettings.py], settings module doing `from settings import *`: drf_permissions follows app/mysettings.py as the star import; import_linter's module_file finds no file")

add("python files that are migrations",
 ["crates/forge-extensions/src/python/drf_permissions.rs:30","crates/forge-extensions/src/python/public_api.rs:36"],
 "Two extensions exclude Django migrations with the same literal regex instead of a role.",
 "drift","DUP","extensions","crates/forge-extensions/src/python/drf_permissions.rs:30",["crates/forge-extensions/src/python/public_api.rs:36"],
 "regex!(r\"(^|/)migrations/\").is_match(p)")

add("PEP 503 name normalisation",
 ["crates/forge-ecosystems/src/python/mod.rs:48","crates/forge-ecosystems/src/python/reach.rs:273","crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:23"],
 "The pypi NamesCode pep503 owns it; reach.rs hand-codes a variant that drops leading and trailing separators, pypi.rs copies the regex.",
 "defect","DUP","ecosystems","crates/forge-ecosystems/src/python/reach.rs:273",
 ["crates/forge-ecosystems/src/python/mod.rs:48","crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:23"],
 "if dash && !out.is_empty() { out.push('-'); }  vs  RUN.replace_all(&name.to_lowercase(), \"-\")",
 "distribution name `foo_` or `_foo`: pep503 gives `foo-`/`-foo`, reach.rs gives `foo`")

add("LSP diagnostic severity",
 ["crates/forge-ecosystems/src/lsp.rs:318","crates/forge-ecosystems/src/lsp.rs:134","crates/forge-tools/src/served.rs:273"],
 "The LSP severity number (absent=error, 2 warning, 3/4 info) is decided in three places by literal numbers; they agree today.",
 "drift","DUP","servers","crates/forge-ecosystems/src/lsp.rs:318",["crates/forge-ecosystems/src/lsp.rs:134","crates/forge-tools/src/served.rs:273"],
 "Some(2) => DiagSeverity::Warning, Some(3 | 4) => DiagSeverity::Info, _ => DiagSeverity::Error  /  .is_none_or(|s| s <= 2)")

add("directory name of an item kind",
 ["crates/forge-packs/src/load/layout.rs:13","crates/forge-packs/src/load/layout.rs:69","crates/forge-packs/src/load/layout.rs:197","crates/forge-packs/src/source.rs:21"],
 "The kind<->directory names are three string lists (RESERVED, ItemKind::of_dir plus a separate `setups` test, PROJECT_DIRS) beside the ItemKind enum.",
 "drift","DUP","packs-loading-model","crates/forge-packs/src/load/layout.rs:69",
 ["crates/forge-packs/src/load/layout.rs:13","crates/forge-packs/src/load/layout.rs:197","crates/forge-packs/src/source.rs:21"],
 "const RESERVED: &[&str] = &[\"rules\", \"policies\", ...]; \"rules\" => ItemKind::Rule, ...; if dir == \"setups\"")

add("which pack files are YAML items",
 ["crates/forge-packs/src/source.rs:61","crates/forge-packs/build.rs:61","crates/forge-packs/src/load/layout.rs:187"],
 "source.rs yaml_files and build.rs as_json take .yaml and .yml; the layout's stem_of accepts only .yaml, so a .yml item file is parsed and then refused.",
 "smell","DUP","packs-loading-model","crates/forge-packs/src/load/layout.rs:187",["crates/forge-packs/src/source.rs:61","crates/forge-packs/build.rs:61"],
 "path.ends_with(\".yaml\") || path.ends_with(\".yml\")  vs  name.strip_suffix(\".yaml\")",
 ".forge/rules/x.yml: read and parsed as YAML (a parse issue if any), then refused '.forge/rules/ holds only .yaml files'")

add("reading of an on/off environment switch",
 ["crates/forge-core/src/world/env.rs:204","crates/forge-core/src/world/env.rs:218","crates/forge-core/src/world/env.rs:242"],
 "Three conventions: FORGE_NO_DOWNLOAD by presence, FORGE_CAPABILITIES/FORGE_SERVERS only the exact word `off` (anything else silently on), FORGE_ASK_REVIEW-style strict words with an error.",
 "smell","DUP","other","crates/forge-core/src/world/env.rs:218",["crates/forge-core/src/world/env.rs:204","crates/forge-core/src/world/env.rs:242"],
 "if self.get(name) == Some(\"off\") { Switch::Off } else { Switch::On }",
 "FORGE_SERVERS=0 or OFF: servers stay on with no error; FORGE_NO_DOWNLOAD=0 turns downloads off")

add("whether a check run covers the whole project",
 ["crates/forge-check/src/exec/mod.rs:131","crates/forge-check/src/exec/keys/tree.rs:68","crates/forge-check/src/functions/mod.rs:86","crates/forge-extensions/src/support/mod.rs:130","crates/forge-sdk/src/action.rs:209"],
 "Exec::whole is copied in keys Tree (which holds the Exec); the SDK Coverage has no change() accessor, so functions/mod.rs and extensions support re-match it.",
 "smell","DUP","sdk","crates/forge-check/src/exec/keys/tree.rs:68",
 ["crates/forge-check/src/exec/mod.rs:131","crates/forge-check/src/functions/mod.rs:86","crates/forge-extensions/src/support/mod.rs:130"],
 "matches!(self.exec.coverage, Coverage::Whole(_))")

add("candidate severity across the SDK",
 ["crates/forge-sdk/src/action.rs:34","crates/forge-check/src/exec/action/code.rs:170","crates/forge-tools/src/sdk.rs:156"],
 "forge-sdk Severity mirrors forge-core output::Severity with a From one way; the other way is written inline twice.",
 "smell","DUP","sdk","crates/forge-check/src/exec/action/code.rs:170",["crates/forge-tools/src/sdk.rs:156","crates/forge-sdk/src/action.rs:34"],
 "Severity::Error => forge_sdk::action::Severity::Error, Severity::Advice => forge_sdk::action::Severity::Advice")

add("JavaScript/TypeScript module extensions",
 ["crates/forge-packs/src/model/tool_config.rs:55","crates/forge-extensions/src/docs/mentions.rs:53","packs/typescript/tools/typescript-native.yaml:23"],
 "An engine crate (forge-packs) names the ESLint flat config dialect and lists JS/TS extensions literally (INV4/DR14); the extension lists also differ from the typescript pack's.",
 "drift","INV4","documents-config","crates/forge-packs/src/model/tool_config.rs:55",
 ["crates/forge-extensions/src/docs/mentions.rs:53","packs/typescript/tools/typescript-native.yaml:23"],
 "matches!(ext, \"js\" | \"mjs\" | \"cjs\" | \"ts\" | \"mts\" | \"cts\").then_some(DialectKind::EslintFlat)")

out={"modality":"discriminations: every match/if on a kind, language, ecosystem, tool name, event name, mode or file extension; same discrimination made in several places",
 "method":"rg over product crates for string-literal comparisons, string match arms, matches! on literals, ends_with/extension() tests, starts_with prefixes; per-enum count of files matching variants (arms.txt); every candidate read at source; pack data read for the same decisions",
 "candidates":C,"findings":F}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r1-2.json','w'),indent=1,ensure_ascii=False)
print(len(C))
