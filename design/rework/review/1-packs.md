# Review 1: crates/forge-packs (special cases and complexity)

Read-only review of every file under `crates/forge-packs` (12,405 lines with README). I ran no build or test. I checked usage
outside the crate with grep only.

## Coverage

| File | Lines | Verdict |
|---|---:|---|
| Cargo.toml | 32 | clean |
| build.rs | 89 | findings #18 (walk and DESKTOP_LITTER copied from source.rs; README says build.rs "only lists files", which is no longer true) |
| README.md | 46 | findings #17 (stale: `items_of`, build.rs) |
| examples/schemas.rs | 18 | clean |
| examples/load_packs.rs | 105 | findings #17 (replaced by forge-extensions `load_catalog`; its comment is stale) |
| src/lib.rs | 31 | findings #17 (exports `EmptyInventory`, which nothing uses) |
| src/schemas.rs | 15 | clean |
| src/catalog.rs | 204 | findings #11, #17, #19 |
| src/ids.rs | 191 | clean |
| src/issues.rs | 187 | clean |
| src/source.rs | 209 | findings #15, #18 |
| src/load/mod.rs | 945 | findings #1, #6, #8, #9, #10, #15, #17 |
| src/load/layout.rs | 391 | findings #14 |
| src/load/globs.rs | 62 | clean |
| src/load/cond.rs | 418 | findings #2, #9, #10 |
| src/load/checks.rs | 436 | findings #3, #6, #7 |
| src/load/eco.rs | 495 | findings #1, #2, #3, #9, #18 |
| src/load/items.rs | 1262 | findings #2, #3, #4, #5, #7, #9, #16b, #18, #20 |
| src/load/support.rs | 701 | findings #1, #3, #5, #9, #11, #13 |
| src/model/mod.rs | 109 | confirms the first pass (`Section`) |
| src/model/code.rs | 291 | findings #8, #17 |
| src/model/condition.rs | 450 | findings #10, #17 |
| src/model/ecosystem.rs | 260 | findings #2; confirms `Section` |
| src/model/items.rs | 932 | findings #4, #7, #17 |
| src/model/project.rs | 317 | findings #3, #4, #9 |
| src/model/support.rs | 376 | findings #13, #17; confirms `Section` |
| src/model/values.rs | 292 | findings #2, #17 |
| src/wire/mod.rs | 343 | findings #15, #16 |
| src/wire/capability.rs | 47 | findings #2 |
| src/wire/command.rs | 186 | clean as a wire type (19 optional fields, validated only through `Section`; see the first pass) |
| src/wire/condition.rs | 157 | findings #2 |
| src/wire/data.rs | 152 | findings #6 |
| src/wire/ecosystem.rs | 224 | findings #2 |
| src/wire/pack.rs | 97 | findings #2, #8 |
| src/wire/policy.rs | 204 | findings #2, #7 |
| src/wire/project.rs | 83 | findings #3 |
| src/wire/role.rs | 132 | findings #13 |
| src/wire/rule.rs | 729 | findings #2, #3, #12 |
| src/wire/setup.rs | 175 | findings #3 |
| src/wire/tool.rs | 1012 | findings #11, #12 |

Every file listed above was read in full.

## First-pass findings met again (confirmed, not repeated)

