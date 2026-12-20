import json
F={}
def f(id,code,family,concept,at,others,what,evidence,severity,inp=""):
    F[id]=dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity,input=inp,verdict="confirmed",gap="G6b")
f("F1","DUP","hooks-session","hook entry timeout","crates/forge-app/src/hook/budgets.rs:91",["crates/forge-app/src/hook/budgets.rs:93","crates/forge-app/src/host/hooks.rs:54","crates/forge-app/src/host/hooks.rs:60","crates/forge-app/src/host/hooks.rs:67"],
 "The pre-tool and post-tool hook entries' timeouts are written twice: in the hook entries table (host/hooks.rs ROWS, which writes them into settings) and as PRE_TOOL_TIMEOUT/POST_TOOL_TIMEOUT in budgets.rs, from which the review budget (180-10) and post_tool_wait derive. Changing one row's timeout leaves the review budget computed from a stale value; nothing ties them.",
 "budgets.rs:91 `const PRE_TOOL_TIMEOUT: Duration = Duration::from_secs(180);` / hooks.rs:54 `row(\"PreToolUse\", ..., \"pre-tool\", Levels::Both, 180)`; budgets.rs:93 `POST_TOOL_TIMEOUT ... from_secs(60)` / hooks.rs:67 `60,`","drift")
f("F2","DUP","tool-resolution-provision","install-complete marker file","crates/forge-tools/src/provision.rs:39",["crates/forge-app/src/pack/install.rs:27"],
 "Two consts name the same marker file with the same meaning (written last, presence = install completed): tools' package install and forge-app's pack-test case project install.",
 "provision.rs:39 `pub const MARKER: &str = \".forge-installed\";` / pack/install.rs:27 `const INSTALLED_MARKER: &str = \".forge-installed\";`","drift")
f("F3","DUP","state-cache","private file and directory mode","crates/forge-app/src/hook/store.rs:129",["crates/forge-app/src/hook/store.rs:130","crates/forge-capabilities/src/store.rs:20","crates/forge-capabilities/src/store.rs:22","crates/forge-capabilities/src/log.rs:17"],
 "The user-only modes are defined three times (twice inside forge-capabilities alone); forge-core's fs/atomic write (Mode::Set) is the one writer, but 'private' has no owner there, so each store picks its own bits.",
 "hook/store.rs:129-130 `const PRIVATE_DIR: u32 = 0o700; const PRIVATE_FILE: u32 = 0o600;` / capabilities store.rs:20,22 `DIR_MODE: u32 = 0o700` `FILE_MODE: u32 = 0o600` / log.rs:17 `FILE_MODE: u32 = 0o600`","drift")
f("F4","DUP","documents-config","forge.yaml decisions writer","crates/forge-app/src/forge_yaml.rs:11",["crates/forge-app/src/pack/project.rs:42","crates/forge-packs/src/model/project.rs:289"],
 "The `decisions` key of forge.yaml is named by a const in forge_yaml.rs (the decisions writer) and again as literals in pack/project.rs, which writes decisions into a test project's forge.yaml through serde_json without forge_yaml's Entry, and in the packs reader.",
 "forge_yaml.rs:11 `const DECISIONS: &str = \"decisions\";` / pack/project.rs:42 `obj.entry(\"decisions\").or_insert_with(|| json!({}))` ... `json!(\"project\")`","drift")
f("F5","DUP","other","Forge's release repository","crates/forge-core/src/world/env.rs:15",["crates/forge-app/src/self_update.rs:14","crates/forge-app/src/host/hooks.rs:119"],
 "The GitHub repository of Forge's releases is spelled in three consts in two crates; moving the repository needs three edits that nothing checks together.",
 "env.rs:15 `\"https://github.com/mde-pach/claude-forge/releases/download\"`; self_update.rs:14 `\"cargo install --git https://github.com/mde-pach/claude-forge forge-cli\"`; hooks.rs:119 `\"curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh\"`","drift")
