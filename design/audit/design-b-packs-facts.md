# Design B: Packs, Conditions, Project facts, Activation, and the pack/code boundary

Scope: crates/forge-packs (model, loader, validate, lib, build.rs, roles, ecosystem, language, extension),
crates/forge-detect (when, activate, signals, facts, place, roles, deps, tools), crates/forge-ecosystems,
crates/forge-extensions/src/{lib.rs,support/}, plus the consumers in forge-render, forge-check,
forge-hooks and forge-cli that re-make the same decisions.

This report does not repeat audit-1 §4 (the concept vocabulary), audit-2 §5 (the YAML format and the one
Condition *grammar*) or audit-3 (crate layering). It covers the **Rust types and decision points**
behind those concepts: where each decision is made today, why the code collects `if`s, and which types
would make those `if`s impossible to write.

Read-only audit: nothing in the repository was changed. Line numbers are from `main` @ 3525c260.

---

## 0. Summary

The owner's complaint, "if statements for micro conditions everywhere", comes from five structural causes.
Each one is a missing type:

| # | Missing type | Symptom in code | Representative sites |
|---|---|---|---|
| 1 | **Condition** (one AST, one evaluator) | 7 condition structs and about 10 evaluators, each with its own all/any semantics, places, globs and fact test | `activate.rs:19`, `when.rs:11`, `place.rs:258`, `forge-check/facts.rs:68`, `offers/mod.rs:443`, `signals.rs:271/295`, `adapter.rs:498`, `mcp.rs:115`, `ecosystem.rs:476` (`Test`), `roles.rs:528` |
| 2 | **Unit** (root/package, with its project root) and **Where** (`Repo \| Units(..)`) | `Option<Vec<String>>` used as a tri-state, `detect_pack` re-run on every query, a global `PLACES` cache, workspaces recomputed from `git ls-files` in the checker | `place.rs:212-283`, `facts.rs:467-488`, `engine.rs:294`, `keys.rs:52`, `context.rs:69-77` |
| 3 | **EvalTime** (`Plan` vs `Run`) on facts and conditions | Rule `when` has plan-time `deps` and run-time `facts` in one struct; context `when.facts` is judged at plan time on the same facts, some of which read `DATABASE_URL` | `model.rs:627-644`, `place.rs:258`, `forge-check/facts.rs:1-4`, `packs/sql/ecosystem.yaml:18-34`, `signals.rs:317` |
| 4 | **Catalog** (validated, ids interned, provenance typed) separate from the wire DTO | `Pack`/`Rule` carry loader-added fields (`dir`, `parent`, `children`, `rules`, `pack`, `origin`, `source`, `file`, `hash`). Ids are `String`, and the pack is derived with `rsplit_once('/')`. Validation is split across file load, set load, build.rs, unit tests and run time. 57 files outside forge-packs import `forge_packs::model::*` | `model.rs:423-488`, `loader.rs:142/221/245/286`, `lib.rs:122-135`, `validate.rs:96-260` |
| 5 | **Typed code registry** (`CodeRef<K>`) | 10 string-keyed registries built by 3 mechanisms. A rule binds to an extension by a substring scan for `forge_<name>` in a shell string. Coverage is checked by unit tests, not by types. A data file and a tool are allowed or refused at run time | `build.rs:461-615`, `extension.rs:55-140`, `forge-ecosystems/lib.rs:66-226`, `forge-extensions/lib.rs:157-249`, `support/mod.rs:34-73` |

Recent fix commits mostly patch the *consequences* of these gaps at one site, so the next site goes on
drifting (§2). The target model (§3) is a pipeline of typed stages:

```
PackSource (wire DTOs, serde+schemars, private to forge-packs)
   └─compile→ Catalog  (PackId/RuleId/FactId interned; Condition compiled; CodeRef resolved; every invariant checked)
ProjectFacts (Units, RepoFiles, ResolvedRoles, Repo-time facts)  ← read once per run, per repo
   └─evaluate(Catalog.conditions, EvalTime::Plan)→ Activation  (per pack: Where + Cause; per item: Gate{Holds|Deferred(residual)|Fails(Verdict)})
Run time: Gate::Deferred(residual) evaluated with EvalTime::Run on MachineFacts → Verdict
forge status / explain render Verdict trees (no parallel "why" code)
```

---

## 1. The concepts as the code represents them today

### 1.1 PACK: loading, wire vs model, identity, provenance

**Representation**
- `model::Pack` (`model.rs:423-488`) is the serde/schemars DTO for `pack.yaml` **and** the loaded model.
  Fields added by the loader live in the same struct under `#[schemars(skip)]`: `dir`, `parent`,
  `children`, `init_dir`, `rules`, `capabilities`, `offers`, `source`. The reason is the cache:
  `Loaded` derives `Serialize/Deserialize` (`loader.rs:31-46`) and is cached as-is. So the wire type
  cannot be changed without changing the cache format and the domain type with it.
- `model::Rule` follows the same pattern: `file`, `hash`, `origin`, `pack` are loader-filled (`model.rs:585-598`).
  `rule.pack` is **derived by string-splitting the id** (`loader.rs:142-146`; the same is copied for
  capabilities `:221`, offers `:245`, roles `:286`). For a local rule outside any pack, `pack` is a string
  that names no pack (`"nowhere"`), and every consumer must remember to check `packs.contains_key(&r.pack)`
  (`lib.rs:700-703`, `lib.rs:749-751`, `extension.rs:122`).
- Identity: every id is a `String`. Pack ids are validated by regex in the schema. Rule ids are checked
  against the path with `format!("{id}/{name}")` three times (`loader.rs:462, 482, 503`).
- Provenance comes from **two overlapping enums**: `Origin {Pack, Local}` for rules, capabilities and offers, and
  `PackSource {Builtin, Local}` for packs (`model.rs:160-168`). A role has both (`loader.rs:281-284`).
  The combination "a rule of a local pack" cannot be expressed, so `offer_file` rebuilds it from a path
  prefix: `Origin::Pack if o.file.starts_with(LOCAL_PACKS_DIR)` (`lib.rs:131`).
- The path shown to users is computed with a `match p.source { Builtin => format!("packs/{..}"), Local => .. }`
  in at least 6 places (`lib.rs:303 pack_file_shown`, `lib.rs:410`, `lib.rs:507`, `lib.rs:546`,
  `lib.rs:567`, `loader.rs:347 role_shown`).
- Overrides: "a local item with the same id replaces the pack's; a local item of an inactive pack is
  dropped with a warning; a local item of no pack is always kept" is written three times, in
  `select_rules` (`lib.rs:691`), `select_capabilities` (`:727`) and `select_offers` (`:769`).
- User vs project level: `Level` is re-branched on **96 times** outside tests (forge-cli/project/mod.rs 16,
  forge-render/changes.rs 14, plan.rs 13, status.rs 11, apply.rs 11, …). In forge-detect and
  render it pairs with `facts: Option<&ProjectFacts>`, so "user level" and "no facts" are two
  encodings of one state (`place.rs:168-180`, `when.rs:15-18`, `activate.rs:74-87`).

**Where validation happens (five stages)**
1. Per file at load: schema, then serde, then `validate::*` (`loader.rs:94-114`, `:127-131`).
2. Per file, **only when bundled**: facts vocabulary and ecosystem ids (`loader.rs:89-92 builtin_vocab`,
   `:132-135`, `:507-513`). Local packs are checked later against repository data (`lib.rs:422 check_local_facts`).
3. Per set: `check_requires`, `check_local_facts`, `check_audited`, `check_switch_offs`,
   `check_extensions`, `set_lints` (`lib.rs:271-580`).
