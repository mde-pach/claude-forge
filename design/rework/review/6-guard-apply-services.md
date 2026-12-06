# Review 6: forge-guard, forge-apply, forge-services

Scope: every file under `crates/forge-guard`, `crates/forge-apply`, `crates/forge-services` (src, examples,
Cargo.toml, README). 68 files, 15,062 lines, all read in full. Read-only: nothing was built or run.

## Coverage

| Path | Lines | Verdict |
|---|---:|---|
| crates/forge-guard/Cargo.toml | 25 | clean |
| crates/forge-guard/README.md | 47 | findings #4 (documents the dead `sandbox()`) |
| crates/forge-guard/examples/explain.rs | 347 | findings #12, #11, #17 |
| crates/forge-guard/src/lib.rs | 39 | findings #4, #21 |
| crates/forge-guard/src/error.rs | 91 | clean |
| crates/forge-guard/src/answer.rs | 101 | clean |
| crates/forge-guard/src/context.rs | 77 | findings #14 |
| crates/forge-guard/src/sandbox.rs | 132 | findings #4 (dead, duplicated in apply) |
| crates/forge-guard/src/permission.rs | 242 | findings #11, #14, #18 |
| crates/forge-guard/src/guard.rs | 279 | findings #17, #18 |
| crates/forge-guard/src/behaviour.rs | 385 | findings #16, #11, #13 |
| crates/forge-guard/src/model.rs | 893 | findings #13, #1, #2, #3 |
| crates/forge-guard/src/matcher.rs | 356 | findings #13, #1 |
| crates/forge-guard/src/line/mod.rs | 279 | findings #14 |
| crates/forge-guard/src/line/args.rs | 69 | findings #1 |
| crates/forge-guard/src/line/lex.rs | 242 | clean (fallback tokenizer, justified by 04.108) |
| crates/forge-guard/src/line/call.rs | 254 | findings #1, #13 |
| crates/forge-guard/src/line/walk.rs | 852 | findings #1, #2, #21 |
| crates/forge-guard/src/decider/mod.rs | 59 | findings #3, #21 |
| crates/forge-guard/src/decider/discard.rs | 73 | findings #3, #1 |
| crates/forge-guard/src/decider/ephemeral.rs | 304 | findings #3, #1 |
| crates/forge-guard/src/decider/package.rs | 324 | findings #3, #14, #21 |
| crates/forge-apply/Cargo.toml | 28 | findings #22 (fancy-regex for one `unless`) |
| crates/forge-apply/README.md | 53 | clean |
| crates/forge-apply/examples/roundtrip.rs | 289 | findings #12 |
| crates/forge-apply/src/lib.rs | 40 | clean |
| crates/forge-apply/src/artifact.rs | 208 | findings #5, #19, #15 |
| crates/forge-apply/src/actual.rs | 72 | clean |
| crates/forge-apply/src/place.rs | 227 | clean |
| crates/forge-apply/src/change.rs | 325 | findings #5 |
| crates/forge-apply/src/diff.rs | 616 | findings #5, #15 |
| crates/forge-apply/src/record.rs | 567 | findings #6, #5, #15 |
| crates/forge-apply/src/write.rs | 183 | findings #19 |
| crates/forge-apply/src/setup.rs | 915 | findings #7, #19, #22 |
| crates/forge-apply/src/edit/mod.rs | 6 | findings #19 |
| crates/forge-apply/src/edit/config.rs | 23 | findings #19 |
| crates/forge-apply/src/edit/block.rs | 179 | findings #7 |
| crates/forge-apply/src/desired/mod.rs | 471 | findings #4, #19 |
| crates/forge-apply/src/desired/hooks.rs | 264 | findings #11, #15 |
| crates/forge-apply/src/desired/commit.rs | 109 | findings #15, #7 |
| crates/forge-apply/src/desired/tools.rs | 281 | findings #19 |
| crates/forge-apply/src/desired/formatters.rs | 68 | findings #19 |
| crates/forge-apply/src/desired/norms.rs | 71 | clean |
| crates/forge-services/Cargo.toml | 25 | clean |
| crates/forge-services/README.md | 47 | findings #10 (says "no tool name"; tsserver is in) |
| crates/forge-services/src/lib.rs | 38 | clean |
| crates/forge-services/src/error.rs | 115 | clean |
| crates/forge-services/src/policy.rs | 61 | clean |
| crates/forge-services/src/control.rs | 61 | findings #20 |
| crates/forge-services/src/server.rs | 167 | findings #20 |
| crates/forge-services/src/socket.rs | 132 | clean |
| crates/forge-services/src/lock.rs | 61 | clean |
| crates/forge-services/src/lifecycle.rs | 220 | findings #8 |
| crates/forge-services/src/child.rs | 73 | findings #9 |
| crates/forge-services/src/start.rs | 193 | findings #8 |
| crates/forge-services/src/rpc.rs | 352 | findings #9, #10 |
| crates/forge-services/src/client.rs | 356 | findings #10, #9 |
| crates/forge-services/src/launch.rs | 125 | findings #20 |
| crates/forge-services/src/serve.rs | 161 | clean |
| crates/forge-services/src/mcp.rs | 368 | findings #8, #9, #7 |
| crates/forge-services/src/types/mod.rs | 147 | clean |
| crates/forge-services/src/types/diag.rs | 71 | findings #20 |
| crates/forge-services/src/types/config.rs | 206 | findings #20, #13 |
| crates/forge-services/src/types/client.rs | 231 | findings #20 |
| crates/forge-services/src/types/service.rs | 516 | findings #8, #9 |
| crates/forge-services/src/hub/mod.rs | 111 | findings #20 |
| crates/forge-services/src/hub/proxy.rs | 41 | clean |
| crates/forge-services/src/hub/service.rs | 719 | findings #8, #9 |

