import json
T="packs/typescript/"
def p(x): return x if x.startswith(("packs/","crates/","spec/")) else T+x
F=[]
def f(code, concept, at, others, what, evidence, severity, inp):
    F.append({"code":code,"family":"pack-data","concept":concept,"at":p(at),"others":[p(o) for o in others],"what":what,"evidence":evidence,"severity":severity,"input":inp})

# ---------------- PACKDRIFT ----------------
f("PACKDRIFT","package manager release-age cooldown","bun/setups/setup/setup.yaml:12",["bun/rules/release-age.yaml:1","npm/rules/release-age.yaml:1","crates/forge-check/src/exec/keys.rs:31","packs/supply-chain/rules/new-npm-dep-exists.yaml"],
 "The cooldown has two values. The bun setup writes 7 days (604800) while the bun and npm release-age rules and the engine constant say 3 days; the npm setup comment (outside this batch) says the npm rule is 7 days. The rules use at_least: cooldown (engine constant) yet their descriptions repeat the literal 3 days / 259200.",
 "setup.yaml:12 minimumReleaseAge: 604800 / :14 'at least 7 days'; release-age.yaml:1 '3 days (... >= 259200)'; keys.rs:31 COOLDOWN_SECONDS = 3 * 86_400; npm/setups/setup/setup.yaml:1 '(typescript/npm/release-age, 7 days)'",
 "drift","forge apply on a bun project writes 604800; rule then accepts anything >= 259200, so a later edit to 259200 passes while the setup and its 'why' text promised 7 days")
f("PACKDRIFT","bun lock command","bun/data/locks.yaml:11",["bun/tools/bun.yaml:74","bun/rules/lock-sync.yaml:1"],
 "The lock command told to the agent lacks --ignore-scripts, while the tool's lock op and the lock-sync description both use it.",
 "locks.yaml:11 command: bun install --lockfile-only  vs  bun.yaml:74 \"lock\": [install, --lockfile-only, --ignore-scripts]",
 "drift","stale bun.lock: the agent is told to run `bun install --lockfile-only` (scripts allowed) while Forge itself relocks with --ignore-scripts")
f("PACKDRIFT","test-file scope","node-test/rules/no-conditional-assert.yaml:2",["bun/rules/no-conditional-expect.yaml:2","jest/rules/no-conditional-expect.yaml:2","node-test/pack.yaml:4","roles/ts-tests.yaml:2","roles/js-test-files.yaml:2","mikro-orm/rules/no-global-context.yaml:2"],
 "Five different definitions of 'a test file': bun rules list *.test/_test/.spec/_spec globs, node-test rules add *-test, test-*, test/**, __tests__ and drop _spec, node-test/pack.yaml uses test/**/*.* not test/**, jest uses the @ts-tests role (.test/.spec + __tests__), js-test-files adds e2e/**. The same test file is in scope for one runner's integrity rules and out of scope for another.",
 "bun: [\"**/*.test.*\",\"**/*_test.*\",\"**/*.spec.*\",\"**/*_spec.*\"]; node-test: [\"**/*.test.*\",\"**/*.spec.*\",\"**/*-test.*\",\"**/*_test.*\",\"**/test-*.*\",\"**/test/**\",\"**/__tests__/**\"]; ts-tests: [\"**/*.{test,spec}.{ts,...}\",\"**/__tests__/**\"]",
 "drift","test/cart-test.ts importing bun:test: bun's no-new-skip does not see it (no *-test glob) while node-test's would; foo_spec.ts importing node:test is out of node-test scope")
f("PACKDRIFT","test runner ownership of a file","jest/rules/no-conditional-expect.yaml:50",["jest/rules/no-fewer-expects.yaml:8","jest/rules/no-matcher-override.yaml:7","bun/rules/no-conditional-expect.yaml","node-test/rules/no-conditional-assert.yaml:8"],
 "Each rule decides which runner owns a file: jest rules by a negative import list (not vitest|bun:test|node:test), bun and node-test rules by a positive import. A file importing another runner (e.g. @playwright/test, mocha via globals, or 'bun:test' through require) falls to jest by default.",
 "jest: not: {inside: {... regex: \"^[\\\"'](vitest|bun:test|node:test)[\\\"']$\"}}  vs  node-test: has import_statement source node:test OR require('node:test')",
 "drift","a jest project with a file `const { test } = require('bun:test')` is judged by jest rules (negative list checks only import_statement) and by no bun rule")