4. At build time: extension ↔ rule binding by `forge_<name>` substring (`build.rs:461-470, 584-602`),
   ecosystem code kinds (`build.rs:634-705`).
5. In unit tests only: "every declaration has its code" (`forge-ecosystems/lib.rs:252-279`,
   `forge-extensions/lib.rs:238-248`) and "every sandbox value has its code" (`forge-ecosystems/lib.rs:226-240`).
6. At run time: an extension reading undeclared data or running an undeclared tool gets a note
   (`forge-extensions/support/mod.rs:34-73`).

`validate.rs:188-218` finds the ecosystem ids an item names by **serialising it to JSON and walking for
keys named `ecosystem` or `library_any`**, because the domain has no typed `EcosystemId` reference
to collect.

`validate.rs:305` special-cases a specific extension: `Target::Check(c) => c.run.trim() == "forge_test_edits"`.

### 1.2 CONDITION: the dialects and their evaluators

| Dialect (type) | Combinator | Atoms | Evaluated in | Places semantics | Fact test |
|---|---|---|---|---|---|
| `PackDetect` (`model.rs:210`) | **any** | files, deps, library, always, sources, content, yaml_keys, facts | `activate.rs:19 detect_pack` | per unit (root, each workspace), any unit | inline `want.iter().any(==)` (`activate.rs:33-37`); any-of over facts |
| `ContextWhen` (`model.rs:293`) | **all**, except `packs` = any and `files` = any | deps, files, facts, packs | `when.rs:11 when_holds` (via `Site::holds` `when.rs:49`) | the pack's places (`places_of`), any unit | `facts_hold` (all-of) |
| Rule `When` (`model.rs:630`) | all | deps (**plan**), facts (**run**), note | deps: `place.rs:258 rule_dirs`; facts: `forge-check/facts.rs:68 unmet`; reason text: `forge-render/rules.rs:160-176`, `status.rs:40 gated_here`, `checker.rs:1481` | deps: per unit; facts: per `dirs` at run time | its own loop with `Unmet` (`forge-check/facts.rs:89-100`) |
| `OfferWhen` (`offer.rs:151`) | all, with any inside rules/packs/exists_any/roles | rules, packs, facts, exists, exists_any, absent, roles, lacks, pins, services, after | `forge-cli/project/offers/mod.rs:443` | **root only** | `facts_hold` on `f.root` |
| Ecosystem signal `Signal{facts, any: [Cond]}` + `Cond` (`ecosystem.rs:341`) | any | file+toml/json/yaml+is, regex, files, declares, pin+version, **env** | `signals.rs:271 signal`, `:295 cond` | `in: [package, root]` (`At`) | `facts_hold` on earlier facts |
| Library `Test` (`ecosystem.rs:476`) | **all/any/not, nested** | key, is, equals, nonempty, item_matches, files, published | `facts.rs` (`read_dir_facts`, library) | one place | n/a |
| Adapter `SessionPath` (`adapter.rs:491`) | all | facts | `adapter.rs:498 holds`, a **second facts test** | root facts (`forge-hooks/rules.rs:442`) | own loop |
| `VersionIf`/`Majors` (`mcp.rs:115`, `types_engine.rs:130`) | n/a | package major in [min,max], absent | `mcp.rs:422`, `forge-cli/mcp.rs:513`, `forge-engine/types.rs:166` | root | n/a |
| `AstGrepTarget.needs` (`model.rs:841`) | all | deps without version | `place.rs:293 missing_needs` | rule's dirs | n/a |
| `CheckTarget.when_changed` | any | globs over changed files | checker | change | n/a |
| Role part `when`/`unless` (`model.rs:1695-1700`) | any | "value read non-empty" / "key present" | `forge-detect/roles.rs:528, 551` | role source | n/a |
| `RoleSource` (`model.rs:1742`) | first found | file, exists, ini, toml, json, yaml, text, regex | `forge-detect/roles.rs` | the tool config | n/a; a **third** file-probe language next to `Cond` and `ToolConfig.places` (`place.rs:50-76`) |
| `mcp.languages(pack_active, has_files, major)` (`forge-render/plan.rs:300-304`) | closure-driven | packs, files (root), package major | `forge-packs/mcp.rs` | root | n/a |

That is **about 12 condition shapes and 10+ evaluators**. Concrete drift between them:

- *any vs all*: `facts_any` in `PackDetect` holds if **one** fact matches (`activate.rs:33`), while `facts` everywhere
  else needs **all** of them (`model.rs:616 facts_hold`). Both are written `facts: {name: values}` in YAML.
- *Glob semantics*: detection and `ContextWhen.files` filter through `facts::reaches` (hidden/vendored dirs are
  not reached; `facts.rs:631-650`). `OfferWhen.exists*` uses `base.join(f).is_file()` (`offers/mod.rs:449-451`),
  `Cond.files` uses `glob_match` over own files without `reaches` (`signals.rs:326-333`), and roles use
  `glob_to_regex` over `git ls-files` (`status.rs:60-90`, `offers/mod.rs:417`). Commit 373717ad added `reaches`
  to two of these sites and left the others alone.
- *Places*: activation looks at any unit; context items look at the pack's units (`when.rs:38`), but
  `render_rules_files` **recomputes** those units with a different fallback (`context.rs:69-77`: `places:
  None` → *every* unit, while `Site::places_of` → root only). Offers look at the root only. Rule facts look at `dirs`
  or the root (`forge-check/facts.rs:83-87`).