## Findings (most valuable first)

### #1 forge-guard parses command options about nine times, by rules that differ slightly
Every reader walks `words` by itself, with small differences:
- `line/args.rs:20` `Args::read`: `--x=v`, takes_value, no clusters (clusters only in `has`).
- `line/call.rs:67-84` `Call::at`: the options before the subcommand, `dir` options as `--x=v` only (not `-Cdir`).
- `line/call.rs:167` `command_after`: `program` options matched by prefix for 2-char shorts, `module` takes the next word.
- `line/call.rs:193` `runs_stdin`: its own long/short/`+`/cluster logic over `Stdin.{value,program,reads,before}`.
- `line/walk.rs:536-577` `emit`: wrapper options (`split`, `chdir`, `value`, `--`, `joined`).
- `line/walk.rs:676-745` `shell_reading`: shell script options; it borrows `model.stdin.value` as the shell's value options.
- `decider/ephemeral.rs:159`, `:230`, `:283`: `launcher`, `initializer` and `module` each skip options again. `module` takes a value only if the next word does not start with `-`, which no other walker does.
- `model.rs:131` `named` and `model.rs:272` `joined`: two more `=value` and attached-value matchers.

The model also has four ways to say "this option takes the next word": `OptionClass::Value`/`Program`
(`model.rs:60`), `Stdin.value/program/reads` (`model.rs:360`), `Wrapper.value/chdir/split/lookup` (`model.rs:248`)
and `Shell.script` (`model.rs:330`).

Cost: a quoting or `=`/cluster fix has to be made in nine places, and the readers already disagree. For example,
`Call::at` does not follow `-Cdir`, but the wrapper walk does through `joined`.

General design: one option vocabulary per command and subcommand (`options: {class: [names]}`, where wrapper,
shell and stdin options are classes too), and one tokenizer, `Args::read(words, &Options) -> [Option{name, value,
class} | Positional | DoubleDash]`, that handles `=`, attached values, clusters and `+` once. Each walker would
then be a filter over tokens. Saves about 250–300 lines; `Stdin`, `Wrapper` and `Shell` shrink to classes.

### #2 "What else runs" is six separate model mechanisms, each with its own path in `emit`
`walk.rs:511-673` handles these one after another, each from a different model field:
- wrapper (with `split`, `operand`, `lookup`)
- runner (`call::runs_at`: `does: run`, `does: exec` without `fetches`, `bins`)
- `shell` (`script`, `applets`, `files`)
- `interprets: stdin | argument`
- `nested` (`after`/`until`)
- `echo` piped into a shell (`piped_text`)