f("PACKDRIFT","Server Action detection","nextjs/rules/rate-limit-sensitive-actions.yaml:28",["nextjs/rules/server-action-auth.yaml:16","nextjs/rules/mutation-revalidates.yaml:30","nextjs/rules/server-action-validate-input.yaml:24","nextjs/rules/server-action-return-dto.yaml:46"],
 "Five copies of the use-server-file / exported-async-function / action utils, and they differ: rate-limit-sensitive-actions lacks the `{kind: arrow_function, regex: ^async, inside: export_statement}` branch; server-action-return-dto's inline-action branch drops the function-kind restriction.",
 "rate-limit:28-32 two branches vs server-action-auth:17-21 three branches; return-dto:49 `- has: {field: body, kind: statement_block, ...}` without `any: [kind: function_declaration, ...]`",
 "smell","no wrong result today (rate-limit also requires a named function, return-dto restricts kinds at line 35), but a fix made to one copy of `action` does not reach the other four")
f("PACKDRIFT","auth-call heuristics","nextjs/rules/route-handler-auth.yaml:22",["nextjs/rules/server-action-auth.yaml:29"],
 "The auth-call util is copied with different names: server-action-auth accepts login/logout, route-handler-auth accepts Signature|Webhook|Hmac|Secret|ApiKey|Key suffixes and webhook verbs. A helper accepted as an auth check in one is a missing check in the other.",
 "route-handler-auth:25 (protect|currentUser|...|can|cannot)$ vs server-action-auth:32 (...|login|logout|can|cannot)$; :27 suffix list differs",
 "drift","a route handler calling `requireApiKey()` passes; a Server Action calling the same helper is reported")
f("PACKDRIFT","schema-parse heuristics","nextjs/rules/route-handler-validate.yaml:23",["nextjs/rules/server-action-validate-input.yaml:36"],
 "schema-parse util copied; server-action-validate-input accepts .isValid(), route-handler-validate does not.",
 "server-action-validate-input:39 (...|validateSync|isValid|assert|...) vs route-handler-validate:26 (...|validateSync|assert|...)",
 "drift","yup `schema.isValid(await request.json())` in a route handler is reported, in a Server Action it is not")
f("PACKDRIFT","url-params util","nextjs/rules/open-redirect.yaml:47",["nextjs/rules/no-search-params-authz.yaml:30"],
 "url-params copied with 3 branches in open-redirect and 5 in no-search-params-authz (member .searchParams and useSearchParams() missing).",
 "open-redirect:47-51 vs no-search-params-authz:30-36",
 "drift","`const { next } = request.nextUrl.searchParams` style destructuring is a request read for one rule, not for the other")
f("PACKDRIFT","request-input util","node/rules/path-traversal.yaml:7",["node/rules/ssrf-user-url.yaml:7"],
 "request-input copied; ssrf adds `await req.json()/formData()`, path-traversal does not.",
 "ssrf-user-url:12 {kind: await_expression, regex: ^await\\s+(req|request)\\.(json|formData)...} absent in path-traversal:7-11",
 "drift","`const { name } = await request.json(); readFile(path.join(base, name))` is not reported by path-traversal")
f("PACKDRIFT","use client directive","nextjs/react/rules/client-hooks.yaml:16",["nextjs/react/rules/client-env-public-only.yaml:12","nextjs/react/rules/no-server-in-client.yaml:10","nextjs/rules/error-boundary-client.yaml:11"],
 "client-hooks tests for 'use client' without nthChild: 1 and without the ;?$ anchor; every sibling requires the first statement to be exactly the directive.",
 "client-hooks:16 {kind: expression_statement, regex: \"^[\\\"']use client[\\\"']\"} vs siblings {kind: expression_statement, nthChild: 1, regex: \"^[\\\"']use client[\\\"'];?$\"}",
 "defect","app/page.tsx: `import { useState } from \"react\";\\n'use client';\\nexport default function P(){ const [n]=useState(0); return n }` (directive after an import, so Next.js treats it as a Server Component and fails) is exempted by client-hooks")
f("PACKDRIFT","NestJS test deps","nestjs/rules/express-path-syntax.yaml:35",["nestjs/rules/validation-pipe-whitelist.yaml:26","nestjs/rules/validation-pipe-forbid-non-whitelisted.yaml:25","nestjs/rules/same-major.yaml:17","nestjs/rules/dto-not-type-import.yaml:71"],
 "Rule test deps pin @nestjs/common 11.x next to @nestjs/core 12.6.3 (appended to every nestjs rule), the mixed-major install that same-major.yaml calls a runtime failure; same-major itself pins core 11.1.6.",
 "express-path-syntax:35 deps @nestjs/common 11.2.8, @nestjs/platform-express 11.0.0, @nestjs/core 12.6.3",
 "drift","pack test of express-path-syntax installs common 11 + core 12: npm peer resolution can refuse (ERESOLVE) or install two DI containers; the case then fails for an install reason, not the rule")
