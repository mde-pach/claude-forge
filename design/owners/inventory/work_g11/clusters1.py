P='packs/'
T='packs/typescript/'
Y='packs/python/'
C=[]
def c(concept, owner_now, owner_should, impls, diffs, enforce):
    C.append(dict(concept=concept, owner_now=owner_now, owner_should=owner_should, implementations=impls, differences=diffs, enforce=enforce))

# ---------- supply chain / managers ----------
c("release cooldown duration",
 "none (engine constant crates/forge-check/src/exec/keys.rs:31 for `at_least: cooldown`; every setup and description restates its own number)",
 "one pack data value (e.g. packs/supply-chain/data/cooldown.yaml `seconds`), read by `at_least: cooldown`, by the new-deps extension and by setups through a `{cooldown}` placeholder converted per unit",
 ["crates/forge-check/src/exec/keys.rs:31 (COOLDOWN_SECONDS = 3*86_400)",
  P+"supply-chain/rules/new-npm-dep-exists.yaml:6 (cooldown_seconds: 259200)", P+"supply-chain/rules/new-pypi-dep-exists.yaml:6 (cooldown_seconds: 259200)",
  T+"npm/rules/release-age.yaml:1 (description '3 days')", T+"bun/rules/release-age.yaml:1 ('3 days ... >= 259200')", T+"pnpm/rules/release-age.yaml:1 ('3 days ... 4320')", T+"yarn/rules/release-age.yaml:1 ('3 days ... 4320')",
  T+"npm/setups/setup/setup.yaml:1,13,29 ('7 days')", T+"bun/setups/setup/setup.yaml:12 (minimumReleaseAge: 604800)", T+"pnpm/setups/setup/setup.yaml:9 (10080 min)", T+"yarn/setups/setup/setup.yaml:10 (npmMinimalAgeGate: 10080)",
  Y+"uv/rules/exclude-newer.yaml:1 ('3 days')", Y+"uv/setups/setup/setup.yaml:18 (exclude-newer: '7 days')", Y+"uv/pack.yaml:8 (norm '7 days')", T+"npm/policies/release-age-command.yaml"],
 ["bun project: forge apply writes minimumReleaseAge 604800 (7 days) and says 'at least 7 days'; typescript/bun/release-age accepts any value >= 259200 (3 days), so a later edit to 259200 passes while setup/norm promised 7 days",
  "pnpm/yarn: setup writes 10080 minutes; rule floor is the engine's 3 days (4320) restated in the description by hand",
  "uv: setup and norm write '7 days'; exclude-newer description says 3 days (engine constant)",
  "supply-chain new-deps: passes cooldown_seconds 259200 itself, not the engine constant; changing COOLDOWN_SECONDS to 7 days leaves new-deps at 3 days and every description saying 3 days/4320"],
 "Move the value to one pack data key; delete COOLDOWN_SECONDS and the extension's `cooldown_seconds` argument; setups and descriptions use `{cooldown}` placeholders; CI pattern check refusing the literals 259200|604800|10080|4320|'[37] days' in packs/ outside that data file")

c("lock files and lock command of a package manager",
 "none (data locks.<pm> for lock-updated text; ecosystem.yaml locks for readers; tool `lock` op for lock-sync; environment-setup globs)",
 "the manager's ecosystem.yaml `locks` entry (forge-packs Catalog) carrying files, rank and the op that writes it; data locks.<pm> and the agent text derived from the tool op's argv",
 [T+"npm/data/locks.yaml:12-13 (npm install --package-lock-only, rank 2)", T+"bun/data/locks.yaml:11-12 (bun install --lockfile-only, rank 4)", T+"pnpm/data/locks.yaml:11-12 (rank 1)", T+"yarn/data/locks.yaml:11-12 (rank 3)", Y+"uv/data/locks.yaml:8",
  T+"npm/ecosystem.yaml:11 (rank 40)", T+"bun/ecosystem.yaml:6 (rank 10)", T+"pnpm/ecosystem.yaml:8 (rank 20)", T+"yarn/ecosystem.yaml (rank 30)", Y+"uv/ecosystem.yaml (rank 10)",
  T+"bun/tools/bun.yaml:74 (lock: install --lockfile-only --ignore-scripts)", T+"yarn/tools/yarn.yaml:70", T+"pnpm/tools/pnpm.yaml", T+"npm/tools/npm.yaml", Y+"uv/tools/uv.yaml:72",
  T+"npm/setups/environment/setup.yaml:8", T+"pnpm/setups/environment/setup.yaml", T+"yarn/setups/environment/setup.yaml:10", T+"bun/setups/environment/setup.yaml"],
 ["stale bun.lock: agent is told `bun install --lockfile-only` (data, scripts run) while lock-sync relocks with `--ignore-scripts` (tool op)",
  "repo holding both bun.lock and package-lock.json: lock-updated ranks npm 2 before bun 4 while the dependency readers rank bun 10 before npm 40, so the lock said to the agent and the lock read for dependencies differ",
  "npm-shrinkwrap.json is a lock in npm/setups/environment but not in data locks.npm files nor lockfile-lint read.names"],
 "Derive data locks.<pm> (command text, files) from ecosystem `locks` plus the tool's `lock` op at load; forge-packs validation refuses a locks data file; one rank order")