- *Fact sources*: plan-time facts come from `read_project_facts` (the repository's ecosystem data, own files listed).
  `facts_of` (`signals.rs:392`) uses **built-in data only and an empty own-files list**. It is called at
  run time by `forge-check/tools.rs:147` (which launcher runs a tool) and `forge-check/builtins/files.rs:329`
  (`{lock[js.pm].exec}` templates). With `own = &[]`, a `Cond.files` atom never holds (`signals.rs:326`
  iterates `self.own()` = `Given(&[])`), so `packs/python/pip/ecosystem.yaml:8` (`python.pm = pip` from
  `requirements*.txt`) **cannot fire there**. The same fact can have different values at plan time and at check
  time. This is the kind of inconsistency that only a single `FactSource` prevents. It is a reading of the code,
  not a reproduced bug: worth a test.
- *Reasons*: activation stores a free-form `why: String` (`activate.rs:13-16`). Capabilities say
  `"its when does not hold in this repository"` (`forge-render/capabilities.rs:51`). Version gates rebuild a "needs"
  string from `when.deps` (`forge-render/rules.rs:160-176`), not from what was evaluated. Run-time gates report
  the first `Unmet` (`forge-check/facts.rs:89-100`). None of these reasons comes from the evaluation that
  made the decision.

### 1.3 PROJECT FACTS: units, workspaces, files, roles, languages

**Representation**
- `ProjectFacts { root: DepFacts, workspaces: Vec<DepFacts> }` (`facts.rs:47-51`). A `DepFacts` has `dir: String`
  (`""` = root), `deps: BTreeMap<Ecosystem, Deps>`, `facts: BTreeMap<String,String>`, `files: Vec<String>`, and
  a `RefCell<HashMap<String,bool>>` memo keyed by `format!("f\0{glob}")` strings (`facts.rs:61-69, 80-129`).
- A unit's **project root** (the workspace declaration that owns it, needed for `in: root` and locks) is not part of
  `DepFacts`. It is stored in a **process-global** `static PLACES: Mutex<HashMap<PathBuf, Vec<Place>>>`
  (`facts.rs:467`), written by `read_project_facts` (`facts.rs:186-189`) and read back by `project_root`
  (`facts.rs:472-488`), which `DirCtx::new` calls (`signals.rs:59-63`). Commit fd8e3baa added this so a
  `DirCtx` could find its root without being given a Unit.
- Workspaces are recomputed outside detection: `forge-check/engine.rs:294` and `forge-check/builtins/keys.rs:52`
  call `workspace_dirs(root, &list_repo_files(root))` with **built-in data only** (`facts.rs:368`), ignoring
  local `ecosystem.yaml`.
- `read_project_facts` is called from 7 places (plan `forge-cli/project/mod.rs:195`, hooks `rules.rs:541`,
  offers `offers/mod.rs:397`, checker `select.rs:36`, guard examples `examples.rs:60`, an extension `condor.rs:371`,
  plus tests). `ecosystem::of(repo)` is reloaded in each fact path (`facts.rs:179`, `forge-check/facts.rs:44`,
  `offers/mod.rs:467`).
- The answer to "which units does this pack apply to" is recomputed on each call, re-running `detect_pack` per unit:
  `pack_dirs` (`place.rs:212`), `pack_places` (`place.rs:235`), `places_of` (`when.rs:38`), and indirectly
  `rule_dirs`/`check_place`/`missing_needs`. `pack_dirs` decides by **comparing the activation reason string**:
  `self.active.why(id) != Some("detected")` (`place.rs:216`).
- `Option<Vec<String>>` is used as a tri-state: `None` = the whole repository, `Some(v)` = these packages,
  `Some([])` = nowhere (`place.rs:208-211, 256-257, 286-290`). `CheckPlace.dirs: None` means the root.
  Callers must remember which meaning applies (`forge-check/facts.rs:83-87` turns `Some([])` into the root).

**Plan time vs run time**
- `lib.rs:1` of forge-detect says facts come "from its content only (never from machine state)". But
  `Cond.env` reads `std::env::var` (`signals.rs:317-324`), and `read_project_facts` computes **every** declared
  fact, `db.url`/`db.host` included (`signals.rs:252-268`). So a context item `when: {facts: {db.url: postgresql}}`
  or a pack `detect.facts_any: {db.host: local}` is accepted by validation (`validate.rs:235-258` checks names and
  values only) and would bake this machine's `DATABASE_URL` into committed rules files or activation. The design
  intent ("rules gate on facts as they run", commit 9d1a233b) exists only as a doc comment on rule `When`.

**File roles**: "which files have role X" is answered from four different role definitions:
1. Effective roles (packs + forge.yaml + tool configs) → `plan.role_globs` (`forge-detect/roles.rs:680 resolve_roles`),
   read by offers (`offers/mod.rs:417`) and status (`status.rs:60`).
2. `forge-check/scope.rs:92 Roles::defaults()`: **built-in** roles only, plus forge.yaml (`with_config`). Local pack
   roles and tool-config-derived patterns are left out.
3. `forge-hooks/rules.rs:372-381`: `default_patterns(&set.roles)`, with packs but without forge.yaml or tool configs.
4. `facts.rs:615-618, 654-660`: `VENDORED`, `NON_SOURCES`, `GENERATED` as **process statics from built-in roles**.
   A project that extends `vendored` in forge.yaml is not honoured by `reaches`.
- Engine-known role names are string constants spread across crates: `"test-files"` twice
  (`forge-check/checker.rs:313`, `forge-extensions/support/mod.rs:31`), `"prose"` (`scope.rs:363`, `lint.rs:643`),
  `"env-files"` (`roles.rs:197`), `"vendored"`, `"non-sources"`, `"generated-sources"` (`facts.rs`). Plus
  hard-coded `.forge`/`.claude`/`.git` (`facts.rs:667-674`) and the `_outside` mirror (`facts.rs:632-639`).

**Languages**: `languages/*.yaml` are validated at load and the result discarded (`loader.rs:575-600`). Rules
read the **build-time index** (`language.rs:187`), so local packs are refused (`loader.rs:583`).
`GRAMMARS` (`language.rs:20`) and the ast-grep mapping `"python" => SupportLang::Python`
(`forge-check/astgrep.rs:22-23`) are engine tables keyed by language strings.

### 1.4 ACTIVATION

- `active_packs` (`activate.rs:67-192`) is a fixed point over `IndexMap<String, String>` (id → reason).
  It has two passes with different reason vocabularies ("forge.yaml", "parent of X", "detected", "required by X",
  then removed: "removed in forge.yaml", "parent X is not active", "requires removed pack X"). Its output
  `Activation { packs: Vec<PackStatus{id, why: String}>, removed, warnings }` records **neither where** the pack is
  active **nor what made detection hold**.
- `is_active` is a linear scan (`activate.rs:55-57`), called inside `when_holds` for every item.
- `Level::User` takes an early return that activates every user pack (`activate.rs:74-87`).
- Per-item activation (rule, norm, capability, offer) is decided in separate places with separate
  "not active" outputs: `select_rules`+`rule_dirs`+`gated_out` (rules), `render_rules_files` (norms),
  `select_capabilities`+`site.holds` (capabilities), `offers::holds` (offers), `extension::outside_inactive`
  (local rules calling extensions, `forge-render/rules.rs` after ff818de3).

### 1.5 The pack ↔ code boundary

| Registry | Declared in | Built by | Keyed by | Checked |
|---|---|---|---|---|
| Extensions (check builtins) | `pack.yaml extensions:` | `build.rs:495` → `for_each_extension!` → `forge-extensions/lib.rs:157 TABLE` | `&str` name, `stringify!` | build.rs (rule lists vs substring), unit test |
| Rule → extension binding | **substring `forge_<name>` in `check.run`** | `build.rs:461-470`, `extension.rs:55 called` | string | build.rs + `extension::check_rule` at load |
| forms, locks, prepare, types, modules, names | `ecosystem.yaml ecosystems.<id>.code.<kind>` | `build.rs:620-705` → 6 macros → `forge-ecosystems/lib.rs:66-110` | `kind: &'static str`, name | unit test `every_declaration_has_its_code` with `match c.kind { "forms" => .., _ => prepare }` (`lib.rs:262-270`) |
| offer actions, offer services | `pack.yaml offer_code:` | `build.rs:713-770` | name | build |
| sandbox values | builtin data `sandbox_values` | **hand-written** `const VALUES` (`forge-ecosystems/lib.rs:220`) | name | unit test |
| machinery (engine builtins) | `machinery.rs` list | hand | name | unit test (`extension.rs:173-183`) |
| adapters / provision / commands / languages / data files | pack files | `build.rs:91-460` | tool name | build |

Run-time capability checks stand in for types: `Options.ext: Option<&'static BuiltinExtension>` is set per call
(`forge-extensions/lib.rs:174-183`), and `data_of`/`allowed` return an error string when the extension reaches
outside its declaration (`support/mod.rs:34-73`). `forge_ecosystems::names_of(eco)` reads **built-in** ecosystem
data (`lib.rs:189-191`) and is used by offers (`offers/mod.rs:459`), so a local ecosystem's naming rule is ignored there.

---

## 2. History: what the fix commits compensated for

Fourteen commits from the last two months touching these crates, classified:

| Commit | What it fixed | Compensated for | Class |
|---|---|---|---|
| **373717ad** Detection: wildcards never step into hidden or environment directories | `compose-ports.yaml` in `.forge/rules` activated docker | No `RepoFiles` type with one glob semantics. `reaches` added to `has_files`, `contains`, `sources`, `when.rs`, but not to offers, signals' `files`, or roles | **decision in N places**: one patched, the others still drift |
| **fd8e3baa** Projects below the root are found | Polar: no TypeScript seen | No `Unit{project_root}`. Added a global `PLACES` cache and made `DirCtx::new` query it | **missing type, replaced by a global** |
| **b0678ae9** Types engine finds the package in workspace packages | TS installed only in `clients/apps/web` | The checker had no unit model, so it recomputed `workspace_dirs` from `git ls-files` with built-in data (`engine.rs:294`) | **decision in wrong place**, plan-time facts not reaching run time |
| **283b8810** TypeScript is the installed package its manifest names, aliased or not | alias `npm:typescript@7` | Dependency identity (declared name vs installed package) is not a type, so it was patched in `forge-engine/types.rs` (+141 lines) | **missing type** (`Dependency{declared, resolves_to}`) |
| **26fefc54** Conditions: one facts test (`facts_hold`) | offers' `files` meant "exists", elsewhere "glob" | Each `when` struct had its own fact test. The fix shared one helper but kept 5 structs. `SessionPath::holds` (`adapter.rs:498`) and `forge-check/facts.rs:89` still have their own | **edge cases factored into a helper instead of one type** |
| **9d1a233b** Facts gates: rules gate on facts as they run | `db.url` must not be baked into the plan | Added `When.facts` judged at run time next to `When.deps` judged at plan time in the same struct, and `env:` to signals. No `EvalTime`, so context/detect facts can still read env | **plan-time vs run-time confusion**; an illegal state stays representable |
| **ff818de3** Local rules outside a pack call extensions | `nowhere/x` rule refused | `rule.pack: String` may name no pack. Added `if source == Local && !packs.contains_key(&rule.pack) { continue }` (`extension.rs:122`) and a planning-time check | **missing type** (`RuleOwner::{Pack, Project}`) |
| **99962444** A helper's runtime word is not a tool | `forge_helper python x.py` counted python as needed | Tools a check needs are found by regex over shell strings. Fixed with another regex (`HELPER_RUNTIME`) | **structure encoded in strings** (no typed command / code ref) |
| **1ec13d93** A guard check takes its own decision | `package-add` + `deny` would forbid every addition | `GuardTarget{check, decision}` let any pair be written. Fixed with a load-time check (`validate.rs`) and `GuardCheck::decision()` | **illegal state representable** (decision should come from the check, not be a field) |
| **0f42b7ee / 3fd8febc** Outside files get advice; `scope.paths` anchors at the repo | rules firing on `/tmp` files | No path kind (`RepoPath` vs `OutsidePath`). `_outside/` prefix checks in `reaches` (`facts.rs:632`) and `scope.rs` | **missing type** |
| **cb8d4666** An installed package's version is detection's | the render layer needed it | Moved a function between crates | **decision in wrong place** |
| **c76c43d0** Built-in ecosystem data is checked by tests, not by each process | start-up cost | Validation moved to tests because the loader re-validates every process. A Catalog compiled at build time (or cached compiled) makes this a non-question | **validation not at a single load boundary** |
| **89d8fb95** A switch_off's key path can come from its expects' groups | oxlint diagnostic names | Name → key mapping grows special modes | data-shape extension, acceptable |
| **0589768f** forge.yaml: an empty file and an emptied key say nothing | schema error on `packs:` with nothing | `Option<Option<..>>` semantics on `ProjectConfig`: null vs absent | **wire/domain conflation** (normalise in the DTO→domain step) |

The pattern: **each fix adds a check at the site where the symptom showed** (a new `if`, a new regex, a new
global, a moved function). The underlying gap stays, so the next symptom shows up at a sibling site.
This is what the owner describes.

---

## 3. Target domain model

Principles:
- **Parse, don't validate.** Wire DTOs exist only inside `forge-packs::wire`. Everything else sees compiled types
  whose constructors enforce the invariants, so consumers never check them again.
- **One decision, one function, one output type that carries its reason.**
- **Time is a type.** A fact that can read the machine is `Machine`, and the compiler of a condition refuses it where
  the site is `Plan`.
- **Where is a type.** No `Option<Vec<String>>` for places.
- **Engine knows kinds, never names.** Specific packs, tools, languages and roles are reached through typed handles
  declared in data (a pack registers code; the engine registers *kinds*).

### 3.1 Identity and provenance

```rust
// forge-packs::id: interned, Copy, cheap to compare/hash; Display gives the path form.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd)] pub struct PackId(u32);
#[derive(Copy, Clone, Eq, PartialEq, Hash, Ord, PartialOrd)] pub struct RuleId(u32);
#[derive(Copy, Clone, Eq, PartialEq, Hash)] pub struct FactId(u16);
#[derive(Copy, Clone, Eq, PartialEq, Hash)] pub struct RoleId(u16);
#[derive(Copy, Clone, Eq, PartialEq, Hash)] pub struct EcosystemId(u8);
#[derive(Copy, Clone, Eq, PartialEq, Hash)] pub struct ToolId(u16);

/// Where a definition came from. Replaces Origin + PackSource + `file.starts_with(LOCAL_PACKS_DIR)`.
#[derive(Copy, Clone, Eq, PartialEq)]
pub enum Source { Bundled, Project /* .forge/ */, Personal /* .forge/local/ */ }

/// A file of a definition: knows how to display itself and read siblings (templates, tables).
pub struct SourceFile { source: Source, rel: Utf8PathBuf }
impl SourceFile {
    pub fn shown(&self) -> String;                 // the one place for "packs/…" vs ".forge/packs/…"
    pub fn sibling(&self, name: &str) -> SourceFile;
    pub fn read(&self, repo: &Path) -> Option<Cow<'static, [u8]>>; // embedded or disk, by `source`
}

/// Who owns a rule/capability/offer. Replaces `pack: String` derived by rsplit_once.
pub enum Owner { Pack(PackId), Project /* a standalone .forge/rules/x.yaml */ }
```

### 3.2 Catalog: the validated, resolved pack set

```rust
pub struct Catalog {
    packs: IdVec<PackId, Pack>,
    rules: IdVec<RuleId, Rule>,          // compiled rules (targets typed elsewhere: Design A)
    norms: Vec<Norm>,
    capabilities: IdVec<CapId, Capability>,
    offers: IdVec<OfferId, Offer>,
    roles: IdVec<RoleId, RoleDef>,
    facts: IdVec<FactId, FactDecl>,      // from all ecosystem.yaml, with their EvalTime
    ecosystems: IdVec<EcosystemId, EcosystemDecl>,
    code: CodeIndex,                      // resolved CodeRef<K> per pack (§3.7)
    names: Interner,                      // id <-> path strings
}

pub struct Pack {
    pub id: PackId,
    pub file: SourceFile,
    pub description: String,
    pub level: Level,                     // invariant: == parent's level
    pub parent: Option<PackId>,
    pub requires: Vec<PackId>,            // invariant: resolved, acyclic
    pub activation: Activation,           // see below: never Option + Level check
    pub tool_off: Vec<ToolOff>,
    pub settings: Vec<SettingDecl>,
}

pub enum Activation {
    /// user level: active in every repository of the person
    Always,
    /// project level: judged per unit at plan time; the compiler guarantees `cond.time() == Plan`
    When(Condition<Plan>),
}

pub struct Norm   { pub pack: PackId, pub key: Option<NormKey>, pub text: String, pub when: Condition<Plan> }
pub struct Rule   { pub id: RuleId, pub owner: Owner, pub file: SourceFile, pub hash: Hash,
                    pub gate: Condition<Run> /* Plan ⊂ Run: see §3.3 */, pub skip_note: Option<String>, /* … */ }
pub struct Capability { pub owner: Owner, pub when: Condition<Plan>, /* … */ }
pub struct Offer  { pub owner: Owner, pub when: Condition<Plan>, pub steps: Vec<Step> }
```

`Catalog::compile(sources: &[PackSource], ecosystem: &EcosystemSource) -> Result<Catalog, Vec<LoadError>>` is the
**only** place invariants are checked. Invariants enforced there (and therefore never re-checked downstream):

1. Every id is unique; a project pack does not reuse a bundled id; rule/cap/offer ids equal `<pack>/<file stem>`
   (or `Owner::Project`). Identity comes from the path (audit-2 §5.1), so the "must equal" checks go away.
2. `requires` and every `Condition::Pack/Rule/Role/Fact/Ecosystem` reference resolves to an interned id.
   This replaces `check_requires`, the `named_ecosystems` JSON walk, `check_facts`×5 and the capability
   `when.packs` check (`lib.rs:271, 341-354`).
3. **Time:** a `Condition<Plan>` contains no `Machine` atom (`Env`, or a `Fact` whose declaration is
   `Machine`). Fact time is *derived*: a fact is `Machine` if any of its signals uses `env`, or reads a
   git-ignored file such as `.env`, which a signal declares with `machine: true`.
4. Level coherence: user-level packs have `Activation::Always` and no project-only items.
5. Code references: every `CodeRef<K>` resolves to a registered function of kind `K`, and the referencing
   pack is in `active_with(code.pack)` (the rule of `extension.rs:108`, now on `PackId`s).
6. Data references: every `DataRef<T>` an extension declares deserialises as `T` (the schema is generated from `T`).
7. Engine roles exist (§3.6) and every `@role` resolves.
8. Overrides resolved once: `Catalog::effective_rules(project overrides)` implements the one replacement rule that
   `select_rules/_capabilities/_offers` copy today.

The cache stores the compiled `Catalog` (bincode with `IdVec`s), keyed by the build id plus local file hashes,
so the wire types no longer need to serialise loader fields.

### 3.3 Condition: one AST, one evaluator, typed by time

```rust
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub enum EvalTime { Plan = 0, Run = 1 }

/// Marker types so a site's allowed time is in its type: Condition<Plan> cannot hold Run atoms.
pub trait Time { const MAX: EvalTime; }
pub enum Plan {} impl Time for Plan { const MAX: EvalTime = EvalTime::Plan; }
pub enum Run  {} impl Time for Run  { const MAX: EvalTime = EvalTime::Run;  }

pub struct Condition<T: Time> { root: Node, _t: PhantomData<T> }

enum Node {
    True,
    All(Vec<Node>),
    Any(Vec<Node>),
    Not(Box<Node>),
    Atom(AtomId),          // index into the catalog's atom table: shared, memoised per unit
}

/// Every leaf a condition can test. One enum: no struct-of-Options with implicit precedence.
pub enum Atom {
    // ---- repository content (Plan), judged per Unit
    Files(GlobSet),                                     // through RepoFiles: one glob semantics
    Sources(GlobSet),                                   // Files minus non-source roles
    Content { files: GlobSet, line: Regex },
    YamlKeys(Vec<String>),
    Dep(DepReq),                                        // { eco: EcosystemId, name: PkgName, range: Option<VersionReq> }
    Library(EcosystemId),
    Key { file: RelPath, at: At, format: Format, key: KeyPath, is: Option<Kind>, equals: Option<Value> },
    Pin { manager: String, range: Option<VersionReq> },
    Declares(DepSourceId),
    Fact { fact: FactId, any_of: SmallVec<[FactValue; 2]> },   // time = fact's declared time
    // ---- plan state (Plan), judged on the Activation being computed
    PackActive(PackId),
    RuleActive(RuleId),
    RoleHasFiles(RoleId),
    // ---- machine (Run)
    Env { var: String, matches: Option<Regex> },
    // ---- offer-run state (Plan, offer sites only: the compiler restricts by Site, §3.3.2)
    StepMade(StepId),
}

impl Atom {
    fn time(&self, cat: &Catalog) -> EvalTime {
        match self {
            Atom::Env { .. } => EvalTime::Run,
            Atom::Fact { fact, .. } => cat.facts[*fact].time,
            _ => EvalTime::Plan,
        }
    }
}
```

What this absorbs: `PackDetect` (= `Any[..]`), `ContextWhen` (= `All[Any(files), deps…, facts…, Any(packs)]`), rule
`When` (deps + facts + note → `gate` + `skip_note`), `OfferWhen` (`exists` = `Files` with a literal path,
`absent` = `Not(Files)`, `lacks` = `Not(Dep)`, `pins` = `Pin`, `services` = an offer-code atom, `after` = `StepMade`),
signal `Cond` (`Key`/`Pin`/`Declares`/`Env`/`Files`+`Content`), library `Test` (`All/Any/Not` + `Key`),
`SessionPath` (`All[Fact…]`), `VersionIf` (`Dep` with a range), ast-grep `needs` (`All[Dep…]`).
YAML stays as audit-2 §5.2 proposes. The point here is that the Rust side becomes **one** `Node` and **one** `Atom`.

#### 3.3.1 The one evaluator, with three-valued results and reasons

```rust
pub enum Truth { True, False, Unknown }   // Unknown = the atom's time is later than the evaluation's

/// The evaluation tree is the explanation: `forge explain` renders it, nothing recomputes "why".
pub struct Verdict { pub truth: Truth, pub why: Why }
pub enum Why {
    Atom   { atom: AtomId, unit: UnitId, seen: Observed },   // "python.pm = poetry at services/api"
    All    (Vec<Why>),   // for False: only the failing children are kept
    Any    (Vec<Why>),   // for True: the first holding child is kept
    Not    (Box<Why>),
    Deferred(AtomId),    // Unknown at this time
}
pub enum Observed {
    File(RepoPath), NoFile, Dep { version: Version }, NoDep,
    Fact(FactValue), Key(Value), NoKey, Pin { version: Version }, Env(Option<String>) /* redacted */, Pack(Cause),
}

pub trait FactSource {
    /// The one place an atom touches the world. Implementations: ProjectFacts (Plan), MachineFacts (Run, wraps ProjectFacts).
    fn atom(&self, atom: &Atom, unit: UnitId) -> (Truth, Observed);
    fn time(&self) -> EvalTime;
}

pub fn eval<T: Time>(c: &Condition<T>, at: &Where, src: &dyn FactSource) -> Verdict {
    // Any unit of `at` in which the whole condition holds (the "one unit" semantics everywhere).
    // Kleene logic: All = min, Any = max, Not swaps True/False and keeps Unknown.
    // An atom whose time > src.time() yields Unknown + Why::Deferred without touching the world.
}

/// Plan-time partial evaluation: what is left to judge at run time.
pub fn residual<T: Time>(c: &Condition<T>, at: &Where, src: &dyn FactSource) -> Gate {
    match eval(c, at, src).truth {
        Truth::True  => Gate::Holds,
        Truth::False => Gate::Fails(verdict),
        Truth::Unknown => Gate::Deferred(simplify(c, known_atoms)),  // stored in plan + lock
    }
}
pub enum Gate { Holds, Deferred(Condition<Run>), Fails(Verdict) }
```

Results:
- The `Unmet` path (`forge-check/facts.rs`), `gated_out` (`place.rs:286`), the "needs" string
  (`forge-render/rules.rs:160`), `gated_here` (`status.rs:40`) and the capability "its when does not hold" string
  all become `Gate::Fails(verdict)` or a run-time `eval(residual, …)`, rendered by **one** `Why` formatter.
- `when.note` becomes the rule's `skip_note`, shown when a `Deferred` gate turns out `False` at run time.
  The validation "note needs facts" (`validate.rs:327-333`) becomes "note needs a gate with a Run atom",
  checked by the compiler.

#### 3.3.2 Site restrictions

Each site that holds a condition declares what it may use, as data in the compiler:

```rust
pub struct Site { pub name: &'static str, pub time: EvalTime, pub atoms: AtomKinds /* bitset */ }
pub const PACK_ACTIVATION: Site = Site { name: "pack when", time: Plan, atoms: REPO | FACTS };   // no PackActive (fixed point), no StepMade
pub const NORM:            Site = Site { name: "norm when", time: Plan, atoms: REPO | FACTS | PACKS };
pub const RULE_GATE:       Site = Site { name: "rule when", time: Run,  atoms: REPO | FACTS | ENV };
pub const OFFER:           Site = Site { name: "offer when", time: Plan, atoms: REPO | FACTS | PACKS | RULES | ROLES | STEPS };
pub const SIGNAL:          Site = Site { name: "signal",    time: Run,  atoms: REPO | ENV | EARLIER_FACTS };
```

"Rule `when` cannot say `files`" (audit-2 §2.6) is then one line of data, not a missing struct field. The error
message comes from `Site::name`.

### 3.4 ProjectFacts: Units, RepoFiles, roles, facts by time

```rust
pub struct ProjectFacts {
    pub repo: RepoRoot,
    pub files: RepoFiles,                 // git ls-files once; ONE glob semantics (reaches + roles' vendored)
    pub units: IdVec<UnitId, Unit>,       // index 0 = root
    pub roles: ResolvedRoles,             // effective patterns: packs + .forge/roles + forge.yaml + tool configs
    eco: Arc<EcosystemData>,              // repository's (bundled + project), loaded once
    memo: AtomMemo,                       // (AtomId, UnitId) -> (Truth, Observed)
}

pub struct Unit {
    pub id: UnitId,
    pub dir: RelDir,                      // "" for root, never compared to "" by callers
    pub kind: UnitKind,
    pub deps: DepTable,                   // by EcosystemId, names normalised by the ecosystem's Names code
    pub library: EcoSet,
    pub facts: FactTable,                 // ONLY Plan-time facts; Machine facts are computed by MachineFacts
    pub files: FileRange,                 // slice of RepoFiles owned by this unit
}
pub enum UnitKind { Root, Package { project_root: UnitId } }   // replaces the global PLACES + project_root()

/// Where something applies. Replaces Option<Vec<String>> (None=repo, Some([])=nowhere).
pub enum Where { Repo, Units(NonEmpty<UnitId>) }
// "nowhere" is not a Where: an item that applies nowhere is not active, and has a Verdict saying why.

pub struct MachineFacts<'a> { project: &'a ProjectFacts, env: &'a dyn Env, memo: … }
impl FactSource for MachineFacts<'_> { fn time(&self) -> EvalTime { EvalTime::Run } … }
```

- `facts_of(dir, repo, &[])`, `workspace_dirs(..)`, `project_root(..)`, `DirCtx::listing` and `forge-check::facts::Facts`
  are removed. Run-time callers get a `MachineFacts` over the plan's `ProjectFacts` (deserialised from the plan, or
  re-read once per run), so a fact has the same value at plan time and at check time unless it is genuinely `Machine`.