f("PACKDRIFT","Next.js version literal","nextjs/rules/update-tag-actions-only.yaml:10",["nextjs/rules/update-tag-actions-only.yaml:52","nextjs/rules/no-dynamic-io.yaml:11"],
 "when '>=16' and deps version '16' while every sibling writes '>=16.0.0' and 16.0.0.",
 "update-tag-actions-only:10 version: '>=16'; :52 version: '16'",
 "smell","deps version '16' is not an exact release; whatever resolves '16' is installed for the case")
f("PACKDRIFT","overlapping service packs","mariadb/pack.yaml:5",["mysql/pack.yaml:5"],
 "mariadb activates on mysql and mysql2 too, so a mysql2 project gets both service packs (and both services).",
 "mariadb:5 name: [mariadb, mysql, mysql2]; mysql:5 name: [mysql, mysql2]",
 "drift","package.json with only mysql2: both typescript/mariadb and typescript/mysql are active")
f("PACKDRIFT","language file globs","ecosystem.yaml:89",["ecosystem.yaml:97"],
 "Languages tsx and typescript both claim *.tsx and *.jsx; a rule scoped to typescript and one scoped to tsx both see a .tsx file, and the scope language says nothing distinct.",
 "ecosystem.yaml:89 files: [\"*.tsx\",\"*.jsx\"]; :97 files: [\"*.ts\",\"*.tsx\",...,\"*.jsx\",...]",
 "smell","nextjs/rules/next-font.yaml (tsx) and nextjs/rules/internal-link.yaml (tsx) vs client-env-public-only (typescript): same .tsx files")
f("PACKDRIFT","raw SQL import check","drizzle/rules/no-sql-raw.yaml:19",["kysely/rules/no-sql-raw.yaml"],
 "drizzle's sql.raw rule has a match case with no drizzle import (flags any sql.raw), while kysely's checks the declared type.",
 "drizzle/no-sql-raw match case 1 has no import of drizzle-orm",
 "drift","a project with its own `sql.raw(x + y)` helper and no drizzle is reported")
f("PACKDRIFT","stale data override path","bun/data/locks.yaml:6",["npm/data/locks.yaml:6","data/comments.yaml:4","spec/02-packs.md"],
 "Data headers say `.forge/builtins/<name>.yaml` replaces a key; spec 02 says overrides come from `.forge/data/<name>.yaml`.",
 "locks.yaml:6 'A project's .forge/builtins/lock.yaml replaces a key.' (also wrong name lock vs locks)",
 "drift","a user following the comment writes .forge/builtins/lock.yaml and nothing changes")
f("PACKDRIFT","stale helper names in comments","npm/data/locks.yaml:1",["bun/data/locks.yaml:1","bun/tools/bun.yaml:2","node/tools/node.yaml:1","graphql-codegen/tools/graphql-codegen.yaml:14","npm/rules/lock-sync.yaml:6","bun/rules/lock-sync.yaml:6"],
 "Comments name forge_lock, forge_do and forge_tool_version as mechanisms; crates/ has none of them (only Home::forge_lock as a path helper).",
 "node.yaml:1 '(`forge_do node eval ...`)'; locks.yaml:1 'What forge_lock <tool> ... read'",
 "smell","reader looks for forge_do in the engine and finds nothing")
f("PACKDRIFT","missing referenced doc","angular/tools/ngc.yaml:22",[],
 "Comment says 'see ngc.md'; no ngc.md exists anywhere in packs/ (and 02.34 forbids such side files).",
 "ngc.yaml:22 '# 12.x); the version is @angular/compiler-cli's package.json `version`: see ngc.md.'",
 "smell","n/a (documentation)")
f("PACKDRIFT","npm command model","npm/commands/npm.yaml:14",["npm/commands/npm.yaml:19"],
 "npm install/ci option lists include pnpm-only flags (-F, --filter, -C, --dir, --reporter, --network-concurrency) and the two lists are identical; the model was copied from pnpm.",
 "npm.yaml:14 value: [..., -F, --filter, -C, --dir, --cwd, --reporter, --network-concurrency, ...]",
 "smell","`npm install -C foo` is parsed as -C taking a value though npm has no -C")
f("PACKDRIFT","guard scope vs pack activation","npm/policies/allow-scripts-command.yaml:9",["npm/pack.yaml:3"],
 "Guards name pnpm, yarn, bun and npx, but the npm pack is active only when js.pm is npm, so those guards never apply to a pnpm/yarn/bun project.",
 "allow-scripts-command:9 {name: [npm, pnpm, yarn, bun, npx], flags_any: [--dangerously-allow-all-scripts]}; pack.yaml:3 facts: {js.pm: npm}",
 "drift","pnpm project: `pnpm install --dangerously-allow-all-scripts` is not asked by this policy")
