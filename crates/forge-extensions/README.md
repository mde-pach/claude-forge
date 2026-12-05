# forge-extensions

Layer 3 of Forge, pack code: the bundled packs' extensions, every `check` and `setup-action` their `pack.yaml`
`code:` lists bind, written against forge-sdk (and forge-core's parsers). `register(&mut Registry)` registers
everything; each module registers its own extension and the schema of each data name it reads.

| Module | Pack | Code |
|---|---|---|
| `docker::nonroot` | `docker` | check `docker-nonroot` (data `docker`) |
| `docker::compose::advice` | `docker/compose` | check `testcontainers-advice` (data `compose-services`) |
| `docker::compose::setup` | `docker/compose` | setup action `compose-services` |
| `docs::mentions` | `docs` | check `docs-mentions` (data `docs-mentions`) |
| `kubernetes::manifests` | `kubernetes` | check `kube-manifests` (kube-linter `lint` with the `with`'s checks) |
| `kubernetes::helm::lint` | `kubernetes/helm` | check `helm` (helm lint, helm template, kubeconform) |
| `openapi::specs` | `openapi` | check `openapi-specs` (`check: lint`: redocly/spectral; `check: breaking`: oasdiff) |
| `python::condor` | `python` | check `condor` (data `condor`) |
| `python::env_example` | `python` | check `env-example-py` |
| `python::import_linter` | `python/import-linter` | check `import-linter` |
| `python::public_api` | `python/library` | check `public-api-py` |
| `python::pinned_requirements` | `python/pip` | check `pinned-requirements` |
| `python::drf_permissions` | `python/django/drf` | check `drf-permissions` |
| `python::alembic` | `python/sqlalchemy/alembic` | checks `alembic-fk-index`, `squawk-alembic` |
| `python::pytest_settings` | `python/pytest` | setup action `settings` |
| `supply_chain::new_deps` | `supply-chain` | check `new-deps` (data `new-deps`) |
| `terraform::tflint` | `terraform` | check `tflint` (data `tflint`) |
| `typescript::env_example` | `typescript` | check `env-example-ts` |
| `typescript::snapshot_stale` | `typescript` | check `snapshot-stale` |
| `typescript::public_api` | `typescript/library` | check `public-api-ts` |
| `typescript::prisma_drops` | `typescript/prisma` | check `prisma-drops` |
| `typescript::test_runners` | `typescript` | setup action `test-runners` |

Not here: the ecosystems' code and the `docker-socket` sandbox value (forge-ecosystems), the `type-service` code
`ty` and `typescript` (resolution 83).

`cargo run -p forge-extensions --example load_catalog` loads the bundled packs with both registries and prints
the registry's issues and the loader's errors.

## Invariants

- An extension reads only its request: the run's files, the change and its base copies, the roles, data and
  tools its code entry declares (spec 08.57); an undeclared one is a `forge-failure` note.
- Tools run only as the request's resolved command lines, through `Ports::proc`; the extension adds its
  operation's arguments and reads the tool's output itself. A tool the request gives as unavailable is a skip.
- An extension never fails a run by its own failure (08.60): its typed `ExtError` becomes a skip or a note
  (`support::respond`), a setup action's becomes `Failed` (`support::propose`).
- No accept filtering (08.61), no git, no environment read but through `Ports`, nothing written outside the
  call's `tmp`; setup actions propose edits and never write.
- No unit tests or doctests: behaviour is tested through the binary (the rules' `tests:`).