- `RepoFiles::matching(&GlobSet) -> impl Iterator<Item=RepoPath>` is the only glob-over-repo function. Offers'
  `exists`, signals' `files`, `ContextWhen.files`, detection and role listing all use it. 373717ad then holds
  everywhere by construction.
- `ResolvedRoles` is computed once with the project's config and passed in. `forge-check/scope.rs Roles::defaults()`,
  the hooks' `default_patterns(&set.roles)` and the `VENDORED/NON_SOURCES/GENERATED` statics go away.

### 3.5 Activation: one fixed point, typed causes and places

```rust
pub struct ActivationSet {
    packs: IdMap<PackId, PackState>,
    pub warnings: Vec<ConfigWarning>,     // typed: UnknownPack(String), UserPackAdded(PackId), …
}
pub enum PackState {
    Active  { at: Where, cause: Cause },
    Removed { cause: RemovedCause },
    Inactive { verdict: Verdict },        // detection did not hold: the explanation, per unit
}
pub enum Cause {
    Detected(Verdict /* True, with the Why of the first unit that holds */),
    Added,                                // forge.yaml packs.add
    ParentOf(PackId),
    RequiredBy(PackId),
    UserLevel,
}
pub enum RemovedCause { InConfig, ParentRemoved(PackId), RequiresRemoved(PackId) }

impl ActivationSet {
    pub fn compute(cat: &Catalog, target: &Target, cfg: &ProjectConfig) -> ActivationSet;
    pub fn is_active(&self, p: PackId) -> bool;            // O(1)
    pub fn at(&self, p: PackId) -> Option<&Where>;          // replaces pack_dirs / pack_places / places_of
}

/// What a plan holds for every item: the single shape status/explain/render/check read.
pub struct Placed<T> { pub item: T, pub at: Where, pub gate: Gate }

pub enum Target<'a> { User, Project(&'a ProjectFacts) }    // replaces Level + Option<&ProjectFacts>
```