f("F6","DUP","hooks-session","claude -p entrypoint","crates/forge-app/src/hook/mod.rs:51",["crates/forge-app/src/hook/review.rs:95"],
 "The `sdk-cli` entrypoint value is written in two consts of the hook module (rewake decision and attendance) with no shared name.",
 "hook/mod.rs:51 `const PRINT_ENTRYPOINT: &str = \"sdk-cli\";` / review.rs:95 `const UNATTENDED: &[&str] = &[\"sdk-cli\", \"sdk-ts\", \"sdk-py\", \"claude-code-github-action\"];`","smell")
f("F6b","INV7","hooks-session","Claude Code entrypoint values","crates/forge-app/src/hook/review.rs:95",["crates/forge-app/src/hook/mod.rs:51"],
 "CLAUDE_CODE_ENTRYPOINT values are Claude Code knowledge but live in the hook module, not in host (ARCHITECTURE: Claude Code is known only in its host module).",
 "review.rs:95 `const UNATTENDED: &[&str] = &[\"sdk-cli\", ...]`; hook/mod.rs:51 `const PRINT_ENTRYPOINT: &str = \"sdk-cli\";`","drift")
f("F7","DUP","paths-files","Forge's directory in a repository","crates/forge-apply/src/write.rs:114",["crates/forge-app/src/pack/mod.rs:35","crates/forge-app/src/project.rs:110","crates/forge-app/src/hook/cache.rs:372","crates/forge-app/src/hook/runtime/planning.rs:74","crates/forge-packs/src/source.rs:86","crates/forge-model/src/files.rs:15","crates/forge-tools/src/config/mod.rs:19"],
 "`.forge` is a private const in forge-apply's writer and a bare literal in eight other places across four crates (and a prefix of FORGE_LAYERS, PERSONAL_FILE, PERSONAL_IGNORE). No crate owns the directory name.",
 "write.rs:114 `const FORGE_DIR: &str = \".forge\";` / source.rs:86 `repo_root.join(\".forge\")` / files.rs:15 `[\".forge\", \".git\", \".claude\"]`","drift")
f("F8","DUP","paths-files",".forge directories that are plan inputs","crates/forge-app/src/hook/cache.rs:26",["crates/forge-packs/src/source.rs:21","crates/forge-tools/src/config/mod.rs:19","crates/forge-tools/src/config/mod.rs:21","crates/forge-app/src/project.rs:24","crates/forge-apply/src/desired/tools.rs:347"],
 "Which `.forge/` subdirectories are inputs is answered twice, differently: the loader reads an allow-list (PROJECT_DIRS), the hook plan cache hashes everything except a deny-list (OUTPUT_DIRS). The output dirs are also spelled again in FORGE_LAYERS, PERSONAL_LAYERS, PERSONAL_FILE and PERSONAL_IGNORE.",
 "cache.rs:26 `const OUTPUT_DIRS: &[&str] = &[\"tools\", \"personal\"];` (used at cache.rs:377 `!OUTPUT_DIRS.iter().any(|o| n == *o)`) / source.rs:21 `const PROJECT_DIRS: &[&str] = &[\"packs\", \"rules\", ...]`","drift",
 "a file `.forge/scratch/notes.txt`: source.rs does not read it (not in PROJECT_DIRS); cache.rs hashes it as a plan input, so editing it invalidates the cached plan")
f("F9","DUP","packs-loading-model","item kind directory names","crates/forge-packs/src/load/layout.rs:13",["crates/forge-packs/src/source.rs:21"],
 "The item-kind directories (rules, policies, capabilities, catalogues, setups, roles, commands, data) are listed twice in forge-packs: a pack's reserved dirs and the project's .forge dirs. A new item kind must be added to both by hand.",
 "layout.rs:13 `const RESERVED: &[&str] = &[\"rules\", \"policies\", \"capabilities\", \"catalogues\", \"roles\", \"tools\", \"commands\", \"setups\", \"data\"];` / source.rs:21 `const PROJECT_DIRS: &[&str] = &[\"packs\", \"rules\", \"policies\", \"capabilities\", \"catalogues\", \"setups\", \"roles\", \"commands\", \"data\"];`","drift")