f("PACKDRIFT","tool output text pinned","npm/rules/lockfile-lint.yaml:11",[],
 "The fails case pins the exact parse-error text, which is the JS engine's message (JSC wording 'JSON Parse error: Unexpected EOF'); under Node it reads 'Unexpected end of JSON input'.",
 "lockfile-lint.yaml:11 says: \"Unable to parse npm lockfile ... | SyntaxError: JSON Parse error: Unexpected EOF\"",
 "drift","lockfile-lint launched by node instead of bun: the fails case reports a mismatch")
f("PACKDRIFT","setup titles and conditions","bun/setups/setup/setup.yaml",["bun/setups/environment/setup.yaml","bun/setups/text-lock/setup.yaml","biome/setups/install/setup.yaml","biome/setups/biome-config/setup.yaml"],
 "Setup titles are 'Bun', 'bun' and 'bun environment'; biome's two setups are both 'Biome'; biome-config writes its condition as all:[...], install as an implicit and.",
 "titles across the three bun setups; biome setups' when forms",
 "smell","forge apply lists two indistinguishable 'Biome' steps")
f("PACKDRIFT","duplicated description text","node/policies/no-ts-node-command.yaml:1",["node/rules/no-ts-node.yaml:1","npm/policies/no-exotic-sources-command.yaml:1","npm/rules/no-exotic-sources.yaml:1"],
 "A policy and a rule carry the same description, each claiming both surfaces ('in package.json ... or run directly'; 'in .npmrc or as a flag'), though each enforces only one.",
 "no-ts-node.yaml:1 == no-ts-node-command.yaml:1; no-exotic-sources.yaml:1 == no-exotic-sources-command.yaml:1",
 "smell","a finding of the .npmrc rule tells the agent about flags it does not check")

# ---------------- PACKDUP ----------------
f("PACKDUP","import alias resolution","nestjs/rules/http-exception.yaml:30",["nestjs/rules/validate-nested-type.yaml:22","nestjs/rules/validate-nested-type.yaml:42","nestjs/rules/dto-is-class.yaml:26","nestjs/rules/dto-not-type-import.yaml:25","aws-cdk/rules/nag-suppressions.yaml:21","aws-lambda/rules/no-callback-handler.yaml:27","aws-s3/rules/no-public-acl.yaml:36","bcrypt/rules/no-sync-hash-in-async.yaml:40","better-auth/rules/no-csrf-disable.yaml:34","better-auth/rules/trusted-origins.yaml:44","effect/rules/no-run-inside-gen.yaml:33","effect/rules/no-throw-in-gen.yaml:32","fastify/rules/no-permissive-trust-proxy.yaml:35","graphql-yoga/rules/masked-errors.yaml:21","hono/rules/no-raw-interpolation.yaml:20","jsonwebtoken/rules/no-decode-trust.yaml:37","jsonwebtoken/rules/verify-algorithms.yaml","mikro-orm/rules/no-global-context.yaml:32","nextjs/rules/update-tag-actions-only.yaml:30","drizzle/rules/no-sql-raw.yaml:19","bun/rules/no-mock-increase.yaml:22","express/rules/session-cookie-flags.yaml:37","fastify/rules/plugin-style.yaml:40"],
 "The block 'import_specifier named X, bound to $V either by alias or by its own name' is hand-written in 20+ rules, instead of the engine's `where: {V: {declared: {package, name}}}` that ai, bun/no-shell-raw, drizzle/no-float-money, hono/jwt-alg, nestjs/express-path-syntax and node/* already use.",
 "any: [all: [has: {field: name, regex: \"^Controller$\"}, has: {field: alias, pattern: $C}], all: [has: {field: name, regex: \"^Controller$\", pattern: $C}, not: {has: {field: alias, kind: identifier}}]]",
 "smell","a namespace import (`import * as nest from '@nestjs/common'; @nest.Controller()`) is missed by every hand-rolled copy but caught by declared:")
