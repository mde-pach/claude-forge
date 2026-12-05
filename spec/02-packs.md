# 02. Packs

## Definitions

- **Pack**: a directory holding a `pack.yaml`, a named bundle of knowledge about one technology.
- **Pack id**: the pack's path below its packs directory, segments joined by `/` (`python/django`).
- **Root pack**: a pack whose id has one segment.
- **Child pack**: a pack directory directly inside another pack's directory; the enclosing pack is its **parent**.
- **Parent chain**: a pack's parent, that parent's parent, and so on up to its root pack.
- **Bundled pack**: a pack of Forge's own `packs/` directory, built into the binary.
- **Project pack**: a pack under the repository's `.forge/packs/`.
- **Project layer**: the repository's `.forge/` directories that hold project rules and other project items outside any pack (`.forge/rules/`, `.forge/policies/`, `.forge/capabilities/`, `.forge/setups/`, `.forge/roles/`, `.forge/commands/`, `.forge/data/`).
- **Project rule**: a rule file in `.forge/rules/`; likewise project policy, capability, setup.
- **Level**: where a pack applies: `project` (a repository, judged on its facts) or `user` (every repository of the person, without facts).
- **User-level pack**: a pack whose level is `user`.
- **File kind**: one of the closed list of files a pack may hold (Formats, "Layout").
- **Item**: one definition in a pack: a rule, policy, capability, setup, role, tool, command model, norm, data key or code entry.
- **Item id**: `<pack id>/<file stem>` for rules, policies, capabilities and setups; the file stem alone for roles, tools and command models.
- **Owner**: the pack an item belongs to, or the project for a project item outside every pack.
- **Composes**: pack `b` composes pack `a` when `a` is in `b`'s parent chain or `b`'s own `when` names `a` in a `packs` atom.
- **Replacement**: a rule or policy declaring `replaces:` another rule's or policy's id, so the replaced one is not active where the replacing one's pack is.
- **Override**: a project item with the id of a bundled or project-pack item, which takes its place whole.
- **Pack extension**: a function compiled into Forge that a bundled pack declares in its `code:` list.
- **Code entry**: one element of `code:`: a code kind and a name, binding a pack extension to the pack.
- **Code kind**: the closed list of roles pack extensions play (Formats, "Code kinds").
- **Code reference**: a field of an item that names a code entry by kind and name.
- **Data name**: the stem of a `data/<name>.yaml` file; its content is read by the code entries that declare it.
- **Load issue**: one problem found while loading packs, with its file, a JSON pointer into it, and a message.
- **Catalog**: the set of every loaded pack and item, after validation.

## Behaviours

### Sources and identity

- **02.1** Forge loads every bundled pack and every project pack on each command that plans, checks or validates; the bundled set is the one built into the running binary.
- **02.2** A pack's id is its directory path relative to `packs/` (bundled) or `.forge/packs/` (project); `pack.yaml` has no `id` field.
- **02.3** A rule's id is `<pack id>/<file stem>` of `rules/<stem>.yaml`; the same holds for `policies/`, `capabilities/`, and `setups/<stem>/setup.yaml`.
- **02.4** A role's name, a tool's id and a command model's id are their file stems; each is defined in one pack only across all loaded packs.
- **02.5** A rule and a policy with the same id are rejected: rules and policies share one namespace.
- **02.6** Every id segment and every file stem matches `^[a-z][a-z0-9-]*$`; another is rejected.
- **02.7** A project pack whose id is a bundled pack's id and whose directory holds a `pack.yaml` is rejected.
- **02.8** A directory of `.forge/packs/` whose path is a bundled pack's id holds no `pack.yaml` and only child pack directories; its child packs are children of that bundled pack.

### Nesting and activation

