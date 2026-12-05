# forge-ecosystems

Layer 3 of Forge, pack code: the bundled packs' ecosystem code and machine values, written against forge-sdk (and
forge-core's parsers). `register(&mut Registry)` registers everything; each module registers its own pack's code.

| Module | Pack | Code |
|---|---|---|
| `python` | `packs/python` | forms `requirements`, `requirements-file`, `constraints`; lock readers `toml-packages`, `pipfile-lock`; names `pep503`; modules `python-modules`; prepare `python-paths` |
| `typescript` | `packs/typescript` | forms `ranges`, `pin`; lock readers `npm-lock`, `pnpm-lock`, `yarn-lock`, `bun-lock`; names `scoped` |
| `docker` | `packs/docker` | sandbox value `docker-socket` (data `sandbox-values`, schema registered) |

Not here: the `type-service` code `ty` and `typescript` (they need the language-server client of
forge-services) and every `check` and `setup-action` (forge-extensions).

## Invariants

- Formats only: which files, keys, order, and which ecosystem uses which code are the packs' data.
- One module per pack; no module looks at another's.
- A lock that does not parse is `Unreadable`, never an empty success.
- The machine is reached through `Ports` (environment, processes); the Docker socket lookup is forge-sdk's `docker` helper.
