# forge-core

Layer 0 of Forge: the types and doors every other crate stands on. It depends on no other Forge crate.

Modules:

- `ids` — validated ids (`PackId`, `RuleId`, `CapabilityId`, `SetupId`, `ToolId`, `RoleName`, `CommandId`) and path components (`SessionId`, `ReleaseVersion`, `PathComponent`); `Arc<str>` inside, cheap to clone.
- `output` — `Finding` (rule, `Severity`, `Location`, related locations, code, message), `Note` (`NoteKind`, `NoteSubject`, text), `Output`; their agent, person and JSON forms.
- `world` — `World { env, home, proc, git, http, clock }`, built once by `World::from_process()`: `Env` (the environment read once, typed `FORGE_*`/`CLAUDE_*` accessors), `Home` (cache and state layout, tool cache layers, `RepoId`), `Proc` (`Invocation` builder, process groups, timeouts; runs to the end, detached, `exec`, or `spawn_piped` for a long-lived child whose stdio the caller holds — `PipedChild` kills its group on drop), `Git`/`GitRepo`, `Http` (HTTPS only, size limit, sha256), `Clock`.
- Utilities — `glob` (one dialect, explicit `Star`/`Hidden`), `jsonc` (positional, spans), `yaml` (strict, with positions), `toml_doc`, `ini` (configparser rules, explicit `KeyCase`), `version` (semver and ranges), `fs` (atomic writes, unique temp names), `hash` (`Sha256Hex`), `shell` (split/quote), `relpath` (lexical normalisation), `archive` (tar.gz/zip extraction), `platform`.

Invariants:

1. Only `world` reads the environment, starts processes, opens connections or reads the wall clock; each such call
   site carries `#[expect(clippy::disallowed_methods)]`, and nothing outside this crate has one.
2. Every failure is a `thiserror` type of its module; no `String` errors, no silent fallbacks (a bad glob is an error).
3. No unit tests or doctests: behaviour is tested through the binary (`forge-tests`).
4. No pack, tool, language or role name in this crate: it names kinds, packs name things.
