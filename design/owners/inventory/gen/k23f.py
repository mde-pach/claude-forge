import json
T="packs/typescript/"
F=[]
def f(code, concept, at, others, what, evidence, severity, inp):
    F.append({"code":code,"family":"pack-data","concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"input":inp})

f("PACKDRIFT","package-manager lock files of a manager",
  T+"yarn/data/locks.yaml:8",
  [T+"yarn/ecosystem.yaml:17",T+"yarn/setups/environment/setup.yaml:10",T+"yarn/tools/yarn.yaml:70",T+"yarn/setups/setup/setup.yaml:19",T+"pnpm/data/locks.yaml:8",T+"pnpm/ecosystem.yaml:8",T+"pnpm/setups/environment/setup.yaml:8",T+"npm/setups/environment/setup.yaml:8"],
  "One manager's lock file is declared in four places: data locks.<manager> (files, default, command, rank), ecosystem.yaml locks (lock, rank, reader), the environment setup's files glob, and the tool's lock op, whose argv the data's `command` text restates. The two rank orders are separate: locks.yaml ranks pnpm 1 and yarn 3 for lock-updated, while ecosystem.yaml ranks them 20 and 30 for the readers.",
  "yarn/data/locks.yaml: files: [yarn.lock] … command: yarn install --mode=update-lockfile … rank: 3 | yarn/ecosystem.yaml: {rank: 30, ecosystem: npm, lock: yarn.lock, reader: yarn-lock} | yarn/tools/yarn.yaml: \"lock\": [install, --mode=update-lockfile]",
  "drift","A pack changes yarn's lock op to add a flag, or adds a second lock name, in one of the four places: lock-updated says one command to the agent, lock-sync runs another, and the environment setup does not see the new lock name.")

f("PACKDUP","environment made from the lock by the manager's sync",
  T+"npm/setups/environment/setup.yaml:1",
  [T+"pnpm/setups/environment/setup.yaml:1",T+"yarn/setups/environment/setup.yaml:1","packs/typescript/bun/setups/environment/setup.yaml:1"],
  "The same setup (4 comment lines, order 5, `not: {environment: npm}`, operation {tool: <pm>, op: sync}, the same what/why/failed) is copied per package manager, with only the manager and its lock globs changed. The lock globs restate data locks.<pm>.files. Nothing generic derives 'sync the env from the lock' from the locks data and the tool's sync op.",
  "title: npm environment / pnpm environment / yarn environment; actions: - operation: {tool: <pm>, op: sync} what: create the project's environment from its lock",
  "drift","A fifth JS manager needs a fifth copy. The copies have already diverged: only yarn's is gated on js.yarn berry, in its own `when`.")

f("PACKDRIFT","Forge's release cooldown",
  T+"pnpm/setups/setup/setup.yaml:9",
  [T+"yarn/setups/setup/setup.yaml:10",T+"npm/setups/setup/setup.yaml:11",T+"pnpm/rules/release-age.yaml:1",T+"yarn/rules/release-age.yaml:1","crates/forge-check/src/exec/keys.rs:31","packs/supply-chain/rules/new-npm-dep-exists.yaml:6","packs/typescript/bun/setups/setup/setup.yaml:12","packs/python/uv/setups/setup/setup.yaml:19"],
  "The cooldown has one owner for the check: the engine constant COOLDOWN_SECONDS = 3 days, read by `at_least: cooldown`. Every setup still writes its own 7-day literal in its own unit (npm '7' days, pnpm/yarn 10080 minutes, bun 604800 s, uv '7 days'). Every rule description hard-codes '3 days … 4320', and supply-chain passes cooldown_seconds: 259200 again. The value the setups write is not the policy the rules check, and neither is data.",
  "pnpm setup: value: 10080 (why: '…at least 7 days ago') | pnpm release-age: 'at least 3 days … 4320 or more' with at_least: cooldown | keys.rs: const COOLDOWN_SECONDS: u64 = 3 * 86_400",
  "drift","If the cooldown changes to 7 days in keys.rs, the rule messages ({want}) say 10080 while the descriptions still say 3 days/4320, and supply-chain still holds new deps for 3 days.")

f("PACKDRIFT","what a setup action does",
  T+"npm/setups/setup/setup.yaml:28",
  [T+"npm/setups/setup/setup.yaml:12"],
  "The `engine` action writes package.json devEngines.packageManager npm >=11.10.0, but its what/why are copied word for word from the cooldown action above it.",
  "what: add npm's cooldown to {files} / why: npm then installs only versions published at least 7 days ago (both actions)",
  "drift","forge apply on a project without packageManager proposes the devEngines block described as 'add npm's cooldown to package.json': the person is told the wrong change.")

f("PACKDRIFT","what pnpm's usage error covers",
  T+"pnpm/tools/pnpm.yaml:30",
  [T+"pnpm/tools/pnpm.yaml:73",T+"pnpm/tools/pnpm.yaml:5",T+"pnpm/rules/settings-location.yaml:12"],
  "The comment says one exit status cannot cover pnpm 1 and 2 and that ToolAdapter.usage needs a per-range status, but line 73 declares usage exit [1, 2]. Lines 4-6 say the policy checks, settings-location among them, read files with Forge's own helpers and never run pnpm, but settings-location runs {op:node/eval}.",
  "line 30: '(see the report: ToolAdapter.usage needs a per-range status)' | line 73: usage: {exit: [1, 2], …}",
  "smell","Read only: a maintainer who trusts the comment works around a limit that no longer exists.")

f("PACKDUP","pnpm settings-location check script",
  T+"pnpm/rules/settings-location.yaml:12",
  [T+"pnpm/rules/settings-location.yaml:14"],
  "The same long shell (node JSON scanner plus .npmrc key list) is written twice, once for `whole` and once for `files`.",
  "whole: {shell: …} and files: {shell: …} carry the same script text",
  "smell","An edit to one copy, such as a new .npmrc key, leaves a whole run and a files run that judge differently.")

f("ENGINE","settings that moved out of .npmrc / package.json into pnpm-workspace.yaml",
  T+"pnpm/rules/settings-location.yaml:12",
  [T+"pnpm/rules/no-removed-settings.yaml:1"],
  "A shell plus an embedded node script parses package.json's `pnpm` field and .npmrc keys by hand. The `keys` enforcement already reads JSON/INI keys with assert ops; a key-absent assertion is the engine's job, not a script's.",
  "{op:node/eval} '<inline JS reading package.json pnpm.*>' plus a hardcoded .npmrc key list in sh",
  "smell","Without node on PATH, or with a JSONC package.json, the script cannot read the file, while a keys enforcement would.")

f("PACKDUP","tailwind @reference check script",
  T+"tailwind/rules/apply-reference.yaml:10",
  [T+"tailwind/rules/apply-reference.yaml:12"],
  "The same shell is written for `whole` and `files`.",
  "whole: {shell: …}; files: {shell: …} identical text",
  "smell","Editing one copy only.")

f("PACKDRIFT","where the stale-lock path is tested",
  T+"pnpm/rules/lock-sync.yaml:13",
  [T+"yarn/rules/lock-sync.yaml:14","packs/typescript/npm/rules/lock-sync.yaml:13"],
  "The comment points to crates/forge-cli/tests/check.rs::the_js_lock_is_kept_in_sync. That file does not exist, and no test of that name is in crates/. Of the stale-lock case, the rule's own cases cover only 'no lock' and 'unchanged'.",
  "# a stale lock needs the package manager: crates/forge-cli/tests/check.rs::the_js_lock_is_kept_in_sync",
  "drift","A reader looks for the stale-lock test and finds nothing; whether a stale pnpm-lock.yaml is relocked is not shown covered.")

f("PACKDUP","lock-sync rule cases",
  T+"pnpm/rules/lock-sync.yaml:16",
  [T+"pnpm/rules/lock-sync.yaml:26",T+"yarn/rules/lock-sync.yaml:16",T+"yarn/rules/lock-sync.yaml:28"],
  "no_match cases 1 and 3 are the same fixture: identical head (package.json + lock) and files src/index.ts. yarn's two differ only in key order.",
  "head: {package.json: …, pnpm-lock.yaml: …} files: {src/index.ts: \"export const x = 1;\\n\"} appears twice",
  "smell","A duplicated case runs twice and tests nothing new.")

f("PACKDRIFT","locks data documentation",
  T+"pnpm/data/locks.yaml:1",
  [T+"pnpm/data/locks.yaml:6",T+"yarn/data/locks.yaml:1",T+"yarn/data/locks.yaml:6","crates/forge-packs/src/model/data.rs:19"],
  "The header names readers that are gone ('forge_lock <tool>', 'forge_lock alone', §6.4/§10.5) and an override file '.forge/builtins/lock.yaml'. The engine reads this data through the functions lock-sync and lock-updated (03.57), with project data in .forge/data/<name>.yaml.",
  "# What forge_lock <tool> (and forge_lock alone) read … A project's .forge/builtins/lock.yaml replaces a key.",
  "drift","A user who follows the comment writes .forge/builtins/lock.yaml, which nothing reads.")

f("PACKDRIFT","yarn command-line grammar",
  T+"yarn/commands/yarn.yaml:52",
  [T+"yarn/commands/yarn.yaml:15",T+"pnpm/commands/pnpm.yaml:51",T+"pnpm/commands/pnpm.yaml:14"],
  "yarn.yaml is a copy of pnpm.yaml. Its value-taking options list pnpm/npm flags (-F, --filter, -C, --dir, --prefix, --omit, --min-release-age, --install-strategy, --allow-scripts), and its 'other' subcommands list pnpm-only ones (store, deploy, patch-commit, approve-builds, self-update, server, fetch, import, env, setup, recursive). pnpm.yaml in turn lists yarn-only ones (constraints, plugin, explain, search, stage, unplug). Each file repeats the same value list 4 times.",
  "- sub: [rm, uninstall, …, store, …, deploy, …, approve-builds, self-update, …, constraints, plugin, explain, search, stage, unplug, recursive]",
  "drift","`yarn -C x add lodash`: -C is taken as a value option, so the parser reads `x` as its value and goes on, where yarn itself rejects the flag. Neither file is a grammar of its own manager.")

f("PACKDUP","pnpm exec/dlx options",
  T+"pnpm/commands/pnpx.yaml:1",
  [T+"pnpm/commands/pnpm.yaml:33",T+"pnpm/commands/pnpm.yaml:38",T+"yarn/commands/yarn.yaml:34"],
  "pnpx.yaml restates the exec/dlx value and package option lists of pnpm.yaml (and yarn.yaml).",
  "value: [-w, --workspace, --prefix, --registry, --cache, --userconfig, --allow-scripts, --loglevel]; package: [-p, --package, -c, --call]",
  "smell","An option added to `pnpm dlx` must be added in pnpx.yaml too.")

f("PACKDUP","TypeORM CLI tool",
  T+"typeorm/tools/typeorm-ts-node-esm.yaml:1",
  [T+"typeorm/tools/typeorm-ts-node-commonjs.yaml:1",T+"typeorm/tools/typeorm.yaml:1"],
  "typeorm-ts-node-esm.yaml and typeorm-ts-node-commonjs.yaml are byte for byte the same. typeorm.yaml differs only in its range's `from` (0.3.0 vs 0.3.2) and `source`. All three are packages {npm: typeorm} with the same 25-line comment, ops, usage and errors: one package with three binaries is written as three tools.",
  "diff typeorm-ts-node-commonjs.yaml typeorm-ts-node-esm.yaml: no output",
  "drift","Changing a usage pattern or op in one file leaves migration-present running a different contract depending on whether the data source is .js, ESM .ts or CJS .ts.")

f("ENGINE","one package exposing several binaries",
  T+"typeorm/tools/typeorm.yaml:29",
  [T+"typeorm/commands/typeorm.yaml:1",T+"typeorm/commands/typeorm-ts-node-esm.yaml:1",T+"typeorm/commands/typeorm-ts-node-commonjs.yaml:1",T+"typeorm/rules/migration-present.yaml:9"],
  "A tool is one binary, so a package with several entry points needs one tool file and one command file per binary (the three command files are identical too), and the rule's shell chooses the binary. The tool model has no 'binaries of one package'.",
  "commands/typeorm*.yaml ×3 identical; tools/typeorm*.yaml ×3 near-identical",
  "smell","A fourth TypeORM binary means two more copied files.")

f("PACKDUP","TypeORM DataSource / TypeOrmModule options matcher",
  T+"typeorm/rules/no-synchronize.yaml:10",
  [T+"typeorm/rules/synchronize-expression.yaml:11"],
  "The same 38-line ast-grep structure (new DataSource({...}), TypeOrmModule.forRoot, a forRootAsync useFactory result, the @nestjs/typeorm import binding, where D: DataSource) is in both rules. Only the value predicate differs (true vs a non-literal). ast-grep utils are per rule, so a pack has no way to share a matcher.",
  "both: - inside: kind: object … has: {field: property, regex: \"^forRootAsync$\"} … where: D: {type: {package: typeorm, name: DataSource}}",
  "smell","A fix for a new TypeOrmModule form, such as forRootAsync with useClass, lands in one rule only.")

f("PACKDUP","Prisma migrations location",
  T+"prisma/roles/prisma-migration-sql.yaml:3",
  [T+"prisma/roles/prisma-migrations.yaml:3"],
  "Both roles carry the same config block (package.json prisma.schema → dir) and differ only in the trailing pattern.",
  "config: - from: [{file: package.json, format: jsonc, key: prisma.schema}] values: dir: {steps: [{replace: …}]}",
  "smell","Editing the schema-path resolution in one role only.")

f("PACKDRIFT","Prisma migrations and schema location",
  T+"prisma/rules/migration-lint.yaml:2",
  [T+"prisma/rules/migration-lint.yaml:7",T+"prisma/rules/migration-present.yaml:17",T+"prisma/rules/migration-present.yaml:23",T+"prisma/rules/validate.yaml:6",T+"prisma/tools/prisma.yaml:2",T+"prisma/roles/prisma-migration-sql.yaml:2","crates/forge-extensions/src/typescript/prisma_drops.rs:15"],
  "The roles prisma-migration-sql and prisma-migrations follow package.json prisma.schema, and destructive-migration (through prisma-drops) uses the role. migration-lint, migration-present, validate and the prisma tool comment instead hard-code prisma/migrations and prisma/schema.prisma.",
  "migration-lint: scope {files: [\"prisma/migrations/**/migration.sql\"]}, shell git ls-files 'prisma/migrations/*/migration.sql'; validate: when_changed: [prisma/schema.prisma]",
  "defect","package.json {\"prisma\": {\"schema\": \"db/schema.prisma\"}} with migrations in db/migrations: a new db/migrations/2026_x/migration.sql with RENAME COLUMN is flagged by destructive-migration but never linted by migration-lint (scope does not match), and changing db/schema.prisma never triggers validate or migration-present.")

f("PACKDRIFT","what migration-present does with prisma's exit codes",
  T+"prisma/tools/prisma.yaml:16",
  [T+"prisma/rules/migration-present.yaml:22"],
  "The NOTE says the rule 'today fails on any non-zero exit', but the rule maps 0→pass, 2→fail and anything else→77 (not checked).",
  "tool: '#   NOTE for the rule: today it fails on any non-zero exit…' | rule: case $? in 0) exit 0 ;; 2) exit 1 ;; *) … exit 77 ;; esac",
  "smell","Read only: the comment describes behaviour that was fixed.")

f("PACKDRIFT","names of the destructive-migration mechanism",
  T+"prisma/rules/destructive-migration.yaml:5",
  [T+"prisma/rules/destructive-migration.yaml:9",T+"prisma/pack.yaml:73"],
  "The comments cite 'SPECS §13.1' and 'forge_prisma_drops'. The mechanism is the extension prisma-drops, declared in pack.yaml, and the spec numbering is chapter.item.",
  "# … (SPECS §13.1) … (forge_prisma_drops)",
  "smell","Read only.")

f("ENGINE","items gated on one dependency version range",
  T+"prisma/pack.yaml:13",
  [T+"prisma/pack.yaml:18",T+"prisma/pack.yaml:23",T+"prisma/pack.yaml:28",T+"prisma/rules/client-generator.yaml:9",T+"prisma/rules/generated-client-import.yaml:7",T+"prisma/rules/no-metrics-preview.yaml:7",T+"react/pack.yaml:1",T+"react/rules/no-forward-ref.yaml:3",T+"react/rules/act-from-react.yaml:3",T+"tailwind/pack.yaml:9",T+"tailwind/rules/apply-reference.yaml:4",T+"tailwind/rules/config-referenced.yaml:4",T+"tailwind/rules/no-tailwind-directives.yaml:4",T+"tailwind/rules/plugin-directive.yaml:4",T+"zod/pack.yaml:10",T+"zod/rules/error-param.yaml:16",T+"zod/rules/function-input-output.yaml:17",T+"zod/rules/no-deep-partial.yaml:17",T+"zod/rules/record-key-value.yaml:14"],
  "The same `when: dep <pkg> <range>` is written on every norm and rule of a version family: prisma >=7 <8 ×7, react >=19 ×11 (7 rules carry the same comment '# React 19's (the pack holds for any React)'), tailwind >=4 ×7, zod >=4 ×7. Packs have no way to state a version range once, as a version child pack or a group `when`.",
  "dep: {ecosystem: npm, name: prisma, version: '>=7.0.0 <8.0.0-0'} (×7)",
  "drift","When Prisma 8 is covered, the range must be edited in 7 places. Miss one and a rule or norm turns off for Prisma 8 projects (or stays on).")

f("PACKDRIFT","production code (not tests)",
  T+"stripe/rules/no-created-ordering.yaml:2",
  [T+"stripe/rules/webhook-idempotent.yaml:2",T+"stripe/rules/webhook-verify-signature.yaml:2",T+"stripe/rules/api-idempotency-key.yaml:2",T+"stripe/rules/no-client-price.yaml:2",T+"prisma/rules/ownership-scope.yaml:2",T+"prisma/rules/no-raw-input-data.yaml:2",T+"rules/log-pii.yaml:2",T+"rules/money-no-float.yaml:2",T+"rules/money-intl-format.yaml:2",T+"rules/no-insecure-random.yaml:2",T+"rules/timing-safe-compare.yaml:2",T+"rules/no-localhost-in-src.yaml:2",T+"rules/no-hardcoded-session-secret.yaml:2",T+"zod/rules/no-loose-request-schema.yaml:2",T+"vitest/rules/no-test-env-branch.yaml:2"],
  "'Application code' is spelled per rule as [\"**/*\", \"!@ts-tests\", \"!@e2e-tests\"] (10+ rules). Some drop !@e2e-tests (stripe no-created-ordering, webhook-idempotent), some add their own exclusions (no-localhost-in-src: 15 globs; no-hardcoded-session-secret: literal globs). No role names production code.",
  "stripe/no-created-ordering: files: [\"**/*\", \"!@ts-tests\"] vs stripe/webhook-verify-signature: files: [\"**/*\", \"!@ts-tests\", \"!@e2e-tests\"]",
  "drift","e2e/checkout.spec.ts that lists charges ordered by created is reported by stripe/no-created-ordering, while every sibling stripe rule exempts e2e tests.")

f("PACKDRIFT","which files are tests",
  T+"roles/js-test-files.yaml:2",
  [T+"roles/ts-tests.yaml:2",T+"roles/e2e-tests.yaml:2",T+"vitest/rules/no-exit-zero.yaml:2",T+"playwright/rules/axe.yaml:6"],
  "Three test roles disagree. js-test-files has '**/*.test.*', '**/*.spec.*', '**/__tests__/**' and e2e/** (any extension). ts-tests has only {test,spec}.{ts,…} and __tests__. e2e-tests has e2e/** and tests/e2e/**. Rules also bypass the roles: no-exit-zero lists its own globs plus '!e2e/**' (not tests/e2e/**), and axe's shell greps 'e2e/*' '*.spec.*'.",
  "axe.yaml: git ls-files … -- 'e2e/*' '*.spec.*' | xargs grep -l AxeBuilder",
  "defect","tests/e2e/a11y.test.ts uses AxeBuilder and package.json depends on @axe-core/playwright. The file is in role e2e-tests, but axe's pathspecs miss it ('e2e/*' is top-level only, and it is not *.spec.*), so the rule reports that no e2e test uses AxeBuilder.")

f("PACKDRIFT","prettier config file names",
  T+"roles/js-formatter-configs.yaml:2",
  [T+"prettier/pack.yaml:4"],
  "prettier/pack.yaml activates on 18 config names. The formatter-configs role lists 9 of them, without .prettierrc.json5, .prettierrc.js/.mjs/.cjs/.ts/.mts/.cts or prettier.config.cjs/.ts/.mts/.cts.",
  "role files: [… \".prettierrc.toml\", \"prettier.config.js\", \"prettier.config.mjs\", …] vs pack when files: [… .prettierrc.cjs, … prettier.config.cjs, prettier.config.ts …]",
  "drift","A project with prettier.config.cjs activates the prettier pack, but its config is not a formatter-config, so whatever reads that role (config protection, setups) skips it.")

f("PACKDRIFT","npm lock file names",
  T+"roles/js-type-environment.yaml:2",
  [T+"roles/js-packaging-files.yaml:2",T+"npm/tools/lockfile-lint.yaml:26",T+"npm/setups/environment/setup.yaml:8"],
  "npm-shrinkwrap.json is a lock in js-packaging-files and in npm's environment setup, but not in js-type-environment or in lockfile-lint's read.names.",
  "js-type-environment files: [\"**/package.json\", …, \"**/package-lock.json\", \"**/pnpm-lock.yaml\", \"**/yarn.lock\", …] (no npm-shrinkwrap.json); lockfile-lint read names: [package-lock.json]",
  "drift","A project locked with npm-shrinkwrap.json: changing it does not count as a type-environment change, and lockfile-lint reads no lock.")

f("PACKDUP","test-integrity rules for a JS test runner",
  T+"vitest/rules/no-conditional-expect.yaml:1",
  [T+"playwright/rules/no-conditional-expect.yaml:1",T+"vitest/rules/no-fewer-expects.yaml:1",T+"playwright/rules/no-fewer-expects.yaml:1",T+"vitest/rules/no-new-skip.yaml:1",T+"playwright/rules/no-new-skip.yaml:1",T+"vitest/rules/no-tautological-expect.yaml:1",T+"playwright/rules/no-tautological-expect.yaml:1",T+"vitest/policies/config-file.yaml:1",T+"playwright/policies/config-file.yaml:1",T+"vitest/rules/no-test-env-branch.yaml:1","packs/typescript/jest/rules/no-test-env-branch.yaml:1","packs/typescript/node-test/rules/no-test-env-branch.yaml:1"],
  "Four rules and a policy are copied between vitest and playwright: the same ast-grep, with scope swapped between @ts-tests and @e2e-tests. no-test-env-branch is copied across vitest, jest and node-test.",
  "diff playwright/rules/no-fewer-expects.yaml vitest/rules/no-fewer-expects.yaml: only description, scope and test fixtures differ",
  "drift","The copies have already diverged; see the expect.soft finding.")

f("PACKDRIFT","tautological expect",
  T+"vitest/rules/no-tautological-expect.yaml:14",
  [T+"playwright/rules/no-tautological-expect.yaml:14"],
  "The playwright copy matches expect and expect.soft (regex ^expect(\\.soft)?$). The vitest copy matches only ^expect$, though Vitest has expect.soft too.",
  "vitest: has: {field: function, regex: \"^expect$\"} | playwright: regex: \"^expect(\\\\.soft)?$\"",
  "defect","A Vitest test with expect.soft(true).toBe(true) is not reported; the same line in a Playwright test is.")

f("PACKDUP","focused tests",
  T+"vitest/rules/no-new-skip.yaml:16",
  [T+"rules/no-focused-tests.yaml:1"],
  "vitest/no-new-skip matches $X.only, and typescript/no-focused-tests forbids .only as well.",
  "vitest no-new-skip: - {pattern: \"$X.only\"}",
  "smell","describe.only in a Vitest test is reported twice, by two rules with two hints.")

f("PACKDUP","N+1 query in a loop",
  T+"prisma/rules/no-query-in-loop.yaml:1",
  [T+"typeorm/rules/no-query-in-loop.yaml:1"],
  "The same loop / map-callback / await structure is written per ORM, with only the receiver type changed.",
  "both: inside for/for…of/while or a .map/.forEach callback, an awaited call whose receiver is the ORM's client type",
  "smell","A new loop form, such as for await or Promise.all(map), fixed in one ORM's rule only.")

f("PACKDUP","SQL built by interpolation",
  T+"typeorm/rules/no-raw-query-interpolation.yaml:1",
  [T+"typeorm/rules/no-qb-where-interpolation.yaml:1",T+"prisma/rules/no-raw-interpolation.yaml:1"],
  "The 'template_substitution | binary + | a variable declared from one' argument shape is written three times.",
  "argument: any: [kind: template_string has template_substitution, kind: binary_expression +, identifier declared from one]",
  "smell","A new shape, such as String.concat or an array join, covered by one rule only.")

f("PACKDRIFT","money amounts as floats",
  T+"prisma/rules/no-float-money.yaml:1",
  [T+"rules/money-no-float.yaml:1"],
  "The money-name list is kept twice, over two file types (schema.prisma vs TS), and the copies already differ: prisma's includes balance, the TS rule's does not.",
  "prisma: (price|amount|subtotal|total|tax|fee|balance|cost) | money-no-float: (price|amount|subtotal|total|tax|fee|cost)",
  "drift","const balance = parseFloat(input.balance) is not reported by money-no-float, while a balance Float field is reported in schema.prisma.")

f("PACKDRIFT","names that denote a secret",
  T+"vite/rules/no-public-secret-env.yaml:8",
  [T+"vite/rules/no-public-secret-env-file.yaml:5",T+"vite/pack.yaml:6",T+"vue/nuxt/rules/no-public-secret.yaml:8",T+"vue/nuxt/pack.yaml:8"],
  "Vite's three copies use SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL. Nuxt's rule also catches token, api key, access/auth key, credential and dsn, and allows publishable/public/anon/site key.",
  "vite: VITE_[A-Z0-9_]*(SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL) | nuxt: (?i)(secret|private|passw(or)?d|credential|token|api_?key|access_?key|auth_?key|service_?role|dsn|database_?url)",
  "defect","VITE_OPENAI_API_KEY=sk-… in .env or import.meta.env.VITE_GITHUB_TOKEN is not reported by vite, though it is bundled into the client; nuxt reports openaiApiKey in runtimeConfig.public.")

f("PACKDUP","LSP language ids of TS/JS files",
  T+"tools/tsc.yaml:121",
  [T+"tools/typescript-native.yaml:32",T+"tools/typescript-language-server.yaml:39"],
  "The same extension→languageId map ({ts: typescript, tsx: typescriptreact, …, \"*\": javascript}) is written in three tool files. It is a fact of the language, not of each server.",
  "languages: {ts: typescript, …, \"*\": javascript} ×3",
  "smell","Adding .mts to one map only: that server is sent .mts files as javascript.")

f("PACKDUP","oxlint plugins a rule switches on",
  T+"react/rules/oxlint.yaml:9",
  [T+"react/rules/no-dangerous-html.yaml:9",T+"rules/oxlint-checks.yaml:9",T+"t3-env/rules/oxlint.yaml:9"],
  "The settings.plugins list [typescript, unicorn, oxc, react…] is repeated in every oxlint tool enforcement, because a rule that sets plugins must restate the whole list.",
  "settings: plugins: [typescript, unicorn, oxc, …]",
  "drift","One rule adds 'import' to its list and the others do not: the merged oxlint config depends on which rules are on.")

f("PACKDRIFT","rule granularity for one intent across linters",
  T+"rules/silent-errors.yaml:5",
  [T+"react/rules/biome.yaml:1",T+"react/rules/oxlint.yaml:1",T+"t3-env/rules/biome.yaml:1",T+"t3-env/rules/oxlint.yaml:1"],
  "silent-errors puts biome, eslint and oxlint enforcements in one rule, while react and t3-env split one rule per linter with identical comments.",
  "silent-errors: - tool: {tool: biome …} - tool: {tool: eslint …} - tool: {tool: oxlint …}",
  "smell","The two layouts accept or switch off differently: in silent-errors one accept covers all three linters, in react it covers one.")

f("PACKDRIFT","t3-env env files",
  T+"t3-env/rules/biome.yaml:8",
  [T+"t3-env/rules/biome.yaml:17",T+"t3-env/rules/oxlint.yaml:4",T+"t3-env/rules/oxlint.yaml:18"],
  "The description names env.ts and env.mjs; the override globs also include env.js.",
  "description: '… env.ts, env.mjs …' vs globs [… env.js …]",
  "smell","Read only.")

f("PACKDUP","upgrade-capability closing instruction",
  T+"react/capabilities/react-19-upgrade.yaml:16",
  [T+"react-native/capabilities/rn-upgrade-helper-diff.yaml:17"],
  "The same closing sentence ('After the codemod or tool finishes, search the repository again…') is written in each capability.",
  "After the codemod or tool finishes, search the repository again …",
  "smell","Read only.")

f("PACKDUP","regexes of generated OpenAPI code",
  T+"openapi/rules/no-generated-edits.yaml:6",
  [T+"openapi/rules/no-generated-edits.yaml:9",T+"openapi/rules/no-generated-edits.yaml:11",T+"openapi/rules/no-generated-edits.yaml:14",T+"openapi/rules/no-generated-edits.yaml:15",T+"openapi/rules/regenerate.yaml:1"],
  "The generated-header regex, the OpenAPI document regex and the package.json generator regex are each written several times, within no-generated-edits and again in regenerate.",
  "same header/generator patterns at lines 6, 9, 11, 14, 15 and in regenerate.yaml",
  "smell","A generator added to one copy is missed by the other rule.")

f("PACKDUP","OpenTelemetry old attribute keys",
  T+"opentelemetry/rules/semconv-stable-keys.yaml:14",
  [T+"opentelemetry/rules/semconv-stable-keys.yaml:15"],
  "The same old-key regex is written twice in one rule.",
  "lines 14 and 15 carry the identical pattern",
  "smell","Read only.")

f("PACKDRIFT","test-runner setup coupling",
  T+"rules/no-network-setup.yaml:2",
  [T+"setups/test-runner/setup.yaml:1",T+"setups/test-runner/no-network.ts:1",T+"setups/test-runner/no-network.cjs:1",T+"vitest/rules/setup-ratchet.yaml:6"],
  "no-network-setup's scope and setup-ratchet's grep hard-code the setup template's file names (test/no-network.ts|cjs, no-network\\.[cm]?[jt]s). The two templates repeat the blocked-host regex.",
  "scope files: [\"**/test/no-network.ts\", \"**/test/no-network.cjs\"]",
  "smell","Renaming the template in the setup silently empties both rules' scope.")

f("PACKDRIFT","setup titles",
  T+"setups/tsconfig/setup.yaml:1",
  [T+"setups/install-typescript/setup.yaml:1"],
  "Two different setups (write a tsconfig; install TypeScript) share the title 'TypeScript'.",
  "title: TypeScript (both)",
  "smell","forge apply lists two 'TypeScript' steps the person cannot tell apart.")

f("PACKDRIFT","no-pass-with-no-tests scope",
  T+"policies/no-pass-with-no-tests.yaml:1",
  [],
  "The description says 'Running bun test…' but the policy also guards jest, playwright and vitest; its test cases are only bun commands, so the jest/playwright/vitest guards have no case.",
  "description: Running bun test …",
  "smell","Read only: the policy's purpose is misdescribed.")

f("PACKDRIFT","typescript pack code entries",
  T+"pack.yaml:15",
  [T+"pack.yaml:16"],
  "A stray comment ('The offers' code (§3.5)… typescript/test-runner's `test_runners` step') sits before `migrations`, away from the code entries it describes, and names `test_runners` (the code is test-runners).",
  "# The offers' code (§3.5): the JavaScript test runners' configs (typescript/test-runner's # `test_runners` step).",
  "smell","Read only.")

f("DEAD","vitest test-files operation",
  T+"vitest/tools/vitest.yaml:33",
  [T+"vitest/tools/vitest.yaml:37",T+"vitest/rules/run.yaml:6"],
  "The op test-files is declared but invoked by no pack: run.yaml uses test and test-changed, and nothing writes {op:vitest/test-files}. The header comment still lists `vitest run <files>` as one of Forge's invocations.",
  "\"test-files\": [run] / \"test-files\": {rest: true}",
  "smell","Dead op that the version ranges must keep correct.")

f("PACKDRIFT","vue-tsc version",
  T+"vue/tools/vue-tsc.yaml:18",
  [T+"vue/tools/vue-tsc.yaml:20"],
  "The comment says `vue-tsc --version` prints TypeScript's version and 'the engine has to read it from the package: see vue-tsc.md'. No vue-tsc.md exists, and the file declares no `version` key, so how the version is read is left unsaid.",
  "# … see vue-tsc.md.",
  "drift","vue-tsc 3.3.13 with TypeScript 5.9.3: if the default version probe runs `--version`, Forge sees 5.9.3 and picks a range by TypeScript's version.")

f("ENGINE","operations the lock-sync function calls",
  T+"yarn/tools/yarn.yaml:71",
  [T+"pnpm/tools/pnpm.yaml:1",T+"npm/tools/npm.yaml:1","crates/forge-check/src/functions/locks.rs:22"],
  "lock-sync receives only `with: {tool}` and calls ops named 'lock-check' and 'lock' by constant in engine code. Each package-manager tool must offer those exact names, a contract that lives in Rust rather than in the rule or data.",
  "const CHECK_OP: &str = \"lock-check\"; const WRITE_OP: &str = \"lock\";",
  "smell","A manager tool that names its op lock-verify loads fine and fails only at run time ('the tool has no op lock-check').")

f("PACKDRIFT","yarn tool absent-version wording",
  T+"yarn/tools/yarn.yaml:2",
  [T+"yarn/tools/yarn.yaml:49"],
  "The comment says 'forge_has_tool treats it as absent'. The mechanism is `version: {uncovered: absent}`.",
  "# another tool: forge_has_tool treats it as absent",
  "smell","Read only.")

f("PACKDUP","module state shared across SSR requests",
  T+"vue/nuxt/rules/no-shared-module-state.yaml:1",
  [T+"svelte/kit/rules/no-shared-module-state.yaml:1"],
  "One concern is written per framework with different severities: nuxt blocks, svelte/kit is advice.",
  "nuxt: no severity (blocks) | kit: severity: advice",
  "smell","The same leak is blocking in Nuxt and advice in SvelteKit.")

f("PACKDRIFT","vitest config/setup files excluded from app code",
  T+"vitest/rules/no-test-env-branch.yaml:2",
  [T+"vitest/rules/no-exit-zero.yaml:2",T+"vitest/rules/no-jest-api.yaml:2"],
  "no-test-env-branch excludes 'vitest.config.*' and 'vitest.setup.*' at the unit root only, while its siblings use '**/vitest.setup.*'.",
  "\"!vitest.config.*\", \"!vitest.setup.*\" vs \"**/vitest.setup.*\"",
  "drift","test/vitest.setup.ts reading process.env.VITEST is reported as application code that branches on Vitest.")

import os
out="/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/k23.findings.jsonl"
with open(out,"w") as fh:
    for x in F: fh.write(json.dumps(x, ensure_ascii=False)+"\n")
print(len(F), sum(1 for x in F if x['severity']=='defect'))
for x in F:
    if x['severity']=='defect': print(x['at'], '|', x['input'][:160])
