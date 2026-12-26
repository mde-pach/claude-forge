# forge-sdk

Layer 3 of Forge: the contract pack code is written against. `forge-ecosystems` and `forge-extensions` see this
crate and forge-core, nothing else (ARCHITECTURE invariant 5). It depends on forge-packs only for the code kinds,
`CodeRef<K>` and the `Inventory` trait it implements.

## Code kinds (spec 02, "Code kinds")

| Kind | Contract | Module |
|---|---|---|
| `check` | `CheckFn`: `Tree(fn(&ActionRequest, &Ports) -> ActionResponse)`, or `Change(fn(&ActionRequest, &Change, &Ports) -> ActionResponse)` for one that reads only what a change does (08.28) | `action` |
| `form` | `FormFn = fn(&Value) -> Vec<Written>` (a value of a manifest or a lock → its packages) | `ecosystem` |
| `versions` | `VersionsFn = fn(&str) -> Allowed` (a version or a range → its lowest version and npm's range) | `ecosystem` |
| `names` | `NamesFn = fn(&str) -> String` | `ecosystem` |
| `modules` | `ModulesFn = fn(&[FileView]) -> Holding` | `ecosystem` |
| `probe` | `ProbeFn = fn(&ProbeInput, &Ports) -> Option<Probed>` | `ecosystem` |
| `prepare` | `PrepareFn = fn(&PrepareInput, &Ports) -> Result<Vec<EnvVar>, NotIsolated>` | `ecosystem` |
| `type-service` | `TypeServiceCode { start: StartFn, .. }`: a `Box<dyn TypeServer>`, a `RunningServer` with the questions | `types` |
| `setup-action` | `SetupActionFn = fn(&SetupRequest, &Ports) -> SetupResponse` (edits proposed, never written) | `setup` |
| `sandbox-value` | `SandboxValueFn = fn(&SandboxRequest, &Ports) -> Result<SandboxValue, SdkError>` | `sandbox` |
| `write-deps` | `WriteDepsFn = fn(&WriteDepsInput) -> Result<Vec<WrittenFile>, Unwritable>` (a rule test's `tests.deps` → its manifest) | `ecosystem` |

## Public API

- `Registry`: `add::<K>(name, code)` (K a kind type, `forge_sdk::kind::Check` …), `data::<T: JsonSchema>(name)` (the
  schema of a data name the code reads), `builtins(..)`; its issues reach the loader through `Built`, the loader's
  `Inventory` (02.47). `get::<K>(name)` is for the pack host only (clippy.toml).
- `action`: `ActionRequest` / `ActionResponse` and their parts, exactly spec 08 Formats. A response's `Attribution`
  is `SelfAttributed`, `ByFile` or `ByKey` (08.71), which says where its run at the base is made: `OnTree`, or
  `InPlace` for a tool that reads other texts for files (the request's `as_base`). `ActionResponse::failed(SdkError)` is
  the one mapping of an error, a tool that is not here included. `ConfigPlace::read` gives the settings a config file holds at a place.
- `Ports`: env, proc, http, clock and the declared tools; built by the pack host only.
- `tools`: a `ToolCall` names a declared tool's operation and what it hands it; the answer is `Read(findings)` or
  `Passed(output)`. forge-tools implements the port; `Refused` answers the kinds of code that run no tool.
- `position::Pos`: a position in a text as language servers count it, and its byte offset.
- `lsp::Lsp`: one LSP server: its lifecycle, what each file shown to it holds, its diagnostics.
- `types::LanguageClients`: the port type-service code opens its language servers through.
- `files::FileView`: reads one directory's files, refusing absolute paths and `..`.
- `version`: what each notation's specifier allows (npm, PEP 440, PEP 508, Poetry).
- `data::DataSet`: declared data read as the registered type; `SdkError::Undeclared` for anything else (08.57).

## Invariants

- One signature per code kind; the kind of a reference and the function's type agree by `Contract`.
- Pack code never reads the environment, runs a process or opens HTTP except through `Ports`; it opens a Unix
  socket only in the docker pack's socket lookup (forge-ecosystems `docker/socket.rs`). It runs a declared tool only through `Ports::tools`: never an argv of its
  own, never a tool's diagnostics parsed by hand where a reader form reads them (a report no reader form reads,
  such as import-linter's contract chains, is passed through and read by its pack code).
- `Registry::data` after `add` records that function's data; the loader refuses data a function reads that its code
  entry does not declare.
- Requests hold only what the code entry declared; accessors refuse the rest.
- No unit tests or doctests: behaviour is tested through the binary.