f("F10","DUP","apply-writing","commit-time check command","crates/forge-apply/src/desired/commit.rs:12",["crates/forge-apply/src/desired/commit.rs:15","crates/forge-apply/src/diff/blocks.rs:10"],
 "The commit-time check is written three times: as the manager block's sh -c line, as the git hook script (same three steps, different not-installed behaviour) and as the substring blocks.rs looks for to skip a manager file that already runs it.",
 "commit.rs:12 `\"sh -c '[ -z \\\"$CLAUDECODE\\\" ] || exit 0; command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge check --changed'\"` / commit.rs:15 GIT_HOOK `exec claude-forge check --changed` / blocks.rs:10 `const CHECK_COMMAND: &str = \"claude-forge check\";`","drift")
f("F11","DUP","other","Forge's program name","crates/forge-core/src/lib.rs:38",["crates/forge-apply/src/desired/commit.rs:12","crates/forge-apply/src/desired/commit.rs:15","crates/forge-apply/src/diff/blocks.rs:10","crates/forge-apply/src/desired/mod.rs:119","crates/forge-app/src/servers.rs:413","crates/forge-core/src/world/http.rs:215","crates/forge-app/src/report/sources/machine.rs:248","crates/forge-app/src/catalogue.rs:158"],
 "PROGRAM owns `claude-forge`, but consts and format strings spell it literally (commit hook, manager block, use permission, MCP fallback command, user agent, report hints).",
 "lib.rs:38 `pub const PROGRAM: &str = \"claude-forge\";` / desired/mod.rs:119 `const USE_ALLOW: &str = \"Bash(claude-forge use *)\";` / http.rs:215 `concat!(\"claude-forge/\", ...)`","drift")
f("F12","DUP","apply-writing","shared record file name","crates/forge-apply/src/place.rs:225",["crates/forge-launcher/src/pin.rs:13","crates/forge-apply/src/desired/mod.rs:115"],
 "`forge.lock` is SHARED_RECORD in forge-apply, LOCK_FILE in forge-launcher, and a literal inside PROJECT_ASKS (with `forge.yaml`, which PROJECT_FILE owns).",
 "place.rs:225 `pub const SHARED_RECORD: &str = \"forge.lock\";` / pin.rs:13 `const LOCK_FILE: &str = \"forge.lock\";` / desired/mod.rs:116 `\"Edit(forge.yaml)\", \"Edit(forge.lock)\"`","drift")
f("F13","DUP","hooks-session","reviewer agent name","crates/forge-app/src/host/mod.rs:81",["crates/forge-apply/src/desired/mod.rs:122"],
 "The reviewer's agent type is a const in host and again embedded in the definition path in forge-apply; renaming the agent breaks the SubagentStart/Stop matchers silently.",
 "host/mod.rs:81 `pub(crate) const REVIEWER: &str = \"quality-reviewer\";` / desired/mod.rs:122 `pub const REVIEWER_FILE: &str = \"agents/quality-reviewer.md\";`","drift")
f("F14","INV7","apply-writing","Claude Code permission rules","crates/forge-apply/src/desired/mod.rs:119",["crates/forge-apply/src/desired/mod.rs:115"],
 "Claude Code's tool names (`Bash`, `Edit`) and permission-rule syntax are written in forge-apply, outside forge-app's host module.",
 "desired/mod.rs:119 `const USE_ALLOW: &str = \"Bash(claude-forge use *)\";` / :115 `const PROJECT_ASKS: &[&str] = &[\"Edit(forge.yaml)\", ...]`","drift")
f("F15","DUP","apply-writing","norms file name prefix","crates/forge-apply/src/desired/norms.rs:21",["crates/forge-apply/src/desired/norms.rs:37","crates/forge-apply/src/desired/mod.rs:116"],
 "The `forge-` prefix and `.md` suffix of norms files are spelled in the name builder, the reader filter and the project ask (which also repeats RULES_DIR).",
 "norms.rs:21 `format!(\"forge-{}\", pack.replace('/', \"-\"))` / norms.rs:37 `name.starts_with(\"forge-\") && name.ends_with(\".md\")` / desired/mod.rs:116 `\"Edit(.claude/rules/forge-*.md)\"`","drift")