c("operations lock-sync asks of a manager's tool",
 "crates/forge-check/src/functions/locks.rs:22-23 (CHECK_OP='lock-check', WRITE_OP='lock')",
 "pack data: the lock-sync rule's `with` (or the ecosystem `locks` entry) names the check and write ops; forge-packs validates them against the tool's ops at load",
 ["crates/forge-check/src/functions/locks.rs:22", "crates/forge-check/src/functions/locks.rs:23", T+"npm/tools/npm.yaml", T+"pnpm/tools/pnpm.yaml", T+"yarn/tools/yarn.yaml", T+"bun/tools/bun.yaml:57-80", Y+"uv/tools/uv.yaml:72"],
 ["a manager tool naming its op `lock-verify` loads fine and lock-sync fails at run time ('the tool has no op lock-check'); the contract is checked nowhere at load"],
 "INV4: remove the op-name literals from forge-check; `with: {tool, check: <op>, write: <op>}` typed in the Catalog with an {op:} reference checked at load")

c("project environment made from the lock by the manager's sync (setup)",
 "none (8 copied setup files)",
 "one generic setup derived by forge-app setups from ecosystem `locks` + the manager tool's `sync` op (or one shared setup template parameterised by manager)",
 [T+"npm/setups/environment/setup.yaml", T+"pnpm/setups/environment/setup.yaml", T+"yarn/setups/environment/setup.yaml", T+"bun/setups/environment/setup.yaml", Y+"uv/setups/environment/setup.yaml", Y+"poetry/setups/environment/setup.yaml", Y+"pdm/setups/environment/setup.yaml", Y+"pipenv/setups/environment/setup.yaml"],
 ["only yarn's copy is gated on js.yarn berry in its own `when`; the others are not",
  "Python copies' comment cites typescript/typecheck (copy-paste); lock globs restate data locks.<pm>.files (npm copy includes npm-shrinkwrap.json, data does not)"],
 "Generate it from ecosystem locks; pack validate refuses a setup whose only action is {op: sync} of the manager tool")

c("lock kept in sync rule per manager",
 "none (one rule per manager, same body)",
 "one rule over the active manager (lock-sync `with: {tool: '{js.pm}'}`) or the ecosystem locks entry",
 [T+"npm/rules/lock-sync.yaml", T+"bun/rules/lock-sync.yaml", T+"pnpm/rules/lock-sync.yaml:13-26", T+"yarn/rules/lock-sync.yaml:14-28", Y+"uv/rules/lock-sync.yaml"],
 ["pnpm/yarn no_match cases 1 and 3 identical (yarn's up to key order); comment points to crates/forge-cli/tests/check.rs which does not exist; no copy has a stale-lock case"],
 "One rule parameterised by the manager fact; CI check for byte-identical rule bodies across packs")

c("value-taking options of a Python manager's add/install/run subcommands",
 "none (uv add's list and conda run's list copied)",
 "each manager's own command model (packs/python/<pm>/commands/<pm>.yaml) with its own grammar; shared lists only through a command-model `extends`",
 [Y+"uv/commands/uv.yaml:23", Y+"pdm/commands/pdm.yaml:13", Y+"pipenv/commands/pipenv.yaml:14", Y+"poetry/commands/poetry.yaml:13", Y+"commands/pipx.yaml:6", Y+"commands/conda.yaml:13", Y+"commands/hatch.yaml", Y+"commands/pixi.yaml", Y+"commands/rye.yaml"],
 ["`poetry add --optional psycopg2` (Poetry 1, --optional is a flag): model classes --optional as value-taking, psycopg2 is swallowed, the guard sees an add with no package",
  "hatch/rye/pipenv/poetry run take no -n/--name/--prefix, yet their models carry conda run's [-n,--name,-p,--prefix,-e,--environment]"],
 "Per-manager option lists verified against each CLI's --help (a pack test per model); CI check refusing identical option lists across command files of different tools")