`Where` of a pack is computed once, in the fixed point: `Detected` → the units where its activation verdict holds
(or `Repo` when the root holds). `Added/ParentOf/RequiredBy` → `Repo`. Then:
- `pack_dirs` + `pack_places` + `places_of` + `context.rs:69-77` → `activation.at(pack)`.
- `rule_dirs` → `at(pack) ∩ units where gate is not False`. `gated_out` → `matches!(gate, Gate::Fails(_))`.
- `check_place` (`place.rs:324`) combines `Where` with the tool's `Where` (audited tool places become a `Where`
  computed by the same `ProjectFacts`).

### 3.6 Engine roles as a typed set

```rust
/// Roles the engine itself relies on. Declared once; the catalog compiler checks each exists in the bundled packs.
#[derive(Copy, Clone, strum::EnumIter, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum EngineRole { Vendored, NonSources, GeneratedSources, TestFiles, Prose, EnvFiles, Packaging }
impl ResolvedRoles { pub fn engine(&self, r: EngineRole) -> &GlobSet; pub fn get(&self, r: RoleId) -> &GlobSet; }
```

This removes the duplicate `TEST_FILES` constants and the role-name string literals in forge-check, forge-detect,
forge-packs and forge-extensions. It is "Forge is the engine" in typed form: the engine names a *slot*, the packs fill it.

