# forge-packs

Layer 1 of Forge. It turns pack files into one validated `Catalog`: the bundled packs built into the binary plus
the repository's `.forge/` layer (project packs and project items). It also reads `forge.yaml` and the personal
file against that catalog. Every format is the one in spec chapters 02–07.

## Modules

| Module | Holds |
|---|---|
| `source` | Where bytes come from: `FileTree` (bundled via `build.rs`, a repository's `.forge/`, a `forge pack validate <dir>` directory, or in-memory files) and `Inputs`. No YAML is read here. |
| `wire` (private) | One serde + schemars type per file kind, `deny_unknown_fields`, exactly the spec's Formats. Both the loader and `schemas()` use these types. |
| `model` | The domain, produced once: `items` (Pack, Rule, Policy, Capability, Setup), `support` (Role, Tool, CommandModel, Data), `ecosystem` (EcosystemIndex), `condition` (the Condition AST), `code` (CodeKind, `CodeRef<K>`, `Inventory`), `command` (Command: a `commands/<cmd>.yaml`, its own schema), `guard` (CommandMatcher, CallMatcher, Behaviour, patterns compiled), `values` (Pattern, Globs, FilePatterns, Places, Template, …), `project` (ProjectConfig, PersonalConfig). |
| `load` (private) | The loader: layout → `pack.yaml`s → code entries → every file parsed → names → compile → cross-checks → lints. |
| `issues` | `Issue` (file shown per 02.52, JSON pointer, level, message) and the collector `Issues`. |
| `ids` | forge-core's ids re-exported, plus the names packs give: FactName, EcosystemId, LanguageId, DataName, CodeName, OpName, ActionId, SourceName, and `Decidable`. |

## Public API

- `Catalog::load(&Inputs, &dyn Inventory) -> Result<Catalog, Issues>`. On failure, `Issues` holds every error
  and warning, sorted by file and then pointer. On success, `catalog.warnings()` holds the warnings.
- Lookups and iteration, all in id order: `pack`, `rule`, `policy`, `capability`, `setup`, `role`, `tool`,
  `command`, `data`, `code_entry`, `ecosystems()`, `decidable(&str)`.
- `ProjectConfig::parse(&Catalog, shown, bytes)` and `PersonalConfig::parse(..)`. A shape error is an `Err`. A
  valid id that names nothing loaded becomes a `ConfigNote` and its entry is dropped (07.13).
- `schemas() -> Vec<(name, JSON Schema)>` returns one schema per file kind (02.50), then one per engine data name
  (`data/<name>`, 03.56); the loader validates each engine data file against it (02.38) and reads the data into the
  same types (`model::data::EngineData`, `Catalog::engine()`), which the engine borrows.
- `Inventory` is what the binary is built with: its compiled pack extensions, its built-ins (engine functions and
  deciders, each with its declaration, `Builtin`, against which the loader checks every reference), grammars, data schemas, and the
  ast-grep rule check. The composition root implements it.

## Invariants

- Parse, don't validate: each file goes strict YAML → its kind's JSON Schema (every error, with its pointer) →
  serde → domain. Nothing downstream sees a wire type.
- `Condition<Plan>` never holds a run atom or a machine fact. Each site's allowed atoms are checked (03.6, 03.7).
- `CodeRef<K>` always resolves to a declared entry of kind `K`, from the item's own pack or a pack it composes
  (02.43, 02.44).
- Every id, role, tool, operation, fact value, ecosystem, language and data name an item uses exists. Every
  regex and every version range compiles.
- Loading collects all issues and never stops at the first one (02.51). `build.rs` embeds each file, with the JSON
  the YAML reader reads beside it, and never fails on pack content: a file the reader refuses is embedded alone.
- No global state: a `Catalog` is a plain value. No environment variables, processes or clock are used, and
  `std::fs` is used only in `FileTree`.
- Sections the spec lists but only one consumer interprets (reader specs, setup steps) are kept as schema-validated JSON (`model::Section`). The cross-references inside them are resolved on
  the typed item that carries them.
- A rule's enforcements and fix are typed model values (`model::files`, `model::keys`, `model::grep`, `RunCheck`,
  `Fix`): one variant per form or operation, each with its own parameters, patterns and globs compiled as read.
  forge-check borrows them; the only JSON it reads of a rule is the ast-grep rule object, which ast-grep reads.