c("pip install and uv tool run option model",
 "none",
 "packs/python/pip/commands/pip.yaml for pip install, packs/python/commands/uvx.yaml for tool run; uv.yaml refers to them",
 [Y+"uv/commands/uv.yaml:14", Y+"pip/commands/pip.yaml:10", Y+"uv/commands/uv.yaml:47-50", Y+"commands/uvx.yaml:2-5"],
 ["identical today; uv's run / tool install / tool run repeat one ~30-option list"],
 "Command-model alias/extends (as grep.yaml `aliases`) so `uv pip install` and `uv tool run` reuse pip/uvx")

c("JS package manager command grammar (npm/pnpm/yarn/npx/pnpx/bun/bunx)",
 "none (yarn.yaml and npm.yaml copied from pnpm.yaml)",
 "one command model per manager with its own options; exec blocks shared by alias",
 [T+"npm/commands/npm.yaml:14,19,23,26,31", T+"npm/commands/npx.yaml:2", T+"pnpm/commands/pnpm.yaml:14,33,38,51", T+"pnpm/commands/pnpx.yaml:1", T+"yarn/commands/yarn.yaml:15,20,34,52", T+"bun/commands/bun.yaml:24,29", T+"bun/commands/bunx.yaml:5"],
 ["`npm install -C foo`: npm has no -C, the model takes `foo` as its value", "`yarn -C x add lodash`: yarn rejects -C; the model reads x as its value and goes on",
  "pnpm.yaml lists yarn-only subcommands (constraints, plugin, explain...), yarn.yaml lists pnpm-only ones (store, deploy, approve-builds...)"],
 "Pack test per command model generated from the CLI's own option list; CI check refusing identical `value:` lists in two command files")

c("where a launched package's binary is installed (exec.installed layout)",
 "pack command models (6 copies) plus engine literals",
 "the command models' exec.installed (pack data), read by the extensions through forge-sdk",
 [T+"npm/commands/npm.yaml:26,31", T+"npm/commands/npx.yaml:5", T+"bun/commands/bun.yaml:24,29", T+"bun/commands/bunx.yaml:5",
  Y+"uv/commands/uv.yaml:50 (.venv/bin/{name})", Y+"commands/uvx.yaml:5",
  "crates/forge-extensions/src/supply_chain/new_deps/mod.rs:172 (node_modules literal)", "crates/forge-extensions/src/typescript/test_runners/mod.rs:207 (node_modules/{name}/package.json)"],
 ["UV_PROJECT_ENVIRONMENT=.env-py: `uv tool run ruff` is judged against .venv/bin/ruff while python/uv/ecosystem.yaml:31 finds the environment from UV_PROJECT_ENVIRONMENT first",
  "engine extensions hard-code node_modules (INV4) instead of reading exec.installed"],
 "INV4: forge-sdk exposes the installed-layout of a manager; CI grep for 'node_modules' in crates/forge-extensions")

c("text naming a remote launch spec",
 "pack data exec.remote (uv.yaml:50, uvx.yaml:5) with an engine fallback",
 "pack data only (exec.remote required where remote launches exist)",
 [Y+"uv/commands/uv.yaml:50", Y+"commands/uvx.yaml:5", "crates/forge-guard/src/decider/ephemeral.rs:203 (unwrap_or(\"a version or source\"))"],
 ["identical text today; a model without exec.remote gets the engine's English fallback"],
 "Make exec.remote required in the Catalog type (DR4: no Option for meaning) and delete the fallback literal")

c("docker-like CLI global/value options",
 "none (3 identical files)",
 "packs/docker/commands/docker.yaml; podman and docker-compose as aliases",
 [P+"docker/commands/docker.yaml:2", P+"docker/commands/podman.yaml:2", P+"docker/compose/commands/docker-compose.yaml:2"],
 ["`docker -c prod volume rm data`: -c (docker's --context short form) is not a value option, `prod` is read as the subcommand and docker-volumes does not ask",
  "compose-only flags (-f, -p, --profile, --project-directory) are value options of plain docker"],
 "aliases: [podman] in docker.yaml (grep.yaml shows the mechanism); CI check for identical option lists")

c("cloud CLI value options (gcloud/doctl/az)",
 "none (one 14-item list in 3 files)",
 "each CLI's own command model",
 [P+"safety/commands/gcloud.yaml:2", P+"safety/commands/doctl.yaml:2", P+"azure/commands/az.yaml:2"],
 ["identical lists mixing all three CLIs' flags: az --subscription/-g, doctl -t/--access-token, gcloud --configuration; a boolean flag of one CLI listed as value for another swallows the next word"],
 "Per-CLI lists; CI identical-list check")