### 3.7 The pack ↔ code boundary: one typed registry

```rust
/// A kind of pack code: its function type and the YAML key that declares it.
pub trait CodeKind: 'static { type Fn: Copy + 'static; const KEY: &'static str; }
pub enum Check {}         impl CodeKind for Check         { type Fn = fn(&Ext, &[String]) -> Report; const KEY: &str = "check"; }
pub enum Form {}          impl CodeKind for Form          { type Fn = FormFn;    const KEY: &str = "form"; }
pub enum LockReader {}    impl CodeKind for LockReader    { type Fn = LockFn;    const KEY: &str = "lock-reader"; }
pub enum Prepare {}       impl CodeKind for Prepare       { type Fn = PrepareFn; const KEY: &str = "prepare"; }
pub enum TypesCode {}     /* … */  pub enum ModulesCode {} /* … */ pub enum NamesCode {} /* … */
pub enum OfferAction {}   /* … */  pub enum OfferServices {} /* … */ pub enum SandboxValue {} /* … */

/// A resolved reference from data to code: carries the declaring pack for the "active with" rule.
#[derive(Copy, Clone)]
pub struct CodeRef<K: CodeKind> { pub name: &'static str, pub pack: PackId, f: K::Fn }
impl<K: CodeKind> CodeRef<K> { pub fn get(&self) -> K::Fn { self.f } }

/// What an extension declared it reads, as types, not names: checked at catalog compile, not at run time.
pub struct Declared { pub data: &'static [DataKey], pub tools: &'static [ToolId], pub roles: &'static [RoleId] }
pub struct DataKey { pub name: &'static str, pub check: fn(&Value) -> Result<(), String> }  // = serde_json::from_value::<T>
```

