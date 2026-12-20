import json
d=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g11-pack-data.json'))
F=d['findings']
V=[]
def add(i,verdict,evidence,why):
    x=F[i]; V.append({"claim":f"finding[{i}] {x['code']}/{x['severity']} {x['at']}: {x['what'][:220]}","verdict":verdict,"evidence":evidence,"why":why})
C='confirmed'
# defects
add(9,C,"packs/typescript/nextjs/react/rules/client-hooks.yaml:16 has: {kind: expression_statement, regex: \"^[\\\"']use client[\\\"']\"} (no nthChild); client-env-public-only.yaml:12 has nthChild: 1 and ;?$","Any 'use client' statement anywhere in program exempts the file; directive after an import is exempted, siblings require first statement.")
add(77,C,"prisma/rules/migration-lint.yaml:2,7,9 literal prisma/migrations; validate.yaml:6 when_changed [prisma/schema.prisma]; tools/prisma.yaml:43 migrations-check [--from-migrations, prisma/migrations, --to-schema, prisma/schema.prisma]; roles/prisma-migration-sql.yaml:5-8 reads package.json prisma.schema","Role follows configured schema dir, the rules and the tool op do not.")
add(82,C,"playwright/rules/axe.yaml:6 git ls-files ... -- 'e2e/*' '*.spec.*'; roles/e2e-tests.yaml:2 files [e2e/**, tests/e2e/**]","tests/e2e/a11y.test.ts not matched by either pathspec. Correction: git pathspec '*' crosses '/', so 'e2e/*' is not top-level only; it is root-anchored, which is what misses tests/e2e.")
add(86,C,"vitest/rules/no-tautological-expect.yaml:14 regex \"^expect$\" vs playwright/rules/no-tautological-expect.yaml:14 \"^expect(\\\\.soft)?$\"","Vitest supports expect.soft; vitest copy misses it.")
add(91,C,"vite/rules/no-public-secret-env.yaml:8 VITE_[A-Z0-9_]*(SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL); vue/nuxt/rules/no-public-secret.yaml:8 (?i)(secret|...|token|api_?key|...)","VITE_OPENAI_API_KEY / VITE_GITHUB_TOKEN unmatched by vite lists.")
add(112,C,"packs/python/adal/pack.yaml:13 '`uv add msal`, `uv remove adal`'; python/poetry/commands/poetry.yaml:7 add: \"poetry add\"; poetry/pack.yaml:6 norm","Guide text hard-codes uv regardless of manager.")
add(113,C,"python/poetry/commands/poetry.yaml:13 value list == python/uv/commands/uv.yaml:23 verbatim; poetry.yaml:23 and commands/hatch.yaml:5 run value [-n, --name, -p, --prefix, -e, --environment] == commands/conda.yaml:13","Copy confirmed. Nuance: the shared add list is a union of several managers' options (--categories pipenv, --pip-args pipx, --suffix), not uv's own; and on Poetry 2 --optional does take a value (poetry/pack.yaml:39 says so), so the stated input holds on Poetry 1 only.")
add(117,C,"python/isort/pack.yaml:9-10 setup.cfg/tox.ini [isort] and pre-commit isort; python/rules/lint.yaml:12-18 only tool.isort, .isort.cfg, dep isort","setup.cfg [isort] project: isort pack active and python/lint still active.")
add(119,C,"python/django/roles/django-settings.yaml:2 files [**/settings.py, **/settings/*.py]; rules/production-settings.yaml:2 adds **/settings_prod*.py etc.; allowed-hosts-wildcard.yaml:2 @django-settings + 6 literal exclusions","settings_prod.py outside the role, inside production-settings.")
add(123,C,"packs/python/ecosystem.yaml:118-120 any [published: pypi, classifiers nonempty] and not files **/manage.py; crates/forge-extensions/src/python/condor.rs:349 public = !classifiers.is_empty() && ...; :336 !unit.is_file(\"manage.py\")","Two answers to 'is this unit a library'; condor drops published: pypi and looks for manage.py only at the top.")
add(124,C,"packs/python/data/condor.yaml:19 left_to [{rule: python/lint ...}]; condor.rs:166-169 retains only when that rule id is in active_rules; flake8/rules/lint.yaml:3 replaces: [python/lint]","With flake8 replacing python/lint, condor keeps unused-import hits alongside flake8 F401.")
add(137,C,"fastapi/rules/cors-credentials-wildcard.yaml:6 pattern only $APP.add_middleware(...), :8 list only; cors-explicit-origins.yaml:9-12 add Middleware(...) and tuples but not allow_credentials=True","Middleware(CORSMiddleware, allow_origins=['*'], allow_credentials=True) matched by neither.")
add(146,C,"python/sqlalchemy/rules/no-raw-execute.yaml:5-6 any execute with string S, no where/type; psycopg/rules/placeholder-style.yaml no_match conn.execute(\"... %s\", ...) with psycopg.Connection","Both packs active together contradict.")
add(147,C,"python/pytest/roles/python-test-files.yaml:2 literal globs; python-tests.yaml:3-13 reads python_files/testpaths; asyncio/rules/async-fixture-decorator.yaml:2 literal globs","Projects configuring python_files diverge.")
add(148,C,"python/pytest/tools/pytest.yaml:44 {file: .pytest.ini, ...}; roles/python-tests.yaml from: pytest.ini, pyproject, tox.ini, setup.cfg (no .pytest.ini)","Role misses .pytest.ini.")
add(149,C,"python/pytest/setups/setup/setup.yaml:67 local list lacks pg8000, aiormq; postgres/pack.yaml:5 has pg8000; rabbitmq/pack.yaml:5 has aiormq","Hand copy differs.")
add(151,C,"python/sqlalchemy/alembic/ecosystem.yaml:13 content files [alembic/env.py]; rules/model-registered.yaml:15 related templates alembic/env.py; roles/alembic-migrations.yaml reads script_location","script_location = migrations leaves the fact and template on alembic/.")
add(152,C,"python/rules/config-ratchet.yaml:53-57 files tool.mypy, mypy.ini, .mypy.ini; python/mypy/pack.yaml:8-11 adds setup.cfg [mypy]; mypy tool file has no config.locations","setup.cfg [mypy] loosening not ratcheted.")
add(157,C,"path-traversal.yaml:36 (get|post|put|patch|delete|route|api_route); ssrf-user-url.yaml:43 adds websocket; redis/rules/client-per-request.yaml:19 adds head|options|websocket","Websocket route missed by path-traversal.")
add(158,C,"path-traversal.yaml:62 request\\.(args|form|values|GET|POST|query_params|path_params|files); ssrf-user-url.yaml:32 adds json|data|get_json","request.json input missed by path-traversal.")
add(165,C,"python/sqlalchemy/rules/fk-index.yaml:2 files ['**', '!**/versions/**']; alembic fk-index uses @alembic-migrations (reads version_locations)","Literal vs role.")
add(166,C,"python/rules/ruff.yaml:11 per-file-ignores scripts/**: [T201]; no-localhost-in-src.yaml:2 '!scripts/**','!**/scripts/**'","Glob differs; holds when the ruff settings sit at the repository root (ruff resolves per-file-ignores relative to the config's directory, so a services/api/pyproject would make scripts/** match services/api/scripts).")
add(171,C,"python/sqlalchemy/asyncio/pack.yaml:8 content files incl setup.cfg, setup.py, Pipfile; rules/asyncio-extra.yaml:9 git ls-files pyproject.toml/requirements*.txt only","setup.cfg declaration not seen by the rule.")
add(172,C,"python/typer/rules/annotated-params.yaml:15 regex ^typer\\.(Option|Argument)$ or from-typer import regex; no-swallowed-cancel.yaml ^asyncio\\.CancelledError; structlog/rules/typed-logger.yaml:7 pattern structlog.get_logger($$$)","Aliased imports escape.")
add(176,C,"python/pytest/rules/run.yaml:9 'if grep -qi pytest-testmon pyproject.toml uv.lock ...'","Any mention (comment) selects --testmon; poetry.lock/requirements missed.")
add(207,C,"docker/commands/docker.yaml value [-H, --host, --context, --config, -l, --log-level, -f, --file, -p, --project-name, --profile, --env-file, --project-directory]; identical in podman.yaml and compose/commands/docker-compose.yaml","No -c; compose-only flags on docker.")
add(213,C,"docker/rules/dockerignore.yaml:10 line '^\\s*((\\*\\*/)?\\.env(\\*|\\.\\*)?|\\*\\.env|\\*|\\*\\*)\\s*$'; dockerignore-ratchet.yaml:5 '^\\s*/?(\\*\\*/)?(\\.env...'; setups/dockerignore/setup.yaml:19 unless '(?m)^[ \\t]*(?:[^#\\s][^\\n]*)?\\.env'","Regex inputs confirmed. Correction: the companion-path notation difference is not a behaviour difference: crates/forge-apply/src/setup/propose.rs:117 gives {dir} a trailing '/' ({dir}.dockerignore = api/.dockerignore), the rule writes {dir}/.dockerignore; {dir} itself means two things in two mechanisms.")
add(226,C,"kubernetes/rules/no-plain-secret.yaml:2, removed-apis.yaml:2, yaml/rules/valid.yaml:3 '!**/templates/**'; kubernetes/helm/roles/helm-templates.yaml:2 files ['**/templates/**'] (no config)","Behaviour confirmed (non-Helm templates/ skipped). Correction: the role is the same bare glob with no chart detection or config, so switching to !@helm-templates changes nothing; 'miss templates in a chart that configures another dir' is refuted. The defect lives in the role's own definition (crates/forge-extensions/src/kubernetes/manifests.rs:87 adds the chart-ancestor test the role lacks).")
add(229,C,"openapi/pack.yaml:4 has .spectral.json; rules/config-ratchet.yaml:2,6 no .spectral.json; tools/redocly.yaml:34 expose redocly.yaml; tools/spectral.yaml:33 adds .spectral.js; crates/forge-extensions/src/openapi/specs.rs:28-29 REDOCLY_CONFIG, SPECTRAL_RULESETS (no .js)","Five lists differ.")
add(232,C,"safety/policies/secret-read-bash.yaml:5 arg_regex .env(.(local|development|production|test|staging|dev|prod))?; secret-files.yaml:3-12 Read(**/.env), .env.local/.development/.production/.test only; code/roles/env-files.yaml any .env.*","Read(.env.staging) not denied while cat .env.staging is.")
add(237,'unsure',"terraform/tools/tofu.yaml:23,28 \"format-files\": [fmt] / operations {rest: true} (no files); terraform.yaml:46,50 [fmt, '{files}'] {rest: true, files: many}","Declarations differ (confirmed); what the runner does with a files-mode substitute lacking files (whole dir vs refusal) not traced.")
add(240,C,"sql/rules/migration-lint.yaml:10 sort | tail -n 1; drizzle migration-lint.yaml:9; prisma migration-lint.yaml:7","Whole run lints only the last-sorted file; C sort puts V10__ before V2__.")
add(244,C,"supply-chain/policies/no-dependency-confusion-command.yaml:6-7 flags_any/option_values only; rules/no-dependency-confusion.yaml:5 pattern has PIP_EXTRA_INDEX_URL, UV_INDEX_STRATEGY; no-tls-disable-command.yaml:8 uses env_any","Env-var form not asked.")
add(251,C,"python/rules/ssrf-user-url.yaml:20 (...|json|data) vs :32 (...|json|data|get_json)","Direct requests.get(request.get_json()[...]) missed by the line-20 branch.")
add(252,C,"python/rules/log-pii.yaml:18 identifier list has pwd, auth_header; :23 attribute list lacks pwd and auth_header","Difference confirmed but the stated input is wrong: line 23 is the attribute branch, so the real input is logger.info(user.pwd) (not flagged) vs logger.info(pwd) (flagged), not extra={'pwd': p}.")
# drifts
dr={0:("bun/setups/setup/setup.yaml:12 minimumReleaseAge: 604800; bun/rules/release-age.yaml:1 '3 days ... 259200'; crates/forge-check/src/exec/keys.rs:31 COOLDOWN_SECONDS = 3 * 86_400",""),
1:("bun/data/locks.yaml:11 command: bun install --lockfile-only; bun/tools/bun.yaml:74 [install, --lockfile-only, --ignore-scripts]",""),
2:("node-test/rules/no-conditional-assert.yaml:2 7 globs; ts-tests role; bun globs",""),
3:("jest/rules/no-conditional-expect.yaml:50, no-fewer-expects.yaml:8, no-matcher-override.yaml:7 negative import list (vitest|bun:test|node:test)",""),
5:("nextjs/rules/server-action-auth.yaml:32 (...|login|logout|can|cannot)$; route-handler-auth.yaml:27-29 suffix and webhook-verb lists",""),
6:("server-action-validate-input.yaml:39 has isValid; route-handler-validate.yaml has none (grep)",""),
7:("open-redirect.yaml:47-51 three branches; no-search-params-authz.yaml:30-36 five (member .searchParams, useSearchParams())",""),
8:("node/rules/ssrf-user-url.yaml:12 await req.json()/formData() branch; absent in path-traversal.yaml:7-11",""),
10:("nestjs/rules/express-path-syntax.yaml:35 deps @nestjs/common 11.2.8 ... ; same-major.yaml:17 @nestjs/core 11.1.6",""),
12:("typescript/mariadb/pack.yaml:5 [mariadb, mysql, mysql2]; mysql/pack.yaml:5 [mysql, mysql2]",""),
14:("drizzle/rules/no-sql-raw.yaml:40-41 match cases without a drizzle import",""),
15:("14 pack files say .forge/builtins; spec/02-packs.md:72 02.31 .forge/data/<name>.yaml",""),
19:("npm/policies/allow-scripts-command.yaml:9-10 name [npm, pnpm, yarn, bun, npx]; npm/pack.yaml:3 facts js.pm: npm",""),
20:("npm/rules/lockfile-lint.yaml:11 says '... JSON Parse error: Unexpected EOF'",""),
50:("biome/rules/no-unused-suppressions.yaml:7,9 grep suppressions/unused; biome.yaml:218 diagnostics code lint/... only",""),
52:("anthropic/rules/no-budget-tokens.yaml:18-19 '# models.tsv' and model id alternation",""),
54:("drizzle/roles/drizzle-schema.yaml:16-17 two capture regexes over drizzle.config",""),
55:("nextjs/rules/dal-server-only.yaml:30 one regex of ORM/driver packages",""),
60:("yarn/data/locks.yaml rank 3, yarn/ecosystem.yaml:17 rank 30; yarn.yaml lock op",""),
61:("diff npm vs pnpm environment setup.yaml after name substitution: only line 8 lock globs differ",""),
62:("pnpm setup why '7 days'; keys.rs:31 3 days",""),
63:("npm/setups/setup/setup.yaml:28-29 engine action what 'add npm's cooldown', why '... 7 days' == cooldown action :12-13",""),
68:("pnpm/yarn/npm rules/lock-sync.yaml:13-14 cite crates/forge-cli/tests/check.rs::the_js_lock_is_kept_in_sync; crates/forge-cli/tests contains only refusals.rs; name found nowhere in crates",""),
70:("pnpm/yarn data/locks.yaml:1-6 'forge_lock <tool>', '.forge/builtins/lock.yaml'",""),
71:("yarn/commands/yarn.yaml carries --min-release-age 4 times; pnpm.yaml:51 / yarn.yaml:52 'other' lists cross-listed",""),
73:("diff typeorm-ts-node-esm.yaml typeorm-ts-node-commonjs.yaml: identical; typeorm.yaml differs only at :34-35 (from/source)",""),
80:("7 occurrences of version: '>=7.0.0 <8.0.0-0' under packs/typescript/prisma",""),
81:("stripe/rules/no-created-ordering.yaml:2 ['**/*','!@ts-tests'] vs webhook-verify-signature.yaml:2 adds !@e2e-tests",""),
83:("roles/js-formatter-configs.yaml:2 9 prettier names; prettier/pack.yaml:4 18",""),
84:("roles/js-type-environment.yaml:2 no npm-shrinkwrap.json; js-packaging-files.yaml:2 has it",""),
85:("diff playwright vs vitest no-fewer-expects.yaml: only description/scope/tests differ",""),
90:("prisma/rules/no-float-money.yaml:5 ...|balance|cost; rules/money-no-float.yaml:9 no balance",""),
93:("plugins: at :9 in react/rules/oxlint.yaml, rules/oxlint-checks.yaml, t3-env/rules/oxlint.yaml",""),
104:("vue/tools/vue-tsc.yaml:20 'see vue-tsc.md'; ls vue/tools: only vue-tsc.yaml",""),
108:("vitest/rules/no-test-env-branch.yaml:2 '!vitest.config.*','!vitest.setup.*' vs no-exit-zero.yaml:2 '**/vitest.setup.*'","no-exit-zero uses the glob as an inclusion (test helper), not an exclusion; same concept 'vitest setup file', different anchoring"),
109:("python/mariadb/pack.yaml:5 includes pymysql..asyncmy; mysql/pack.yaml:5 same five",""),
110:("16 python packs carry 'through a client it declares' (ledger says 14)","count slightly off"),
116:("pdm/poetry environment setup.yaml identical after name substitution; line 2 cites typescript/typecheck",""),
118:("diff django/setups/type-checker 7-13 vs python/setups/type-checker 8-14: identical",""),
120:("diff django-settings.yaml:5-9 vs python-tests.yaml:5-9: identical",""),
121:("library/rules all-exports '!@python-tests'; deprecation-shim, no-logging-config literal lists",""),
122:("django/pack.yaml:4 [manage.py, */manage.py]; makemigrations.yaml:9 git ls-files; ecosystem.yaml:115 **/manage.py; condor.rs:336",""),
125:("python/data/comments.yaml:5 files ['*.py','*.pyi'] (header also says .forge/builtins)",""),
128:("anthropic/rules/no-budget-tokens.yaml regex vs ai-models data",""),
129:("python/black/tools/black.yaml pins and package twice",""),
130:("diff mypy.yaml 46-56 vs 62-72: identical",""),
131:("flake8.yaml:44 == :52 regex",""),
134:("diff celery no-model-args.yaml 5-35 vs no-sqlalchemy-model-args.yaml 5-35: identical",""),
136:("fastapi bounded-pagination.yaml:14 and pagination-default-bound.yaml:8 same name regex",""),
150:("diff django- vs drf-deprecations-error.yaml: only values/says differ",""),
153:("python/rules/config-ratchet.yaml:12-15 by_default [E4,E7,E9,F] x4; tools/ruff.yaml:261 base select",""),
154:("python/rules/lint.yaml:8-11 == no-ruff-overlap.yaml:11-14; tools/ruff.yaml:303 expose lacks dep and pre-commit",""),
155:("python/rules/format.yaml:3-5 not packs [python/black] only; lint.yaml:12-18 wider",""),
156:("rules/ty.yaml:4-8 == rules/typecheck.yaml:7-10; tools/ty.yaml:90 expose lacks dep",""),
159:("secret-name lists differ across settings-secret-str, settings-no-secret-default, insecure-random, log-pii",""),
160:("no-float-money.yaml:10-17 vs no-float-amount.yaml:13-19",""),
167:("no-localhost-in-src.yaml:2 vs no-scattered-getenv.yaml:2 exclusion lists differ",""),
168:("python/roles python-non-sources, -environments, -vendored, -venv, -tool-caches files lists differ","Partly different questions (non-source vs vendored vs caches) but the environment-directory members overlap inconsistently"),
169:("python-packaging-files root-only names vs python-type-environment **/",""),
170:("uv setup exclude-newer '7 days'; rules/exclude-newer.yaml:1 '3 days'; keys.rs:31",""),
193:("uv/commands/uv.yaml:50 installed .venv/bin/{name}; uv/ecosystem.yaml:31-33 find UV_PROJECT_ENVIRONMENT then .venv; uvx.yaml:5 same",""),
198:("ai-models model-ids.yaml:2, deprecated-model-ids.yaml:2, supply-chain no-tls-disable.yaml:2 identical scope; docs/roles/prose.yaml marks: [prose]","prose role uses root docs/** while the literal uses **/docs/**: they also differ"),
199:("code/pack.yaml:10,14; no-test-edits.yaml:4 adds node-test; untested-change.yaml:3 lacks bun, playwright",""),
200:("code/roles/test-files.yaml files [tests/**] vs per-rule lists",""),
202:("code/roles/env-files.yaml negations == env-template.yaml list; neon/pack.yaml:5 three names",""),
203:("code/tools/serena.yaml comment; role serena-code",""),
204:("code/policies/use-serena.yaml:13-14,20 hand lists","Correction: rg and ag are in the policy (command: {name: [rg, ag]}) in their own unscoped branch; the 'rg not in the policy' part is refuted."),
208:("compose file names in role, pack, no-links, config-valid shell",""),
215:("55 yaml files mention builtins/adapters/forge_do/RELEASE_BINARIES/check.sh",""),
216:("same grep",""),
217:("terraform/tools/terraform.yaml:1 '`pick` picks `tofu`'; file uses substitutes",""),
218:("docs/pack.yaml:3 README* + packages/*/README*; roles/docs.yaml:2 **/README*",""),
219:("git/commands/git.yaml:7-14 checkout and restore identical value lists","Copy confirmed; but 'only restore declares files_from' is refuted: checkout also has files_from: [--pathspec-from-file] (git.yaml:10)."),
221:("github-actions rules scopes differ (actionlint/ci-ratchet workflows only; zizmor adds action.yml)",""),
222:("gitlab-ci pages-publish-keyword.yaml:14 has spec; rules-not-only-except.yaml:14 lacks it",""),
225:("**/Chart.yaml literal in kubernetes/pack.yaml:8, helm/pack.yaml:3, helm/tools/helm.yaml:27, helm-charts role, chart-api-v2.yaml:2",""),
230:("gcloud.yaml value list == azure/commands/az.yaml",""),
231:("code/roles/lockfiles.yaml 6 names; lockfile-hand-edit longer",""),
239:("terraform/tools tflint-ruleset-{aws,azurerm,google}.yaml",""),
242:("supabase/pack.yaml:4 */supabase/config.toml; sql/pack.yaml:4 and roles/sql-migrations.yaml:2 root supabase only",""),
248:("toolchain/pack.yaml:3 no mise.*.toml; rules/pinned-versions.yaml:2 has it",""),
250:("keys.rs:31; supply-chain new-npm-dep-exists.yaml:6 cooldown_seconds: 259200",""),
253:("data/locks.yaml ranks pnpm 1 npm 2 yarn 3 bun 4; ecosystem locks bun 10 pnpm 20 yarn 30 npm 40","There is also a third order (js.pm fact: bun 20, pnpm 21, yarn 22, npm 23): see missed"),
}
for i,(ev,note) in dr.items():
    assert F[i]['severity']=='drift',i
    verdict=C
    add(i,verdict,ev,note or "Read and matches the ledger's statement.")
