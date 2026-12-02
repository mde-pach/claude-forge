<!-- Generated from the built-in packs by crates/forge-packs/tests/spec_tables.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-packs --test spec_tables -->

## 13. Packs and rules: `openapi`

### openapi

OpenAPI documents, whatever the language that serves them.

Detected by: a file matching `**/openapi.yaml`, `**/openapi.yml`, `**/openapi.json`, `redocly.yaml`, `.spectral.yaml`, `.spectral.yml`, `.spectral.json`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `openapi/config-ratchet` | The OpenAPI linter config is not loosened: in redocly.yaml or .spectral.yaml a rule lowered (error > warn > info / hint > off) or removed, an extends entry removed or an overrides entry added, and new entries in .redocly.lint-ignore.yaml, are reported; loosening the linter is the user's decision: ask them. | any: `redocly.yaml`, `.redocly.yaml`, `.spectral.yaml`, `.spectral.yml`, `.redocly.lint-ignore.yaml` | keys `extends` no-removed-entries; `rules.*` no-loosen; `rules.*` no-removed-entries; `rules.*` no-new-entries; `overrides` no-new-entries in `redocly.yaml`, `.redocly.yaml`, `.spectral.yaml` or `.spectral.yml`<br>keys `*.*.*` no-new-entries in `.redocly.lint-ignore.yaml` |
| `openapi/lint` | OpenAPI documents pass the project's linter on the lines the change adds: the pinned Redocly CLI with redocly.yaml, the pinned Spectral CLI with .spectral.yaml (.yml, .json), both when both are configured, else Redocly's recommended rules; errors count. | any: `**/*.yaml`, `**/*.yml`, `**/*.json` | check lint: a shell script calling `forge_do redocly lint`, `forge_do spectral lint`, `forge_openapi_specs` (when `**/*.yaml`, `**/*.yml` or `**/*.json` changes) |
| `openapi/no-breaking` | A changed OpenAPI document has no breaking change against its base version (oasdiff breaking, level ERR: removed paths and fields, new required parameters, narrowed types), $refs to other files included; a breaking change is the user's decision: ask them. | any: `**/*.yaml`, `**/*.yml`, `**/*.json` | check lint: `forge_once forge_do oasdiff diff $(forge_openapi_specs)` (when `**/*.yaml`, `**/*.yml` or `**/*.json` changes) |

Extensions (§6.4; code: `crates/forge-extensions/src/openapi`):

| Extension | What it decides | Reads | Called by |
|---|---|---|---|
| `forge_openapi_specs` | The repository's OpenAPI documents, read from their content, for forge_do. | the change | `openapi/lint`, `openapi/no-breaking` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `openapi/contract-test` | Testing a running API against its OpenAPI document with Schemathesis, which generates requests from it. | on-demand | The task changes REST endpoints described by an OpenAPI document.<br>The task asks whether an API matches its OpenAPI document. | wherever its pack is |