f("PACKDUP","test-runner integrity rule set","node-test/rules/no-new-skip.yaml:7",["bun/rules/no-new-skip.yaml","jest/rules/no-new-skip.yaml","node-test/rules/no-exit-zero.yaml:7","node-test/rules/no-fewer-asserts.yaml:9","node-test/rules/no-mock-increase.yaml:9","node-test/rules/no-tautological-assert.yaml:7","node-test/rules/no-conditional-assert.yaml:8"],
 "The same seven integrity rules (conditional assert, exit 0, fewer asserts, more mocks, new skip, tautology, setup ratchet) are written per runner (bun, jest, node-test); node-test repeats the 'file imports node:test' inside-block 6 times verbatim.",
 "inside: {stopBy: end, kind: program, has: {stopBy: end, any: [{kind: import_statement, has: {field: source, regex: \"^[\\\"']node:test[\\\"']$\"}}, {kind: call_expression, ... require ...}]}} x6",
 "smell","adding vitest-style rules for a 4th runner means a 4th copy of every rule")
f("PACKDUP","matcher name list","bun/rules/no-matcher-override.yaml:17",["jest/rules/no-matcher-override.yaml:17"],
 "A 60-name matcher regex appears 3 times in each file (6 copies).",
 "lines 17-19 in both files",
 "smell","a new matcher is added in one copy only")
f("PACKDUP","Server Action utils","nextjs/rules/server-action-auth.yaml:14",["nextjs/rules/mutation-revalidates.yaml:28","nextjs/rules/rate-limit-sensitive-actions.yaml:26","nextjs/rules/server-action-return-dto.yaml:38","nextjs/rules/server-action-validate-input.yaml:22"],
 "use-server-file / exported-async-function / action utils copied into 5 rules (no shared util mechanism across rules).",
 "utils: use-server-file: inside: {kind: program, ...'use server'...} exported-async-function: ... action: ...",
 "smell","n/a (see the PACKDRIFT finding on the copies' differences)")
f("PACKDUP","effect gen block","effect/rules/no-run-inside-gen.yaml:8",["effect/rules/no-throw-in-gen.yaml:7"],
 "Identical 30-line 'inside Effect.gen with Effect import' block in both rules.",
 "no-run-inside-gen.yaml:8-37 == no-throw-in-gen.yaml:7-36",
 "smell","n/a")
f("PACKDUP","tainted SQL argument","drizzle/rules/no-sql-raw.yaml:20",["hono/rules/no-raw-interpolation.yaml:22","kysely/rules/no-sql-raw.yaml:10"],
 "template_substitution | binary + | variable declared from one: the same 18-line taint block in three rules.",
 "drizzle:20-37, hono:22-39, kysely:10-27",
 "smell","n/a")
f("PACKDUP","query in loop","drizzle/rules/no-query-in-loop.yaml:7",["kysely/rules/no-query-in-loop.yaml:7","mongoose/rules/no-query-in-loop.yaml:7"],
 "Loop-ancestor block identical in three ORM rules.",
 "lines 7-13 in each",
 "smell","n/a")
f("PACKDUP","write without where","drizzle/rules/write-with-where.yaml",["kysely/rules/write-with-where.yaml"],
 "Chain-without-where block copied.","both rules' rule bodies","smell","n/a")
f("PACKDUP","forbidden file present","bun/rules/text-lockfile.yaml:6",["astro/rules/content-config-location.yaml:6","eslint/rules/flat-config-only.yaml:8"],
 "Shell 'git ls-files <name> | if found printf; false' written three times instead of a files/absent enforcement.",
 "run.whole.shell: git ls-files ... ; printf ...; false",
 "smell","n/a")
f("PACKDUP","role names no file","angular/rules/typecheck.yaml:9",["better-auth/rules/schema-check.yaml:9"],
 "Shell 'role resolves to no file: print set it in forge.yaml; exit 77' copied.",
 "exit 77 with the same message shape","smell","n/a")
f("PACKDUP","inline node script","library/rules/exports-map.yaml:7",["library/rules/exports-map.yaml:9","library/rules/types-condition-first.yaml:8","library/rules/types-condition-first.yaml:10"],
 "Each library rule repeats its node script in both whole and files, and both rules share the git ls-files package.json loop.",
 "exports-map.yaml:7-10, types-condition-first.yaml:8-10","smell","n/a")
f("PACKDUP","tool version ranges","biome/tools/biome.yaml:38",["eslint/tools/eslint.yaml:56"],
 "Each version range restates the whole ops table when only some ops change (biome 4 ranges, eslint 2 ranges with identical ops).",
 "biome.yaml:38-72; eslint.yaml:56-85","smell","a flag change in one op must be edited in every range")
f("PACKDUP","config file lists","biome/tools/biome.yaml:181",["biome/tools/biome.yaml:202","eslint/tools/eslint.yaml:106","eslint/tools/eslint.yaml:148","eslint/pack.yaml:4"],
 "audit.applies.files restates config.locations; eslint's list also appears in eslint/pack.yaml.",
 "biome.yaml:181-183 vs 202; eslint.yaml:106-112 vs 148","smell","n/a")