- `Section(Value)` is everywhere: Tool has 7 Section fields, Ecosystem, ToolRun, Language, workspace members, Role.config, KeyAssert.params, FilesCheck.spec, Behaviour.spec, PolicyCase, CommandModel, and others. `read_raw` keeps both the typed wire value and the raw JSON just to cut Sections out by pointer. Finding #5 is a sharper consequence of this.
- The ESLint dialect reaches the engine wire too: `wire/tool.rs:222` `Dialect::EslintFlat` (#12).

## Findings (most valuable first)

### 1. Seven gathering routines with five different override policies
Item files are found and the project layer resolved by different code for each kind:
- `load/mod.rs:761-780` `gather` (rules, policies, capabilities): pack-scoped id `{pack}/{stem}`. The layer overrides by id path.
- `load/mod.rs:809-840` `gather_setups`: the same, plus templates and a `setup.yaml` check.
- `load/support.rs:32-72` `gather_roles`: a global name. A second pack defining the name is an error (02.4), even a project pack against a bundled one. The layer overrides.
- `load/support.rs:159-200` `gather_tools`: a project pack overrides a bundled one. A placement check (02.32). The layer is refused (`layout.rs:337-344`).
- `load/support.rs:619-657` `compile_commands`: a project pack overrides a bundled one, and the layer overrides too. Same-origin duplicates are an error.
- `load/mod.rs:845-901` `read_data`: merged by key. A duplicate key across packs is an error; the layer overrides keys.
- `load/eco.rs:163-180` `ranked`: one entry per rank, and a project pack replaces a bundled entry.

Cost: the same "who wins" question is answered seven times, with seven sets of error wording and spec numbers. Roles and commands differ only in whether a project pack may override a bundled file. I could not tell from the code whether that is intended (unsure; check spec 02.4/02.29/02.30).

General design: one `gather(layout, kind) -> Vec<Found>` driven by a per-kind policy row (`namespace: Pack | Global`, `project_pack: Overrides | Conflicts`, `layer: Overrides | Refused | MergeKeys`). Setups' templates ride along as an attachment of `Found`. Every kind becomes a row in the table, not a function.

Saves about 200 lines.

### 2. Each wire enum is duplicated as a model enum, joined by hand-written mapping functions
The model enums have no `Deserialize`, so every wire choice exists twice and is mapped field by field:
- Place (`wire/condition.rs:56`) is mapped to `values::Place` twice, verbatim: `cond.rs:95-107` and `eco.rs:182-195`. It is mapped again to `RoleAnchor` in `support.rs:109-112`.
- Formats: `KeyFormat` (`wire/condition.rs:90`), `KeysFormat` (`wire/rule.rs:214`), `ConfigFormat` (`wire/data.rs:40`) and `DataFormat` (`model/values.rs:262`). Three of these have the same 7 variants. `ManifestFormat` exists in both wire and model (`eco.rs:228-234`).
- `ValueKind` (`cond.rs:399-406`), `FormShape` (`mod.rs:359-364`), `Mode`/`PatternMode` (`items.rs:268`), `Phase` (`items.rs:276`), `Base`/`BaseRef`, `KeyOp` (13 variants twice, map at `items.rs:822-838`), `Presence`, `Severity` (`items.rs:756-760`), `Decider` (`items.rs:890`), `Decision` (`items.rs:906`), `Os` (`items.rs:913`), `Deliver` (`items.rs:1122`), `OpFiles` (`support.rs:324`), `Level`.

Cost: adding a variant means editing two enums and one match, and each match is a place to get the mapping wrong.

General design: derive `Deserialize` and `JsonSchema` (with the serde rename) on the model enums and use them in the wire structs. `Option<True>` fields that only become a two-variant model enum (`StandIn`, `Scratch`, `Configured`, `Rest`, `Strictness`, `Precedence`) can deserialize straight into that enum with `#[serde(default)]`.

Saves about 250-300 lines.

### 3. "Exactly one of" is written as several Option fields plus a schema `oneOf` plus a runtime check, not as one sum type
- Setup `Action` (`wire/setup.rs:29-57`) has 11 `Option` step fields plus `extend("oneOf")`. `items.rs:1173-1238` then walks them in an 11-branch `if/else if` ladder, and ends with a runtime "an action gives one step kind" check that the schema has already made unreachable.
- `Files` forms (`wire/rule.rs:403-417`) have 4 Options plus `oneOf`. `items.rs:620-651` builds a `forms` table and re-checks "exactly one".
- These runtime "X or Y, not both" checks run after the schema, where a typed choice would make them unnecessary:
  - signal `value`/`pinned` (`eco.rs:301-308`)
  - substitute `when`/`when_unavailable` (`support.rs:300-310`)
  - assert `op`/`present` (`items.rs:568-576`)
  - `hint`/`accept_hint` (`items.rs:729-741`)
  - grep `pattern`/`patterns` and `table`/`records` (`checks.rs:129-134`)
  - role change `add`/`set`, where the schema already has `oneOf` and `project.rs:224-231` checks again
  - accept `file`/`text` (`project.rs:171`)
  - policy body controls versus behaviour (`items.rs:925-1039`)

Cost: every choice is written three times (struct, schema patch, runtime check). Each runtime check is also a branch that is unreachable for valid input.

General design: write each choice as a wire enum (externally tagged for the action and form keys, untagged for the value/pinned-style choices). serde and schemars then reject a bad file with one message, and the model receives the enum. Unsure: `deny_unknown_fields` does not combine with `#[serde(flatten)]` for the shared fields (`what`, `why`, `says`, `phase`, …). The common fields may need a wrapper struct, with the closedness enforced by the schema only.

Saves about 150 lines.

### 4. "Either, or both" is modelled as a 3- or 4-variant enum
- `GuardMatch::{Commands, Decider, CommandsDecided}` (`model/items.rs:667-674`, built at `items.rs:1007-1015`).
- `AcceptMatch::{File, Text, FileAndText}` (`model/project.rs:30-37`, built at `project.rs:202-207`).
- `Hint::{None, Text, Accept, TextAndAccept}` (`model/items.rs:497-506`). `TextAndAccept` is never constructed (the loader refuses both, `items.rs:733-739`), yet `forge-check/src/run.rs:1371` matches it.

General design: a struct with two Options, plus the "at least one" check. Consumers then read the fields instead of matching combinations, and the dead variant goes away.

Saves about 30 lines here, plus match arms downstream.

### 5. Validated, then thrown away
The loader compiles a value to prove it is valid, then keeps only the raw JSON. The consumer compiles it again from the `Section`:
- `items.rs:577-594`: `pattern`, `matching`, `values_matching` and `version` of keys assertions.
- `items.rs:629-634`: files `content.pattern`, and `let _ = patterns(fl.matching…)`.
- `items.rs:726`: `let _ = patterns(fx.when_changed…)`.
- `items.rs:973-977`: guard `arg_regex`.
- `items.rs:1182-1186`: ignore `unless`.
- `support.rs:418-422`: reader `lines`/`skips`/`fails` patterns.
- `mod.rs:928`: `related` rules are deserialized into `RelatedRule` and dropped.

Cost: each value is parsed twice, with two error paths. The README invariant "every regex compiles" holds only because two places stay in step.

General design: store the compiled `Pattern`, `FilePatterns` or `VersionRange` on the typed model, which shrinks the Section the consumer re-reads. This is the first pass's Section theme, listed here because these are the concrete places.

### 6. "Engine data" is a special category beside the normal data-consumer path
- `wire/data.rs` (152 lines) holds schema-only types with `#[allow(dead_code)]` on every struct. Their real readers live elsewhere as separate types, for example `forge-check/src/functions/locks.rs:25` `LockEntry`, which repeats `wire::data::Lock`.
- The data names are string constants repeated across crates: `"config-formats"` at `load/checks.rs:230` and `forge-check/src/exec/keys.rs:33`. `"locks"`, `"test-blocks"` and `"hook-managers"` appear in forge-check and forge-apply.
- `check_data` (`mod.rs:906-910`) marks engine names "consumed" by fiat and picks the engine schema before `inventory.data_schema`.
- The `files_via` data has a special key, `RELATED_KEY = "related"` (`items.rs:820`). It is handled by `ctx.related_data` plus a dedicated branch in `check_data` (`mod.rs:923-931`).

General design: engine consumers register `(name, schema)` through the same `Inventory::data_schema` and consumer-declaration path that extension code uses. One Rust type serves as both the schema and the reader. The engine stops being a special consumer, and `wire/data.rs`, the engine branch and `related_data` go away.

Saves about 180 lines here, plus duplicate types in consumer crates.

### 7. Built-in behaviours are closed enums beside the code-kind extension mechanism
- `EngineFunction` (lock-sync, lock-updated, test-edits; `model/items.rs:377-401`) and `Decider` (4 variants, with a hard-coded `decision()` and `reads_fact()` table; `model/items.rs:618-663`, `wire/policy.rs:57`) are named, registered behaviours. That is what `CodeKind` (`Check`, `SandboxValue`, …) and `CodeRef<K>` already model.
- Special rules are bolted onto them:
  - a rule's `review` is accepted only if a run calls exactly `test-edits` (`checks.rs:401-417`; `forge-hooks/src/cache.rs:289` matches `TestEdits` too)
  - `decision` must equal the decider's fixed decision (`items.rs:985-992`)
  - `fact` presence depends on `reads_fact` (`items.rs:993-1001`)

General design: functions and deciders become code entries of a kind (or one engine registry) whose declaration states its decision, whether it reads a fact, and whether it supports review. The loader checks the reference against the declaration as it does for any `CodeRef`. The special cases become data on the entry. This is a larger design change, flagged as such.

### 8. The code-kind list is written four times, and `entry_kind` is computed twice
- The list appears as `wire::pack::CodeKind` (`wire/pack.rs:49`), as `model::code::CodeKind` with `ALL` and `as_str` (`code.rs:17-70`), as the `kind::` marker types (`code.rs:104-125`), and as `EntryKind` with a 10-arm `code_kind()` (`code.rs:192-231`). `EntryKind` exists only to carry `FormShape` for `Form`.
- `entry_kind()` (`mod.rs:357-379`) runs in `code_entries` (`mod.rs:396`) and again in `compile_packs` (`mod.rs:519`). The second run rebuilds a `PendingCode` 5-tuple (`mod.rs:487, 513-537`) from the same wire list.

General design: one macro generates the kind enum, its strings and its marker types. `CodeEntry { kind: CodeKind, shape: Option<FormShape> }` replaces `EntryKind`. `code_entries` stores the raw `data`/`roles`/`tools` lists on the entry (or in a side map) in its single pass.

Saves about 100 lines.

### 9. Name resolution ("parse, look up, 'no X is loaded (02.54)'") is hand-rolled about 12 times
- Instances: `Ctx::tool` and `Ctx::data_name` (`mod.rs:141-170`), `eco::fact` (`eco.rs:483`), `cond::ecosystem` (`cond.rs:352`), the three `resolve` closures (`cond.rs:265-298`), roles in `support.rs:88-92`, `support.rs:412-417` and `mod.rs:465-471`, language at `items.rs:408-418`, `yields_to` at `items.rs:1110-1114`, and the catalog lookups in `project.rs`.
- `cond::ecosystem` needs a fake `At` with an unrelated `Site` just to report: `Site::Signal` in `eco.rs:478-481` and `support.rs:289`, `Site::Rule` in `items.rs:298-301`.
- `Ctx.role_names: BTreeMap<RoleName, ()>` (`mod.rs:71, 251`) is a second copy of `names.roles`. `tool_ids` and `data` live beside `Names` instead of in it.

General design: `Names` holds every id set, and one generic `ctx.resolve::<Id>(text, file, pointer)` uses an `Id: Named` trait that gives the set and the noun. Ecosystem resolution then no longer goes through `At`.

Saves about 120 lines.

### 10. Four recursive walkers over the wire Condition
- `positive_packs`, `facts_named` and `has_run_atom` (`cond.rs:68-93`), and `all_packs_named` (`mod.rs:668-674`).
- `has_run_atom` repeats `Atom::time`. `AtomKind::is_run` (`condition.rs:363-366`) is unused.

General design: walk the compiled `Node` (`Condition::atoms()` plus a polarity-aware visitor). Unsure: the fact-time fixed point runs before signals are compiled, so the order may need compiling signal whens first with fact times left provisional.

Saves about 40 lines.

### 11. Tool-file special cases
- `support.rs:232-247`: a project tool override is re-parsed (`Reader::yaml`, bypassing the prepared cache and throwing its issues away) only to spot `provision`/`serve` keys that the shared wire type accepts. A separate project-tool schema (or an origin-dependent field list in the Reader) would let the schema reject them like any unknown field.
- `support.rs:222-230`: the replaced bundled file is read again only to carry its pin over.
- "Include setup": `Catalog::include_setup` (`catalog.rs:174-181`) builds a setup id `{pack}/tools/{tool}` from `config.layering`. `decidable` scans every tool for it (`catalog.rs:167`), and `forge-apply/src/desired/tools.rs:92` re-implements the same id format. General: at load, turn each such tool's include into a real `Setup` item, so decisions, apply and status treat it as an ordinary setup.
- `launch` is a Section assembled from three unrelated top-level keys (`support.rs:438-443`). `code_places` and `code_keys` (`support.rs:462-472, 684-701`) are two derivations of the same `audit.effective.at` and `config.options_at`.

### 12. Wire tool and rule types repeat field groups
- `AuditReport` (`wire/tool.rs:336-346`) copies 9 fields of `Reader` (`wire/tool.rs:456-468`): exit, format, json, lines, unmatched, on_file, zero_based, severity, skips. `AuditSkip` is `Skip` plus an `on` field. General: the audit's report is a `Reader`, or both flatten a shared `LineRead`.
- The selection fields `files`/`matching`/`content`/`compare` are declared 5 times in `wire/rule.rs`: `Files` (409-412), `FileSet` (449-452), `Immutable` (503-506), `Forbidden` (513-516), `Related` (545-548).
- `Assert` (`wire/rule.rs:308-347`) has 35 optional fields mixing entry parameters and every op's parameters, so which parameters an op takes is not typed (unsure whether forge-check checks it).
- Tool- and host-specific names sit in the engine wire: `Dialect::EslintFlat` (`tool.rs:222`), `Protocol::Tsserver` (`tool.rs:797`), `OtherTools::{MultiEdit, Read}` (`tool.rs:985`), and `HOOK_TOOLS` (`items.rs:772`).

### 13. Role markers are 9 booleans
- `wire/role.rs:25-33` has 9 `Option<True>` fields. `support.rs:95-108` maps them through a 9-row table into `BTreeSet<RoleMarker>`.
- General: `marks: [vendored, tests, …]` deserialized straight into `BTreeSet<RoleMarker>`. A new marker is then one enum variant.
- Some markers (`Packaging`, `FormatterConfig`, `TypeEnvironment`) each serve a single consumer. Whether the consumer could name a pack-declared role instead is unsure.

Saves about 25 lines.

### 14. Layout special cases
- Pack-test recordings (`.answers.json`) are skipped by the loader in two places (`layout.rs:111-115, 259, 324`): a `forge pack test` artifact convention leaks into the layout.
- `place_setup` takes a `nested` flag that is always `false` (its only call is at `layout.rs:253`). The layer has its own second setup-placement algorithm (`layout.rs:351-385`). General: one placement function for both trees.
- `here_is_graft` implies `graft_dir` (`layout.rs:157-160`), so one boolean is redundant.
- The `PackDir` literal is duplicated (`223-229`, `245-251`), and `SetupDir` `or_insert_with` appears 4 times.

Saves about 40 lines.

### 15. One trust mode stored twice
- `BundledChecks` becomes `trust_bundled` in both `Reader` (`wire/mod.rs:236`) and `Ctx` (`load/mod.rs:77`), set separately (`mod.rs:196, 219`). Keep one, on `Ctx`, and pass it to the Reader.
- `Reader.parsed` is keyed by byte address and length (`wire/mod.rs:239-242`). That is correct but fragile; keying by `FileRef` would be clearer.

### 16. Schema error reporting parses jsonschema's English messages
- `wire/mod.rs:175-177` matches "not valid under any of the schemas listed in the 'anyOf'".
- `wire/mod.rs:186-193` extracts property names from quoted message text.
- `wire/mod.rs:197, 205` match `is not of type "null"`.

Cost: a library upgrade silently changes what authors see. General: decide from `ValidationErrorKind` and the evaluation keyword, not from the message.

16b. The sandbox-key conflict rule is written twice. `items.rs:777-814` (with the uncommitted "or both set the same value" exception) and `forge-guard/src/sandbox.rs:92-127` each encode "lists merge, equal values agree, the deeper pack wins". General: one `merge(a, b) -> Merged | Conflict` in forge-packs, used by both.

### 17. Dead or stale code
- `Catalog::items_of` (`catalog.rs:183-203`): no caller; the README advertises it.
- `EmptyInventory` (`code.rs:270-291`, exported in `lib.rs:27`): no user anywhere.
- `AtomKind::is_run` (`condition.rs:363-366`).
- `Template::placeholders` (`values.rs:209-212`) and `Pattern::regex` (`values.rs:32-35`): no caller.
- `Hint::TextAndAccept`: never built (#4).
- `mod.rs:292-294` resets `pack.children` to empty, but `compile_packs` just built them empty (`mod.rs:630`).
- `examples/load_packs.rs`: superseded by `forge-extensions/examples/load_catalog.rs`, which has the same grammar scan and the real registries. Its doc comment ("the extension registry does not exist yet") is stale.
- README: "build.rs only lists files" is false since build.rs embeds parsed JSON, and `items_of` is listed.

Saves about 130 lines.

### 18. Small repetitions
- The `section(raw, ptr)` helper is defined twice (`eco.rs:224`, `items.rs:254`) and written inline in `support.rs:437`.
- The `ecosystem()` wrapper is defined twice (`eco.rs:478`, `items.rs:298`), and `places()` twice (#2).
- `template()` (`items.rs:250`) only wraps `Template::new`.
- `eco.rs` threads tuples where named structs would read better: the facts tuple `(Vec<String>, bool, Vec<FactName>)` (`eco.rs:51`) and `RankedEntry` 5-tuples. `per_ecosystem` zips the sorted ranks with `ranked`'s output, relying on `ranked` keeping exactly one entry per rank in order (`eco.rs:208-219`).
- `DESKTOP_LITTER` and the directory walk exist in both `build.rs` and `source.rs`. This is acceptable for a build script, but could be shared with `#[path]` as `yaml.rs` already is.

### 19. Catalog API shape
- `Catalog` has 9 hand-written get/iter pairs. `decidable` (`catalog.rs:151-172`) tries each id type in turn.
- `data()` takes `&DataName`, so forge-check does `all_data().find(|d| d.name.as_str() == name)` 4 times (`exec/keys.rs:309`, `exec/pattern.rs:307`, `exec/action.rs:740`, `exec/files.rs:161`). That is API friction; a `data(&str)` lookup would serve them.

### 20. Smaller one-off rules worth a look
- `DEFAULT_TIMEOUT_SECS = 300` (`items.rs:817`) is an engine default not in the spec ("the spec gives only the bounds"), so it is a hidden constant.
- `rule.unmet` is accepted only with a run-time `when` (`checks.rs:51`).
- Rule tests are required except for tool-only rules or a run-time `when` (`checks.rs:421-436`).
- A policy needs tests unless it is sandbox-only (`items.rs:1051-1057`).

Each of these is a reasonable spec rule, but the exemptions are coded as exceptions. Unsure: whether the spec could state "tests required where a case can be judged offline" as one property computed per item.

## Themes

- **Mirrors joined by hand-written maps.** The wire and model layers mirror each other, joined by hand-written maps: about 20 duplicated enums, plus Option-structs with a schema `oneOf` and runtime "exactly one" checks. Letting the model types be the serde types, and writing every choice as an enum, removes the largest share of the code (#2, #3, #4, #8, #13).
- **Per-kind routines where a table would do.** Each item kind has its own gather, override and resolve routine with slightly different rules. One policy table and one generic resolver would turn the special kinds into rows (#1, #9, #14).
- **Special mechanisms beside existing general ones.** Engine data, engine functions, deciders and include setups each run on a mechanism of their own when a general one already exists: data consumers, code kinds, setup items (#6, #7, #11).
- **Validation that keeps nothing.** Patterns and ranges are compiled and thrown away, Sections are re-read downstream, and schema errors are judged from message text (#5, #16).
- **Dead code and stale docs.** About 130 lines of dead API, an obsolete example and a stale README can go now at no risk (#17).