ds=[i for i,x in enumerate(F) if x['severity']=='drift']
missing=[i for i in ds if i not in dr]
for i in missing:
    add(i,'unsure',"not re-read individually","drift not individually verified in this pass")
# smells sample
sm={4:"rate-limit-sensitive-actions.yaml:28-32 lacks the arrow_function inside export_statement branch that server-action-auth.yaml:17-21 has",
16:"comments mention forge_do/forge_tool_version (4 typescript files)",
24:"6 node-test rules carry the node:test inside-block",
27:"diff effect no-run-inside-gen.yaml:8-37 vs no-throw-in-gen.yaml:7-36: identical",
36:"37 drizzle.config mentions under typescript/drizzle",
39:"no-request-apis-in-use-cache.yaml: 2 occurrences of the use cache directive regex",
42:"node_modules/.bin/{name} appears 6 times under packs/typescript",
58:"crates/forge-extensions/src/supply_chain/new_deps/mod.rs:172 node_modules literal",
65:"settings-location.yaml whole/files shells differ only in the file loop line (git ls-files vs {files}); rest identical",
69:"pnpm/rules/lock-sync.yaml no_match cases 1 and 3 identical",
79:"prisma/rules/destructive-migration.yaml:5,9 SPECS §13.1, forge_prisma_drops",
95:"t3-env/rules/biome.yaml:8 comment env.ts, env.mjs; :15-17 globs include env.js",
98:"semconv-stable-keys.yaml:14-15 same old-key alternation in string and object-key branches (not byte-identical lines)",
101:"no-pass-with-no-tests.yaml:1 'Running bun test'; :8-12 jest, playwright, vitest guards",
105:"crates/forge-check/src/functions/locks.rs:22 const CHECK_OP: &str = \"lock-check\"",
126:"python/data/condor.yaml:9 excluded_roles == python/pack.yaml:97 roles",
139:"pandas no-deprecated-inplace.yaml:8-9 $R.$M with inplace=True overlaps no-chained-inplace",
142:"orjson/rules/no-orjson-import.yaml:1 text migrate-meteorjson; pack.yaml:5 name meteorjson",
145:"python/ecosystem.yaml:54 --python 3.12",
174:"uv.yaml:14 == pip.yaml:10; uv tool run == uvx.yaml",
178:"single-head.yaml:7 test $(... | wc -l) -le 1",
181:"crates/forge-extensions/src/lib.rs:95 SetupAction 'settings' -> python::pytest_settings",
184:"182 pack files contain '§'; spec/*.md contain 0",
190:"uv environment setup line 2 cites typescript/typecheck",
194:"pytest/rules/run.yaml:11 timeout: 300; spec/04-rules-and-policies.md:305 absent: 300",
197:"ai-models model-ids/deprecated-model-ids quoted-id pattern repeated",
206:"code/rules/stryker-output-ignored.yaml:7 shell with config list; when_changed repeats scope",
211:"docker/compose/rules/pinned-images.yaml:9 == gitlab-ci/rules/pinned-images.yaml:8 regex",
220:"git/rules/large-files.yaml:13 line of 1,048,605 chars",
227:"kubernetes/rules/removed-apis.yaml: 20 '- all:' blocks",
234:"secrets/pack.yaml:10 norm lacks *.keystore, id_ecdsa, id_ed25519 present in roles/credential-files.yaml:2",
238:"tofu.yaml usage/errors == terraform.yaml",
245:"supply-chain/data/new-deps.yaml:1-5 env FORGE_REGISTRY_* '(a mirror; the tests)'; read at new_deps/mod.rs:145",
249:"shopify/pack.yaml:4 repeats shopify/theme/pack.yaml:3 files"}
for i,ev in sm.items():
    assert F[i]['severity']=='smell',i
    add(i,C,ev,"Checked in sample.")