f("PACKDUP","drizzle config names","drizzle/roles/drizzle-schema.yaml:5",["drizzle/roles/drizzle-migrations.yaml:5","drizzle/ecosystem.yaml:8","drizzle/ecosystem.yaml:12","drizzle/ecosystem.yaml:16","drizzle/ecosystem.yaml:20"],
 "The 7 drizzle.config.* names are written 6 times.","drizzle.config.{ts,mts,cts,js,mjs,cjs,json}","smell","n/a")
f("PACKDUP","language extension list","ecosystem.yaml:97",["data/comments.yaml:6","biome/rules/format-lint.yaml","better-auth/rules/schema-check.yaml","dependency-cruiser/rules/rules.yaml","knip/rules/unused.yaml","graphql-codegen/rules/up-to-date.yaml","dependency-cruiser/tools/depcruise.yaml","roles/ts-tests.yaml:2"],
 "The ts/tsx/mts/cts/js/jsx/mjs/cjs list is retyped instead of referencing the language.","[\"*.ts\",\"*.tsx\",\"*.mts\",\"*.cts\",\"*.js\",\"*.jsx\",\"*.mjs\",\"*.cjs\"]","smell","n/a")
f("PACKDUP","app router globs","nextjs/rules/no-pages-data.yaml:2",["nextjs/rules/no-next-head-in-app.yaml:2","nextjs/cache-components/rules/no-segment-config.yaml:2","nextjs/react/rules/client-hooks.yaml:2","nextjs/react/rules/no-ssr-false-in-server.yaml:2","nextjs/rules/parallel-route-default.yaml:5","nextjs/rules/cookies-set-in-render.yaml:2","nextjs/rules/update-tag-actions-only.yaml:5","nextjs/rules/route-handler-auth.yaml:2","nextjs/rules/route-handler-validate.yaml:2","nextjs/rules/error-boundary-client.yaml:2"],
 "[\"app/**\", \"src/app/**\"] and its page/layout/route variants are retyped in 11 rules instead of a role.","scope.files: [\"app/**\", \"src/app/**\"]","smell","a project with app/ under apps/web/ is out of scope of all of them")
f("PACKDUP","use cache directive","nextjs/rules/no-request-apis-in-use-cache.yaml:20",["nextjs/rules/no-request-apis-in-use-cache.yaml:24"],
 "Same directive test written twice in one rule (block and program).","regex \"^[\\\"']use cache(: [a-z-]+)?[\\\"'];?$\" twice","smell","n/a")
f("PACKDUP","linter-codes rule template","nextjs/rules/biome.yaml:1",["nextjs/rules/eslint.yaml:1","nextjs/rules/oxlint.yaml:1","nextjs/react/rules/biome.yaml:1","nextjs/react/rules/oxlint.yaml:1","eslint/rules/type-checked.yaml:1"],
 "Same description template and same explanatory comment per linter; oxlint's plugins settings list repeated; descriptions are generated-looking ('switched on in nextjs react code', 'in eslint code').",
 "\"The <Tool> checks switched on in <pack> code report as errors: fix what <Tool> says.\"","smell","n/a")
f("PACKDUP","ValidationPipe option rules","nestjs/rules/validation-pipe-whitelist.yaml:4",["nestjs/rules/validation-pipe-forbid-non-whitelisted.yaml:4"],
 "Two 26-line rules differing only in the key name and severity.","pair key ^whitelist$ vs ^forbidNonWhitelisted$","smell","n/a")
f("PACKDUP","package exec model","npm/commands/npx.yaml:2",["npm/commands/npm.yaml:23","npm/commands/npm.yaml:26","npm/commands/npm.yaml:31","bun/commands/bunx.yaml:5","bun/commands/bun.yaml:24","bun/commands/bun.yaml:29"],
 "npx.yaml repeats `npm exec`'s options and exec block verbatim; the `installed: [node_modules/.bin/{name}, node_modules/{name}/package.json]` block appears 6 times; bun.yaml's x subcommand duplicates bunx.yaml.",
 "exec: {installed: [path: \"node_modules/.bin/{name}\", path: \"node_modules/{name}/package.json\"], scoped: true, paths: true, ...}","smell","n/a")
f("PACKDUP","install/ci options","npm/commands/npm.yaml:14",["npm/commands/npm.yaml:19"],
 "install and ci carry the identical 19-option value list.","lines 14 and 19","smell","n/a")
