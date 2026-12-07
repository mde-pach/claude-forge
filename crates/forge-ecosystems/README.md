# forge-ecosystems

Layer 3 of Forge, pack code: the bundled packs' ecosystem code and machine values, written against forge-sdk (and
forge-core's parsers). `register(&mut Registry)` registers everything; each module registers its own pack's code.

| Module | Pack | Code |
|---|---|---|
| `python` | `packs/python` | forms `requirements`, `requirements-file`, `constraints`; lock readers `toml-packages`, `pipfile-lock`; names `pep503`; modules `python-modules`; prepare `python-paths`; type service `ty`; write-deps `pyproject-deps` (`python::pyproject_deps`) |
| `typescript` | `packs/typescript` | forms `ranges`, `pin`; lock readers `npm-lock`, `pnpm-lock`, `yarn-lock`, `bun-lock`; names `scoped`; type service `typescript` (tsserver and TypeScript 7's language server); write-deps `package-json-deps` (`typescript::package_json_deps`) |
| `docker` | `packs/docker` | sandbox value `docker-socket` (data `sandbox-values`, schema registered) |

The type services drive their servers through forge-sdk's `LanguageClients` port (resolution 116). Both run on one
skeleton, the private `type_server` module (`TypeService<L: Language>`: the files shown, questions grouped by file and
kind, diagnostics with and without the change, a name's declaration, the cache of what dependencies declare); a
`Language` adds its own (`check`, `decl`, `in_import`, `deprecated`). Its server is a `Protocol`: `lsp::Lsp` (the
`initialize` handshake, documents with versions, pull diagnostics) for both, and tsserver's (its wire and its
`open`/`updateOpen` document sync) in `typescript`, chosen once by the entry's `protocol`. The TypeScript service
preloads one source of each tsconfig project among the unit's files (`ServerLaunch::files`). Not here: every `check` and `setup-action`
(forge-extensions).

Not ported from the old engine: ty's "packages without typing as Any" (`settings: python: {untyped-packages}`, 07),
which probed the pinned ty with a `reveal_type` file. It needs a ty operation in `packs/python/tools/ty.yaml` and the
project's settings in `ConfigureInput`.

## Invariants

- Formats only: which files, keys, order, and which ecosystem uses which code are the packs' data.
- One module per pack; no module looks at another's.
- A lock that does not parse is `Unreadable`, never an empty success.
- The machine is reached through `Ports` (environment, processes); the Docker socket lookup is the docker pack's `docker/socket.rs`, the one place pack code opens a Unix socket.
