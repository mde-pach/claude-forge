# Review 7: forge-core, forge-model, workspace build and CI

Scope: `crates/forge-core/**`, `crates/forge-model/**` (src, examples, Cargo.toml, README), root `Cargo.toml`,
`clippy.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `.cargo/config.toml`, `.github/workflows/*.yml`, `install.sh`.
Read-only review; usage claims checked with grep across `crates/` and `packs/`.

## Coverage

| Path | Lines | Verdict |
|---|---:|---|
| Cargo.toml (root) | 97 | findings #16 |
| clippy.toml | 17 | findings #14 |
| rust-toolchain.toml | 4 | clean |
| rustfmt.toml | 3 | clean |
| .cargo/config.toml | 4 | findings #16 |
| .github/workflows/ci.yml | 136 | findings #16 |
| .github/workflows/e2e-claude.yml | 58 | clean |
| .github/workflows/release.yml | 234 | findings #16 |
| install.sh | 116 | findings #16 (minor) |
| crates/forge-core/Cargo.toml | 29 | clean |
| crates/forge-core/README.md | 18 | findings #18 (doc drift) |
| crates/forge-core/src/lib.rs | 29 | clean |
| crates/forge-core/src/archive.rs | 116 | clean |
| crates/forge-core/src/fs.rs | 111 | clean |
| crates/forge-core/src/glob.rs | 268 | findings #6, #9 |
| crates/forge-core/src/hash.rs | 76 | clean |
| crates/forge-core/src/ids.rs | 342 | findings #6 |
| crates/forge-core/src/ini.rs | 173 | findings #6, #18 |
| crates/forge-core/src/jsonc.rs | 302 | clean |
| crates/forge-core/src/output.rs | 346 | findings #6, #7 |
| crates/forge-core/src/parallel.rs | 26 | known (three pools); clean otherwise |
| crates/forge-core/src/platform.rs | 106 | findings #16 (platform list duplicated) |
| crates/forge-core/src/relpath.rs | 67 | findings #6 |
| crates/forge-core/src/shell.rs | 95 | findings #6 |
| crates/forge-core/src/toml_doc.rs | 33 | clean |
| crates/forge-core/src/version.rs | 126 | clean |
| crates/forge-core/src/yaml.rs | 350 | findings #6 |
| crates/forge-core/src/world/mod.rs | 51 | clean |
| crates/forge-core/src/world/clock.rs | 25 | findings #14 |
| crates/forge-core/src/world/env.rs | 308 | findings #6, #14, #15 |
| crates/forge-core/src/world/git.rs | 328 | findings #6, #18 |
| crates/forge-core/src/world/home.rs | 332 | findings #6 |
| crates/forge-core/src/world/http.rs | 297 | findings #6 |
| crates/forge-core/src/world/proc.rs | 495 | findings #6, #18 |
| crates/forge-model/Cargo.toml | 23 | clean |
| crates/forge-model/README.md | 59 | findings #18 (ToolConfigs port missing) |
| crates/forge-model/examples/plan.rs | 258 | findings #17 |
| crates/forge-model/src/lib.rs | 51 | clean |
| crates/forge-model/src/error.rs | 34 | clean (`Section` variant is the known Section(Value) issue) |
| crates/forge-model/src/doc.rs | 85 | findings #1 |
| crates/forge-model/src/inputs.rs | 114 | findings #5, #8, #9, #13 |
| crates/forge-model/src/files.rs | 143 | findings #9 |
| crates/forge-model/src/ports.rs | 184 | findings #4, #7 |
| crates/forge-model/src/activation.rs | 207 | findings #5, #13 |
| crates/forge-model/src/decisions.rs | 224 | findings #7 |
| crates/forge-model/src/deps.rs | 305 | findings #2, #4, #7, #8, #12 |
| crates/forge-model/src/facts.rs | 311 | findings #8 |
| crates/forge-model/src/eval.rs | 662 | findings #4, #13 |
| crates/forge-model/src/plan.rs | 815 | findings #5, #7, #8, #10, #11 |
| crates/forge-model/src/roles.rs | 835 | findings #3, #8, #12 |
| crates/forge-model/src/units.rs | 368 | findings #8, #12 |

51 files.

## Findings

### 1. Two readers of "a config file as a value" that disagree on what the same format names mean
- `crates/forge-model/src/doc.rs:10-35` (`DataFormat`, read by `key` condition atoms, roles and workspaces) and
  `crates/forge-check/src/exec/keys/doc.rs:9-80` (`Format`, read by the `keys` enforcement) each define the same
  seven formats and dispatch to the same forge-core parsers. Two of the formats behave differently:
  - `kv-lines`: the model keeps the last `key=value` (no `;` comments, no quote stripping, no `key[]`). Check
    collects repeated keys and `key[]` into lists, strips quotes, and skips `;` comments.
  - `text`: the model returns the whole file. Check returns the first line that is not empty or a comment.
- The cost: one word in pack YAML means two things depending on whether a condition or an enforcement reads it.
  That is a special case nobody chose on purpose.
- `navigate` (the dotted-key walk with `*` and `a|b`) is also copied verbatim into
  `crates/forge-check/src/manifest.rs:45-63`.
- General design: one module (forge-core `doc`, or forge-packs next to `DataFormat`) holding the format enum, `parse`,
  `navigate`, `is_kind` and `is_nonempty`. forge-check imports it and keeps only its extras (line of a key, show as
  text).
- Saves about 100 lines and removes the disagreement.

### 2. Reading a manifest's dependencies is implemented twice (model and check)
- `crates/forge-check/src/manifest.rs:80-119` (`Manifests::declared`) redoes the per-file body of
  `DepReader::read`/`manifests` (`crates/forge-model/src/deps.rs:152-258`): parse by `ManifestFormat`, apply
  `read.key`/`FormShape`, call the `form`, apply `skip`, normalise with `names`.
- More copies:
  - `of_source` (manifest.rs:33-42) repeats the glob/literal file test of `deps.rs:238-246`.
  - `declared_text` (manifest.rs:66-72) repeats the formatting of `DepVersion`'s `Display` (deps.rs:38-45).
- The copies already drift: check drops `Pin` entries and form errors silently, while the model records a `FactNote`.
- General design: forge-model exposes one pure function, `declarations(source, &Value) -> Vec<(EcosystemId, written,
  normalised, Declared)>`. DepReader runs it per unit file, and forge-check runs it on a text at two moments.
- Saves about 80 lines.

### 3. The role "config part" language has grown one knob per tool (roles.rs, ~610 lines)
- `crates/forge-model/src/roles.rs:224-835` holds the wire types `Part`, `Source`, `ValueSpec`, `Split` and `Nearest`.
  They are deserialized from untyped section JSON at `:385`, which confirms the known `Section(Value)`/`*Wire` issue.
  Their interpreter is new.
- Most knobs serve exactly one role file in `packs/` (grep of `packs/**/roles/*.yaml`):

  | Knob | Used only by |
  |---|---|
  | `nearest` | typescript/esm-modules |
  | `module_path` | python/django/django-settings |
  | `here`, `split.by`/`map`, `invalid`, `unless` | python/sqlalchemy/alembic/alembic-migrations |
  | `strip_prefix`, `skip_empty`, `otherwise` | sql/sql-migrations |
  | `extract` | typescript/drizzle/drizzle-schema |
  | `each`, `exists` | typescript/prisma/generated-clients |
  | `dirname_if` | typescript/prisma/prisma-migrations |
  | `even_empty` | python/pytest/python-tests, django-settings |

- This is tool knowledge carried as engine branches (`transform`, `read_value`, `split`, `nearest`), against "Forge is
  the engine": every new tool layout adds a field to `ValueSpec` and a branch here.
- General design: role readers become a pack code kind, like `form` and `lock-reader` (a `role-reader` registered in
  forge-ecosystems/forge-extensions). It is given the repository files and returns patterns. The model keeps only the
  generic path: read file, apply format and key, fill `{var}` templates, then `repo_path`.
- The engine shrinks by about 350 lines, and the knowledge moves next to the ecosystem it describes.

### 4. A package manager's "pin" runs as a parallel track beside dependencies
The pieces:
- `FormEntry::Pin` (ports.rs:128-134).
- `Pin`, `UnitDeps.pins`, and the `pin` boolean switch (deps.rs:71-80, 178-192). Every pin is also pushed as a
  dependency.
- `Atom::Pin`, `Seen::Pin`/`NoPin` (eval.rs:143-151, 214-215, 442-454).
- `SignalValue::Pinned` (eval.rs:596-601).

Why it costs:
- All of this serves one JS concept (`packageManager`). It is used by `packs/typescript/ecosystem.yaml:29` (`js.pm`
  signal `pinned: true`) and by two `pin:` atoms (yarn ecosystem and setup).
- `Atom::Pin` has `in:` places while `Atom::Dep` does not: a near-duplicate atom that differs in one detail.

General design:
- A pin is a dependency read by a named dependency source (say `package-manager`).
- `pin:` becomes `dep:` over that source; give `dep` the `in:` places.
- `pinned: true` becomes "the first dependency of source X among the fact's values".

Saves about 60 lines in the model, plus the matching wire and loader in forge-packs and the `Pin` type in
forge-ecosystems.

### 5. Plan building repeats one placement pipeline per item kind; item enumeration repeats again in inputs.rs
- `crates/forge-model/src/plan.rs:455-556` runs the same binding → `place` → `replacements` → `replace` sequence 4
  times (rules, policies, capabilities, setups).
- Each `replacements` call needs a 5-10 line closure building `(Decidable, owner, replaces)`.
- `crates/forge-model/src/inputs.rs:48-67` walks the same item list again (packs' `when`, norms, rules, policies,
  capabilities, setups) to collect globs.
- `activation.rs:155-163` (`Activator::decide`) and `plan.rs:683-689` (`Placer::place`) repeat "judge in the owner's
  units plus the root, intersect with the owner's `Where`". They differ only in `holding()` vs `not_false()`.
- General design: one item view, from a trait on the forge-packs items or a `Catalog::decidables()` iterator, yielding
  `id: Decidable`, `owner`, `when`, `replaces`. The plan places all items in one loop into
  `BTreeMap<Decidable, Placement>`, and kind-specific maps are views. ConditionInputs iterates the same view, and one
  `judge_within(when, at, strictness)` helper serves activation and placement.
- Saves about 90 lines, and a new item kind becomes one line.

### 6. Dead code in forge-core (no caller anywhere in `crates/`)

| Code | Location | Lines saved |
|---|---|---:|
| `yaml::Parsed.scalars`, `Scalar`, `Style`, and all pointer tracking (`child_pointer`, `escape_pointer`, the pointer return of `attach`, `pointer` fields of `Frame`). Every caller (10 sites) takes `.value`. | yaml.rs:12-43, 108-111, 157-166, 201-263 | ~70 |
| `shell::split` and `ShellWordsError`. Only `quote`/`join` are used. | shell.rs:7-80 | ~70 |
| `relpath::normalize_rel` and `RelPathError` | relpath.rs:9-38 | ~30 |
| `Git::with_timeout`, which leaves `Inner.timeout` always `None` and the branch in `invocation` dead | git.rs:45, 61, 65-74, 117-119 | ~15 |
| `Env::timings` and the `Timings` enum. `FORGE_TIMINGS` is read nowhere; `forge-tests/src/run.rs:18` still documents setting it. | env.rs:67-74, 290-293 | ~12 |
| `Home::registry_dir`, `selector_answer`, `packs_dir`, `timings` | home.rs:199-202, 217-230, 279-282 | ~16 |
| `Http::download`, a wrapper with no caller. Make `expected` mandatory in `download_checked` and drop the `Option` mode. | http.rs:224-234 | ~8 |
| `glob::Star`, a one-variant enum carried in every `Dialect`. `Dialect::SCOPE` is identical to `Dialect::FILES` (glob.rs:45-47); two names for one value suggest a difference that does not exist. `Dialect` reduces to `Hidden`. | glob.rs:18-23, 36-48 | ~15 |
| `ini::KeyCase`: all 7 callers pass `Lower`, so `AsWritten` and the parameter go | ini.rs:8-15, 114-117 | ~10 |
| `ids` `item_methods::in_pack`, `Location::at`, `git::Diff::Between`, `Invocation::arguments`/`working_dir` | ids.rs:218-221, output.rs:54-57, git.rs:167-168/224-227, proc.rs:150-158 | ~25 |

About 270 lines in total.

### 7. Dead or mode-switching code in forge-model
- `ports::NoEcosystemCode` (ports.rs:167-184) has no user. About 18 lines.
- `Plan::build` and `Plan::build_with` with `EveryToolConfigured` (plan.rs:436-449, ports.rs:54-62):
  - Two entry points differ by one argument.
  - The callers re-branch on it: `forge-app/src/project.rs:210` and `forge-hooks/src/runtime/planning.rs:137` both
    do `None => Plan::build(..)`, `Some => build_with(..)`.
  - General design: one `Plan::build(facts, decisions, level, &dyn ToolConfigs)`. Callers without a tool table pass
    `&EveryToolConfigured`.
- `deps.rs:151, 155, 209-217, 224` carries dead data. The `declared` tuple stores `Declared` and the source index,
  and neither is ever read (`(ecosystem, mut dep, _, _)`). `in_file` keeps `Declared` only to feed that field. Drop
  both.
- `Candidate` (decisions.rs:160-189), my reading of the code, not confirmed:
  - It is built only by `Candidate::of(&Finding)`, at one site (`forge-check/src/settle.rs:183`).
  - It re-formats `Location`'s `Display` by hand (`format!("{}:{}")`).
  - Its doc says "several [paths] for a count", but `of` takes only `location` and ignores `related`, although
    `Finding::paths()` exists (output.rs:122).
  - Likely bug: an `accept` `file:` glob is judged on a counted finding's first path only.
  - It also shares its name with `forge_check::outcome::Candidate`.
  - General design: `Accepts::holding(&Finding)` using `finding.paths()` and `location.to_string()`. About 30 lines.

### 8. Silent fallbacks where globs and declarations are recompiled from strings
forge-core README invariant 2 says "no silent fallbacks (a bad glob is an error)". forge-model breaks it wherever it
recompiles a string glob:
- `inputs.rs:74`: `filter_map(.. Glob::new(..).ok())`.
- `deps.rs:240`: `let Ok(glob) = .. else { continue }`.
- `plan.rs:194`: the anchored glob becomes `None`. `contains` then falls back to the unanchored `written` glob, so the
  scope's meaning changes silently.
- `roles.rs:192`: `compiled: Option<Glob>`, so a bad pattern never matches.
- `roles.rs:762`.
- `units.rs:285`: an unparsable workspace declaration is skipped.
- `facts.rs:153`: `Roles::compute(..).unwrap_or_default()`.

General design: these globs were already validated at pack load (forge-packs `Globs` hold compiled `Glob`s). Reuse the
compiled values and give `Glob` an infallible `anchored(dir)`. That removes `RolePattern.compiled: Option`,
`ScopeEntry::Glob.here: Option` and the `unwrap_or(written)` uses at plan.rs:254 and 277. About 25 lines, and one
class of silent behaviour removed.

### 9. Glob concepts duplicated across layers
- forge-core `GlobList` (include/exclude, glob.rs:116-146) and forge-packs `model::values::Globs` (entries with
  `Polarity`, values.rs:73-100) are two "list with `!` exclusions" types with the same `is_match`. `GlobList` has two
  users (`forge-app/src/servers.rs:340`, `forge-guard/src/behaviour.rs:126`).
- The rule "a glob ending in `/` matches a directory holding the file" is coded twice in forge-model
  (`files.rs:115-117` and `inputs.rs:103-105`).
- "Has a wildcard" (`contains(['*','?','[','{'])`) is written in 5 places: `glob.rs:91`, `forge-model/src/files.rs:142`,
  `forge-packs/src/load/items.rs:849`, `forge-check/src/manifest.rs:36`, `forge-check/src/exec/keys.rs:87`.
- General design:
  - Keep one polarity list type, in forge-core.
  - Give `Glob` `is_literal()` (it already knows `Matcher::Literal`).
  - Give `Glob` `matches_dir_of(path)` for the `/` rule.
- About 40 lines.

### 10. Hidden-name exception for language globs (plan.rs:235-239, "R205")
- `UnitScope::contains` judges `.gitlab-ci.yml` as `gitlab-ci.yml`. That is an exception bolted onto the dialect's
  hidden rule.
- General design: language `files` are name globs, so match them in the `Hidden::Matched` dialect (as forge-guard's
  `PATHS` dialect does, `permission.rs:86`) and let packs write `.gitlab-ci.yml` literally.
- Not verified whether a spec line mandates the dot-stripping. About 5 lines, plus a rule removed.

### 11. Enforcement-kind branching in the plan (confirms the known `Enforcement::` matching issue)
- `plan.rs:756-760` reads `stand_in` separately from `Grep` and `AstGrep`, the same field on two kinds.
- `asks_types` (330-336) and `effect` (776-813) match every kind.
- General design: put `stand_in` (and the "asks types" property) on the enforcement envelope or as methods on
  `Enforcement`.

### 12. "Format chosen by which key is present": three shapes for one idea
Current shapes:
- `roles.rs:279-290, 420-432`: `Source { ini, toml, json, yaml: Option<..> }`.
- `units.rs:245-253, 276-281`: `Member { json, toml, yaml: Option<String> }`.
- The `key` condition atom: `{ file, format: DataFormat, at }`.
- `ManifestFormat { Toml, Json, Text }` is a hand-mapped subset of `DataFormat` (deps.rs:254-258,
  forge-check manifest.rs:85-89).

General design: one `{file, format: DataFormat, key}` shape in the pack schema, and delete `ManifestFormat`. About 40
lines here, plus wire and schema.

### 13. Small duplications inside eval and activation
- `activation.rs:199-207`: `named_packs` re-walks the condition tree, though `Condition::atoms()` exists and
  `inputs.rs:45` uses it.
- `inputs.rs:45-47`: the `fn atoms<T: Time>` wrapper adds nothing.
- `eval.rs:473-480` (`Packs`) and `495-502` (`Rules`) are the same body over two maps.
- `eval.rs:504-506, 516-518`: `Env` and `LocalFile` re-check `Moment::Run`, though `:385` already defers run atoms at
  plan time. Unsure: this holds only if both atoms report `EvalTime::Run`.
- About 25 lines.

### 14. World ports only half enforced
- Monotonic time: `Clock::instant` (clock.rs:21-24) exists, but there are 47 direct `Instant::now()` calls outside
  forge-core against 8 `clock.instant()`.
- Executable path: `std::env::current_exe` is missing from `clippy.toml`, and `forge-launcher/src/lib.rs:236` reads it
  directly although `Env` snapshots it (env.rs:93, `current_exe()`).
- General design: either drop `Clock::instant` (monotonic time is not world state) or add `Instant::now` to
  `disallowed-methods`. Add `current_exe` to the list and use `env.current_exe()`.

### 15. env.rs: several near-identical two-state enums
- `Caller`, `Switch`, `Downloads`, `Forced` and the dead `Timings` (env.rs:29-74) are each built from one variable's
  presence or value.
- `Downloads` is a `Switch` keyed on presence.
- Fold `Downloads` into `Switch` (`Off` when set) and delete `Timings`. About 20 lines.
- The single-use leaf accessors (`review_model`, `ask_review`, `edit_typecheck`, `snapshot_timeout`, `term_program`)
  are the deliberate spec 11 registry, so I left them as they are.

### 16. Workspace, CI and release
- Root `Cargo.toml:29-64` declares six workspace dependencies that no crate uses: `blake3`, `globset`, `include_dir`,
  `libc`, `rmp-serde`, `wait-timeout`. The workspace also carries two regex engines (`regex` in 5 crates,
  `fancy-regex` in 5).
- `Cargo.toml:3`: `exclude = ["old"]` names a directory that does not exist.
- `Cargo.toml:96-97`: `[profile.forge-test.package."*"] opt-level = 2` probably repeats what `inherits = "dev"`
  already gives. Unsure whether custom profiles inherit package overrides.
- `ci.yml:73-74`: `cargo build --locked -p forge-cli -p forge-tests` then `cargo t`. The alias already builds
  forge-cli (`.cargo/config.toml:2`). Fold `--locked` into the alias and drop the step.
- CI has no unused-dependency check (cargo-machete or udeps), which would have caught the six dependencies above.
- The platform set is written in 5+ places:
  - `release.yml` matrix (56-81);
  - `test "$#" -eq 4` (159) and `-eq 6` (193);
  - the npm directory list (232);
  - `install.sh:32-42`;
  - `platform.rs:65-72`.
  Adding a target means editing all of them. General design: derive the counts from the matrix (or one
  `platforms.json` read by the workflow, `npm/stage.mjs` and the checks).
- `install.sh:102-108` repeats `Home::from_env`'s state-root rules. That is unavoidable in shell, but it is untested
  against home.rs. Low.

### 17. forge-model/examples/plan.rs: 258 lines of copied tooling
- It re-implements a permissive `Inventory` with a pack-tree `walk` (lines 24-94). The same thing exists 6 times:
  forge-apply roundtrip, forge-check check, forge-guard explain, forge-packs load_packs, forge-tools resolve, and here.
- It re-implements a `Naive` `EcosystemCode` (96-148), 3 times in total.
- Its report (150-257) duplicates what `forge explain`/`status` render.
- It reads `std::env::args` directly, and CI compiles it via `clippy --all-targets`.
- General design: delete it, since the CLI shows the plan. If examples stay, share one `Inventory::permissive()` and
  one stand-in code. About 250 lines here and about 800 across the examples.

### 18. Minor
- `forge-core/README.md` invariant 4 ("no tool … name in this crate") is broken in docs only: `ini.rs:1-2` names
  `setup.cfg`, `tox.ini`, `.flake8` and `mypy.ini`.
- `git.rs:84` special-cases macOS `/usr/bin/git`. That is a justified platform fact, but it writes a cache file from
  a getter.
- `proc.rs:356-364` forks `kill` to signal a group, because `unsafe_code` is denied. That is acceptable and worth one
  comment.
- `forge-model/README.md` "Ports" omits `ToolConfigs`.
- `decisions.rs:104-116` and `eval.rs:259` list every `ProjectConfig`/`PlanState` field in `static`s, so a new field
  means editing them (const-default limitation).

## Themes
- The same idea is implemented again in the next crate up: format parsing and navigation (#1), manifest reading (#2),
  glob lists, the wildcard test and the dir-glob rule (#9). Each copy drifts, and #1 already changes meaning.
- Engine code keeps growing knobs for single tools or ecosystems (#3 the role DSL, #4 pins, #10 the hidden-name
  rule). Pack code kinds (`form`/`lock-reader`-style) are the existing normal path they should use.
- Per-kind repetition where one item view would do (#5 placement, #11 enforcement fields, #12 format-by-key shapes).
- A layer of vestigial public API and data (#6, #7, #16, #17), about 600 lines plus 6 unused dependencies. Nothing
  flags it because forge-core has no tests and `unreachable_pub` does not see cross-crate pub items.
- Validated pack values are re-parsed or recompiled from strings downstream, which forces silent `.ok()` fallbacks
  (#8, and the known `Section(Value)` issue behind #3 and #12).
