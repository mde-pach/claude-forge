# forge-tools

Layer 4 of Forge. Every external program Forge runs goes through this crate (spec 06). It holds no tool
names: everything about a tool comes from its pack's tool file, through the Catalog.

| Module | Owns |
|---|---|
| `spec` | `ToolSpecs`: the Catalog's tools by id. Every section is typed once, in forge-packs `model` (`tool_reader`, `tool_diagnostics`, `tool_audit`, `tool_config`, `tool_provision`, `tool_version`, `tool_serve`), and checked when the tool file loads; forge-tools borrows those types and adds the behaviour. |
| `resolve` | `ToolTable`: the one tool table of a Project (built by forge-project alone, `ToolTable::new(TableParts)`): its specs, search path, version cache, provisioner (under the invocation's `Downloads`) and servers. `ToolTable::resolve(unit, tool)` answers "which executable, which version" (substitutes, then project, then pinned cache, then path) once per (tool, unit) per process; `configured` / `project_configures` answer the plan. `Resolutions` is a view over the table's resolutions a report lists (the pairs asked, read from the one memo). |
| `provision` | `Provisioner` (the table's): pins, release downloads checked against their sha256 under a per-tool lock, installer packages, remembered failures, PATH directories (`link_path_dirs`, `path_dirs`). |
| `runner` | `ToolRunner`: the one place that builds an `Invocation` (search PATH, tool env) and runs it through core's `Proc`. |
| `ops` | `bind(table, unit, OpCall) -> BoundOp`, or a typed `Refusal`. `BoundOp::words/invocation/run` turn placeholders into argv; `OpOutcome::output` is the one reading of an outcome outside a rule run (06.47–06.50). Also usage errors, and code names across releases. |
| `read` | `read(reader, output, ctx) -> ReadOutcome` (`Hits` or a typed skip note). Handles lines, JSON and annotation formats, then `Hit::finding(rule)`. `read::diagnostics` covers summary, location, fix and unresolved-import forms. |
| `config` | `location` / `configured` / `personal_layer` (06.56–06.66), and dialects (TOML, JSON, YAML, JS module). Layer rendering (`render_forge_layer`, `include_edits`, `owned_key_edits`, `render_personal_layer`, `replaced_keys`) returns text. It never writes: forge-apply is the only writer. |
| `audit` | `RunsWith` (what the config a tool runs with says of codes), `judge` → `AuditStatus` (06.104–06.113). Writing the test files is the caller's job. |
| `serve` | `Places`: the server of a tool's `language_server` a unit runs, its program and its files found among their launch candidates, or `NotFound`, why there is none (06.123). |
| `served` | The served port (06.155): `Servers` (`served`: an operation a running server answers; `verdicts`: a code question's answers, or `NoAnswer`), which forge-services' `Running` implements and the ToolTable holds; forge-check asks a server through it alone. |
| `unit` | `UnitView`: what resolution needs from a unit. A port: forge-app answers it from the plan (`FactsUnits`). |
| `format` | `Formatters`: bytes as the active formatter covering their path leaves them (10.13). |
| `launch` | `Launch`: a tool as the agent's own calls run it, kept with the identities of what it was made from (06.102, 06.150). |
| `provided` | Provided values: another tool's operation run once per unit and run, kept across runs (06.151). |
| `versions` | `VersionCache`: what each executable identity answers, across runs (06.12). |
| `run_files`, `output` | What Forge writes and reads beside one run; what a tool printed, escape sequences removed (06.46). |
| `sdk` | `PackTools`: the SDK's tool port, a pack code's `ToolCall` run and read here. |

Caches are values, never globals: the `ToolTable` holds the `VersionCache` (`<state>/facts/tool-versions.json`, LRU)
and the `Provisioner`.