- **02.9** A root pack is active in the units where its own `when` holds (chapter 03); holding in the root unit makes it active in every unit.
- **02.10** A child pack is active in a unit if and only if its parent is active in that unit and its own `when` holds there (holding in the root unit counts for every unit).
- **02.11** A pack without `when` is active wherever its parent is; a root pack without `when` is active in every unit.
- **02.12** A child pack inherits no rule, policy, norm, capability, setup, role, tool, condition or setting from its parent; each item applies only through the pack that holds it.
- **02.13** `react` installed in a project activates `typescript/react`; Astro activates `typescript/astro`; React inside an Astro project activates `typescript/react`, `typescript/astro` and `typescript/astro/react`.
- **02.14** A pack whose `when` names packs (`packs` atom) is evaluated after them; a cycle among packs' `when`s, or a pack naming itself or a pack of its own subtree, is rejected.
- **02.15** A pack added in `forge.yaml` (chapter 07) is active in every unit together with its parent chain; the cause shown is `added in forge.yaml`.
- **02.16** A pack removed in `forge.yaml` is inactive in every unit together with its whole subtree; the cause shown is `removed in forge.yaml`.
- **02.17** For two pack names `a` and `b`, the loader rejects a pack id with segment `a` followed later by final segment `b` when another pack id has segment `b` followed later by final segment `a` (`python/flask/sqlalchemy` with `python/sqlalchemy/flask`).
- **02.18** `forge status` shows each pack's units and cause, and for an inactive pack the reason its condition (or its parent's) does not hold.

### Levels

- **02.19** A root pack's `level` defaults to `project`; a child pack takes its root pack's level, and a `level` field in a child's `pack.yaml` is rejected.
- **02.20** A user-level pack has no `when` (rejected) and is active in every user-level plan; it is never active in a project-level plan.
- **02.21** A user-level pack holding `rules/`, `setups/`, `roles/` or `ecosystem.yaml` is rejected; a norm or capability of a user-level pack whose `when` uses an atom other than `packs` is rejected.

### Replacement and overrides

- **02.22** A rule or policy with `replaces: [<id>]` makes each named rule or policy inactive in the units where the replacing item's pack is active; elsewhere the replaced item stays active.
- **02.23** A `replaces` entry naming an item whose pack the replacing item's pack does not compose is rejected.
- **02.24** A `replaces` entry naming an unknown id, or an item of a different kind (a rule replacing a capability), is rejected.
- **02.25** `forge status` lists a replaced item as `replaced by <id>` in its units and the replacing item as `replaces <id>`.
- **02.26** A project rule's id is its path below `.forge/rules/` without `.yaml`: `.forge/rules/<pack id>/<name>.yaml` belongs to that pack, `.forge/rules/<name>.yaml` belongs to the project.
- **02.27** A project rule whose directory part names no loaded pack is rejected; a project-owned rule whose name equals a pack id is rejected.
- **02.28** A project rule with a pack rule's id overrides it whole wherever that pack is active; `forge status` shows it as `overridden by .forge/rules/<path>`.
- **02.29** A project rule belonging to a pack is active only where that pack is active; a project-owned rule is active in every unit where its own `when` holds.
- **02.30** Behaviours 02.26–02.29 hold alike for `.forge/policies/`, `.forge/capabilities/` and `.forge/setups/<path>/setup.yaml`.
- **02.31** `.forge/roles/<name>.yaml` and `.forge/commands/<id>.yaml` add a role or command model, or override the loaded one of that name.
- **02.32** A project pack's `tools/<tool>.yaml` with a bundled tool's id overrides the bundled definition; two project packs defining one tool id are rejected.
- **02.33** A key of `.forge/data/<name>.yaml` overrides that key of the packs' `data/<name>.yaml`, whole.

### Tools and commands placement

- **02.34** When a bundled pack's final segment equals a tool's id, that tool's file is in that pack's `tools/`; the same tool defined in another bundled pack is rejected.
- **02.35** A command model (`commands/<cmd>.yaml`) and a tool (`tools/<tool>.yaml`) with the same id are rejected.

### Layout

- **02.36** A pack directory holds only `pack.yaml`, `ecosystem.yaml`, the reserved directories `rules/`, `policies/`, `capabilities/`, `roles/`, `tools/`, `commands/`, `setups/`, `data/`, and child pack directories; any other file is rejected.
- **02.37** A non-reserved subdirectory without a `pack.yaml` is rejected; a child pack cannot be named after a reserved directory.
- **02.38** Each `setups/<name>/` holds one `setup.yaml`; its other files are that setup's templates, read only by it.
- **02.39** `data/<name>.yaml` of every loaded pack, active or not, are merged by top-level key into one value per data name; a key defined by two packs is rejected.
- **02.40** A data name that no code entry declares is rejected; a data file that does not match its reading code's schema is rejected.
- **02.41** `ecosystem.yaml` of every loaded pack is read whether the pack is active or not (chapter 03).

### Code binding