f("F16","DUP","other","seconds per day","crates/forge-app/src/hook/budgets.rs:97",["crates/forge-extensions/src/supply_chain/new_deps/mod.rs:37","crates/forge-check/src/exec/keys.rs:31","crates/forge-check/src/exec/keys/ops/requirements.rs:18","crates/forge-check/src/exec/keys/ops/requirements.rs:40","crates/forge-packs/src/model/keys.rs:145"],
 "The day in seconds is a const in two crates and a bare 86_400 in three more; requirements.rs also parses its own duration units beside forge-packs' DurationUnit.",
 "budgets.rs:96-97 `const HOUR: u64 = 3600; const DAY: u64 = 24 * HOUR;` / new_deps/mod.rs:37 `const DAY: u64 = 86_400;` / keys.rs:31 `const COOLDOWN_SECONDS: u64 = 3 * 86_400;`","smell")
f("F17","DUP","notes-text-output","paragraph separator","crates/forge-capabilities/src/triggers.rs:19",["crates/forge-capabilities/src/deliver.rs:19"],
 "Two consts of the same crate name the blank-line separator, and the rest of the code joins with a bare \"\\n\\n\".",
 "triggers.rs:19 `const PART_SEPARATOR: &str = \"\\n\\n\";` / deliver.rs:19 `const BLANK_LINE: &str = \"\\n\\n\";`","smell")
f("F18","DUP","other","regex compiled once","crates/forge-extensions/src/support/mod.rs:26",["crates/forge-check/src/exec/shell.rs:108","crates/forge-check/src/exec/shell.rs:117","crates/forge-tools/src/output.rs:9","crates/forge-tools/src/versions.rs:151","crates/forge-tools/src/read/diagnostics.rs:14","crates/forge-ecosystems/src/python/mod.rs:49","crates/forge-ecosystems/src/python/requirements.rs:13","crates/forge-ecosystems/src/typescript/mod.rs:73"],
 "Three idioms hold a compiled regex: the extensions' `regex!` macro (LazyLock + expect), hand-written `LazyLock<Regex>` statics in forge-ecosystems (7), and `OnceLock<Option<Regex>>` statics in forge-check and forge-tools (5). No crate owns the idiom.",
 "support/mod.rs:26 `static RE: std::sync::LazyLock<regex::Regex> = ...` / shell.rs:108 `static RE: OnceLock<Option<Regex>> = OnceLock::new();` / python/mod.rs:49 `static RUN: LazyLock<Regex> = ...`","smell")
f("F19","DUP","extensions","test files role id","crates/forge-extensions/src/python/public_api.rs:20",["crates/forge-extensions/src/python/drf_permissions.rs:23","crates/forge-extensions/src/typescript/public_api.rs:15","crates/forge-extensions/src/docs/mentions.rs:20"],
 "The `test-files` role id is a private const in four extension modules (one named TESTS).",
 "public_api.rs:20 `const TEST_FILES: &str = \"test-files\";` / drf_permissions.rs:23 same / typescript/public_api.rs:15 same / docs/mentions.rs:20 `const TESTS: &str = \"test-files\";`","drift")
f("F20","DUP","extensions","public API removal hint","crates/forge-extensions/src/python/public_api.rs:23",["crates/forge-extensions/src/typescript/public_api.rs:18"],
 "The removal hint text is copied verbatim in the Python and TypeScript public-API extensions.",
 "both: `const MAJOR: &str = \"if the removal is intended for a major version, ask the user to accept this change\";`","drift")
f("F21","DUP","extensions","helm charts role id","crates/forge-extensions/src/kubernetes/manifests.rs:20",["crates/forge-extensions/src/kubernetes/helm/lint.rs:14"],
 "The `helm-charts` role id is a const in two kubernetes extension modules.",
 "manifests.rs:20 `const CHARTS: &str = \"helm-charts\";` / helm/lint.rs:14 `const CHARTS: &str = \"helm-charts\";`","drift")
