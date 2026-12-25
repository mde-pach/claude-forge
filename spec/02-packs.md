# 02. Packs

## Definitions

- **Pack**: a directory holding a `pack.yaml`, a named bundle of knowledge about one technology.
- **Pack id**: the pack's path below its packs directory, segments joined by `/` (`python/django`).
- **Root pack**: a pack whose id has one segment.
- **Child pack**: a pack directory directly inside another pack's directory; the enclosing pack is its **parent**.
- **Parent chain**: a pack's parent, that parent's parent, and so on up to its root pack.
- **Bundled pack**: a pack of Forge's own `packs/` directory, built into the binary.
- **Project pack**: a pack under the repository's `.forge/packs/`.
- **Project layer**: the repository's `.forge/` directories that hold project rules and other project items outside any pack (`.forge/rules/`, `.forge/policies/`, `.forge/capabilities/`, `.forge/catalogues/`, `.forge/setups/`, `.forge/roles/`, `.forge/commands/`, `.forge/data/`).
- **Project rule**: a rule file in `.forge/rules/`; likewise project policy, capability, setup.
- **File kind**: one of the closed list of files a pack may hold (Formats, "Layout").
- **Item**: one definition in a pack: a rule, policy, capability, setup, role, tool, command model, norm, data key or code entry.
- **Item id**: `<pack id>/<file stem>` for rules, policies, capabilities and setups; the file stem alone for roles, tools and command models.
- **Owner**: the pack an item belongs to, or the project for a project item outside every pack.
- **Composes**: pack `b` composes pack `a` when `a` is in `b`'s parent chain or `b`'s own `when` names `a` in a `packs` atom.
- **Replacement**: a rule, policy, capability or setup declaring `replaces:` another item's id, so the replaced one is not active where the replacing one's pack is.
- **Override**: a project item with the id of a bundled or project-pack item, which takes its place whole.
- **Pack extension**: a function compiled into Forge that a bundled pack declares in its `code:` list.
- **Code entry**: one element of `code:`: a code kind and a name, binding a pack extension to the pack.
- **Code kind**: the closed list of roles pack extensions play (Formats, "Code kinds").
- **Code reference**: a field of an item that names a code entry by kind and name.
- **Data name**: the stem of a `data/<name>.yaml` file; its content is read by the code entries, rule enforcements and tools that name it.
- **Load issue**: one problem found while loading packs, with its file, a JSON pointer into it, and a message.
- **Catalog**: the set of every loaded pack and item, after validation.

## Behaviours

### Sources and identity

- **02.1** Forge loads every bundled pack and every project pack on each command that plans, checks or validates; the bundled set is the one built into the running binary.
- **02.2** A pack's id is its directory path relative to `packs/` (bundled) or `.forge/packs/` (project); `pack.yaml` has no `id` field.
- **02.3** A rule's id is `<pack id>/<file stem>` of `rules/<stem>.yaml`; the same holds for `policies/`, `capabilities/`, `catalogues/`, and `setups/<stem>/setup.yaml`.
- **02.4** A role's name, a tool's id and a command model's id are their file stems; each is defined in one pack only across all loaded packs. Ids are per kind: a role, a tool and a command model may share a stem.
- **02.5** A rule and a policy with the same id are rejected: rules and policies share one namespace.
- **02.6** Every id segment and every file stem matches `^[a-z][a-z0-9-]*$`; another is rejected.
- **02.7** A project pack whose id is a bundled pack's id and whose directory holds a `pack.yaml` is rejected.
- **02.69** A pack id equal to a rule, policy, capability or setup id (`python/uv` as a pack and as a rule of the
  pack `python`) is rejected, so that a key of `forge.yaml`'s decisions names one thing.
- **02.70** Two packs whose norms files (05.3) could share a name (`a/b` and `a-b`; `a` and `a-0f3c2b1d`, which reads as
  `a` with a unit set) are rejected: a norm would be read as the other pack's.
- **02.8** A directory of `.forge/packs/` whose path is a bundled pack's id holds no `pack.yaml` and only child pack directories; its child packs are children of that bundled pack.

### Nesting and activation