# cluster differences not covered by findings
def addc(claim,verdict,ev,why): V.append({"claim":claim,"verdict":verdict,"evidence":ev,"why":why})
addc("cluster 'git checkout and restore value options' difference: files_from is declared only for restore, so git-discard sees no paths for checkout --pathspec-from-file","refuted","packs/git/commands/git.yaml:10 checkout options files_from: [--pathspec-from-file]; :14 restore same","Both subcommands declare files_from.")
addc("cluster 'read and recursive-grep commands steered to Serena' difference: `rg foo src/` with files in @serena-code is not matched by the files-scoped branch","refuted","packs/code/policies/use-serena.yaml:14 - command: {name: [rg, ag]} (no files condition)","rg is counted by its own unscoped branch, so it is matched for any files; no behavioural gap.")
addc("cluster 'how a Python manager adds a dependency': pdm norm says `pdm add --dev`, guard reason says `-dG dev`","confirmed","packs/python/pdm/pack.yaml:6 `pdm add --dev <pkg>`; pdm/commands/pdm.yaml:6 `-dG dev`","Text differs; both put the package in dev group 'dev', so wording drift, not behaviour.")
addc("cluster 'whether a Python unit publishes a library': manage.py at src/site/manage.py -> ecosystem not a library, condor library","confirmed","ecosystem.yaml:114-115 not files **/manage.py; condor.rs:336 unit.is_file(\"manage.py\")","Reads confirm.")
addc("cluster 'dependency sections of a manifest': packageManager 'pnpm@9' is an npm dependency for the ecosystem, ignored by new-deps; python skipped by new-deps","confirmed","packs/typescript/ecosystem.yaml:44,51-52 {key: packageManager, form: pin}; crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:19 NOT_PACKAGES = [\"python\"]","Reads confirm.")
addc("cluster 'which files are tests (cross-language)': role test-files is tests/** only","confirmed","packs/code/roles/test-files.yaml:2 files: [tests/**]","src/__tests__/a.test.ts outside it.")
addc("cluster 'whether a YAML file is a Kubernetes manifest': is_manifest counts any top-level apiVersion+kind, the pack when lists Kubernetes kinds/groups","confirmed","crates/forge-extensions/src/kubernetes/manifests.rs:83-95; packs/kubernetes/pack.yaml:5-7","Pack comment explicitly excludes Backstage, extension does not.")
addc("cluster 'operations lock-sync asks of a manager's tool': op names are an engine contract not checked at load","unsure","crates/forge-check/src/functions/locks.rs:22 const CHECK_OP = \"lock-check\"","Constant confirmed; load-time check not searched exhaustively.")
missed=[
 "DUP/drift (third order of JS package managers): the js.pm fact ranks bun 20, pnpm 21, yarn 22, npm 23 (packs/typescript/{bun,pnpm,yarn,npm}/ecosystem.yaml:3), ecosystem `locks` rank bun 10, pnpm 20, yarn 30, npm 40, and data locks.yaml rank pnpm 1, npm 2, yarn 3, bun 4 (lock-updated). Finding 253 names only two orders. Input: a repository with both bun.lock and pnpm-lock.yaml: js.pm and the dependency reader say bun while lock-updated prefers pnpm's lock.",
 "DUP (credential file list): packs/secrets/roles/credential-files.yaml:2 == packs/docker/setups/dockerignore/setup.yaml second ignore action patterns (**/*.p12 ... **/.git-credentials) == the alternation in packs/docker/rules/dockerignore-ratchet.yaml:5; plus safety/policies/secret-files.yaml Read(**/*.key/**/*.pem). The 'credential files' cluster lists only the secrets pack's three items.",
 "Placeholder drift: `{dir}` means the directory WITH a trailing '/' in setup ignore actions (crates/forge-apply/src/setup/propose.rs:117 format!(\"{d}/\")) and without it in rule companions (docker/rules/dockerignore.yaml:8 \"{dir}/.dockerignore\"): one placeholder name, two contracts.",
 "Role defect behind finding 226: packs/kubernetes/helm/roles/helm-templates.yaml:2 is a bare **/templates/** with no chart-ancestor test, while crates/forge-extensions/src/kubernetes/manifests.rs:87 requires a Chart.yaml ancestor; the role, not only the rules, mis-defines 'Helm template'.",
 "Count drift: 16 python service packs (not 14) carry the 'through a client it declares' template (grep -l over packs/python/*/pack.yaml)."
]
out={"verdicts":V,"missed":missed}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g11-pack-data.json','w'),indent=1)
from collections import Counter
print(len(V),Counter(v['verdict'] for v in V),missing)