f("F22","DUP","ecosystems","dependency install directory of a path","crates/forge-ecosystems/src/python/types.rs:58",["crates/forge-ecosystems/src/python/types.rs:372","crates/forge-ecosystems/src/type_server.rs:117","crates/forge-ecosystems/src/typescript/types.rs:150","crates/forge-ecosystems/src/typescript/types.rs:314"],
 "Whether a declaration's path is in the installed dependencies is answered by the trait const DEPENDENCIES (type_server hierarchy cache) and again by library_rel/declared_in literals, and the Python answers differ: DEPENDENCIES knows only site-packages, library_rel also dist-packages.",
 "types.rs:58 `const DEPENDENCIES: &'static str = \"/site-packages/\";` / types.rs:372 `[\"/site-packages/\", \"/dist-packages/\"]` / type_server.rs:117 `if !inside || loc.uri.contains(L::DEPENDENCIES)`","drift",
 "a declaration at `<repo>/.venv/lib/python3.12/dist-packages/pkg/m.py`: library_rel treats it as a library file; type_server.rs:117 treats it as project code (inside the root, no /site-packages/), so its hierarchy is not cached")
f("F23","DUP","ecosystems","site-packages directories of an environment","crates/forge-ecosystems/src/python/probe.rs:17",["crates/forge-ecosystems/src/python/reach.rs:265","crates/forge-ecosystems/src/python/environment.rs:72"],
 "An environment's package directories are found three ways: the interpreter's sysconfig purelib/platlib (PY_PATHS), a scan of `<env>/lib/*/site-packages` plus `Lib/site-packages` (reach.rs), and a scan of `lib` and `lib64` (environment.rs). They differ on lib64.",
 "probe.rs:17 PY_PATHS `for k in (\"purelib\", \"platlib\"): print(paths[k])` / reach.rs:268 `env.join(\"lib\")...join(\"site-packages\")` / environment.rs:74 `for lib in [\"lib\", \"lib64\"]`","drift",
 "a venv whose platlib is a real `lib64/python3.12/site-packages` directory (not a symlink to lib): environment.rs reads it, the probe reports it, reach.rs site_packages returns only `lib/python3.12/site-packages` and misses distributions installed under lib64")
f("F24","DUP","tool-resolution-provision","package installer timeout","crates/forge-tools/src/provision.rs:85",["crates/forge-app/src/pack/install.rs:21"],
 "Running a provisioned installer for packages has two time limits: 15 min in tools' provisioner, 10 min in forge-app's pack-test case install (which uses the same provisioner and runner).",
 "provision.rs:85 `const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);` / pack/install.rs:21 `const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);`","drift",
 "a package install that takes 12 minutes: succeeds when Forge provisions a tool, fails as a `forge pack test` case's tests.deps install")
f("F25","DUP","other","launched version variable","crates/forge-launcher/src/lib.rs:34",["crates/forge-core/src/world/env.rs:215"],
 "The launcher sets FORGE_LAUNCHED_VERSION through a const; forge-core's Env reads the same name as a literal.",
 "lib.rs:34 `pub const LAUNCHED_VERSION_VAR: &str = \"FORGE_LAUNCHED_VERSION\";` / env.rs:215 `self.get(\"FORGE_LAUNCHED_VERSION\")`","drift")
f("F26","DUP","cli-composition","background download command","crates/forge-launcher/src/lib.rs:38",["crates/forge-cli/src/cli.rs:242"],
 "The launcher spawns `internal download-forge` by string; forge-cli answers it through the clap variant `Internal::DownloadForge` whose kebab-case name is derived. Nothing in code ties the two spellings.",
 "lib.rs:38 `pub const BACKGROUND_DOWNLOAD: [&str; 2] = [\"internal\", \"download-forge\"];` / cli.rs:242 `DownloadForge {`","drift")