- **02.9** A root pack is active in the units where its own `when` holds (chapter 03); holding in the root unit makes it active in every unit.
- **02.10** A child pack is active in a unit if and only if its parent is active in that unit and its own `when` holds there (holding in the root unit counts for every unit).
- **02.11** A pack without `when` is active wherever its parent is; a root pack without `when` is active in every unit.
- **02.12** A child pack inherits no rule, policy, norm, capability, setup, role, tool, condition or setting from its parent; each item applies only through the pack that holds it.
- **02.13** `react` installed in a project activates `typescript/react`; Astro activates `typescript/astro`; React inside an Astro project activates `typescript/react`, `typescript/astro` and `typescript/astro/react`.
- **02.14** A pack whose `when` names packs (`packs` atom) is evaluated after them; a cycle among packs' `when`s, or a pack naming itself or a pack of its own subtree, is rejected.
- **02.15** For two pack names `a` and `b`, anywhere among the loaded packs, the loader rejects a pack id with segment `a` followed later by final segment `b` when another pack id has segment `b` followed later by final segment `a` (`python/flask/sqlalchemy` with `python/sqlalchemy/flask`).
- **02.16** `forge status` shows each active pack's units and cause, and for an inactive pack the failing branch of its condition's (or its parent's) reason tree (03.11).

### Levels

- **02.17** Every pack is a project's: no pack is active at user level (10.69).

### Replacement and overrides

- **02.20** A rule, policy, capability or setup with `replaces: [<id>]` makes each named item inactive in the units where the replacing item's pack is active; elsewhere the replaced item stays active.
- **02.21** A `replaces` entry naming an item whose pack the replacing item's pack does not compose is rejected; a project-owned item (02.24) may replace any item of its kind.
- **02.22** A `replaces` entry naming an unknown id, or an item of a different kind (a rule replacing a capability; rules and policies count as one kind), is rejected.
- **02.23** `forge status` lists a replaced item as `replaced by <id>` in its units and the replacing item as `replaces <id>`.
- **02.24** A project rule's id is its path below `.forge/rules/` without `.yaml`: `.forge/rules/<pack id>/<name>.yaml` belongs to that pack, `.forge/rules/<name>.yaml` belongs to the project.
- **02.25** A project rule whose directory part names no loaded pack is rejected; a project-owned rule whose name equals a pack id is rejected.
- **02.26** A project rule with a pack rule's id overrides it whole wherever that pack is active; `forge status` shows it as `overridden by .forge/rules/<path>`.
- **02.27** A project rule belonging to a pack is active only where that pack is active, and `forge status` says why where it is not; a project-owned rule is active in every unit where its own `when` holds.
- **02.28** Behaviours 02.24–02.27 hold alike for `.forge/policies/`, `.forge/capabilities/`, `.forge/catalogues/` and `.forge/setups/<path>/setup.yaml`.
- **02.29** `.forge/roles/<name>.yaml` and `.forge/commands/<id>.yaml` add a role or command model, or override the loaded one of that name.
- **02.30** A project pack's `tools/<tool>.yaml` with a bundled tool's id overrides the bundled definition; two project packs defining one tool id are rejected.
- **02.31** A key of `.forge/data/<name>.yaml` overrides that key of the packs' `data/<name>.yaml`, whole.

### Tools and commands placement

- **02.32** When a bundled pack's final segment equals a tool's id, that tool's file is in that pack's `tools/`; the same tool defined in another bundled pack is rejected.
- **02.33** A command model (`commands/<cmd>.yaml`) and a tool (`tools/<tool>.yaml`) may share an id (`docker`, `uv`): the tool is what Forge runs, the command model what the guard reads (chapter 06); two tools, or two command models, with one id are rejected (02.4).

### Layout

- **02.34** A pack directory holds only `pack.yaml`, `ecosystem.yaml`, the reserved directories `rules/`, `policies/`, `capabilities/`, `catalogues/`, `roles/`, `tools/`, `commands/`, `setups/`, `data/`, and child pack directories; any other file is rejected.
- **02.35** A non-reserved subdirectory without a `pack.yaml` is rejected; no pack, top-level or child, can be named after a reserved directory.
- **02.36** Each `setups/<name>/` holds one `setup.yaml`; its other files are the texts that setup's actions write, read only by it.
- **02.37** `data/<name>.yaml` of every loaded pack, active or not, are merged by top-level key into one value per data name; a key defined by two packs is rejected. A data file is a map (key → entry), and merging maps by key is the only way data combines: a table of records is a map keyed by each record's key (04.33), never a list.
- **02.38** A data name that no condition, code entry, rule enforcement (`table`, `records`, `files_via`) or tool operation (`prepares`) names, and that is not one the engine reads (03.56), is rejected; a data file that does not match its consumer's schema is rejected.
- **02.39** `ecosystem.yaml` of every loaded pack is read whether the pack is active or not (chapter 03).

### Code binding

- **02.40** A code entry names a kind and a name; the pair must be a pack extension compiled into Forge for that pack, else it is rejected.
- **02.41** Code names are unique per kind across all packs; a second entry of one kind and name is rejected, and a `check` named like an engine function (04.72), since a rule names both `forge/<name>`.
- **02.42** A project pack's `code:` list is rejected: project packs reference bundled code and declare none.
- **02.43** An item's code reference (a rule's check, a lock's reader, a setup action, a sandbox value) resolves to a declared code entry of the expected kind, else it is rejected.
- **02.44** An item of a bundled pack may reference only code declared by its own pack or a pack its pack composes; another reference is rejected. An item of a project pack may reference any bundled code entry, whether or not its pack composes the declaring pack (03.54).
- **02.45** A code entry's `data`, `roles` and `tools` name existing data names, roles and tools, else it is rejected, and `tools` on any kind but `check` and `setup-action` is: no other kind runs a tool. At run time the code reads only what it declares.
- **02.46** No item binds to code through text: a shell string mentioning a code name is not a reference.
- **02.47** Every pack extension compiled into Forge is declared by exactly one bundled code entry. Every load refuses code compiled wrong: a name registered twice, two schemas of one data name, an extension no entry declares, one that reads data its entry does not declare, data an entry declares that no code gives a schema.

### Validation

- **02.48** YAML anchors, aliases, custom tags and duplicate keys are rejected; scalars follow YAML's core schema.
- **02.49** A field that a file kind's schema does not define is rejected, `id`, `name` and `tool` included; its load issue points at the field itself (`/<field>`).
- **02.50** Each file kind has a JSON Schema in the repository's `schemas/<kind>.schema.json`, generated from the type the loader reads.
- **02.51** Loading collects every load issue of every file before stopping; it never stops at the first.
- **02.52** Each load issue is printed as `<file>: <JSON pointer>: <message>`, with the file shown as `packs/…` for a bundled file and as its repository path for a project file.
- **02.53** A command that loads packs and finds a load issue does nothing else and exits 2 (chapter 11), except `forge pack validate` (02.58).
- **02.54** A reference to an unknown pack, rule, policy, role, fact, fact value, ecosystem, language, tool, command model, code entry or data name is rejected.
- **02.55** A regular expression that does not compile, a version range or a key path (chapter 04 Formats) that does
  not parse, or a JSON pointer that is not one (RFC 6901), is rejected.
- **02.68** A marker field (a field whose only value is `true`, such as `prose`, `stand_in`, `only_new`) is
  written `true` or left out; absent means not marked, and `false` is rejected.
- **02.56** A pack's `settings` is one Shape: it validates the pack's section of `forge.yaml`'s `settings`, keyed by the pack's id (07.35); a Shape outside the subset of Formats is rejected.
- **02.57** The bundled packs load with no load issue and no warning.

### `forge pack validate`

- **02.58** `forge pack validate` loads the bundled and project packs, prints every load issue and every warning, and exits 1 if and only if a load issue exists. Outside a git repository the pack commands (`validate`, `test`, `dump`) load the bundled packs alone; without git or a working directory, those that read the repository's packs (every form but `validate <dir>`, which reads `<dir>` alone, 02.59) stop as a project-level command does (12.7).
- **02.59** `forge pack validate <dir>` validates `<dir>` as a packs directory added to the bundled packs, laid out as `.forge/packs/`.
- **02.60** A warning (a content lint of chapters 04 and 05) never stops a command; a rule without `tests` is a load issue (04.82).
- **02.61** `forge pack validate --json` prints one JSON object per issue with `file`, `pointer`, `severity` and `message`.

### `forge pack test`

- **02.62** `forge pack test` runs every test case of every loaded rule, policy and catalogue; `forge pack test <id>…` runs those of the named packs (with their subtrees) and items.
- **02.63** A rule case runs the rule's enforcements as a run does (chapter 08), with the real tools; a policy case runs its decider; a catalogue case lists its entries (05.106). A capability has no test cases: whether a prompt selects it is the selector's judgement, a third-party answer that tests do not check (05.62).
- **02.64** A rule case passes as 04.84 says and a catalogue case as 05.106 says. A policy's `match` case passes when the policy decides the call (04.126), its `no_match` case when it does not.
- **02.65** A case whose tool is unavailable fails with the tool's reason; no case is skipped.
- **02.66** `forge pack test` prints each failing case with its item id, case index and what happened as soon as the case ends, then a summary line (`<n> passed, <m> failed in <s> s`), and exits 1 if and only if a case fails.
- **02.67** `forge pack test --json` prints one JSON object per case with `item`, `case`, `expect`, `outcome`, `detail` and `ms` (how long the case ran), each line written as soon as its case ends (cases run in parallel, so lines come in no set order); the summary line goes to stderr.

## Formats

### Layout

```
packs/<pack>[/<child>…]/              (bundled)    .forge/packs/<pack>[/<child>…]/   (project)
  pack.yaml                 required
  ecosystem.yaml            ecosystems, package managers, facts, signals, dependency sources, workspaces, languages (chapter 03)
  rules/<name>.yaml         one rule (chapter 04)
  policies/<name>.yaml      one policy (chapter 04)
  capabilities/<name>.yaml  one capability (chapter 05)
  catalogues/<name>.yaml    one catalogue (chapter 05)
  roles/<name>.yaml         one file role (chapter 03)
  tools/<tool>.yaml         one tool (chapter 06)
  commands/<cmd>.yaml       one command model (chapter 06)
  setups/<name>/setup.yaml  one setup, the texts it writes beside it (chapter 05)
  data/<name>.yaml          data for pack extensions
  <child>/                  a child pack

.forge/                                          (project layer)
  rules/[<pack id>/]<name>.yaml
  policies/[<pack id>/]<name>.yaml
  capabilities/[<pack id>/]<name>.yaml
  catalogues/[<pack id>/]<name>.yaml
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
| `when` | Condition (chapter 03) | no | The pack's own condition, at plan time; absent: always holds. |
| `norms` | list of Norm | no | Text the agent reads while the pack is active (chapter 05, Formats). |
| `code` | list of Code entry | no (bundled only) | The pack extensions bound to this pack. |
| `settings` | Shape | no | The shape of the pack's section of `forge.yaml`'s `settings` (chapter 07). |
| `tool_off` | list of Tool off | no | Tool diagnostics the pack switches off where it is active (chapter 04). |
| `migrations` | list | no | `{name, from, to, when, guide, sources}`: moves to what Forge prefers that no tool file holds (05.107). |

Code entry:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `kind` | Code kind | yes | The role the code plays. |
| `name` | kebab-case string | yes | Unique per kind across packs; what references name. |
| `description` | string | yes | One line: what the code does. |
| `data` | list of data name | no | Data the code reads. |
| `roles` | list of role | no | File roles the code reads. |
| `tools` | list of tool id | no | Tools the code runs. |
| `shape` | `list` \| `table` \| `text` \| `value` \| `pin` | `form` only | What a manifest entry read by this form looks like, for readers without the code. |
| `runs` | list of `after-edit` \| `turn-end` \| `commit` \| `pull-request` \| `full-report` | `check` only, no | The triggers the check runs at (08.66); absent: every one. |

Shape (`settings`): a JSON Schema subset: `type` (`object`, `array`, `string`, `boolean`, `integer`), `description`, `enum`, `properties`, `items`, `minLength`. An object with `properties` takes no other key than `type: object` and `description`; its `type` is implied.

Tool off:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `tool` | tool id | yes | The tool whose diagnostic is switched off. |
| `code` | string | yes | The diagnostic, as the tool names it. |
| `reason` | string | yes | Why its fix is harmful where the pack is active. |

### Package

A package is one string, `<ecosystem>:<name>`, then a space and a version range (chapter 06, Versions and ranges) where
only some versions are meant: `npm:typescript <7`, `pypi:django >=5.0`. The name is compared as the ecosystem's `names`
code says (03.27).

### Code kinds

| Kind | Referenced by | Does |
|---|---|---|
| `check` | a rule enforcement (chapter 04) | Judges a change and returns findings. |
| `form` | a dependency source's `read[].read_by` (chapter 03) | Reads one manifest entry into dependencies. |
| `lock-reader` | a lock's `read_by` (chapter 03) | Reads resolved versions from a lock file. |
| `names` | an ecosystem's `code` (03.54) | Normalises package names for comparison. |
| `modules` | an ecosystem's `code` (03.54) | Says what an environment's package directories hold: distributions, and the local folders they were installed from (03.67). |
| `prepare` | an ecosystem's `code` (03.54) | Readies a copy of the project in which its environment is linked (08.44). |
| `probe` | an ecosystem's `code` (03.54) | Turns the path a way found into an environment's root and values (03.69). |
| `type-service` | the `code` of a tool's language server (chapter 06) | Answers type questions through a language server it opens with the engine's language client. |
| `setup-action` | a setup step (chapter 05) | Performs a setup step. |
| `sandbox-value` | a sandbox policy value (chapter 04) | Finds a machine value a sandbox setting needs. |
| `write-deps` | an ecosystem's `code` (03.54) | Writes the manifest of a rule test's project declaring its `tests.deps` (04.83). |

### Item files (shape)

Each kind's file has these fields; the chapter named defines them, with those of its sections.

| Kind | Fields | Defined in |
|---|---|---|
| `rules/<name>.yaml` | `description` (required), `scope`, `when` (run time), `unmet`, `severity`, `enforce` (required), `fix`, `hint`, `review`, `tools`, `tests`, `replaces` | chapter 04 |
| `policies/<name>.yaml` | `description` (required), `when` (plan time), at least one of `deny`, `ask`, `sandbox`, `review`, `let`, `note`, `tests`, `replaces` | chapter 04 |
| `capabilities/<name>.yaml` | `description` (required), `when` (plan time), `relevant`, `threshold`, `deliver`, `text`, `yields_to`, `replaces` | chapter 05 |
| `catalogues/<name>.yaml` | `description` (required), `when` (plan time), `scope`, `entry`, `reach`, `tests`, `replaces` | chapter 05 |
| `setups/<name>/setup.yaml` | `title` (required), `order`, `when` (run time, at apply), `why`, `actions` (required), `adds_to`, `replaces` | chapter 05 |
| `roles/<name>.yaml` | `description` (required), `files`, `config`, `part_of`, `marks` | chapter 03 |
| `tools/<tool>.yaml` | `description` (required), `source` (required), `label`, `programs`, `runtime`, `package`, `requires`, `preferred`, `substitutes`, `version`, `releases`, `operations`, `values`, `usage`, `errors`, `env`, `codes`, `renamed`, `config`, `audit`, `pin`, `installer`, `on_path_when`, `language_server`, `mcp` | chapter 06 |
| `commands/<cmd>.yaml` | `aliases`, `ecosystem`, `environment`, `local`, `does`, `downloads`, `options`, `options_combine`, `operands`, `stdin`, `subcommands`: the command's model for the guard | chapter 06 |
| `ecosystem.yaml` | `ecosystems`, `managers`, `facts`, `signals`, `dependencies`, `workspaces`, `languages` | chapter 03 |

`replaces`: list of ids of items of the same kind, each of a pack the item's pack composes (02.20–02.22).

### `data/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `<key>` | per the data name's schema | — | One entry; keys are merged across packs, each defined once. |

A data file's top level is always a map. The data names the engine reads, and their entries, are in chapter 03
("Data the engine reads").

The schema of each data name the engine reads (03.56) is published as `schemas/data/<name>.schema.json`, generated from
the type that reads it. The others are checked at load (02.38).