- **02.42** A code entry names a kind and a name; the pair must be a pack extension compiled into Forge for that pack, else it is rejected.
- **02.43** Code names are unique per kind across all packs; a second entry of one kind and name is rejected.
- **02.44** A project pack's `code:` list is rejected: project packs reference bundled code and declare none.
- **02.45** An item's code reference (a rule's check, a lock's reader, a setup action, a sandbox value) resolves to a declared code entry of the expected kind, else it is rejected.
- **02.46** An item may reference only code declared by its own pack or a pack its pack composes; another reference is rejected.
- **02.47** A code entry's `data`, `roles` and `tools` name existing data names, roles and tools, else it is rejected; at run time the code reads only what it declares.
- **02.48** No item binds to code through text: a shell string mentioning a code name is not a reference.
- **02.49** Every pack extension compiled into Forge is declared by exactly one bundled code entry; `forge pack validate` reports one that is not.

### Validation

- **02.50** YAML anchors, aliases, custom tags and duplicate keys are rejected; scalars follow YAML's core schema.
- **02.51** A field that a file kind's schema does not define is rejected, `id`, `name` and `tool` included.
- **02.52** Each file kind has a JSON Schema in the repository's `schemas/<kind>.schema.json`, generated from the type the loader reads.
- **02.53** Loading collects every load issue of every file before stopping; it never stops at the first.
- **02.54** Each load issue is printed as `<file>: <JSON pointer>: <message>`, with the file shown as `packs/…` for a bundled file and as its repository path for a project file.
- **02.55** A command that loads packs and finds a load issue does nothing else and fails.
- **02.56** A reference to an unknown pack, rule, policy, role, fact, fact value, ecosystem, language, tool, command model, code entry or data name is rejected.
- **02.57** A regular expression that does not compile, or a version range that does not parse, is rejected.
- **02.58** A `settings` section named like one of `forge.yaml`'s own keys, or already declared by another pack, is rejected.
- **02.59** The bundled packs load with no load issue and no warning.

### `forge pack validate`

- **02.60** `forge pack validate` loads the bundled and project packs, prints every load issue and every warning, and exits non-zero if and only if a load issue exists.
- **02.61** `forge pack validate <dir>` validates `<dir>` as a packs directory added to the bundled packs, laid out as `.forge/packs/`.
- **02.62** A warning (a content lint of chapters 04 and 05, a rule or capability without `tests`) never stops a command.
- **02.63** `forge pack validate --json` prints one JSON object per issue with `file`, `pointer`, `severity` and `message`.

### `forge pack test`

- **02.64** `forge pack test` runs every test case of every loaded rule, policy and capability; `forge pack test <id>…` runs those of the named packs (with their subtrees) and items.
- **02.65** A rule case runs the rule's enforcements as a run does (chapter 08), with the real tools; a policy case runs its decider; a capability case runs the capability selector (chapter 05).
- **02.66** A case passes when a `match` case gives a finding and a `no_match` case none (`selected` / `not_selected` for capabilities).
- **02.67** A case whose tool is unavailable fails with the tool's reason; no case is skipped.
- **02.68** `forge pack test` prints each failing case with its item id, case index and what happened, and exits non-zero if and only if a case fails.
- **02.69** `forge pack test --json` prints one JSON object per case with `item`, `case`, `expect`, `outcome` and `detail`.

## Formats

### Layout

```
packs/<pack>[/<child>…]/              (bundled)    .forge/packs/<pack>[/<child>…]/   (project)
  pack.yaml                 required
  ecosystem.yaml            ecosystems, facts, signals, dependency sources, locks, tool runs, workspaces, languages (chapter 03)
  rules/<name>.yaml         one rule (chapter 04)
  policies/<name>.yaml      one policy (chapter 04)
  capabilities/<name>.yaml  one capability (chapter 05)
  roles/<name>.yaml         one file role (chapter 03)
  tools/<tool>.yaml         one tool (chapter 06)
  commands/<cmd>.yaml       one command model (chapter 06)
  setups/<name>/setup.yaml  one setup, its templates beside it (chapter 05)
  data/<name>.yaml          data for pack extensions
  <child>/                  a child pack

.forge/                                          (project layer)
  rules/[<pack id>/]<name>.yaml
  policies/[<pack id>/]<name>.yaml
  capabilities/[<pack id>/]<name>.yaml
  setups/[<pack id>/]<name>/setup.yaml
  roles/<name>.yaml
  commands/<cmd>.yaml
  data/<name>.yaml
  packs/…
```