The schema also carries `Operand::{None,One}` and `ScriptFiles::{Run,None}` for this. Each new way a command runs
another one becomes a new field plus a new branch in `emit`.

General design: one `runs:` list on a command or subcommand. Each entry says where the nested command comes from
(after the options, an option's value, the words between markers, the joined arguments, stdin) and its scope
(own or same shell). `emit` becomes one loop over those entries. About 150 lines and a smaller schema. Unsure: it
is a spec-level (06 Formats) change.

### #3 Package-ecosystem knowledge is written in Rust in the engine deciders
`Decider` is a closed enum, matched at `decider/mod.rs:43`. Its four implementations hold domain content:
- `ephemeral.rs` parses npm specs. It splits `name@version` (`:263`), knows `@scope/name` (`:216`, `:267`),
  `user/repo` templates "from {host}" (`:253`) and fetched module prefixes. It stops the installed-binary search at
  a `.git` directory (`:124`). Its English findings name "a registry" (`:47`, `:60`, `:198`, `:203`, `:226`, `:256`,
  `:276`, `:301`).
- `package.rs:189-215` (`manager_detail`) composes manager commands. `:256` and `:269` hardcode "installs the
  project's environment" and "creates and fills the project's environment", and `Does::Venv` gets its own branch
  (`:261`).
- `discard.rs:37` reads git pathspec magic (`:`) and glob prefixes.

The model grew fields that serve one decider each: `Initializer` (`model.rs:171`), `Exec.templates/remote/fetches`
(`model.rs:187-194`), `Manager.add/sync/requirements` (`:293-298`), `Declared.pin/spec` (`:312-315`).

Cost: this conflicts with "Forge is the engine". Every new launcher or manager shape is an engine change.

General design: deciders become registered code, the way `sandbox-value` already works through forge-ecosystems:
`kind::GuardDecider`, with the parsed `Line` and `Call` handed over. Failing that, every user-visible text becomes a
model template (as `Manager.detail` and `Declared.detail` already are) and the Rust fallbacks go. This moves about
600 lines out of the engine and drops the single-use model fields.

### #4 `forge_guard::sandbox()` is dead, and the same logic is reimplemented in forge-apply
- `forge-guard/src/sandbox.rs` (132 lines) is exported in `lib.rs:39` and documented in the README, but no crate
  imports it (`LeftOut`, `SandboxSettings`, `sandbox(` and `forge_guard::SandboxValues` have no users outside the
  file).
- `forge-apply/src/desired/mod.rs:263-306` computes the same thing with its own trait,
  `desired::SandboxValues::find -> Result<Vec<String>, String>` (guard's is `-> Option<Value>`).
- The two use different resolution-93 algorithms. Guard reads in id order, replaces on a deeper pack and records
  `Conflict`s. Apply sorts deepest first and skips a scalar key already set.

General design: delete `sandbox.rs`, its exports and the README rows, keeping apply's version. Or have apply call
the guard version and delete apply's 40 lines; one of the two goes. About 140 lines.

### #5 forge-apply: five artifact kinds, each with its own parallel copy of every concept
Files, entries, blocks, includes and runtime each have:
- a `Desired` vec (`artifact.rs:178-193`)
- an `Ownership` variant (`artifact.rs:23`)
- a `Recorded` variant (`record.rs:67`)
- a `Wire*` struct (`record.rs:185-236`)
- a render branch (`record.rs:530-564`)
- an `Edit::Add*`/`Remove*` pair (`change.rs:17-62`)
- a `Drift` variant (`change.rs:120`)
- a diff routine with its own "stale recorded items" loop (`diff.rs:117`, `212`, `337`, `440`, `581`)

The five diff routines share one skeleton: find the record, read the text, compute the wanted text, compare hash
or value, push drift, push a change, then remove stale items. They differ in about three lines each.

General design: one artifact abstraction (an enum with methods, or a trait) giving its key, its recorded form,
`present(text)`, `put(text)` and `take_out(text)`. One diff loop per file then applies the wanted puts and the
stale take-outs and derives drift from the recorded form. Saves about 300 lines across diff, record and change, and
a sixth kind becomes one implementation.

### #6 record.rs: TOML written by hand, beside wire structs that re-implement `deny_unknown_fields`
- `render_store` (`record.rs:506-567`, with `q`, `key_list`, `value_line` and `table`) writes TOML by hand.
- Six `Wire*` structs (`:157-236`) each carry `#[serde(flatten)] other: BTreeMap<String, toml::Value>` only to
  report unknown keys through `Reader::unknown` (`:292`).
- `Meta` is copied field by field from `Wire` (`:378-386`).

General design: `Serialize`/`Deserialize` on `Recorded` and `Meta`, with `deny_unknown_fields` (or a single
flattened `other` at the top). The same types then read and write. About 150 lines. Unsure: spec 10 Formats pins
the byte layout, so the serializer output must be checked against it, or kept for ordering only.

### #7 Setup file edits are written per format, two to three times, and YAML is edited by hand in four places
- `setup.rs:156-236` holds the edit: `toml_edit_text`/`toml_add`, `json_add`, `yaml_add`, `ini_add`.
- `setup.rs:772-837` (`lacking`) re-derives, per format again, which keys are missing.
- `SetupStep::ToolConfig` (`:359-386`) has a third per-dialect branch, which knows only Toml and Json.
- `write_action` (`:843-891`) builds a fake `Doing` with a 23-line `NoRunner` null object (`:893-915`) just to reuse
  `step` for one file edit.

YAML is line-edited in four places:
- `setup.rs:464` `yaml_add`
- `edit/block.rs:114-157` `YamlList`/`YamlMap`
- `forge-services/src/mcp.rs:148-186` `settings_text`
- `desired/commit.rs:51-75` (the `unless` probe)

forge-tools already has a `Dialect` per format (`get`, `remove_include`) for YAML too (`edit/config.rs`).

General design: forge-tools' `Dialect` gains `add_absent(text, path, keys) -> (text, added)`. The
`Toml`/`Json`/`Yaml`/`Ini` steps become one `Edit { file, at, keys }` step whose format comes from the file name.
`lacking` is the `added` result, `ToolConfig` uses the same call, and file-edit steps split from command steps,
which removes `NoRunner`. About 250 lines.

### #8 forge-services: one lifecycle, driven four different ways
- The effect loop (`while !effects.is_empty() { match Note/Refuse/Stop/Spawn }`) is copied in `start.rs:106-123`,
  `types/service.rs:306-324` and `hub/service.rs:312-331`.
- `mcp.rs` does not follow the effects:
  - `:280` discards `StartRequested`'s `Spawn` effect, then `:281` spawns directly.
  - `:331-337` ignores `Stop` and `Refuse`.
  - `:308` and `:312` step `ReadyCheckPassed` with a fingerprint made up for a server without a socket.
- "Record that the server ended" builds a fake supervisor (`Supervisor::new`, state forced to `Ready`, then `step`
  the end event, then `save_record`). This appears twice: `types/service.rs:150-153` and `hub/service.rs:160-163`.
- `State::Stale` is never constructed (no `State::Stale {` outside patterns), yet it is matched in 5 places
  (`lifecycle.rs:141`, `:170-172`, `start.rs:98`, `:131`, `:187`).

General design: `Supervisor::drive(event, now, policy, &mut impl Runtime { fn spawn(&mut self) -> Event; fn
stop(&mut self); fn note(&mut self, Note) }) -> Result<(), Refusal>`, used by all four. Add
`save_end(place, label, event)`, and drop `Stale`. About 70 lines; mcp becomes a normal client of the lifecycle.

### #9 forge-services: the supervised child relay is written three times
- Spawn, a reader thread and shutdown: `rpc::Connection::start/stop` (`rpc.rs:236-316`),
  `hub::Hub::start_server/stop_server` (`hub/service.rs:346-388`, its own `shutdown`/`exit` frames and a reader
  thread with a generation), and `mcp::spawn` (`mcp.rs:229-249`, a line thread with a generation).
- Server requests are answered twice, differently: `client.rs:330` (`configuration_handler`, from the entry) and
  `hub/service.rs:580-592` (nulls, plus `workspaceFolders`).
- The JSON-RPC error `-32603` literal is built 4 times (`hub/service.rs:336`, `:421`, `:662`, `mcp.rs:322`).
- A log line with elapsed time is written twice: `types/service.rs:72-88` (`Log`) and `hub/service.rs:227-232`.

General design: one `SupervisedChild { framing: Frame | Line, generation, events: Sender }` that spawns, reads into
the channel and ends gracefully. `rpc::Connection`, the hub and mcp would all sit on it, with one `rpc_error(id,
msg)` helper and one `Log`. About 100 lines.

### #10 The tsserver protocol is hardcoded in forge-services
The README (line 5) says "the crate holds no tool, language or server name". However:
- `rpc.rs:63-151` has `Protocol::Tsserver`: `seq`, `request_seq`, `success`, line out and frames in.
- `client.rs:172-243` branches on it in `show` (`open`, `updateOpen`, `scriptKindName`, `projectRootPath`),
  `changed_on_disk` (`open` then `close`) and `stop`.

Cost: TypeScript's server protocol lives in the engine, and every client method has a protocol branch. The
type-service code is already pack code (forge-ecosystems, R83) holding a `LanguageConnection` with `notify` and
`request`.

General design: tsserver's document sync moves into that pack code (it can be done through `notify`). Services
keep LSP plus, if needed, a data-described line protocol (id, method and argument key names in the server entry).
About 100 lines out of services, and no `Protocol` branches in `LanguageClient`.

### #11 Claude Code host knowledge is scattered over four crates
- `permission.rs:44-71`: `FileTool::from_name`/`name`, two match tables of tool names.
- `permission.rs:141`: `const BASH`.
- `behaviour.rs:75-81`: `ToolCall::SHELL`, `COMMAND_KEY`, `PATH_KEYS`. Its comment says "the one place these keys
  are written", but the keys are also in `forge-capabilities/src/digest.rs:123-125` (`PATH_FIELDS`, `SHELL_TOOL`)
  and `examples/explain.rs:308`.
- `forge-apply/src/desired/hooks.rs:29-43`: `CLAUDE_TOOLS` by kind.

General design: one host table (tool name, kind, input path keys) in one crate. forge-hooks' wire or a
`forge_core::host` module would do. `FileTool`, `CLAUDE_TOOLS` and the capability digest read it. About 40 lines,
and one source of truth when Claude Code adds a tool.

### #12 The two examples are copies of commands and tests that exist elsewhere (636 lines)
- `forge-guard/examples/explain.rs` re-implements several things:
  - `forge explain` (forge-app `status.rs:117`).
  - Policy test judging (`run_tests`, `:249-347`): test-case parsing, a `BehaviourCounts` impl, and a skip rule
    that matches `GuardMatch` variants. This is the third copy beside forge-app `pack.rs:1630` and forge-hooks.
  - An inventory that greps YAML lines for `kind:` and `name:` (`:45-79`).
  - A retry loop for "packs mid-migration" unread data (`:112-144`), which is vestigial.
- `forge-apply/examples/roundtrip.rs` has a second, different inventory scanner (`:85-115`) and a "naive"
  ecosystem stand-in that parses pip requirement lines (`:118-163`). It hardcodes `forge-python.md` (`:255`).

General design: delete both. The roundtrip check belongs in forge-tests, if it is not already there. 636 lines.

### #13 Model types copied as wire types, and booleans dressed as two-variant enums (confirms the first pass)
- `model.rs:564-893` (`mod wire`, about 330 lines) is a 1:1 copy of the domain:
  - `OptionsW` has 14 named `Vec` fields mapped by hand onto `OptionClass` (`:643-663`).
  - `Mark` bools become `BTreeSet<ModelTrait|ExecTrait>` sets read back with `has(t)` (`:803-810`, `:708-716`).
- Booleans are dressed as two-variant enums:
  - guard: `Operand` (`model.rs:263`), `ScriptFiles` (`:320`), `Target` (`:230`), `Presence` (`:140`), `Alone`
    (`call.rs:34`), `FedInput` and `PipeRuns` (`matcher.rs:86-96`), `Decided` (`behaviour.rs:382`).
  - services: `Preload` (`types/config.rs:23`), `Weigh` (`types/diag.rs:9`).
- `matcher.rs:152-159` clones the matcher JSON and rewrites `option_values` from a map into pairs before
  deserializing. A `BTreeMap<String, String>` field does that directly.

General design: deserialize straight into the domain types (`OptionClass` as a map key, plain `bool`s), and drop
the enum wrappers unless a third value is planned. About 200 lines.

### #14 Paths are resolved four ways, with two normalizers
The four resolvers:
- `context.rs:69` (`Context::absolute`: `~/`, `/`, cwd)
- `package.rs:147` (`inside`: `~/`, `/`, `$`, dir)
- `line/mod.rs:215` (`chdir`: `~`, `$HOME`, `${HOME}`, `/`, base)
- `permission.rs:228-230`

The first three use `line::normalize` (`line/mod.rs:246`). `permission.rs` uses
`forge_core::relpath::normalize_lexically`.

General design: one `resolve(word, dir, home) -> Option<PathBuf>` (with `None` for dynamic or unknown) and one
normalizer, from forge-core. About 30 lines.

### #15 Git's own pre-commit hook is the special case beside the data-driven hook managers
Hook managers are pack data (`hook-managers`, `commit.rs:83`), but git's hook is hand-coded and treated as an
exception in several places:
- `GIT_HOOK` const (`commit.rs:19`) and the `CommitArtifact::{Hook, Block}` enum (`:37`).
- `Proposal::GitHook` (`artifact.rs:45`).
- A diff exception "created only when absent" (`diff.rs:168`).
- A record-validation exception `COMMIT_HOOK` (`record.rs:239`, `:306`).

Related string checks:
- `diff.rs:41`/`:391` sniffs the file for `"claude-forge check"` to skip a block. That duplicates `CHECK` in
  `commit.rs:16`.
- The "`command -v claude-forge || exit 0`" guard is written three times (`commit.rs:16`, `:19-24`,
  `hooks.rs:204`).
- The manager data has an `unless` exception probe (`commit.rs:68`).

General design: git's hook is the last-rank `hook-managers` entry, with a whole-file shell form and
`create: when-absent`. "Already runs the check" becomes a data `detect` condition, and one constant builds every
shell guard. Removes about 4 special branches and about 40 lines.

### #16 A behaviour without `count` takes a special path
`behaviour.rs`:
- `Decides::AnyCounted` vs `Calls` (`:230`).
- `None if kinds.is_empty() => Decides::Calls(vec![])` (`:282`).
- `Class::Decided` (`:377`), reached through `if self.kinds.is_empty()` (`:311`).
- An extra arm in `step` (`:333`).

A behaviour without a count is a count of one kind (its `decides` calls) with limit 1. Normalizing at
`from_json` removes `Class::Decided`, `AnyCounted` and two special arms; about 15 lines. Also, `from_json` reads
the section by hand (`quiet`: number vs any string, `:285-289`), which is the first pass's untyped-section theme.

### #17 `GuardTest` is a product of two optionals spelled as three variants
`guard.rs:75-79` has `Commands`, `Decider` and `CommandsDecided`, mirrored from forge-packs `GuardMatch`. It is
matched in `guard.rs:141-147` and `:253-264`, and in `explain.rs:254-255`.

General design: `{ commands: Vec<CommandMatcher> /* empty = every command */, decider: Option<(Decider,
Option<FactName>)> }`. About 15 lines here, plus the forge-packs side.

### #18 `PermissionCall::Other`'s argument is always `None`
The only caller is `guard.rs:277`: `PermissionCall::Other(call.tool, None)`. So `permission.rs:214`, `Spec::Exact(s)
=> arg == Some(s)`, never holds. A `via: hook` permission `Tool(specifier)` on any tool other than Bash or a file
tool silently never matches. `permission.rs:205-208` adds another special case: a file tool called without a path.

Either pass the specifier argument, or drop the field and the branch. Unsure whether this is a bug or intended:
check 04.96. `PermissionCall`, `PermissionRule` and `CommandMatcher` are also `pub` but used only in the crate
(`lib.rs:36-38`).

### #19 forge-apply: small duplications and pass-throughs
- `IncludeText` (`artifact.rs:157-167`) copies forge-tools' `IncludeEdit` 1:1 and needs a mapper
  (`desired/tools.rs:101-108`). Use `IncludeEdit`; about 25 lines.
- `desired/tools.rs:187-193` and `:214-221` repeat the same "table of the found location" block.
- `setup.rs` builds the setup-written `Change` literal 3 times (`:629`, `:690`, `:876`). One
  `Change::setup_written(path, before, after)` would do.
- "missing packages, then push `AddPackages`" appears 3 times (`setup.rs:395`, `:402`, `:436`).
- Trivial wrappers: `field()` (`setup.rs:148`), `yaml_scalar()` (`:234`), `error_text()` (`:729`), and the whole of
  `edit/config.rs` (23 lines) plus `edit/mod.rs`.
- The "remove, ignore NotFound" match appears 3 times in `write.rs` (`:86`, `:90`, `:126`).
- "The tools an enforcement calls" (`chain(whole, files, format_stdin)` then a match on `Action`) is walked in
  `desired/mod.rs:416-433`, `desired/formatters.rs:30-46`, forge-app `pipeline.rs:213` and forge-hooks
  `cache.rs:279`. Belongs on the model as `Run::actions()` and `Enforcement::tools()`.

Together about 120 lines.

### #20 forge-services: dead code and small duplicates
- `ServerKind` and `ServerName::kind()` (`server.rs:18-27`, `:55-62`) have no user.
- `State::Stale` is never constructed (see #8).
- `TypesClient::stop` (`types/client.rs:178-185`) repeats `control::stop`'s wait-for-socket loop
  (`control.rs:54-60`).
- `DiagSeverityKey` (`types/diag.rs:35-50`) copies forge-sdk's `DiagSeverity` only to get `Hash`. Derive `Hash` in
  forge-sdk; about 20 lines.
- `serve` sections stay untyped (first-pass theme), read through `launch.rs:103-110` `text()`/`strings()` in
  `types/config.rs:112-177`, `hub/mod.rs:41-110` and `mcp.rs:65-141`. Version ranges are parsed by hand
  (`config.rs:112-122`).

About 60 lines.

### #21 forge-guard: small duplications
- The `installs` iterator exists twice: `decider/mod.rs:54` (over `line.commands`) and `decider/package.rs:166`
  (over `inputs.commands`).
- The pipeline-stage "save dir, set stage, walk, restore" loop is written 3 times: `walk.rs:175-190`, `:222-228`
  and `:248-265`.

About 25 lines.

### #22 An `unless` exception and a dependency for one call
`setup.rs:326-335` (the ignore step's `unless`) is the only user of `fancy-regex` (`setup.rs:460`, Cargo.toml line
15). With `commit.rs:68`'s `unless`, this is the "general mechanism with an exception bolted on" pattern. Express
the condition through the step's existing file/`have` check (a pattern already present), or use `regex` from
forge-core, and drop the dependency.

## Themes
- **Domain spread into the engine.** Package launchers and managers (#3), tsserver (#10) and Claude Code's tool
  table (#11) are written in Rust in crates that claim to hold no domain names. Each would be the normal path as
  registered code or pack data.
- **One concept, many hand-rolled copies.** Option parsing (#1), "what runs nested" (#2), path resolution (#14),
  format editors and YAML line editing (#7), child relays (#9) and the lifecycle effect loop (#8) are each
  implemented 3–9 times with small differences.
- **Parallel structures per kind instead of one abstraction.** Five artifact kinds across seven parallel
  enums/structs in apply (#5, #6), and three-variant enums that are products of optionals (#17, #16).
- **Dead or duplicated surfaces.** `forge_guard::sandbox` (#4), the examples (#12), `ServerKind`/`State::Stale`
  (#20), and boolean enum wrappers (#13) carry code with no user.
- **Two approaches to one problem in different crates.** Sandbox resolution (#4), YAML editing (#7) and include
  edits (#19) show that the same problem was solved again in a second crate.
