# forge-ecosystems

Layer 3 of Forge, pack code: the bundled packs' ecosystem code and machine values, written against forge-sdk (and
forge-core's parsers). `register(&mut Registry)` registers everything; each module registers its own pack's code.

| Module | Pack | Code |
|---|---|---|
| `python` | `packs/python` | forms `requirements`, `requirements-file`, `constraints`; lock readers `toml-packages`, `pipfile-lock`; type service `ty`; the ecosystem `pypi`'s code `python`: names, modules, probe, prepare, write-deps (`python::pyproject_deps`) |
| `typescript` | `packs/typescript` | forms `ranges`, `pin`; lock readers `npm-lock`, `pnpm-lock`, `yarn-lock`, `bun-lock`; type service `typescript` (tsserver and TypeScript 7's language server); the ecosystem `npm`'s code `npm`: write-deps (`typescript::package_json_deps`) |
| `docker` | `packs/docker` | sandbox value `docker-socket` (data `sandbox-values`, schema registered) |

The type services drive their servers through forge-sdk's `LanguageClients` port. Both run on one
skeleton, the private `type_server` module (`TypeService<L: Language>`: the files shown, questions grouped by file and
kind, diagnostics with and without the change, a name's declaration, the cache of what dependencies declare); a
`Language` adds its own (`check`, `decl`, `in_import`, `deprecated`). Its server is a `Protocol`: `lsp::Lsp` (the
`initialize` handshake, documents with versions, pull diagnostics) for both, and tsserver's (its wire and its
`open`/`updateOpen` document sync) in `typescript`, chosen once by the entry's `protocol`. The TypeScript service
preloads one source of each tsconfig project among the unit's files (`ServerLaunch::files`). Not here: every `check` and `setup-action`
(forge-extensions).

## Invariants

- Formats only: which files, keys, order, and which ecosystem uses which code are the packs' data.
- One module per pack; no module looks at another's.
- A lock that does not parse is `Unreadable`, never an empty success.
- The machine is reached through `Ports` (environment, processes); the Docker socket lookup is the docker pack's `docker/socket.rs`, the one place pack code opens a Unix socket.
