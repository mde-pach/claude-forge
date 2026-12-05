# forge-tools

Layer 4 of Forge. Every external program Forge runs goes through this crate (spec 06). It holds no tool
names: everything about a tool comes from its pack's tool file, through the Catalog.

| Module | Owns |
|---|---|
| `spec` | `ToolSpec`: each tool file section typed once (version reading, operations, launch, config, audit, readers, diagnostics, pin). Range layout (06.33) is checked here; template placeholders (06.38) are checked by the loader. `ToolSpecs` is built from the Catalog. |
| `resolve` | `ToolResolver::resolve`: one function answers "which executable, which version" (substitutes, then project, then pinned cache, then path). `ToolTable` is the per-run value of `Resolution = Result<ResolvedTool, Unavailable>`, and it can be saved and loaded. |
| `provision` | `Provisioner`: pins, release downloads checked against their sha256 under a per-tool lock, installer packages, remembered failures, PATH directories (`link_path_dirs`, `path_dirs`, `session_path`). |
| `runner` | `ToolRunner`: the one place that builds an `Invocation` (search PATH, tool env/unset) and runs it through core's `Proc`. |
| `ops` | `bind(table, resolver, unit, OpCall) -> BoundOp`, or a typed `Refusal`. `BoundOp::words/invocation/run` turn placeholders into argv. Also usage errors, and code names across releases. |
| `read` | `ReaderSpec::read(output, ctx) -> ReadOutcome` (`Hits` or a typed skip note). Handles lines, JSON and annotation formats, then `Hit::finding(rule)`. `read::diagnostics` covers summary, location, fix and unresolved-import forms. |
| `config` | `location` / `configured` / `personal_layer` (06.56–06.66), and dialects (TOML, JSON, YAML, JS module). Layer rendering (`render_forge_layer`, `include_edits`, `owned_key_edits`, `render_personal_layer`, `replaced_keys`) returns text. It never writes: forge-apply is the only writer. |
| `audit` | `AuditSpec`, `judge`, `code_on`, `codes_in_text` → `AuditStatus` (06.104–06.113). Writing the test files is the caller's job. |
| `serve` | Launch candidates (`Candidate`) and `choose` for forge-services (06.120, 06.123). |
| `unit` | `UnitView`: what resolution needs from a unit. It is a port until forge-model provides one. |

Caches are values, never globals: `ToolTable`, `VersionCache` (`<state>/facts/tool-versions.json`, LRU) and
`Provisioner`.

## Example

```sh
cargo run -p forge-tools --example resolve -- /tmp/forge-home ruff gitleaks biome
```

This loads the bundled packs and resolves the named tools into a fresh Forge home, installing pinned tools for
real (release download plus sha256 check, or the installer package). Tool files the spec refuses are listed and
left out.