- build.rs emits **one** macro, `pack_code! { (Check, condor, python::condor::condor), (LockReader, "pnpm-lock",
  typescript::pnpm_lock), … }`, from one `code:` list per pack (audit-2 §5.4). Each implementing crate expands it into
  `static REGISTRY: Registry = …` with one `&[(name, K::Fn)]` per kind. A missing function is a compile error. The
  hand-written `VALUES` table and the `match c.kind { "forms" => … }` test go away.
- Rules reference code structurally (`enforce: [{check: condor, args: [...]}]`). The compiler resolves a
  `CodeRef<Check>`, so the `forge_<name>` substring scanning in `build.rs:461-470`, `extension.rs:55` and the
  regex patch of 99962444 have nothing left to do. A check that still runs shell gets its tools from the adapter
  `run` model, not from a regex.
- `data_of::<T>(name)` becomes `ext.data::<T>(DATA_KEY)` where `DATA_KEY` is in the extension's `Declared`. The compiler
  already parsed it as `T`, so the run-time "does not declare" note (`support/mod.rs:39-46`) becomes unreachable.
- `names_of(eco)` and the other built-in-only lookups take the repository's `EcosystemData` from `ProjectFacts`.

### 3.8 Wire → domain, in one module

```
forge-packs/
  wire/            # serde + schemars DTOs, exactly the YAML; pub(crate); no loader fields
    pack.rs rule.rs condition.rs ecosystem.rs offer.rs …
  compile/         # wire -> domain; the ONLY place with error messages about pack content
    ids.rs (interner)  condition.rs (WireCondition -> Condition<T>, Site checks)
    facts.rs (FactDecl.time derivation)  code.rs (CodeRef resolution)  catalog.rs (fixed invariants)
  domain/          # Catalog, Pack, Rule, Condition<T>, Atom, Source, Owner, Where, Gate, Verdict
forge-detect/      # ProjectFacts (Plan), MachineFacts (Run), FactSource impls, ActivationSet
```

Consumers (render, check, hooks, cli) import only `domain::*`. Today 57 files import `forge_packs::model::*`.

---

## 4. Before → after, with real code

### 4.1 "In which units does this pack apply?" (four functions and a string compare → one field)

**Before** (`forge-detect/src/place.rs:212-254`):
```rust
pub fn pack_dirs(&self, id: &str) -> Option<Vec<String>> {
    let pack = self.set.packs.get(id)?;
    let facts = self.facts?;
    if facts.workspaces.is_empty()
        || self.active.why(id) != Some("detected")      // decision by reason string
        || detect_pack(pack, &facts.root)               // re-evaluates detection
    { return None; }                                     // None = whole repo
    Some(facts.workspaces.iter().filter(|w| detect_pack(pack, w)).map(|w| w.dir.clone()).collect())
}
pub fn pack_places(&self, id: &str) -> Vec<String> {     // same detection again, different fallback
    …
    if detect_pack(pack, &facts.root) { out.push(String::new()); }
    out.extend(facts.workspaces.iter().filter(|w| detect_pack(pack, w)).map(|w| w.dir.clone()));
    if out.is_empty() { out.push(String::new()); }
    out
}
```
plus `when.rs:38 places_of` and the third version in `forge-render/src/context.rs:69-77`.

**After**:
```rust
// computed once inside ActivationSet::compute
let at = match &pack.activation {
    Activation::Always => Where::Repo,
    Activation::When(c) => match verdicts_per_unit(c) {
        v if v.root_holds() => Where::Repo,
        v => Where::Units(v.holding_units()?),          // NonEmpty; empty => PackState::Inactive{verdict}
    },
};
// every consumer
let Some(at) = activation.at(pack_id) else { return };   // rules-file frontmatter, norm evaluation, rule_dirs, check_place
```
This removes three re-evaluations, the reason-string compare, the tri-state `Option<Vec<String>>`, and the
context.rs disagreement about the fallback.

### 4.2 Rule gates: plan-time deps + run-time facts → one Condition, partial evaluation, one reason

**Before**: one struct, three evaluators, three reason producers.
```rust
// forge-packs/src/model.rs:630 — the type mixes two times
pub struct When { pub deps: Vec<DepSpec>, pub facts: BTreeMap<String, OneOrMany<String>>, pub note: Option<String> }

// forge-detect/src/place.rs:263 — plan: deps only
let holds = |f: &DepFacts| when.deps.iter().all(|d| f.dep_matches(d));

// forge-check/src/facts.rs:89 — run: facts only, own loop, own reason
let miss = facts.iter().find_map(|(name, want)| {
    let value = self.value(dir, name).unwrap_or_default();
    (!want.as_slice().contains(&value)).then(|| Unmet { fact: name.clone(), value, want: … })
});

// forge-render/src/rules.rs:160 — reason rebuilt from the declaration, not the evaluation
let needs = r.when.as_ref().map(|w| w.deps.iter()
    .map(|d| format!("{} {}", d.name, d.version.as_deref().unwrap_or(""))).collect::<Vec<_>>().join(", "));
```

**After**:
```rust
// plan (forge-render): the same call for every item kind
let gate = residual(&rule.gate, &at, &project_facts);  // Dep atoms decided; Fact{db.url} (Machine) → Deferred
plan.rules.push(Placed { item: rule.id, at, gate });

// run (forge-check)
match &placed.gate {
    Gate::Holds => run(rule),
    Gate::Fails(_) => unreachable!("not in the plan"),
    Gate::Deferred(rest) => match eval(rest, &placed.at, &machine_facts) {
        Verdict { truth: Truth::True, .. } => run(rule),
        v => report_skipped(rule.skip_note.as_deref(), &v.why),   // same Why type as status/explain
    },
}

// forge status / explain: render, never recompute
fn explain(why: &Why, cat: &Catalog) -> String   // "needs next >=15 (services/web has 14.2)", "db.url is sqlite here, needs postgresql"
```

### 4.3 Ecosystem signal conditions: struct-of-Options with hidden precedence → enum

**Before** (`forge-packs/src/ecosystem.rs:341-364`, evaluated at `forge-detect/src/signals.rs:295-337`):
```rust
pub struct Cond {
    pub file: Option<OneOrMany<String>>, pub toml: Option<String>, pub json: Option<String>, pub yaml: Option<String>,
    pub is: Option<Kind>, pub regex: Option<String>, pub files: Vec<String>, pub declares: Option<String>,
    pub pin: Option<String>, pub version: Option<String>, pub env: Option<String>,
}
fn cond(&self, c: &Cond, places: &[At]) -> bool {
    if let Some(name) = &c.pin { … return …; }        // pin wins over everything
    if let Some(name) = &c.declares { … return …; }   // then declares
    if let Some(var) = &c.env { … return …; }         // then env (machine state, at "detection")
    if !c.files.is_empty() { … return …; }            // then files (over own(): empty for facts_of(.., &[]))
    places.iter().any(|at| c.file_names().iter().any(|f| self.file_holds(c, *at, f)))
}
```
`{pin: pnpm, env: X}` is accepted and silently means `pin`. Nothing marks `env` as machine-time. forge-cli builds a
`Cond { pin: Some(..), version: .., ..Cond::default() }` to reuse the evaluator (`offers/mod.rs:470-476`).

