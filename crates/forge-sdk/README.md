# forge-sdk

Layer 3 of Forge: the contract pack code is written against. `forge-ecosystems` and `forge-extensions` see this
crate and forge-core, nothing else (ARCHITECTURE invariant 5). It depends on forge-packs only for the code kinds,
`CodeRef<K>` and the `Inventory` trait it implements.

## Code kinds (spec 02, "Code kinds")

| Kind | Contract | Module |
|---|---|---|
| `check` | `CheckFn = fn(&ActionRequest, &Ports) -> ActionResponse` | `action` |
| `form` | `FormFn = fn(&FormInput) -> FormRead` (deps with `DepVersion`, optional `Pin`) | `ecosystem` |
| `lock-reader` | `LockReaderFn = fn(&str) -> Result<Vec<Locked>, Unreadable>` | `ecosystem` |
| `names` | `NamesCode { normalise, wildcard, layout }`; `NamesCode::AS_WRITTEN` when an ecosystem has none | `ecosystem` |
| `modules` | `ModulesCode { installed(&[FileView], &NamesCode), guess(&str, &ImportNames) }` | `ecosystem` |
| `prepare` | `PrepareFn = fn(&PrepareInput, &Ports) -> Result<Vec<EnvVar>, NotIsolated>` | `ecosystem` |
| `type-service` | `TypeServiceCode { start, configure }` → `Box<dyn TypeServer>` (questions, diagnostics, check) | `types` |
| `setup-action` | `SetupActionFn = fn(&SetupRequest, &Ports) -> SetupResponse` (edits proposed, never written) | `setup` |
| `sandbox-value` | `SandboxValueFn = fn(&SandboxRequest, &Ports) -> Result<SandboxValue, SdkError>` | `sandbox` |

## Public API

- `Registry`: `add::<K>(name, code)` (K a kind type, `forge_sdk::kind::Check` …, whose `Contract::Code` is the
  signature above), `data::<T: JsonSchema>(name)` (the schema of a data name the code reads), `get(&CodeRef<K>)`,
  `named::<K>(name)`, `entries()`, `check(&Catalog) -> Vec<RegistryIssue>` (duplicates, data conflicts, unbound
  functions, entries without a function, data without a schema), `call_check(name, json, ports)` for
  `forge internal <function>`.
- `Built { registry, grammars }`: the loader's `Inventory`; `Grammars` is what the binary parses sources with.
- `action`: `ActionRequest` / `ActionResponse` and their parts, exactly spec 08 Formats; `schemas()`.
- `Ports::of(&World)`: env, proc, http, clock. No `Home`, no `Git`.
- `files::FileView`: reads one directory's files, refusing absolute paths and `..`.
- `version`: `DepVersion` (`Known(Version)` | `Unknown`, which satisfies every range), npm ranges, PEP 440,
  Poetry constraints, PEP 508 `Requirement`, `requirements_lines`, `unpinned_requirement`, `requirements_pinning`.
- `data::DataSet`: declared data read as the registered type; `SdkError::Undeclared` for anything else (08.57).
- `docker`: Docker's socket lookup (`DOCKER_HOST`, the CLI's current context, `is_socket`, `answers` to `GET /_ping`);
  the one place pack code opens a Unix socket (resolution 82).

## Invariants

- One signature per code kind; the kind of a reference and the function's type agree by `Contract`.
- Pack code never reads the environment, runs a process or opens HTTP except through `Ports`; it opens a Unix
  socket only through `docker::answers`.
- Requests hold only what the code entry declared; accessors refuse the rest.
- No unit tests or doctests: behaviour is tested through the binary.