c("read and recursive-grep commands steered to Serena",
 "packs/code/policies/use-serena.yaml (hand lists)",
 "the command models' `does: read` / grep aliases (packs/code/commands/*.yaml), matched by kind in the policy",
 [P+"code/policies/use-serena.yaml:13-21", P+"code/commands/grep.yaml:1", P+"code/commands/rg.yaml", P+"code/commands/cat.yaml", P+"code/commands/sed.yaml", P+"code/commands/bat.yaml"],
 ["policy lists ugrep and ag, which have no command model; `rg foo src/` with files in @serena-code is not matched by the files-scoped branch (rg only in the unscoped branch), grep is"],
 "Guard matcher by command kind (does: read / search) instead of name lists")

c("TypeORM CLI tool and command model per binary",
 "none (3 tool files, 3 command files)",
 "one tool with several binaries (tool model feature) and one command model with aliases",
 [T+"typeorm/tools/typeorm.yaml", T+"typeorm/tools/typeorm-ts-node-esm.yaml", T+"typeorm/tools/typeorm-ts-node-commonjs.yaml", T+"typeorm/commands/typeorm.yaml", T+"typeorm/commands/typeorm-ts-node-esm.yaml", T+"typeorm/commands/typeorm-ts-node-commonjs.yaml"],
 ["ts-node-esm and ts-node-commonjs tool files are byte-identical (verified md5); typeorm.yaml differs only in range from 0.3.0 vs 0.3.2 and source text; the 3 command files are byte-identical"],
 "Tool model `binaries:` (engine change, say first) or command `aliases`; CI byte-identical file check")

c("git checkout and restore value options",
 "packs/git/commands/git.yaml (one list copied to both)",
 "git.yaml, one list per subcommand",
 [P+"git/commands/git.yaml:7", P+"git/commands/git.yaml:12"],
 ["`git checkout --pathspec-from-file=paths.txt` discards listed files; files_from is declared only for restore, so git-discard sees no paths; restore gets checkout's -b/-B/--orphan"],
 "Pack test cases for checkout --pathspec-from-file")

c("how a Python manager adds a dependency (norm, guard reason, migration guides)",
 "none (manager.add in command models; norms; guide texts with `uv add`)",
 "the command model's manager.add/reason (pack data), referenced by norms and guides through a placeholder",
 [Y+"pdm/pack.yaml:6", Y+"pdm/commands/pdm.yaml:3-6", Y+"pipenv/pack.yaml:6", Y+"pipenv/commands/pipenv.yaml:3-6", Y+"poetry/pack.yaml:6", Y+"poetry/commands/poetry.yaml:3-7",
  Y+"adal/pack.yaml:13", Y+"appdirs/pack.yaml:12", Y+"cx-oracle/pack.yaml:12", Y+"databricks-cli/pack.yaml:13", Y+"django/pack.yaml:46", Y+"duckduckgo-search/pack.yaml:11",
  Y+"pytest/capabilities/coverage-gaps.yaml:9"],
 ["pdm: norm says `pdm add --dev <pkg>`, guard reason says `-dG dev`", "Poetry project declaring adal: `forge use migrate-msal` says `uv add msal` / `uv remove adal` while the poetry norm and guard say `poetry add`",
  "pytest coverage-gaps capability says `uv run --with pytest-cov` under poetry/pdm/pipenv too",
  "pdm/pipenv/poetry state the manager twice (managed_by: python.pm and manager.fact: python.pm)"],
 "A `{pm.add}` / `{pm.remove}` text placeholder resolved from the active manager's command model; CI grep refusing '`uv add' in packs/python/*/pack.yaml migration guides")

c("dependency sections of a manifest (package.json, pyproject)",
 "packs/typescript/ecosystem.yaml:40 and packs/python/{,poetry/,uv/}ecosystem.yaml dependencies (Catalog/ProjectFacts); restated in the new-deps extension",
 "forge-model ProjectFacts dependencies (from ecosystem data), exposed to extensions through forge-sdk",
 [T+"ecosystem.yaml:36-48", Y+"ecosystem.yaml:69-80", Y+"poetry/ecosystem.yaml:5-13", Y+"uv/ecosystem.yaml:15-21",
  "crates/forge-extensions/src/supply_chain/new_deps/npm.rs:12 (NPM_SECTIONS)", "crates/forge-extensions/src/supply_chain/new_deps/npm.rs:15", "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:11 (REQUIREMENT_KEYS)", "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:15 (CONSTRAINT_KEYS)", "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:19 (NOT_PACKAGES)", "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:56", "crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:106"],
 ["[tool.poetry.dependencies] python = \"^3.11\": poetry ecosystem reads it (no skip on that key) while new-deps skips `python` everywhere",
  "package.json packageManager 'pnpm@9': the ecosystem's rank-11 source makes pnpm an npm dependency; new-deps ignores it",
  "package.json with comments (JSONC): ecosystem strict json and serde_json both refuse; agree"],
 "forge-sdk call returning the change's added dependencies per ecosystem; delete the key lists from forge-extensions; CI grep for 'devDependencies' / 'tool.poetry' in crates/")