**After**: the wire `Cond` compiles to `Atom::{Pin, Declares, Env, Files/Content, Key}`. A cond that sets two
kinds is a compile error with the site's name. `Env` gives the fact `EvalTime::Run`, so a norm or pack
activation that names `db.url` fails to load:
```
packs/x/pack.yaml: norm when: fact db.url is judged on this machine (it reads DATABASE_URL);
a norm is written to committed files at plan time. Gate a rule on it instead.
```
Offers use `Atom::Pin` directly. They do not construct a DTO.

### 4.4 Code binding: substring scan + 10 string tables → `CodeRef<K>`

**Before**:
```rust
// forge-packs/build.rs:461 — binding found by text search in YAML shell strings
fn calls(text: &str, name: &str) -> bool { let needle = format!("forge_{name}"); … }
// forge-packs/src/extension.rs:122 — patched for rules owned by no pack (ff818de3)
if source == PackSource::Local && !packs.contains_key(&rule.pack) { continue; }
// forge-ecosystems/src/lib.rs:220 — hand-written, test-checked
const VALUES: &[(&str, ValueFn)] = &[("docker-socket", docker::docker_socket as ValueFn)];
// forge-ecosystems/src/lib.rs:262 — kind as string, fallthrough default
let found = match c.kind { "forms" => …, "locks" => …, "types" => …, "modules" => …, "names" => …, _ => super::prepare(c.name).is_some() };
// forge-extensions/src/support/mod.rs:39 — declaration enforced at run time
if let Some(e) = opts.ext && !e.data.contains(&name) { return Err(format!("extension {} reads builtin data {name}, which pack {} does not declare …")) }
```

**After**:
```rust
// packs/python/condor/pack.yaml
code:
  - {kind: check, name: condor, data: [condor], tools: [condor, ruff]}
// rule
enforce: [{check: condor}]

// generated once by build.rs and expanded by each implementing crate
pack_code! { (Check, "condor", python::condor::condor), (SandboxValue, "docker-socket", docker::docker_socket), … }

// compile (forge-packs::compile::code)
let r: CodeRef<Check> = registry.resolve::<Check>(name).ok_or(err!("no check code {name}"))?;
ensure!(cat.active_with(rule.owner).contains(&r.pack), "{} is pack {}'s code, which {} does not require", …);

// extension body
fn condor(ext: &Ext, args: &[String]) -> Report { let data: &CondorData = ext.data(CONDOR); … }  // typed, pre-validated
```

### 4.5 Offers' condition evaluator moves into the one evaluator

**Before** (`forge-cli/src/project/offers/mod.rs:443-463`): a 20-line conjunction with its own semantics (root-only
facts, `is_file()` instead of repo globs, `lacks` with built-in names, `pins` through a constructed `Cond`).
**After**: `eval(&offer.when, &Where::Repo, &OfferFacts { project, made_steps })`, where `OfferFacts` adds
`StepMade` and the offer-code `services` atom to `ProjectFacts` by delegation. The CLI keeps the UI and no longer
holds condition semantics.

---

## 5. Migration path (no backward compatibility, staged so each stage removes `if`s)

1. **Ids and provenance**: introduce `PackId/RuleId` interning, `Source`, `SourceFile`, `Owner`. This deletes the
   `rsplit_once` pack derivation, the `starts_with(LOCAL_PACKS_DIR)` check, the six `shown` matches and the three
   `select_*` copies (one `effective_items` generic over an `Owned` trait).
2. **Units and Where**: `Unit{kind: Package{project_root}}`, `Where`, `RepoFiles`, `ResolvedRoles` with `EngineRole`.
   This deletes `PLACES`, `project_root`, `workspace_dirs` callers in forge-check, `facts_of`, the `DirRole` statics,
   and the `Option<Vec<String>>` tri-states.
3. **Condition + evaluator** with `EvalTime` and `Verdict`: compile all wire dialects into it, with the sites of §3.3.2.
   Activation, norms, capabilities, rule gates, offers, signals and libraries use `eval`. Status and explain render `Why`.
   This deletes `detect_pack`, `when_holds`, `facts_hold`, `SessionPath::holds`, `forge-check/facts.rs`,
   `offers::holds`, `gated_here`, the "needs" string, and `PackStatus.why: String`.
4. **ActivationSet** with `Cause`/`Where`/`Gate` and `Placed<T>` in the plan.
5. **Typed code registry** (`code:` list, `CodeRef<K>`, `DataKey`). This deletes the `forge_<name>` scanning, the
   10 lookup functions, the coverage unit tests and the run-time declared-data/tool notes.
6. **Wire module private**: forge-packs exports `domain::*` only. The cache stores the compiled Catalog.

Per "say before changing the engine": every stage is a Rust change and needs the owner's go. Stages 1-2 change no
pack YAML. Stage 3 pairs with audit-2 §5.2 (the YAML grammar), and stage 5 with audit-2 §5.4.

---

## 6. Design rules for contributors

1. **Decide once, store the decision, carry the reason.** If a function answers "is X active / where / why",
   its output type includes the reason (`Verdict`, `Cause`, `Gate`). Nothing else may recompute that answer, and
   no code may branch on a reason's *text*.
2. **No `Option` for meaning.** If `None` means something other than "absent", for example "everywhere", "user
   level" or "root", use an enum (`Where`, `Target`, `UnitKind`). `Some(vec![])` with a meaning is a bug waiting.
3. **No struct-of-Options for alternatives.** When fields are mutually exclusive or have precedence, the domain type
   is an enum. Wire DTOs may be lenient; the compile step makes them exact and reports the conflict.
4. **Wire types stay in `forge-packs::wire`.** No `serde`/`schemars` attribute on a domain type. No loader-filled
   field on a wire type. Outside forge-packs, nobody imports `wire::*`.
5. **Validate at the catalog boundary, nowhere else.** Code downstream of `Catalog::compile` may `expect()` any
   reference invariant. A run-time "is this declared?" check means a missing compile-time check.
6. **Time is explicit.** Every fact and atom has an `EvalTime`. Plan-time code receives `&ProjectFacts`, never
   `std::env`. Anything machine-dependent comes through `MachineFacts`. A condition at a plan-time site
   cannot contain a run-time atom, because the type refuses it.
7. **One evaluator.** A new condition key is a new `Atom` variant with its `time()`, its `Site` membership and its
   `FactSource::atom` arm. Never a new struct with its own `holds()`.
8. **One file model.** Glob questions about repository files go through `RepoFiles`. Role questions go through
   `ResolvedRoles`. Never through `git ls-files` + `glob_to_regex`, `Path::exists`, or built-in role defaults
   in a static.
9. **Units are given, not found.** Functions that work "in a package" take a `UnitId` or `&Unit`. They do not
   re-derive workspaces, project roots or ecosystem data from a path.
10. **The engine names kinds, packs name things.** No pack, tool, language, extension or role name as a string
    literal outside tests. Engine-relied roles are `EngineRole` variants. Code is reached through `CodeRef<K>`.
    A new kind of pack code is a new `CodeKind` impl, not a new macro and lookup table.
11. **Data binds to code by structure, never by text.** A YAML field names code (`check: condor`). The build and the
    loader never search shell strings for identifiers.
12. **A fix goes to the decision's owner.** If a bug shows up in consumer X but the wrong answer came from a concept
    (units, facts, globs, activation), fix the concept's type or function and add the test there, even when patching X
    would be shorter. Commit messages name the concept that changed.
