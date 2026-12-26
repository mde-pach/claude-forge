# forge-core

Layer 0 of Forge: the types and doors every other crate stands on. It depends on no other Forge crate.

Modules:

- `ids` — validated ids (`PackId`, `RuleId`, `CapabilityId`, `SetupId`, `ToolId`, `RoleName`, `CommandId`) and path components (`SessionId`, `ReleaseVersion` (an exact version, compared as one), `PathComponent`); `Arc<str>` inside, cheap to clone; `AgentNames`, the names the agent uses for active capabilities and catalogues.
- `output` — `Finding` (rule, `Severity`, `Location`, related locations, code, message), `Note` (`NoteKind`, `NoteSubject`, text), `Output`; their agent, person and JSON forms.
- `config` — the one reader of a configuration: the person's optional file, or data embedded in Forge, as strict YAML of one shape.
- `world` — `World { env, home, proc, git, http, clock }`, built once by `World::from_process()`: `Env` (the environment read once, typed `FORGE_*`/`CLAUDE_*` accessors), `Home` (cache and state layout, one function per path, tool cache layers, `RepoId`, the debug log state files tell), `Proc` (`Invocation` builder, process groups, timeouts; runs to the end, detached, `exec`, or `spawn_piped` for a long-lived child whose stdio the caller holds — `PipedChild` kills its group on drop; `kill_group` signals a group through rustix), `Git`/`GitRepo`, `Http` (HTTPS only, size limit, sha256, the release mirror of `<config>/downloads.yaml`), `Clock`; `interrupt`, the signals port (INT, HUP, TERM taken once per process: a commit run's `Guard`, a long command's `Hold` with its cleanup).
- Texts a pack writes, each parsed once where it is read — `pattern` (the one regular expression, 03.61), `template` (`{name}` over the vocabulary of its place), `json_template` (JSON whose strings are templates), `glob` (one dialect, explicit `Hidden`).
- Utilities — `jsonc` (positional, spans), `json_edit` (`JsonDoc`: a JSON(C) object edited in place by spans), `keypath` (the one key-path language over a document read as a value), `yaml` (strict, and lenient for the project's own files), `yaml_edit` (edited in place, or refused), `tree` (the nodes of a JSON(C) or YAML text with their places), `toml_doc` (read as JSON; the walk to a table being edited), `ini` (configparser rules), `number` (one reading of a number across formats), `lines` (the line diff, logical lines), `text` (texts made of parts), `undo` (the way back from an edited text), `failure` (why a process failed, from its output), `random`, `version` (semver and ranges), `fs` (the one atomic write, `Mode::Private` for the state and cache roots: files 0600, directories 0700; `append` of whole lines in one write; `Lock`, the one cross-process lock with a wait that ends in `LockError::Locked`), `state` (`StateFile<T>`: Forge's JSON state, absent or unreadable is the default with a debug line, `update` under the file's lock), `file_uri` (`file://` URIs, percent-encoded), `hash` (`Sha256Hex`), `shell` (quoting, brace expansion), `relpath` (lexical normalisation), `archive` (tar.gz/zip extraction), `release` (a pinned release fetched under its lock: download, sha256, extraction into a stage; used by forge-tools and forge-launcher), `platform`.

Invariants:

1. Only `world` reads the environment, starts processes, opens connections or reads the wall clock; each such call
   site carries `#[expect(clippy::disallowed_methods)]`, and nothing outside this crate has one.
2. Every failure is a `thiserror` type of its module; no `String` errors, no silent fallbacks (a bad glob is an error).
3. No unit tests or doctests: behaviour is tested through the binary (`forge-tests`).
4. No pack, tool, language or role name in this crate: it names kinds, packs name things.