f("PACKDUP","locks data header","npm/data/locks.yaml:1",["bun/data/locks.yaml:1","packs/typescript/pnpm/data/locks.yaml:1","packs/typescript/yarn/data/locks.yaml:1"],
 "The 6-line schema comment of the locks data is pasted in each package manager's file.","identical lines 1-6","smell","n/a")
f("PACKDUP","test fixtures","knip/rules/unused.yaml",["dependency-cruiser/rules/rules.yaml","drizzle/rules/applied-migrations.yaml","drizzle/rules/migration-lint.yaml","drizzle/rules/migration-present.yaml","library/rules/deprecation-shim.yaml","cloudflare-workers/rules/env-types-generated.yaml"],
 "Same head fixture pasted into many cases of a rule (knip x6, depcruise x4); no shared fixture mechanism.","repeated head: blocks","smell","n/a")
f("PACKDUP","norm and capability text","langchain/pack.yaml:5",["langchain/pack.yaml:9","apollo/pack.yaml:5","apollo/pack.yaml:16","apollo/pack.yaml:70","mcp/capabilities/sdk-v2-codemod.yaml:15","expo/capabilities/expo-sdk-bump.yaml:18","nextjs/capabilities/cache-components-adoption.yaml:17","data/test-blocks.yaml:6"],
 "Identical prose blocks: langchain's two norms differ only in when; apollo legacy package list x3; the 'After the codemod or tool finishes, search the repository again' paragraph x3; mcp capability repeats its migration guide; test-blocks comment lines 1-4 repeated at 6-9.",
 "langchain/pack.yaml:5-12; expo-sdk-bump:18 == sdk-v2-codemod:15 == cache-components-adoption:17","smell","n/a")
f("PACKDUP","pack when equals migration when","next-auth/pack.yaml:3",["next-auth/pack.yaml:9","faker/pack.yaml","emotion/pack.yaml","mui/pack.yaml","google-genai/pack.yaml","node-sass/pack.yaml:3","node-sass/pack.yaml:9"],
 "Migration-only packs restate their pack's when on their only migration.","next-auth:3 == :9; node-sass:3 == :9","smell","n/a")
f("PACKDUP","Next.js 16 gate comment","nextjs/rules/no-request-apis-in-use-cache.yaml:2",["nextjs/rules/parallel-route-default.yaml:2","nextjs/rules/proxy-exports.yaml:2","nextjs/rules/proxy-not-middleware.yaml:2","nextjs/rules/revalidate-tag-profile.yaml:2","nextjs/rules/stable-cache-imports.yaml:2"],
 "Same gate comment and when: next >=16.0.0 written per rule; no pack-level sub-gate (cache-components shows the sub-pack mechanism exists).","'# Next.js 16's (the pack holds from 13.4, the App Router's first stable release)'","smell","n/a")
f("PACKDUP","security name lists","nextjs/rules/no-public-secret-env.yaml:8",["nextjs/pack.yaml:30","astro/rules/no-secret-in-client-script.yaml:5","astro/rules/use-astro-env.yaml:10"],
 "Secret-name lists (SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL) and env built-ins are copied between rule regexes and norm texts.","regex (SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL) and norm text listing the same","smell","n/a")

# ---------------- ENGINE ----------------
f("ENGINE","logic in shell","better-auth/rules/schema-check.yaml:7",["angular/rules/typecheck.yaml:7","astro/rules/on-demand-prerender.yaml:7","bun/rules/test.yaml:7","eslint/rules/ts-version.yaml:6","library/rules/exports-map.yaml:7","library/rules/types-condition-first.yaml:8","drizzle/rules/migration-lint.yaml:11","cloudflare-workers/rules/env-types-generated.yaml:7","aws-cdk/rules/context-committed.yaml:6","graphql-codegen/rules/up-to-date.yaml:7","mikro-orm/rules/migration-present.yaml:10","nextjs/rules/parallel-route-default.yaml:10"],
 "Rules carry programs: adapter detection by grep, file loops, picking the last .sql, inline JS parsers, find + sed output shaping, exit-code mapping. The engine cannot see, test or report these steps; each is a per-tool special case in data.",
 "parallel-route-default:10 missing=$(find app src/app -type d -name '@*' ... | while ... done) ... sed 's/$/: parallel route slot .../'",
 "smell","a path with a newline or a project with app/ elsewhere: the shell loop silently passes")
f("ENGINE","text parsing of tool output","biome/rules/no-unused-suppressions.yaml:7",["biome/tools/biome.yaml"],
 "The rule greps biome's human output for 'suppressions/unused' (DR8: parse only through the tool model); the tool's diagnostics pattern captures only lint/ codes, so the code is invisible to the normal path.",
 "no-unused-suppressions.yaml:7,9 grep suppressions/unused","drift","biome changes its text format: the rule passes silently")