c("whether a Python unit publishes a library",
 "crates/forge-model/src/facts.rs:279 Facts::library from packs/python/ecosystem.yaml:100 `libraries`",
 "forge-model Facts::library (03.37), exposed to extensions through forge-sdk",
 [Y+"ecosystem.yaml:97-120", "crates/forge-model/src/facts.rs:279", "crates/forge-extensions/src/python/condor.rs:334 (library)", "crates/forge-extensions/src/python/condor.rs:341 (publishes)", Y+"library/pack.yaml:3"],
 ["pyproject with name and build-system, no scripts, no classifiers, CI uploading to PyPI: ecosystem/Facts say library (published: pypi branch), condor says Application (requires classifiers)",
  "manage.py at src/site/manage.py: ecosystem `not files **/manage.py` says not a library; condor (unit.is_file(\"manage.py\")) says library"],
 "forge-sdk `unit.is_library(ecosystem)`; delete condor's library()/publishes(); clippy disallowed-method none possible, so a CI grep for 'build-system' in crates/forge-extensions")

c("whether a YAML file is a Kubernetes manifest",
 "two answers: packs/kubernetes/pack.yaml:2-7 (kind/group lists) and crates/forge-extensions/src/kubernetes/manifests.rs:83 is_manifest",
 "pack data (a role kubernetes-manifests by content, as the pack's when) read by the extension through call.in_role",
 [P+"kubernetes/pack.yaml:2-7", "crates/forge-extensions/src/kubernetes/manifests.rs:83"],
 ["a Backstage catalog-info.yaml (apiVersion: backstage.io/v1alpha1, kind: Component) in a Kubernetes repo: the pack's when excludes it, is_manifest counts it (any top-level apiVersion+kind) and kube-linter is run on it"],
 "Role `kubernetes-manifests` with the pack's content patterns; extension asks in_role; delete the line scanner")

c("language of a path by extension",
 "pack data `languages.<lang>.files` (packs/python/ecosystem.yaml:121-124, packs/typescript/ecosystem.yaml:86-97)",
 "Catalog languages (forge-packs), exposed through forge-sdk",
 [Y+"ecosystem.yaml:121-124", T+"ecosystem.yaml:86-97", "crates/forge-extensions/src/docs/mentions.rs:49 (Lang::of)", Y+"data/comments.yaml:5", T+"data/comments.yaml:6",
  T+"biome/rules/format-lint.yaml", T+"better-auth/rules/schema-check.yaml", T+"dependency-cruiser/rules/rules.yaml"],
 ["identical extension sets today; languages tsx (*.tsx,*.jsx) and typescript (also *.tsx,*.jsx) overlap, so a .tsx file is in both scopes",
  "comments data repeats languages.python.files instead of hanging on the language entry"],
 "forge-sdk `language_of(path)`; comment syntax as a field of the language entry; CI grep for '\"tsx\" | \"jsx\"' match arms in crates/forge-extensions")

c("LSP language ids of TS/JS files",
 "none (3 tool files)",
 "the language entry in packs/typescript/ecosystem.yaml (lsp id per extension)",
 [T+"tools/tsc.yaml:121", T+"tools/typescript-native.yaml:32", T+"tools/typescript-language-server.yaml:39"],
 ["identical maps today; adding .mts to one sends .mts files to the others as javascript"],
 "Language-level `lsp_ids`; tool files reference the language")

c("languages and files Serena serves",
 "packs/code/tools/serena.yaml mcp.languages; restated in role serena-code",
 "serena.yaml mcp.languages, role serena-code derived from it",
 [P+"code/tools/serena.yaml:4", P+"code/roles/serena-code.yaml:1"],
 ["adding a language to serena mcp.languages without editing serena-code: use-serena does not steer grep on that language's files (comment admits the copy)"],
 "Role files derived from the tool's languages (engine: role `from_tool`), or a pack-test asserting equality")
