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
| `type-service` | `TypeServiceCode { start, configure }`; `start(&ServerLaunch, &dyn LanguageClients, &Ports)` → `Box<dyn TypeServer>` (questions, diagnostics, check) | `types` |
| `setup-action` | `SetupActionFn = fn(&SetupRequest, &Ports) -> SetupResponse` (edits proposed, never written) | `setup` |
| `sandbox-value` | `SandboxValueFn = fn(&SandboxRequest, &Ports) -> Result<SandboxValue, SdkError>` | `sandbox` |
| `write-deps` | `WriteDepsFn = fn(&WriteDepsInput) -> Result<Vec<WrittenFile>, Unwritable>` (a rule test's `tests.deps` → its manifest, resolution 156) | `ecosystem` |

## Public API

- `Registry`: `add::<K>(name, code)` (K a kind type, `forge_sdk::kind::Check` …, whose `Contract::Code` is the
  signature above), `data::<T: JsonSchema>(name)` (the schema of a data name the code reads), `get(&CodeRef<K>)`,
  `named::<K>(name)`, `entries()`, `check(&Catalog) -> Vec<RegistryIssue>` (duplicates, data conflicts, unbound
  functions, entries without a function, data without a schema), `call_check(name, json, ports)` for
  `forge internal <function>`; `builtins(...)` registers the engine's built-ins (forge-check's `register`, forge-guard's
  `builtins()`), which `Built` lists to the loader.
- `Built { registry, grammars }`: the loader's `Inventory`; `Grammars` is what the binary parses sources with.
- `action`: `ActionRequest` / `ActionResponse` and their parts, exactly spec 08 Formats; `schemas()`.
- `Ports::of(&World, &dyn Tools)`: env, proc, http, clock, and the declared tools. No `Home`, no `Git`.
- `tools`: the `Tools` port (resolution 106): a `ToolCall` names a declared tool's operation and what it hands it
  (args, codes, files, base tree, `RunDir::Unit`/`Own`); the answer is `Read(findings)` (the operation's reader ran,
  each finding with its fields), `Passed(output)` (no reader, 06.51) or `Skipped(note)`. forge-tools implements it
  (`forge_tools::sdk::PackTools`); `NoTools` refuses every call.
- `ActionRequest::listed(glob)` (the unit's files a file glob matches) and `settings::<T>()` (the pack's
  `forge.yaml` section); `SetupRequest::settings::<T>()`.
- `types::LanguageClients` (resolution 116): the port type-service code opens its language servers through;
  `start(&ServerLaunch, Box<dyn Wire>)` gives a `Box<dyn LanguageConnection>` (`request` → `Pending`, `notify`,
  `alive`, `stop`). The `Wire` is the code's: how messages are written and read (`JsonRpc` is LSP's, which the hub
  also answers server requests and errors with; tsserver's is the typescript pack's). forge-services implements the
  port (`rpc::Clients` over `rpc::Connection`).
- `files::FileView`: reads one directory's files, refusing absolute paths and `..`.
- `version`: `DepVersion` (`Known(Version)` | `Unknown`, which satisfies every range) and the lowest version a
  semver range admits. An ecosystem's own notations (PEP 440, PEP 508, Poetry) are its pack code's.
- `data::DataSet`: declared data read as the registered type; `SdkError::Undeclared` for anything else (08.57).

## Invariants

- One signature per code kind; the kind of a reference and the function's type agree by `Contract`.
- Pack code never reads the environment, runs a process or opens HTTP except through `Ports`; it opens a Unix
  socket only in the docker pack's socket lookup (forge-ecosystems `docker/socket.rs`, resolution 82). It runs a declared tool only through `Ports::tools`: never an argv of its
  own, never a tool's diagnostics parsed by hand where a reader form reads them (a report no reader form reads,
  such as import-linter's contract chains, is passed through and read by its pack code).
- `Registry::data` after `add` records that function's data; `Registry::check` reports data a function reads that
  its code entry does not declare.
- Requests hold only what the code entry declared; accessors refuse the rest.
- No unit tests or doctests: behaviour is tested through the binary.
