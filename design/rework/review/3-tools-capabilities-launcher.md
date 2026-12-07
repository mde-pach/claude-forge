# Review 3: forge-tools, forge-capabilities, forge-launcher

Read-only review. Every file below was read in full. "Verified" means checked by grep across `crates/` (and `packs/` where
it says so); "unsure" marks what I could not fully settle.

## Coverage

forge-launcher has no `examples/` directory; every file it does have is listed.

| Path | Lines | Verdict |
|---|---:|---|
| crates/forge-tools/Cargo.toml | 27 | clean |
| crates/forge-tools/README.md | 30 | findings #7 (README lists the dead `session_path`) |
| crates/forge-tools/examples/resolve.rs | 202 | findings #18 |
| crates/forge-tools/src/lib.rs | 39 | findings #7 ("Nothing here holds a global cache" is false) |
| crates/forge-tools/src/unit.rs | 34 | clean |
| crates/forge-tools/src/output.rs | 61 | clean |
| crates/forge-tools/src/format.rs | 107 | findings #17 |
| crates/forge-tools/src/runner.rs | 130 | findings #7 (`SearchPath::value` duplicated) |
| crates/forge-tools/src/versions.rs | 151 | findings #6, #7 |
| crates/forge-tools/src/spec.rs | 426 | findings #1, #10, #12 |
| crates/forge-tools/src/resolve.rs | 709 | findings #6, #7 |
| crates/forge-tools/src/provision.rs | 1085 | findings #2, #6, #7, #8 |
| crates/forge-tools/src/ops.rs | 441 | findings #2, #7, #19 |
| crates/forge-tools/src/sdk.rs | 259 | findings #2; confirms first-pass "reader protocol ×4" |
| crates/forge-tools/src/serve.rs | 291 | findings #12 |
| crates/forge-tools/src/audit.rs | 514 | findings #3, #5, #19 |
| crates/forge-tools/src/config/mod.rs | 820 | findings #4, #5 |
| crates/forge-tools/src/config/dialect.rs | 924 | findings #11; confirms first-pass ESLint dialect |
| crates/forge-tools/src/config/json_edit.rs | 292 | findings #11 |
| crates/forge-tools/src/read/mod.rs | 1182 | findings #1, #2, #3, #9, #10 |
| crates/forge-tools/src/read/json.rs | 296 | clean (minor: `indexmap_free` wrapper module, #10) |
| crates/forge-tools/src/read/diagnostics.rs | 311 | findings #1, #9 |
| crates/forge-capabilities/Cargo.toml | 24 | clean |
| crates/forge-capabilities/README.md | 49 | findings #15 (describes `AnswerCache`, which no longer exists) |
| crates/forge-capabilities/data/selector.yaml | 7 | findings #14 (timeout also hardcoded in config.rs) |
| crates/forge-capabilities/data/triggers.yaml | 61 | findings #14 |
| crates/forge-capabilities/src/lib.rs | 45 | clean |
| crates/forge-capabilities/src/use_cmd.rs | 21 | clean |
| crates/forge-capabilities/src/select.rs | 89 | clean |
| crates/forge-capabilities/src/log.rs | 128 | clean |
| crates/forge-capabilities/src/config.rs | 136 | findings #14 |
| crates/forge-capabilities/src/error.rs | 138 | clean |
| crates/forge-capabilities/src/gates.rs | 144 | findings #15 (minor) |
| crates/forge-capabilities/src/store.rs | 146 | findings #15 (minor) |
| crates/forge-capabilities/src/deliver.rs | 175 | findings #13 |
| crates/forge-capabilities/src/session.rs | 189 | findings #13 (uses `is_forge`) |
| crates/forge-capabilities/src/selector.rs | 204 | clean |
| crates/forge-capabilities/src/cases.rs | 242 | findings #15 |
| crates/forge-capabilities/src/digest.rs | 281 | findings #16 (minor) |
| crates/forge-capabilities/src/triggers.rs | 338 | clean |
| crates/forge-launcher/Cargo.toml | 21 | findings #16 (stale comment) |
| crates/forge-launcher/README.md | 15 | clean |
| crates/forge-launcher/src/lib.rs | 239 | clean |
| crates/forge-launcher/src/command.rs | 61 | findings #16 |
| crates/forge-launcher/src/note.rs | 118 | clean |
| crates/forge-launcher/src/pin.rs | 181 | findings #8 |
| crates/forge-launcher/src/download.rs | 177 | findings #8, #13 |

47 files.

## Findings (most valuable first)

### #1 Dead tool-file vocabulary: options are typed but never read, so pack behaviour is silently skipped
Several tool-file options are deserialised, typed in forge-tools, and then never read anywhere in `crates/` (grep for
field access, enum variants and destructuring outside `forge-tools/src`). Some of them are used by bundled packs, so those
packs ask for behaviour that never happens.

| Option (typed at) | Consumer | Pack usage (verified in packs/) |
|---|---|---|
| `read.<op>.first {op, says}` → `ReaderSpec.first` (read/mod.rs:442, 654) | none | typeorm ×3 (`first: {op: migrate…}`): the migration is never run first |
| `attribute.swap` / `about` / `touched` / `all` (read/mod.rs:351-367, 670-678) | none (forge-check reads only `key`, `rerun`, `no_base`) | jscpd uses `about` + `swap` |
| `own_files` → `OwnFiles` (read/mod.rs:470, 668) | none | kube-linter |
| `unformatted` → `Option<()>` (read/mod.rs:421, 636) | none | prettier, editorconfig-checker |
| `hint` (read/mod.rs:472) | none (the rule's own `hint` is a different field) | oasdiff |
| `all` (read/mod.rs:423) | none | sqlfluff |
| op `settled_by`/`settle` → `Settler::TypeService(Settle)` (spec.rs:153-171, 274-280) | none. `forge_services::types::client::check` (the 06.130 call) also has no caller | tsc `typecheck-incremental` |
| op `selects_files` → `FileChoice` (spec.rs:145-151) | none | 3 tool files |
| op `base` → `BaseUse` (spec.rs:135-142) | none in Rust beyond the loader's own placeholder check | — |
| `launch.direct` → `Direct` (spec.rs:216-223) | none | terraform/trivy/tflint/tofu |
| `config.unprefixed` → `Prefix` (config/mod.rs:175-182) | none | ty |
| `diagnostics.messages` → `MessageForm` (diagnostics.rs:85-94, 154-161): regexes compiled at every load | none | biome |
| `diagnostics.excerpt` (diagnostics.rs:128) | none | 2 tool files |
| diagnostics line kinds `error`/`location`/`test` → `LineKind` (diagnostics.rs:57-70) | only `read_plain`, which treats `Error`/`Test` exactly like `Finding` | several |
| `audit::code_on` (audit.rs:448-482), with its `Array→first`, `Object→"level"` value-shape cases | dead: forge-app's audit reads only `effective.text` | — |

Why it costs: the pack language promises things the engine does not do, and every unread option is still schema, wire
and typing code to maintain (the wire copies live in forge-packs/src/wire/tool.rs).
General design: either implement each option in its one consumer, or delete it from the schema, the wire and the typed
form. A loader rule "every typed option has a consumer" cannot be checked in Rust, but a pack-test case per option
would catch it. Lines saved by deleting: about 150 in forge-tools, plus the wire and schema entries.
Unsure: a consumer could read the raw `Section` JSON instead of the typed field. I found none for these names
(grep for the YAML keys across `crates/` hits only forge-packs/wire and forge-tools).

### #2 `{name}` templates are filled by at least 6 implementations in scope, with different semantics
- provision.rs:273 `fill`: single pass, unknown placeholder kept. serve.rs:272 also uses it.
- read/mod.rs:934 `render` + `ReadContext::render` (874): single pass, rejects names containing space or `{`, and
  `ReadContext::render` turns an unknown name into "" while `render` keeps it.
- ops.rs:266 `BoundOp::fill` (via forge-packs `template_parts`), with a separate whole-word branch for `{args}`/`{files}`
  (ops.rs:239-252).
- config/mod.rs:547 `fill_pointer` and audit.rs:457-462 (inline): sequential `replace` plus JSON-pointer escaping.
- sdk.rs:185 `per_code`: line duplication on `{code}`.
- Outside scope, the same job again: forge-check exec/files/sets.rs:84, forge-services launch.rs:113, forge-check
  keys/ops.rs:971/990, forge-check exec/pattern.rs:89, forge-model roles.rs:674, and forge-app audit.rs `{stem}/{file}`.

Why it costs: the same YAML `{x}` means slightly different things in different sections (an unknown name is kept in
one, blanked in another; values are substituted once in one, again on later passes in another), and every new section
writes its own filler.
General design: one forge-core `Template` (parsed once at load, with its placeholder set) with
`render(&dyn Fn(&str) -> Option<Cow<str>>, escape)`. Unknown-name policy and escaping (pointer, shell) become arguments,
not separate functions. Saves about 80 lines in scope and 150+ across the workspace.

### #3 The reader's "report" part is written twice: `ReaderSpec` and `AuditReport`
audit.rs:47-58 and 131-153 restate ReaderSpec's ok/found/format/json/lines/unmatched/on_file/numbering/severity/skips.
audit.rs:279-290 repeats the bool→enum mapping of read/mod.rs:655-666. Four `*WireExt` newtypes exist only so audit can
reuse read's private wires (read/mod.rs:548-579). `LinesReader` (read/mod.rs:746-762) is a view struct that exists only
because the same fields sit in two places, and `lines_reader()` is written twice (read/mod.rs:683, audit.rs:157). There
are also two skip types with the same shape: `Skip` (`on: Option<String>`) and `AuditSkip` (`on: String`).
General design: one `Report` struct, deserialised once (`#[serde(flatten)]` into both `read.<op>` and
`audit.report`). `ReaderSpec { report: Report, … }`, `AuditSpec { report: Report, … }`, and `read_items(&Report, …)`.
Saves about 90 lines and the four wrapper types.

### #4 config/mod.rs: the same setup step 6 times, a per-directory loop twice, and tables that are always TOML
- `spec.config.as_ref().ok_or(NoDialect)` → `cfg.dialect_kind().ok_or(NoDialect)` → `kind.dialect()` appears at :590,
  :626, :671, :722, :766-775 and :806-814. Resolve the dialect once, when the config is parsed:
  `ConfigSpec.dialect: &'static dyn Dialect`, required whenever `config` is present (a config with no dialect is a
  load error, not six runtime `NoDialect`s).
- "the table prefix of a `Within`" is computed 5 times (:649-652, :682-685, :731-733, :778-781, :815-818). Use
  `Within::table() -> &[String]`.
- `include_edits` (:620) and `owned_key_edits` (:664) share the same loop: location, else `create`, dedupe by file.
  Extract it as `targets(spec, root, dirs) -> Vec<(file, within)>`. Saves about 25 lines.
- Special case: `Within::Table` is checked with `has_table`, which always parses the file as TOML (:294-299), and
  `Within::Section` is always INI. A `table:` location in a JSON or YAML file (`package.json` `eslintConfig`) would
  never be found. General design: look up the key path with the dialect of the location's file
  (`DialectKind::of_file(&l.file)`), and drop the TOML/INI branches. Today only pyproject tables exist, so this is
  latent.
- The same table is spelled twice. ty.yaml has `locations[].table: tool.ty` and `config.table: tool.ty`, and ruff does
  the same.

### #5 "Where code X lives in the tool's config" is spelled three ways
- `audit.effective.at` (a regex with named groups → JSON pointers, plus `effective.on` levels), used by
  config::code_place (:567) to render Forge's layer.
- `config.options_at` (a pointer with the same named groups, :207-209).
- `config.off` (`form` regex with numbered groups, plus `path` segments and a `value`; raw `Value` read by setups;
  oxlint.yaml/biome.yaml), for the same code→config-location mapping.
- audit::code_on (dead, #1) was a fourth reader, with value-shape special cases (`[level, opts]` → first,
  `{level: …}` → `.level`, and "ruff's extend-select" `/-` lists).

General design: one `codes:` placement entry in the tool file (`pattern` → `pointer`, `on` levels, `off` value,
`options` pointer). Rendering the layer, turning a code off (setups) and options placement all read it. Removes
`off` as raw JSON and one regex dialect (numbered vs named groups).

### #6 resolve.rs: a mechanism repeated three times and an exception bolted on
- "installed? use it; else `ensure` if the network is allowed; else none" is written 3 times (resolve.rs:396-400,
  458-462, 511-523). `Provisioner::ensure` (provision.rs:743-753) already returns `Installed` first and refuses under
  `CacheOnly`, so the first two are just `self.provisioner.ensure(pin).ok()`. Saves about 15 lines and one source of
  drift.
- R204 (resolve.rs:389-405) is a post-hoc exception: after a source has won, an uncovered version is swapped for the
  pin. General design: coverage is a filter inside `search`. A source whose executable no range covers is skipped
  (remembered for the note) when a later `pinned` source exists, so source order alone decides and the second pass
  disappears.
- `Provenance` says "recorded with it, never worked out again from its path" (:27), yet the `Path` source infers `Pin`
  from `exe.starts_with(home.path_root())` (:558-562). An exposed pin found on PATH should come from the provisioner
  (`PinOnPath` already exists for that).
- `ask_cached` with `VersionQuery::Manifest` falls back to the hardcoded `["--version"]` (:602-605). That is a second,
  implicit version query for manifest tools.
- `versions::version_in` (versions.rs:145) duplicates `forge_core::Version::coerce`. `minor()` (resolve.rs:700)
  parses `Version`'s Display output because `Version` has no `minor()`. `version_text`/`opt_version_text` (:62-90)
  exist because `Version` has no serde impl. Add `minor()` and `Serialize/Deserialize` to forge-core `Version` and
  delete about 45 lines.

### #7 Provisioning: hidden global state, stringly typed kinds, duplicated messages, and policy structs nobody sets
- provision.rs:555 `static INSTALLED: Mutex<Vec<…>>` contradicts lib.rs:17 and the README ("Nothing here holds a
  global cache"). It exists so `ensure_all` can report installs that a resolution did earlier. General design: the
  `Provisioner` (already shared by reference) holds the `Mutex` as a field.
- `InstallFailure.kind: String` plus `note_kind_of` (:345-372), a hand-written list of all six `NoteKind`s for
  parsing back. Derive `Deserialize` on `NoteKind` (it already derives `Serialize`) and store the enum. Saves about 15
  lines.
- Duplicate texts and variants. `ProvisionError::NoPlatform` (:396) and `Unavailable::NoPlatform` (resolve.rs:242)
  format the same sentence. `Refusal::NotCovered` (ops.rs:53-60, 108-113) restates `Unavailable::NotCovered`
  (resolve.rs:141-150, 234-240) field for field. Wrap them instead (`Refusal::Unavailable(Unavailable::NotCovered)`).
- `ResolvePolicy`, `VersionCachePolicy`, `ProvisionPolicy` (resolve.rs:252-263, versions.rs:55-66,
  provision.rs:329-342) are only ever built with `::default()`, in all 4 wirings (forge-app wiring.rs, forge-hooks
  checks.rs, forge-check example, forge-tools example). These are one-field config structs with a single user. Make
  them constants and drop a constructor parameter each.
- Dead: `session_path` (provision.rs:1044, no caller, and a copy of `SearchPath::value`); `Pin::record` + `PinRecord`
  (:236-261); `ToolTable::is_present` (resolve.rs:665).

### #8 A pinned release is downloaded and installed twice, and "exact version" is represented twice
- forge-launcher download.rs:143-164 (`fetch_into`) and forge-tools provision.rs:791-835 (`install_release`) do the
  same pipeline: a per-release lock file, `TempPath::sibling_of`, `http.download_verified(sha)`, `archive::extract`
  into a stage, then rename. The launcher also re-implements `Release::open` locking (download.rs:116-131) like
  provision.rs:754-760.
- `Pin { id: ReleaseVersion, version: Version }` in the launcher (pin.rs:23-26) and `Pin { version, release }` in
  forge-tools (provision.rs:166-168) both carry the same dual representation. The launcher adds a hand-written semver
  validator (`is_exact_semver`, pin.rs:164-181).

General design: forge-core gets `ReleaseVersion` that carries its parsed `Version` (and an exact-only parser), and one
`install_release(asset_url, sha, files, dest_dir, lock)` used by both. Saves about 60 lines. The launcher can still
depend only on forge-core.

### #9 Two line-pattern languages for reading plain output
Reader `lines[]` (read/mod.rs:116-127: `start`/`adds`/`end`/`once`/`output` booleans → `LineRole`) and diagnostics
`lines[]` (diagnostics.rs:26-34: `error`/`location`/`header`/`test` booleans → `LineKind`) are two grammars for "a
regex with named groups becomes a Hit". Both encode mutually exclusive roles as independent booleans, and the parser
picks a precedence (read/mod.rs:531-539, diagnostics.rs:145-151).
- read_plain re-implements `hit_of` inline (diagnostics.rs:277-283 vs 234-244).
- `read_plain(forms: &[&DiagnosticsSpec])` is general over many forms, but its one caller (forge-check action.rs:555)
  passes a single one.

General design: one `role:` enum per line pattern in YAML (`finding|start|adds|end|header|location`). One line reader
that diagnostics forms and readers both use, and read_plain becomes `read_items` with the diagnostics' patterns plus
the default location form. Saves about 60 lines.

### #10 Stringly typed fields, presence-only fields and silent defaults (adds to the first pass's `Section(Value)`)
Manual mapping with `_ =>` defaults, so an unknown value silently becomes the default:
- `version.from == "manifest"`, `uncovered == "absent"` (spec.rs:111-118).
- `args`/`files`/`each`/`format`/`fails_on` (read/mod.rs:581-587, 622-642, 658).
- `example` strings (audit.rs:262-268).
- Presence-only fields where the value is ignored: `settled_by: types` (only `Some(_)` matters, and `settle` must also
  be given, spec.rs:274-280), `no_base: advice` (`is_some()` → Advice, read/mod.rs:675), and `report: false|true|<name>`
  as one untyped `Value` with three modes (read/mod.rs:607-611).
- `unformatted: Option<()>` where every sibling flag is an enum.

About 120 lines of bool/string→enum mapping in spec.rs, read/mod.rs, config/mod.rs and audit.rs would disappear with
serde enums (`#[serde(rename_all)]`, `#[serde(default)]`) on the typed structs themselves (the first pass's fix for
`*Wire` copies). Settle should be just `settle: {…}`.

### #11 JSON is edited by two engines in the same module
`JsonDialect::include` (dialect.rs:414-475) splices text itself on the jsonc tree. `JsonDialect::set` (:486-506)
re-serialises the whole document and refuses any file with comments. Meanwhile `JsonDoc` (json_edit.rs) is a span
editor that keeps comments and layout (`append`, `set_absent`, `remove_*`, `collapse`). It is used by forge-apply and by
the dialect's own removal, but not by include/set.
- `included()` is identical in TOML/JSON/YAML (dialect.rs:281-287, 406-412, 558-564), and `create()` is identical in
  TOML/JSON (:346-353, :477-484). Both should be trait defaults.
- `names_path` is duplicated (dialect.rs:796-799, 883-886).
- Removal "back byte for byte" is done by guessing: `finish` + `module_candidates` (:161-182, :882-924) try 2×2×6
  whitespace/separator variants. General design: apply records the pre-edit text when it edits, and removal restores
  it when the file is unchanged since.

Route JSON include/set through `JsonDoc` (and move `JsonDoc` to forge-core beside `jsonc`, since forge-apply uses it
for non-tool settings). Saves about 60 lines and removes the "JSON with comments cannot be set" special case.

### #12 serve.rs: its own glob, path inference, a one-off version condition, and the only section typed late
- `first_match`/`wildcard` (serve.rs:195-236) re-implement glob matching. forge-core `glob` exists (audit.rs:229 uses
  it).
- `install_dir` (:181-191) infers the install directory from argv[0] and a literal `"bin"` parent name. The resolver or
  provisioner knows the install dir and could record it in `ResolvedTool`.
- `PackageVersion { min, max: Option<u64> majors, absent: bool }` (:26-52) is a one-off version-condition language next
  to forge-core `VersionRange` and pack `Condition<Run>`, and forge-packs wire/tool.rs:859 keeps a copy. Use a
  `VersionRange` (+ `absent`).
- spec.rs claims every section is "typed once" (spec.rs:1-3), but `serve` is not in `ToolSpec`. forge-services calls
  `Candidate::parse_list` on the raw `Value` at each launch (forge-services launch.rs:61), so its errors show up at run
  time, not at load.

### #13 Forge's own program identity is scattered, and `is_forge` lives in the wrong crate
`"claude-forge"` is defined as forge-capabilities deliver.rs:16 `PROGRAM`, forge-cli main.rs:35 `PROGRAM` and
forge-launcher download.rs:18 `RELEASE_BINARY`. `INSTALLED_NAMES`/`is_forge` (deliver.rs:18-23) are imported by
forge-hooks (runtime/mod.rs:13, decide/pre.rs:7) for the guard, which has nothing to do with delivery. Move them to
forge-core (`forge_core::PROGRAM`, `is_forge`) next to `FORGE_VERSION`.

### #14 Capabilities: the disclosure text repeats the trigger data in Rust, and the reviewer name appears 3 times
- config.rs:110-116 hardcodes the trigger list in the disclosure ("On each prompt, and when Claude leaves plan mode,
  starts a subagent or a task, or runs a command that fails"). That restates data/triggers.yaml. Adding or removing a
  trigger needs a Rust edit, and because the disclosure is hashed for consent (store.rs:102), it also forces new
  consent. General design: each trigger in triggers.yaml carries its `discloses:` phrase, and `disclosure()` joins
  them.
- `DEFAULT_TIMEOUT_MS = 1500` (config.rs:19) duplicates `timeout_ms: 1500` in data/selector.yaml. Make the field
  required (the shipped file always sets it).
- triggers.yaml:51-52 `unless: tool_input.subagent_type: quality-reviewer` is the third copy of the reviewer's name
  (forge-apply desired/hooks.rs:46 `REVIEWER`, and forge-hooks review.rs:155 text). Low cost, but it can drift.

### #15 Capabilities: dead and stale pieces
- `Answered` / `CaseOutcome::Pass { answered }` (cases.rs:111-127) is never read (Display ignores it, and nothing
  outside the crate matches it).
- The README (lines 25, 47) documents `AnswerCache`, `<cache>/selector/<hash>.json` and a `run_cases` signature that no
  longer exist (it is now `Recording`/`Answers`).
- `Answers::Replay(Option<Result<&Recording, &str>>)` (cases.rs:80) pushes the caller's file-load outcome into the API.
  The caller could pass a `Recording` (empty when absent) and report a parse error itself, which also removes two of
  the three Replay arms (cases.rs:211-215).
- Minor: `Missing.why: ToolHere` can hold `Resolves`, which the comment says never happens (gates.rs:34). Use a
  2-variant enum. `OffReason::SwitchedOff` is not a store state; the store never returns it, and session.rs:123
  special-cases it.

### #16 Smaller special cases
- forge-launcher command.rs:41-45 classifies commands by literal names (`"internal"|"serve"|"types"|"self"`,
  `hook … session-start`, `apply --upgrade`), duplicating forge-cli's command table. This is acceptable because it must
  run before clap, but a launch-policy attribute on the CLI's command definitions, exported as a small table, would
  keep a single list (unsure whether the owner wants the launcher to stay forge-core-only).
- forge-launcher Cargo.toml:6-7 has a stale comment ("its 1.85 is stale"; the workspace now says 1.89). Delete it.
- digest.rs:129-132 `SHELL_SETUP` restates shell knowledge that forge-guard partly holds (`CHDIR`/`POPD` in
  forge-guard line/mod.rs:33-35). Low.

### #17 `format` is a reserved operation name checked inside the generic spec parser
format.rs:17-34: the op named `"format"` must be `stdin: true, files: one`, and `ToolSpec::from_tool` calls this one
check at the end (spec.rs:325-327). It is the only op name the engine knows. General design: a `formats: true` op flag
(or a `role`), validated by the pack schema like other op shapes. Then the engine no longer reserves a name. Low
priority, about 10 lines.

### #18 examples/resolve.rs: 200 lines that mostly duplicate other code
It contains a hand-written YAML line-scraper for `pack.yaml` `kind:`/`name:`/`grammar:` (resolve.rs:48-81), a 4th copy
of the provisioner/search/resolver wiring (:155-185, the first pass's "setup copied" theme), and it builds every
`ToolSpec` twice (:135-145). Delete it, or make it call the app's wiring, keeping it as a 20-line example.

### #19 Dead functions (verified: no caller)
- `ops::takes_files` (ops.rs:439), `BoundOp::code_name` (:350), `BoundOp::codes` (:200).
- `audit::code_on` (audit.rs:451, see #1).
- `provision::session_path`, `Pin::record`/`PinRecord`, `ToolTable::is_present` (see #7).
- `read::annotation` is `pub` but only used internally.

Together about 90 lines.

### Confirmed from the first pass (not re-argued)
- `Section(Value)` re-parsed into `*Wire` copies: present in every forge-tools section parser (spec.rs, read/mod.rs,
  config/mod.rs, audit.rs, provision.rs, diagnostics.rs, serve.rs). `PackageVersion` is even defined twice (serve.rs
  and forge-packs wire).
- The reader protocol is run several times: sdk.rs `PackTools::call` re-does writes/report placeholder/neutralised
  copies/`keep`/`keeps` that forge-check action.rs also does.
- The setup is copied: the resolver wiring with the three `::default()` policies appears 4 times (#7, #18).
- ESLint config dialect in forge-tools: dialect.rs:626-924, and `DialectKind::of_config` maps any JS/TS extension to
  `EslintFlat` (:40-45).

## Themes
1. The typed tool-file model has drifted from its consumers. Many options are parsed and typed but never read (#1, #19),
   and several are relied on by packs, so the pack format promises behaviour the engine silently skips.
2. One concept, many spellings: placeholder templates (#2), the reader report (#3), line patterns (#9), code placement
   in config (#5), JSON editing (#11) and release installation (#8) each exist 2–6 times with small differences.
3. Repeated setup steps instead of resolving once at load: dialect lookup ×6, table prefix ×5, "installed else ensure"
   ×3, and policy structs that are always default. These should be decided when the spec is parsed, not at each use.
4. Hidden exceptions inside general mechanisms: the R204 second resolution pass, Pin provenance inferred from a path,
   tables always parsed as TOML, the reserved `format` op, the global `INSTALLED` list, and a disclosure text that
   repeats the trigger data.