f("ENGINE","exit 77 convention","angular/rules/typecheck.yaml:9",["better-auth/rules/schema-check.yaml:9"],
 "Shell 'exit 77' is used as an implicit 'not enforced' signal, a convention known only to the runner, not declared in data.","exit 77","smell","n/a")
f("ENGINE","model table in regex","anthropic/rules/no-budget-tokens.yaml:19",["anthropic/rules/no-forced-tool-choice.yaml:19"],
 "Model names are hand-copied into regexes (comments cite models.tsv); data that belongs in a table/catalogue lives in rule patterns.","regex alternation of model ids; comment 'models.tsv'","drift","a new model id: both rules miss it until both regexes are edited")
f("ENGINE","generated regex","astro/rules/no-secret-in-client-script.yaml:5",["astro/rules/use-astro-env.yaml:10"],
 "A giant generated regex emulates a negative lookahead and is duplicated twice in one pattern; the built-in list duplicates use-astro-env.","pattern line 5","smell","adding an Astro built-in env name needs regenerating the regex")
f("ENGINE","config read by regex from source","drizzle/roles/drizzle-schema.yaml:17",["drizzle/roles/drizzle-migrations.yaml"],
 "The schema role captures drizzle.config.ts's schema: by regex over the TS text (two capture steps) instead of evaluating or reading a declared value.",
 "capture: '(?m)^[ \\t]*[\"']?schema[\"']?[ \\t]*:[ \\t]*(\\[[^\\]]*\\]|\"[^\"]*\"|...)'","drift","schema: path.join(__dirname, 'src/db') or a const variable: role resolves to nothing")
f("ENGINE","DB driver knowledge in nextjs","nextjs/rules/dal-server-only.yaml:30",["drizzle/ecosystem.yaml","kysely/pack.yaml","mongoose/pack.yaml"],
 "One regex lists Prisma, 20 drizzle-orm drivers, kysely, pg, postgres, mysql2, neon, vercel-postgres, planetscale, libsql, better-sqlite3, mongodb, mongoose: other packs' knowledge copied into nextjs; a new driver pack does not extend it.",
 "regex ^[\"'](@prisma/client|...|drizzle-orm/(node-postgres|...)|kysely|pg|postgres|mysql2|...)[\"']$","drift","drizzle-orm/bun-sql or a new driver: the module is not required to import server-only")
f("ENGINE","test runner ownership per rule","jest/rules/no-fewer-expects.yaml:8",["bun/rules/no-fewer-expects.yaml","node-test/rules/no-fewer-asserts.yaml:9"],
 "Which runner owns a test file is decided inside every rule by an import regex; there is no fact or role for 'files run by runner X'.","not: {inside: {... (vitest|bun:test|node:test) ...}}","smell","n/a")

# ---------------- INV4 ----------------
f("INV4","test-files role literal","crates/forge-extensions/src/typescript/public_api.rs:15",["crates/forge-extensions/src/docs/mentions.rs:20","packs/code/roles/test-files.yaml","roles/js-test-files.yaml:3","library/pack.yaml:14"],
 "Extension crates hard-code the role name 'test-files' that packs define (js-test-files part_of: [test-files]; library code roles: [test-files]).",
 "const TEST_FILES: &str = \"test-files\";","smell","renaming the role in packs silently empties the extension's exclusion")
f("INV4","npm install layout in engine","crates/forge-extensions/src/supply_chain/new_deps/mod.rs:172",["crates/forge-extensions/src/typescript/test_runners/mod.rs:207","npm/commands/npm.yaml:26"],
 "Engine code knows node_modules/<name>/package.json, the same layout the npm/bun command models declare in data (exec.installed).",
 "f.split('/').any(|p| p == \"node_modules\"); format!(\"node_modules/{name}/package.json\")","smell","n/a")

# ---------------- DEAD ----------------
f("DEAD","untested tool options","eslint/rules/type-checked.yaml:6",[],
 "The rule passes options to consistent-type-assertions but has no tests; 04.82 exempts only tool enforcements without settings, so the options (and the 16 type-aware codes needing projectService) are never exercised by pack test.",
 "tool: {tool: eslint, codes: [...16], options: {'@typescript-eslint/consistent-type-assertions': {assertionStyle: as, objectLiteralTypeAssertions: never}}}; no tests:","smell","an eslint release renaming objectLiteralTypeAssertions: nothing fails until a user run")

with open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/k22.findings.jsonl","w") as fh:
    for x in F: fh.write(json.dumps(x, ensure_ascii=False)+"\n")
print(len(F))