f("F27","DUP","hooks-session","session-start hook name","crates/forge-launcher/src/command.rs:7",["crates/forge-app/src/host/hooks.rs:52","crates/forge-app/src/host/hooks.rs:127","crates/forge-app/src/host/hooks.rs:141"],
 "The `session-start` hook name is a launcher const and three literals in host/hooks.rs.",
 "command.rs:7 `const SESSION_START: &str = \"session-start\";` / hooks.rs:127 `if hook == \"session-start\"`","drift")
f("F28","DUP","guard-commands","setup-only shell statements","crates/forge-guard/src/line/mod.rs:40",["crates/forge-guard/src/line/mod.rs:32","crates/forge-guard/src/line/mod.rs:34","crates/forge-guard/src/line/mod.rs:38"],
 "SETUP restates the words of CHDIR, POPD and DECLARE as literals instead of composing them; its doc says 'the words above'.",
 "mod.rs:40 `pub const SETUP: &[&str] = &[\"cd\", \"pushd\", \"popd\", \"export\", \"declare\", \"typeset\", \"readonly\", \"local\", \"set\", ...]` / :32 `CHDIR = [\"cd\", \"pushd\"]` / :38 `DECLARE = [\"export\", \"declare\", \"typeset\", \"readonly\", \"local\"]`","drift")
f("F29","DUP","tool-run","default enforcement timeout","crates/forge-check/src/policy.rs:249",["crates/forge-packs/src/load/items/enforce.rs:249"],
 "The 08.6 default action timeout (300 s) is owned twice: the loader fills it into every `run` enforcement lacking one, and the run policy holds ACTION_TIMEOUT for filters and fixes. A run-policy change does not reach run enforcements.",
 "policy.rs:249 `const ACTION_TIMEOUT: Duration = Duration::from_secs(300);` / enforce.rs:249 `const DEFAULT_TIMEOUT_SECS: u32 = 300;` used at enforce.rs:207 `r.timeout.unwrap_or(DEFAULT_TIMEOUT_SECS)`","drift")
f("F30","DUP","servers","start.args project placeholder","crates/forge-services/src/mcp/mod.rs:23",["crates/forge-app/src/servers.rs:408"],
 "The `{project}` placeholder of an MCP server's start.args is expanded in forge-services through a const and again in forge-app's settings entry through a literal.",
 "mcp/mod.rs:23 `const PROJECT: &str = \"{project}\";` / servers.rs:408 `if a == \"{project}\" { from_cwd }`","drift")
f("F31","LIT","tool-run","served tool default server wait","crates/forge-tools/src/served.rs:19",["crates/forge-services/src/policy.rs:58"],
 "The wait for a running server's answer when the run gives none is a private const in forge-tools instead of a row of the clients' waits table (06.117), which already holds language_request at the same 60 s.",
 "served.rs:19 `const ASK_LIMIT: Duration = Duration::from_secs(60);` / policy.rs:58 `language_request: Duration::from_secs(60),`","smell")
f("F32","LIT","capabilities","selector prompt wording","crates/forge-capabilities/src/selector.rs:153",["crates/forge-capabilities/src/selector.rs:156","crates/forge-capabilities/src/selector.rs:159","crates/forge-capabilities/src/selector.rs:160"],
 "The selector's prompt texts are code constants, while the rest of the selector (endpoint, model, key, timeout) is configuration a user file replaces whole; the wording cannot be tuned without a release.",
 "selector.rs:153 `const SITUATION: &str = \"A user is working with a coding agent ...\";` / :159 `const TRUE: &str = \"The statement holds for what the user asks the agent to do now.\";`","smell")
f("F33","INV7","capabilities","Claude Code own prompt markers","crates/forge-capabilities/src/digest.rs:104",[],
 "Claude Code's injected-prompt markers (<system-reminder>, <command-name>, ...) are transcript knowledge kept in forge-capabilities, outside forge-app's host module.",
 "digest.rs:104 `const CLAUDE_CODE_MESSAGES: &[&str] = &[\"<local-command\", \"<command-name>\", ..., \"<system-reminder>\"]`","drift")