### `pack.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string | yes | One line: what the pack knows. |
| `level` | `project` \| `user` | no (root only; default `project`) | The pack's level; rejected in a child. |
| `when` | Condition (chapter 03) | no | The pack's own condition, at plan time; absent: always holds. |
| `norms` | list of Norm | no | Text the agent reads while the pack is active (chapter 05). |
| `code` | list of Code entry | no (bundled only) | The pack extensions bound to this pack. |
| `settings` | map section → Shape | no | `forge.yaml` sections the pack declares (chapter 07). |
| `tool_off` | list of Tool off | no | Tool diagnostics the pack switches off where it is active (chapter 04). |

Norm:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `text` | string | yes | The norm. |
| `when` | Condition | no | Plan-time condition, in the units where the pack is active. |
| `key` | string | no | Norms sharing a key are shown once, the first in pack-id order. |

Code entry:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `kind` | Code kind | yes | The role the code plays. |
| `name` | kebab-case string | yes | Unique per kind across packs; what references name. |
| `description` | string | yes | One line: what the code does. |
| `data` | list of data name | no | Data the code reads. |
| `roles` | list of role | no | File roles the code reads. |
| `tools` | list of tool id | no | Tools the code runs. |
| `shape` | `list` \| `table` \| `text` \| `pin` | `form` only | What a manifest entry read by this form looks like, for readers without the code. |

Shape (a `settings` section): a JSON Schema subset: `type` (`object`, `array`, `string`, `boolean`, `integer`), `description`, `enum`, `properties`, `items`, `minLength`. An object with `properties` takes no other key.

Tool off:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `tool` | tool id | yes | The tool whose diagnostic is switched off. |
| `code` | string | yes | The diagnostic, as the tool names it. |
| `reason` | string | yes | Why its fix is harmful where the pack is active. |

### Code kinds

| Kind | Referenced by | Does |
|---|---|---|
| `check` | a rule enforcement (chapter 04) | Judges a change and returns findings. |
| `form` | a dependency source's `read[].form` (chapter 03) | Reads one manifest entry into dependencies. |
| `lock-reader` | a lock's `reader` (chapter 03) | Reads resolved versions from a lock file. |
| `names` | an ecosystem's `names` (chapter 03) | Normalises package names for comparison. |
| `modules` | an ecosystem's `modules` (chapter 03) | Lists the modules an installed distribution provides. |
| `prepare` | an environment's `base.prepare` (chapter 03) | Prepares a copy of the project's environment. |
| `type-service` | a tool's `serve` (chapter 06) | Answers type questions through a language server. |
| `setup-action` | a setup step (chapter 05) | Performs a setup step. |
| `setup-service` | a setup condition (chapter 05) | Lists what a setup offers per service. |
| `sandbox-value` | a sandbox policy value (chapter 04) | Finds a machine value a sandbox setting needs. |

### Item files (shape)

Each item file's fields are defined in its chapter; the fields below are common.

| Kind | Common fields | Defined in |
|---|---|---|
| `rules/<name>.yaml` | `description` (required), `scope`, `when` (run time), `enforce` (required), `tests` (`match`, `no_match`), `fix`, `replaces` | chapter 04 |
| `policies/<name>.yaml` | `description` (required), exactly one of `permission`, `guard`, `sandbox`, `behaviour`, `when` (plan time), `tests`, `replaces` | chapter 04 |
| `capabilities/<name>.yaml` | `description` (required), `when` (plan time), `relevant`, `deliver`, `text`, `tools`, `tests` (`selected`, `not_selected`) | chapter 05 |
| `setups/<name>/setup.yaml` | `description` (required), `when` (plan time), `steps` | chapter 05 |
| `roles/<name>.yaml` | `description` (required), `files`, `config`, `part_of` | chapter 03 |
| `tools/<tool>.yaml` | `description` (required), `source`, `versions`, `config`, `audit`, `read`, `provision`, `serve` | chapter 06 |
| `commands/<cmd>.yaml` | `description` (required), the command's model for the guard | chapter 06 |
| `ecosystem.yaml` | `ecosystems`, `facts`, `signals`, `dependencies`, `locks`, `tool_runs`, `workspaces`, `libraries`, `publish`, `languages` | chapter 03 |

`replaces`: list of rule or policy ids, each of a pack the item's pack composes.

### `data/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `<key>` | per the data name's schema | — | One entry; keys are merged across packs, each defined once. |

Each data name's schema is published as `schemas/data/<name>.schema.json`, generated from the type its reading code declares.