f("F34","VIS","other","public surface of consts","crates/forge-apply/src/place.rs:11",["crates/forge-apply/src/record.rs:16","crates/forge-apply/src/desired/mod.rs:122","crates/forge-apply/src/desired/norms.rs:11","crates/forge-apply/src/desired/norms.rs:14","crates/forge-apply/src/edit/block.rs:9","crates/forge-apply/src/edit/block.rs:11","crates/forge-apply/src/desired/commit.rs:12","crates/forge-apply/src/desired/commit.rs:15","crates/forge-core/src/release.rs:18","crates/forge-core/src/world/env.rs:15","crates/forge-launcher/src/lib.rs:34","crates/forge-tools/src/config/mod.rs:21","crates/forge-model/src/files.rs:24"],
 "14 consts are `pub` (or pub(crate)) in public modules but referenced only in their own file; DR16 asks for the narrowest visibility.",
 "place.rs:11 `pub const CLAUDE_PREFIX`; record.rs:16 `pub const HEADER`; block.rs:9 `pub const BEGIN`; commit.rs:12 `pub const CHECK`; release.rs:18 `pub const MAX_DOWNLOAD`; files.rs:24 `pub(crate) const CONTENT_LIMIT` (grep -w finds no other reference)","smell")
f("F35","VIS","test-harness","public surface of harness consts","crates/forge-tests/src/serve.rs:17",["crates/forge-tests/src/selector.rs:22","crates/forge-tests/src/selector.rs:26","crates/forge-tests/src/paths.rs:59","crates/forge-tests/src/paths.rs:234","crates/forge-tests/src/terminal.rs:18"],
 "Six harness consts are pub but used only in their own file.",
 "serve.rs:17 `pub const START_SECS: u64 = 60;` / selector.rs:22 `pub const SHIPPED_CONFIG` / paths.rs:234 `pub const PASSED_THROUGH`","smell")
f("F36","DUP","cli-composition","forge subcommand names","crates/forge-app/src/check.rs:53",["crates/forge-launcher/src/command.rs:41","crates/forge-cli/src/cli.rs:55"],
 "The agent's allowed commands are matched by first word against a string list that restates clap's subcommand names (and the launcher keeps its own exempt list of the same names); renaming a subcommand leaves the list stale.",
 "check.rs:53 `const AGENT_COMMANDS: &[&str] = &[\"activate\", \"exec\", \"hook\", \"internal\", \"serve\", \"types\", \"use\", \"pack\"];` / command.rs:41 `Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\")`","smell")
f("F37","DUP","ecosystems","manifest file names","crates/forge-ecosystems/src/python/mod.rs:202",["crates/forge-extensions/src/python/condor.rs:148","crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:164","crates/forge-ecosystems/src/typescript/mod.rs:191","crates/forge-extensions/src/typescript/public_api.rs:27","crates/forge-extensions/src/supply_chain/new_deps/npm.rs:132"],
 "pyproject.toml and package.json are consts in forge-ecosystems and literals in forge-extensions; ecosystem manifests have no owner pack code shares.",
 "python/mod.rs:202 `const PYPROJECT: &str = \"pyproject.toml\";` / condor.rs:148 `call.read(\"pyproject.toml\")` / typescript/mod.rs:191 `const PACKAGE_JSON: &str = \"package.json\";` / npm.rs:132 `changed_named(run.call, \"package.json\")`","smell")
f("F38","DR9","tool-resolution-provision","install-complete marker file","crates/forge-tools/src/provision.rs:401",["crates/forge-app/src/pack/install.rs:133"],
 "A marker file's existence alone decides that an install is complete (DR9: a file's existence never carries meaning by itself). provision.rs writes tool+version into it but reads only is_file(); install.rs never reads its content.",
 "provision.rs:401 `PinSource::Package(_) => dir.join(MARKER).is_file() && is_executable(&exe)` / install.rs:133 `if !marker.is_file() {`","smell")
out=open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06-consts.findings.jsonl','w')
for k,v in F.items():
    if not v['input']: del v['input']
    out.write(json.dumps(v)+"\n")
json.dump({k:(v['code'],v['severity']) for k,v in F.items()},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06/fmap.json','w'))
print(len(F))
