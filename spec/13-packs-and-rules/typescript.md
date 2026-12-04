<!-- Generated from the built-in packs by crates/forge-packs/tests/spec_tables.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-packs --test spec_tables -->

## 13. Packs and rules: `typescript`

### typescript

TypeScript projects, type-checked with tsc.

Detected by: a dependency on `typescript` (npm); or a file matching `tsconfig.json`.

Context (in `.claude/rules/forge-*.md`, §7):

- TypeScript, strict.
- No `ignoreDeprecations` in a tsconfig, and no new `baseUrl`, `moduleResolution: "node10"`, `target: "es5"` or `esModuleInterop: false` (deprecated in TypeScript 6, removed in 7).
- `!` non-null assertions and `as unknown as T` are not used: narrow with a check, or parse with a schema.
- Type-only imports and re-exports use `import type` / `export type`. `JSON.parse` and `res.json()` results stay `unknown` until a schema validates them; literals take `satisfies T` or an annotation, not `as T`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/a11y` | Biome's accessibility rules are errors in JSX and in Vue, Svelte, Astro and HTML templates (the European Accessibility Act applies to e-commerce since June 2025); Biome lints templates with html.experimentalFullSupportEnabled. | any: `**/*.{tsx,jsx,vue,svelte,astro,html}` | tool biome `lint/a11y/useAltText`<br>tool biome `lint/a11y/useButtonType` |
| `typescript/array-sort-compare` | .sort() and .toSorted() always get a compare function (strings too, (a, b) => a.localeCompare(b)); the default compares as strings, so [10, 9].sort() is [10, 9]. | typescript | tool biome `lint/suspicious/useArraySortCompare`<br>tool eslint `@typescript-eslint/require-array-sort-compare`<br>tool oxlint `typescript(require-array-sort-compare)` |
| `typescript/await-thenable` | await is only applied to a promise (or another thenable): awaiting a plain value usually means the called API is not what the code assumes. | typescript | tool biome `lint/nursery/useAwaitThenable`<br>tool eslint `@typescript-eslint/await-thenable`<br>tool oxlint `typescript(await-thenable)` |
| `typescript/bounded-retry` | A retry loop (while (true) or for (;;) around a try that exits on success) gives up after a maximum number of attempts, so a permanently failing call does not loop forever: count the attempts and rethrow after the last one, ideally with a growing delay. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/config-files` | The Biome, TypeScript, ESLint, Oxlint, Deno, Prettier, package manager (pnpm-workspace.yaml, .npmrc, .yarnrc.yml, bunfig.toml) and Turborepo configs decide what every check and build does: editing them needs the user's confirmation. | any | permission ask `Edit(**/biome.json)`<br>permission ask `Edit(**/biome.jsonc)`<br>permission ask `Edit(**/tsconfig*.json)`<br>permission ask `Edit(**/eslint.config.*)`<br>permission ask `Edit(**/.oxlintrc.json)`<br>permission ask `Edit(**/deno.json)`<br>permission ask `Edit(**/deno.jsonc)`<br>permission ask `Edit(**/.prettierrc*)`<br>permission ask `Edit(**/prettier.config.*)`<br>permission ask `Edit(**/pnpm-workspace.yaml)`<br>permission ask `Edit(**/.npmrc)`<br>permission ask `Edit(**/.yarnrc.yml)`<br>permission ask `Edit(**/bunfig.toml)`<br>permission ask `Edit(**/turbo.json)` |
| `typescript/config-ratchet` | Biome, tsconfig and package.json test scripts are not loosened (rules lowered or turned off, strict flags removed, paths excluded, --passWithNoTests-like flags added, the random test order or nock's network block switched off); loosening one is the user's decision: ask them. | any: `**/biome.json`, `**/biome.jsonc`, `**/tsconfig*.json`, `**/package.json` | keys `compilerOptions.{strict,noImplicitAny,strictNullChecks,strictFunctionTypes,strictBindCallApply,strictPropertyInitialization,strictBuiltinIteratorReturn,noImplicitThis,useUnknownInCatchVariables,alwaysStrict,noUncheckedIndexedAccess,exactOptionalPropertyTypes,noImplicitReturns,noFallthroughCasesInSwitch,noImplicitOverride,noPropertyAccessFromIndexSignature,noUnusedLocals,noUnusedParameters,checkJs}` stays-on; `compilerOptions.skipLibCheck` stays-off; `compilerOptions.ignoreDeprecations` no-new-entries; `exclude` no-new-entries; `include` no-removed-entries; `extends` unchanged in `**/tsconfig*.json`<br>keys `scripts./(?i)test\|check\|lint\|type\|e2e\|ci\|verify/` no-removed-entries; `scripts./(?i)test\|check\|lint\|type\|e2e\|ci\|verify/` no-new-entries in `**/package.json`<br>keys `{linter,formatter}.enabled` stays-off; `linter.rules.recommended` stays-off; `linter.rules.preset` no-loosen; `linter.rules.*` no-loosen; `linter.rules.*.*` no-loosen; `{files,linter}.includes` no-new-entries; `{files,linter}.ignore` no-new-entries; `overrides` no-new-entries in `**/biome.json` or `**/biome.jsonc` |
| `typescript/cors-credentials-wildcard` | CORS with credentials true names its allowed origins. origin "*" is refused by browsers with credentials; origin true, or a function that returns the origin it is given (alone or with a ?? / \|\| fallback, as an expression or a return), lets any site make credentialed requests. Covers cors (Express), hono/cors, @fastify/cors and Nest's enableCors. | typescript | ast-grep forbid (where `$CORS`, `$PLUGIN`, `$APP`, `$NEST`: types engine, §15) |
| `typescript/env-example` | A key of a Zod env schema (t3-env createEnv, or z.object(...) parsed from process.env) in a changed file is listed in the .env template next to it (.env.example, .env.template, .env.sample, .env.dist, .env.<name>.example): always when it has no .default() or .optional(), and also otherwise when the template already lists at least half of the schema's keys. Checked at Stop and pre-commit. | typescript | check lint: `forge_env_example_ts` |
| `typescript/error-cause` | A catch block that throws a new error passes the caught one as its cause: new Error("…", { cause: err }). | typescript | tool biome `lint/style/useErrorCause`<br>tool oxlint `eslint(preserve-caught-error)` |
| `typescript/error-message` | new Error() and its subclasses get a message that says what failed: an empty error cannot be diagnosed from a log. | typescript | tool biome `lint/suspicious/useErrorMessage`<br>tool oxlint `unicorn(error-message)` |
| `typescript/exhaustive-switch` | A switch over a union or enum handles every member, so a member added later is a type error instead of a silent fall-through. | typescript | tool biome `lint/nursery/useExhaustiveSwitchCases`<br>tool eslint `@typescript-eslint/switch-exhaustiveness-check`<br>tool oxlint `typescript(switch-exhaustiveness-check)` |
| `typescript/format-lint` | TypeScript and JavaScript files, the Vue, Svelte, Astro and HTML templates and the JSON files Biome reads, are formatted and linted with Biome. | any: `**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs,vue,svelte,astro,html,json,jsonc}` | check lint: `forge_do biome ci .` |
| `typescript/iframe-sandbox` | No iframe sandbox with both allow-scripts and allow-same-origin: together they let the framed page remove its own sandbox. | tsx | tool biome `lint/nursery/noUnsafeIframeSandbox`<br>tool oxlint `react(iframe-missing-sandbox)` |
| `typescript/implicit-returns` | Every code path of a function that returns a value returns one (noImplicitReturns); a branch that falls through would yield undefined. | typescript | tool tsc `TS7030` |
| `typescript/lockfile-updated` | A package.json whose dependencies, devDependencies, optionalDependencies or peerDependencies (the sections the ecosystem data reads) changed comes with a lock file (pnpm-lock.yaml, package-lock.json, yarn.lock or bun.lock, when the project has one) whose changed lines name each changed dependency: run the project's package manager to update it. A lock change that names none of them (a blank line) does not count. A lock that its package manager's lock-sync rule keeps in sync (typescript/<pm>/lock-sync, when active) is left to that rule. At Stop it blocks once per turn, then accepts. | any | check lint: `forge_once forge_lock` (when `**/package.json` changes) |
| `typescript/log-pii` | A log call (console, logger) does not write passwords, tokens, secrets, API keys, cookies, Authorization headers, card numbers or whole request headers or bodies: logs are kept long and read widely. Log an id, a masked value or a boolean (hasToken: !!token) instead. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/max-params` | A function takes at most four parameters: with more, call sites pass positional values that are easy to swap and hard to read. Group the related ones in an options object (function f(a, { b, c, d, e })) instead; constructors with injected parameter properties are exempt. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/money-intl-format` | An amount is formatted by gluing toFixed(…) to a currency symbol or code: the symbol's position, the decimal and grouping separators and the number of decimals depend on the currency and the locale. Format it with Intl.NumberFormat(locale, { style: "currency", currency }) (or toLocaleString with the same options). | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/money-no-float` | A money value (a price, amount, total, tax, fee or cost) is parsed with parseFloat / Number() or multiplied by a decimal factor: binary floating point cannot hold most cents exactly, so sums and taxes drift by a cent. Keep money in integer minor units (cents) or a decimal library, and round explicitly where a rate applies. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/no-accumulating-spread` | No spread of the accumulator inside reduce ((acc, x) => ({ ...acc, … })): it copies the accumulator on every step, O(n²). Mutate the accumulator, or use Object.fromEntries / push. | typescript | tool biome `lint/performance/noAccumulatingSpread`<br>tool oxlint `oxc(no-accumulating-spread)` |
| `typescript/no-banned-types` | No Function, Object, String, Number, Boolean or {} as types; write the function signature, object shape or primitive type. | typescript | tool biome `lint/complexity/noBannedTypes`<br>tool oxlint `typescript(no-unsafe-function-type)` |
| `typescript/no-barrel-files` | A folder inside src/ has no index file that re-exports everything (export * from): barrels load every module for one import, slow tests and bundlers and hide import cycles. Import from the module that defines the name instead; a package's own entry point (src/index.ts) is fine. | typescript: `**/src/*/index.{ts,tsx,mts}` | ast-grep advise<br>advice, never blocks |
| `typescript/no-blind-throws` | An assertion that code throws names what it expects (toThrow(NotFound), toThrow(/missing/), assert.throws(fn, NotFound)): a bare toThrow(), toThrow(Error) or assert.throws(fn) also passes when the code crashes for another reason (a TypeError from a typo). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/no-commented-out-code` | No commented-out code: version control keeps old code, and a commented line rots unseen. Delete it, or restore it as live code; explain a choice in words instead. | typescript | grep advise `^[[:space:]]*//[[:space:]]*((const\|let\|var)[[:space:]]+[A-Za-z_$][A-Za-z0-9_$]*[[:space:]]*(:[^=]*)?=[^=>]\|return([[:space:]].*)?;[[:space:]]*$\|await[[:space:]]+[A-Za-z_$][A-Za-z0-9_$.]*\(\|import[[:space:]].*[[:space:]]from[[:space:]]+["']\|import[[:space:]]+["']\|export[[:space:]]+(const\|function\|class\|default\|\{)\|[A-Za-z_$][A-Za-z0-9_$]*(\.[A-Za-z_$][A-Za-z0-9_$]*)*\(.*\);?[[:space:]]*$\|[A-Za-z_$][A-Za-z0-9_$.]*[[:space:]]*[-+]?=[^=].*;[[:space:]]*$\|if[[:space:]]*\(.*\)[[:space:]]*\{[[:space:]]*$\|\}[[:space:]]*(else[[:space:]]*\{)?[[:space:]]*$)`<br>advice, never blocks |
| `typescript/no-console` | No console.log, info or debug in application code; console.warn and console.error stay allowed. | typescript | tool biome `lint/suspicious/noConsole`<br>tool oxlint `eslint(no-console)` |
| `typescript/no-const-enum` | No const enum; isolated transpilers and type stripping cannot inline it. Use a union of literals or an as const object. | typescript | tool biome `lint/suspicious/noConstEnum`<br>tool oxlint `oxc(no-const-enum)` |
| `typescript/no-deprecated` | No use of a declaration marked @deprecated (the project's, a library's, @types/node's): a call, construction, property, type or import TypeScript reports as deprecated (for an overloaded function, the signature the call resolves to), or an object literal key whose property is deprecated. Use the replacement the deprecation names. | typescript | ast-grep forbid (where `$N`: types engine, §15)<br>applies where `typescript >=5.0.0` (npm) declared |
| `typescript/no-double-assertion` | No double type assertions (x as unknown as T). Parse with a schema or narrow with a type guard. | typescript | ast-grep forbid |
| `typescript/no-dynamic-regexp` | A RegExp built from a non-literal pattern (new RegExp(input), RegExp(`^${p}`)) escapes it (RegExp.escape() where the runtime has it, ES2025 / Node 24, else an escaping helper) unless the text is meant as a pattern: unescaped input changes what matches and can backtrack for ever. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/no-empty-block` | No empty block statements; an intentionally empty block says why in a comment. | typescript | tool biome `lint/suspicious/noEmptyBlockStatements`<br>tool oxlint `eslint(no-empty)` |
| `typescript/no-eval` | No eval(). Parse data with JSON.parse or a schema; never run strings as code. | typescript | tool biome `lint/security/noGlobalEval`<br>tool oxlint `eslint(no-eval)`<br>ast-grep forbid |
| `typescript/no-explicit-any` | No explicit any. Use unknown with narrowing, or a Zod schema. | typescript | tool biome `lint/suspicious/noExplicitAny`<br>tool oxlint `typescript(no-explicit-any)`<br>ast-grep forbid |
| `typescript/no-floating-promises` | A promise is awaited, returned, or handled with .catch(); a call left floating loses its rejection and lets the caller continue before the write it started has finished. | typescript | tool biome `lint/nursery/noFloatingPromises`<br>tool eslint `@typescript-eslint/no-floating-promises`<br>tool oxlint `typescript(no-floating-promises)` |
| `typescript/no-focused-tests` | No focused tests (.only). They silently turn every other test into a pass. | typescript: `@ts-tests`, `@e2e-tests` | tool biome `lint/suspicious/noFocusedTests`<br>ast-grep forbid |
| `typescript/no-hardcoded-session-secret` | No string literal as a signing secret (express-session, cookie-parser, better-auth, hono/jwt, jsonwebtoken sign/verify, @fastify/cookie, @fastify/session). Read it from the environment or a secret store; a secret in the code signs every session for whoever reads the repository. | typescript: `!**/*.test.*`, `!**/*.spec.*`, `!**/__tests__/**`, `!e2e/**` | ast-grep forbid (where `$OPTS`, `$PLUGIN`, `$JWT`, `$COOKIES`: types engine, §15) |
| `typescript/no-html-sinks` | No HTML built from a value written into the DOM (XSS): no innerHTML or outerHTML assigned anything but a constant string, and no insertAdjacentHTML, document.write, writeln, createContextualFragment or setHTMLUnsafe whose HTML argument is not constant. Set textContent, build elements, or sanitise in one place. | typescript | ast-grep forbid (where `$E`: types engine, §15) |
| `typescript/no-ignore-deprecations` | No "ignoreDeprecations" in tsconfig files. TypeScript 7 removes the options it silences; migrate them instead. | any: `tsconfig*.json`, `**/tsconfig*.json` | check lint: `! grep -n '"ignoreDeprecations"' /dev/null $(git ls-files '*tsconfig*.json')` (when `tsconfig*.json` or `**/tsconfig*.json` changes) |
| `typescript/no-implicit-any` | Implicit any is a type error (noImplicitAny, part of strict). | typescript | tool tsc `TS7006` |
| `typescript/no-import-cycles` | No import cycle between modules (a.ts imports b.ts, which imports a.ts): one of them sees the other's exports undefined while it initialises, depending on which is loaded first. Move what both need into a third module. | typescript | tool biome `lint/suspicious/noImportCycles`<br>tool oxlint `import(no-cycle)` |
| `typescript/no-insecure-random` | Math.random() is predictable, so it never produces a token, secret, nonce, salt, password, API key, session id or verification code: use crypto.randomUUID(), crypto.getRandomValues() or node:crypto's randomBytes/randomInt instead. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/no-localhost-in-src` | Application code does not hard-code a localhost URL (http://localhost:3000, http://127.0.0.1:8000, redis://localhost:6379), not even as a fallback (?? "http://localhost:3000"): read it from the environment or the project's config module, so the code works where it is deployed. Tests, config files and scripts may use one. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests`, `!**/*.config.*`, `!**/config.*`, `!**/config/**`, `!**/env.*`, `!scripts/**`, `!**/scripts/**`, `!**/__mocks__/**`, `!**/mocks/**`, `!**/fixtures/**`, `!**/*.stories.*`, `!docs/**`, `!examples/**` | ast-grep forbid |
| `typescript/no-misused-promises` | A promise is not used where a value is expected: if (isAdmin(id)) on an async function is always true, and an async callback passed to filter or forEach is never awaited. Await it first. | typescript | tool biome `lint/nursery/noMisusedPromises`<br>tool eslint `@typescript-eslint/no-misused-promises`<br>tool oxlint `typescript(no-misused-promises)` |
| `typescript/no-nested-ternary` | A ternary does not hold another ternary in its branches (JSX included): chained conditions are hard to read and easy to get wrong. Use if/else or early returns, a lookup object, or a small component or helper per case instead. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/no-network-opt-out` | Tests are not let back onto the network: no new nock.enableNetConnect() or nock.restore() in tests. A test that needs a remote service mocks it (nock, msw) or starts it locally; letting a test reach the network is the user's decision: ask them. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase<br>applies where `nock *` (npm) declared |
| `typescript/no-network-setup` | The tests' no-network setup file keeps its nock.disableNetConnect(): without it every test may reach the network again. A test that needs a remote service mocks it or starts it locally; letting tests reach the network is the user's decision: ask them. | any: `**/test/no-network.ts`, `**/test/no-network.cjs` | grep no-decrease `disableNetConnect\(\)` |
| `typescript/no-new-suppressions` | No new suppression comments (biome-ignore, eslint-disable and oxlint-disable in any form, deno-lint-ignore, prettier-ignore, @ts-expect-error) or coverage ignore hints (istanbul ignore, c8 ignore, v8 ignore); a changed file may not have more than it had. Fix the finding instead. | typescript | ast-grep no-increase |
| `typescript/no-non-null-assertion` | No non-null assertions (x!). Check for null, use optional chaining, or narrow the type. | typescript | tool biome `lint/style/noNonNullAssertion`<br>tool oxlint `typescript(no-non-null-assertion)`<br>ast-grep forbid |
| `typescript/no-object-literal-assertion` | No type assertion on an object or array literal ({ … } as T, [x] as T[]); it hides missing and misspelled fields. Annotate the variable, use satisfies T, or pass a type argument; as const and an empty [] are fine. | typescript | ast-grep forbid |
| `typescript/no-other-pm` | Dependencies are installed with the project's package manager (the js.pm fact: packageManager, else the lock file), never with another one (npm, pnpm, Yarn or Bun): it would write a second lock file. | any | guard deny: check `package-manager` |
| `typescript/no-proto` | No __proto__; use Object.getPrototypeOf, Object.setPrototypeOf or Object.create. | typescript | tool biome `lint/suspicious/noProto`<br>tool oxlint `eslint(no-proto)` |
| `typescript/no-removed-ts-options` | No tsconfig option TypeScript 6 deprecates and 7 removes: target es3/es5, downlevelIteration, moduleResolution node/node10/classic (use bundler or nodenext), baseUrl (paths resolve from the tsconfig), outFile, module amd/umd/system. | any: `tsconfig*.json`, `**/tsconfig*.json`, `jsconfig*.json`, `**/jsconfig*.json` | grep forbid `"(downlevelIteration\|baseUrl\|outFile)"[[:space:]]*:\|"target"[[:space:]]*:[[:space:]]*"es[35]"\|"moduleResolution"[[:space:]]*:[[:space:]]*"(node\|node10\|classic)"\|"module"[[:space:]]*:[[:space:]]*"(amd\|umd\|system)"` (ignoring case)<br>applies where `typescript >=6.0.0` (npm) declared |
| `typescript/no-secrets` | No API keys, tokens or private keys in code. Read them from the environment. | typescript | tool biome `lint/security/noSecrets` |
| `typescript/no-shadow` | No variable shadows one of an enclosing scope: an edit made later to the inner one is easily meant for the outer one. Rename one of them. | typescript | tool biome `lint/suspicious/noShadow`<br>tool eslint `@typescript-eslint/no-shadow`<br>tool oxlint `eslint(no-shadow)` |
| `typescript/no-stub` | No stub left behind. A throw of "Not implemented" (or "TODO", "unimplemented"), or a named function or method with an empty body, is a stub; overload signatures, interfaces and constructors with parameter properties are not. | typescript: `!**/*.d.ts` | ast-grep forbid |
| `typescript/no-swallowed-catch` | A catch block rethrows or uses the error it caught; .catch(() => {}) is not allowed either. Handle the error, log it, or let it propagate. | typescript | ast-grep forbid |
| `typescript/no-test-setup-opt-out` | Test commands in CI and scripts do not switch off what makes hidden test problems fail: the random order (vitest --sequence.shuffle=false, jest or bun test --randomize=false / --no-randomize, or a fixed --seed / --sequence.seed) or nock's network block (NOCK_OFF=true). Fix the test that depends on the order or the network; switching one off is the user's decision: ask them. | any: `.github/workflows/*.yml`, `.github/workflows/*.yaml`, `.gitlab-ci.yml`, `**/Makefile`, `**/justfile`, `**/Taskfile.yml`, `**/*.sh`, `**/turbo.json` | grep no-increase `--sequence\.shuffle[= ]false\|--no-sequence\.shuffle\|--randomize[= ]false\|--no-randomize\|--(sequence\.)?seed[= ]-?[0-9]\|NOCK_OFF[=:][[:space:]]*["']?true` |
| `typescript/no-test-sleep` | A test does not wait a fixed time (await new Promise((r) => setTimeout(r, 500)), await setTimeout(500) from node:timers/promises, Bun.sleep(500)): the wait is either too short on a slow CI machine (a flaky test) or wasted everywhere else. Wait for the condition itself (vi.waitFor, a polled assertion, the promise or event), or control time with fake timers (vi.useFakeTimers, jest.useFakeTimers, mock.timers). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/no-ts-ignore` | No @ts-ignore. Fix the type, or use @ts-expect-error with a reason. | typescript | tool biome `lint/suspicious/noTsIgnore`<br>tool oxlint `typescript(ban-ts-comment)`<br>ast-grep forbid |
| `typescript/no-ts-nocheck` | No @ts-nocheck. It turns off type checking for the whole file. | typescript | ast-grep forbid |
| `typescript/no-unchecked-json` | The result of JSON.parse() or a fetch Response's .json() is not asserted (as T) or annotated (const x: T =) to a type it was never checked against: take it as unknown and validate it with a schema. | typescript | ast-grep forbid (where `$R`: types engine, §15) |
| `typescript/no-undeclared-deps` | Every imported package is declared in the package.json of the importing package: a transitive dependency works locally and breaks on the next install. Add it with the package manager. | typescript | tool biome `lint/correctness/noUndeclaredDependencies` |
| `typescript/no-unused-args` | No unused function parameter: it is usually left from a refactor that stopped half-way. Remove it, or prefix an intentionally unused one with an underscore. | typescript | tool biome `lint/correctness/noUnusedFunctionParameters`<br>tool oxlint `eslint(no-unused-vars)` |
| `typescript/no-unused-suppressions` | No biome-ignore comment that suppresses nothing. Biome reports these as warnings only (no setting makes them errors), so this check fails on them. | typescript | check lint: `! forge_do biome lint . 2>&1 \| grep -E '^[^[:space:]]+:[0-9]+:[0-9]+ suppressions/unused'` |
| `typescript/no-unused` | No unused imports or variables. | typescript | tool biome `lint/correctness/noUnusedImports`<br>tool biome `lint/correctness/noUnusedVariables`<br>tool oxlint `eslint(no-unused-vars)` |
| `typescript/no-useless-catch` | No catch that only rethrows the error it caught: remove the try, or handle the error. | typescript | tool biome `lint/complexity/noUselessCatch`<br>tool eslint `no-useless-catch`<br>tool oxlint `eslint(no-useless-catch)` |
| `typescript/node-version-file` | The root .nvmrc / .node-version is a Node version (not an alias like lts/*) that satisfies package.json engines.node and devEngines.runtime (name node); a partial version (22) stands for the newest release of that line. | any: `.nvmrc`, `.node-version`, `package.json` | keys `.` satisfies in `.nvmrc` or `.node-version` |
| `typescript/postmessage-origin` | window.postMessage is never sent to targetOrigin "*": the message reaches whatever page the frame has navigated to. Name the receiver's origin. | typescript | ast-grep forbid (where `$W`: types engine, §15) |
| `typescript/strict-function-types` | Function parameters are checked contravariantly (strictFunctionTypes, part of strict). | typescript | tool tsc `TS2322` |
| `typescript/strict-null-checks` | null and undefined are checked (strictNullChecks, part of strict). | typescript | tool tsc `TS18047` |
| `typescript/throw-only-error` | Only Error objects are thrown (throw new Error("…"), never throw "failed"): a string or object carries no stack trace. | typescript | tool biome `lint/style/useThrowOnlyError`<br>tool eslint `@typescript-eslint/only-throw-error`<br>tool oxlint `typescript(only-throw-error)` |
| `typescript/throws-single-statement` | The function an assertion expects to throw holds only the call expected to throw (expect(() => parse("")).toThrow(…), assert.throws(() => parse(""), …)): the setup goes before it, or an earlier statement throwing the same error passes the test. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/timing-safe-compare` | A signature, HMAC, digest, token, secret or API key is compared in constant time, not with === or !==, which stops at the first differing character and leaks it through timing: use crypto.timingSafeEqual on equal-length buffers (or compare digests of both values). | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/ts-expect-error-reason` | Every @ts-expect-error says why, after the directive. | typescript | ast-grep forbid |
| `typescript/typecheck` | The project passes tsc. | typescript | check typecheck: `forge_do tsc typecheck-incremental "$(forge_state_file tsc.tsbuildinfo)"` |
| `typescript/unchecked-index` | Indexed access can be undefined (noUncheckedIndexedAccess); check the element before using it. | typescript | tool tsc `TS18048` |
| `typescript/verbatim-imports` | Imports and re-exports used only as types are written import type / export type, so type stripping and isolated transpilers drop them instead of importing a module that has no such value at run time. | typescript | tool biome `lint/style/useImportType`<br>tool biome `lint/style/useExportType`<br>tool oxlint `typescript(consistent-type-imports)`<br>tool oxlint `typescript(consistent-type-exports)` |

Extensions (§6.4; code: `crates/forge-extensions/src/typescript`):

| Extension | What it decides | Reads | Called by |
|---|---|---|---|
| `forge_snapshot_stale` | Output code changed while the snapshot tests importing it did not (Vitest and Jest snapshots). | the change | `typescript/jest/snapshot-stale`, `typescript/vitest/snapshot-stale` |
| `forge_env_example_ts` | A Zod env schema's keys in a changed file are in the .env template next to it. | roles `@env-template` | `typescript/env-example` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/page-performance` | Measuring a web page's load performance with Lighthouse and reading which resources slow it down. | on-demand | The task is to make a web page load faster or to find why it loads slowly.<br>The task is about a page's Core Web Vitals, such as LCP, CLS or INP. | wherever its pack is |

### typescript/ai

The Vercel AI SDK (ai).

Detected by: a dependency on `ai` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- (when `ai >=7.0.0` (npm) declared) AI SDK 7: system prompts go in `instructions`, not in a `role: "system"` message in `messages` / `prompt` (unless `allowSystemInMessages: true`).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/ai/no-system-in-messages` | No { role: "system" } entry in the messages (or prompt) array literal of a generateText or streamText call from ai 7, unless the same options set allowSystemInMessages: true: ai 7 rejects it with InvalidPromptError. Put it in instructions. | typescript | ast-grep forbid (where `$F`: types engine, §15)<br>applies where `ai >=7.0.0` (npm) declared |

### typescript/angular

Angular 20+ templates and security APIs.

Detected by: a dependency on `@angular/core >=20.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Angular 20+: templates use built-in control flow (`@if`, `@for (x of xs; track x.id)`, `@switch`); `*ngIf`, `*ngFor` and `[ngSwitch]` are deprecated and rejected (`ng generate @angular/core:control-flow` migrates them).
- `DomSanitizer.bypassSecurityTrust*` turns off Angular's XSS protection and is not used; bind values and let Angular sanitise them.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/angular/control-flow` | Templates use built-in control flow (@if, @for (...; track ...), @switch), not the deprecated *ngIf, *ngFor, [ngSwitch], *ngSwitchCase or *ngSwitchDefault. ng generate @angular/core:control-flow migrates them. | any: `**/*.html`, `**/*.ts` | grep forbid `\*ng(If\|For\|SwitchCase\|SwitchDefault)[[:space:]]*=\|\[ngSwitch\][[:space:]]*=` |
| `typescript/angular/no-bypass-sanitizer` | No DomSanitizer.bypassSecurityTrustHtml, Script, Style, Url or ResourceUrl: they turn off Angular's XSS protection for that value. Bind the value and let Angular sanitise it. | typescript | ast-grep forbid (where `$S`: types engine, §15) |
| `typescript/angular/typecheck` | The Angular compiler type-checks the templates: ngc -p <tsconfig> --noEmit for each tsconfig of file role @angular-tsconfig (each angular.json project's build tsConfig, else tsconfig.app.json); tsc does not read templates. | any: `**/*.ts`, `**/*.html` | check typecheck: a shell script calling `forge_do ngc typecheck`, `forge_role_files` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/angular/generate` | Creating Angular components, services and other building blocks with the Angular CLI's generators. | on-demand | The task adds an Angular component, service, directive, pipe, guard or other building block. | wherever its pack is |

### typescript/anthropic

Anthropic TypeScript SDK.

Detected by: a dependency on `@anthropic-ai/sdk` (npm).
Child of `typescript`: active only where it is.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/anthropic/no-budget-tokens` | No thinking: { type: 'enabled', budget_tokens } in a messages call whose model is a literal that rejects it with a 400 (Opus 4.7 and later, Sonnet 5 and 5.5, Fable 5 and 5.1, Mythos 5 and 5.1, Haiku 5.5; Bedrock's anthropic. prefix included): use thinking: { type: 'adaptive' } and output_config: { effort }. | typescript | ast-grep forbid (where `$C`: types engine, §15) |
| `typescript/anthropic/no-forced-tool-choice` | No tool_choice: { type: 'any' } or { type: 'tool' } in a messages call whose model is a literal that rejects forced tool use with a 400 (claude-opus-5-5, claude-sonnet-5-5, claude-fable-5-1, claude-mythos-5-1): use tool_choice: { type: 'auto' } with strict: true tools and an instruction naming the tool, or structured outputs (output_config.format). | typescript | ast-grep forbid (where `$C`: types engine, §15) |

### typescript/apollo

Apollo Server and Apollo Client (CSRF prevention, error responses, imports, client lifetime).

Detected by: a dependency on one of `@apollo/server` (npm), `@apollo/client` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- (when `@apollo/server *` (npm) declared) Apollo Server: `csrfPrevention` stays on (no `csrfPrevention: false`), and `includeStacktraceInErrorResponses` is never set to a literal `true`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/apollo/client-not-in-render` | An ApolloClient is created once, at module scope (or once per request on the server), not inside a component or a useState / useMemo / useRef initializer: a client made while rendering is rebuilt on remount and loses its cache. Create it outside the component and pass it to ApolloProvider. | typescript | ast-grep forbid (where `$N`: types engine, §15)<br>applies where `@apollo/client >=3.0.0` (npm) declared |
| `typescript/apollo/csrf-prevention` | No csrfPrevention: false in new ApolloServer({...}): it re-opens CSRF through simple GET and POST requests that browsers send cross-site without a preflight. | typescript | ast-grep forbid (where `$N`: types engine, §15) |
| `typescript/apollo/graphql-error` | A resolver reports an error meant for the client with GraphQLError and an extensions.code (BAD_USER_INPUT, UNAUTHENTICATED, FORBIDDEN, NOT_FOUND): a plain Error reaches the client as INTERNAL_SERVER_ERROR. Keep a plain Error only for unexpected failures. | typescript: `**/*`, `!@ts-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/apollo/no-legacy-server-imports` | Apollo Server 5 code imports from @apollo/server, not from the legacy apollo-server / apollo-server-* packages or @apollo/server/express4 (removed in v5): the Express middleware comes from @as-integrations/express5 (or @as-integrations/express4). | typescript | ast-grep forbid<br>applies where `@apollo/server >=5.0.0` (npm) declared |
| `typescript/apollo/no-stacktrace` | No literal includeStacktraceInErrorResponses: true in new ApolloServer({...}): error responses then carry server stack traces in every environment, production included. | typescript | ast-grep forbid (where `$N`: types engine, §15) |
| `typescript/apollo/react-imports` | Apollo Client 4 exports its React API from @apollo/client/react: import useQuery, useMutation, useSuspenseQuery, ApolloProvider and the other hooks from there, not from @apollo/client. | typescript | ast-grep forbid<br>applies where `@apollo/client >=4.0.0` (npm) declared |

### typescript/astro

Astro sites and their type checking.

Detected by: a dependency on `astro` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Astro. `.astro` components render on the server; the default output is static HTML.
- `.astro` files are type-checked with `astro check`, not `tsc`.
- Content collections are declared in `src/content.config.ts` with the `glob()` / `file()` loaders; entries are identified by `entry.id` (no `slug`).
- `Astro.glob()` is removed: use `getCollection()` or `import.meta.glob()`. View transitions use `<ClientRouter />`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/astro/action-auth` | An Astro action that writes data is a public endpoint: anyone can call it. Read the user or session from context.locals in the handler and reject a caller who may not write, unless the middleware already gates this action. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/astro/action-input-schema` | An Astro action whose handler reads its input declares an input schema: without input, the handler gets unvalidated JSON or raw FormData typed as unknown. Add input: z.object({...}) (also for a form action). | typescript | ast-grep forbid |
| `typescript/astro/check` | The project passes astro check (types in .astro files). | any: `**/*.astro`, `**/*.ts`, `**/*.tsx` | check typecheck: a shell script calling `forge_do astro check` |
| `typescript/astro/collection-schema` | A content collection loaded with glob(), file() or an inline loader declares a schema: without one, entry data is untyped and unvalidated at build time. Add schema: z.object({...}). | typescript | ast-grep forbid |
| `typescript/astro/content-config-location` | Content collections are declared in src/content.config.ts, not src/content/config.ts (the legacy location Astro 6 refuses): move the file there. | any | check lint: `! git ls-files 'src/content/config.*' \| grep .` (when `src/content/**` or `src/content.config.*` changes)<br>applies where `astro >=5.0.0` (npm) declared |
| `typescript/astro/no-astro-glob` | No Astro.glob(): it is deprecated in Astro 5 and removed in 6. Use getCollection() for content, or import.meta.glob() with { eager: true } for other files. | any: `**/*.astro` | grep forbid `Astro\.glob[[:space:]]*(<[^>]*>)?[[:space:]]*\(`<br>applies where `astro >=5.0.0` (npm) declared |
| `typescript/astro/no-astrojs-tailwind` | No @astrojs/tailwind with Tailwind CSS 4: the integration supports Tailwind 3 only. Remove it and add the @tailwindcss/vite plugin under vite.plugins in astro.config, with @import "tailwindcss" in the global CSS. | any: `package.json` | check lint: a shell script calling `forge_pkg_deps` (when `package.json` changes)<br>applies where `tailwindcss >=4.0.0` (npm) declared |
| `typescript/astro/no-entry-render` | Content entries render with render(entry) imported from astro:content (const { Content } = await render(entry)), not entry.render(), which content-layer collections do not have. | any: `src/**/*.astro`, `src/**/*.ts`, `src/**/*.tsx`, `src/**/*.js` | grep forbid `\{[^}]*(Content\|headings\|remarkPluginFrontmatter)[^}]*\}[[:space:]]*=[[:space:]]*await[[:space:]]+[A-Za-z_$][A-Za-z0-9_$.]*\.render\([[:space:]]*\)`<br>applies where `astro >=5.0.0` (npm) declared |
| `typescript/astro/no-hybrid-output` | No output: 'hybrid' in astro.config: Astro 5 removed it. The default static output already allows on-demand pages; mark them with export const prerender = false (with an adapter), or use output: 'server'. | any: `astro.config.*` | grep forbid `output[[:space:]]*:[[:space:]]*['"]hybrid['"]`<br>applies where `astro >=5.0.0` (npm) declared |
| `typescript/astro/no-secret-in-client-script` | A non-PUBLIC_ variable from import.meta.env is never passed to a client island's props (client:*) or into define:vars: both are written into the page's HTML, so the secret ships to every visitor. Use the secret on the server and pass only its result, or use a PUBLIC_ variable for values meant for the browser. | any: `**/*.astro` | grep forbid `(client:[a-z]+\|define:vars).*import\.meta\.env\.([CE-LNOQRT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|A([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-SU-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|T([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|_([0-9A-OQ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|P([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-EG-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|F([0-9A-HJ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9A-WYZ_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|X([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))))))))))))\|B([0-9B-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|A([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|_([0-9A-TV-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|U([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-KM-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|L([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)))))))))\|D([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-UW-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|V([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|M([0-9A-NP-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|O([0-9A-CE-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|D([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)))))\|P([0-9A-QSTV-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-NP-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|O([0-9A-CE-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|D([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|U([0-9AC-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|B([0-9A-KM-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|L([0-9A-HJ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9ABD-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|C([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)))))))\|S([0-9A-HJ-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9A-SU-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|T([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|S([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)))))\|import\.meta\.env\.([CE-LNOQRT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|A([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-SU-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|T([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|_([0-9A-OQ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|P([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-EG-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|F([0-9A-HJ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9A-WYZ_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|X([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))))))))))))\|B([0-9B-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|A([0-9A-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|S([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|_([0-9A-TV-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|U([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-KM-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|L([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)))))))))\|D([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-UW-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|V([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|M([0-9A-NP-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|O([0-9A-CE-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|D([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)))))\|P([0-9A-QSTV-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-NP-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|O([0-9A-CE-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|D([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|U([0-9AC-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|B([0-9A-KM-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|L([0-9A-HJ-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9ABD-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|C([0-9A-Za-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)))))))\|S([0-9A-HJ-RT-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|I([0-9A-SU-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|T([0-9A-DF-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|E([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))\|S([0-9A-QS-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$)\|([^A-Za-z0-9_]\|$)\|R([0-9A-Z_a-z][A-Za-z0-9_]*([^A-Za-z0-9_]\|$))))).*client:[a-z]+` |
| `typescript/astro/no-set-html` | No set:html in .astro files; it injects unescaped HTML. Render the content as text or sanitise it in a component. | any: `**/*.astro` | grep forbid `set:html[[:space:]]*=` |
| `typescript/astro/no-view-transitions` | No <ViewTransitions />: Astro 5 renamed it <ClientRouter /> (import { ClientRouter } from "astro:transitions") and Astro 6 removed the old name. | any: `**/*.astro` | grep forbid `<ViewTransitions([[:space:]/>]\|$)\|[{,[:space:]]ViewTransitions[[:space:]]*[},].*astro:transitions`<br>applies where `astro >=5.0.0` (npm) declared |
| `typescript/astro/on-demand-prerender` | In a static Astro site, a page or endpoint that reads the request (Astro.cookies, Astro.request headers, method or body, a POST/PUT/PATCH/DELETE handler) exports const prerender = false: a prerendered page reads it once at build time, with no real request. | any: `src/pages/**` | check lint: a shell script of 9 lines (when `src/pages/**` or `astro.config.*` changes) |
| `typescript/astro/server-island-fallback` | A server island (server:defer) with no children renders nothing until it loads, so the page jumps. Give it placeholder content: <Component server:defer><div slot="fallback">…</div></Component>. | any: `**/*.astro` | grep advise `server:defer([^>]*/>\|[^>]*>[[:space:]]*</)`<br>advice, never blocks |
| `typescript/astro/use-astro-env` | Astro 5 reads environment variables through astro:env: declare each one in env.schema in astro.config with envField, then import it from astro:env/server (or astro:env/client), so it is typed and validated at startup, instead of reading import.meta.env. | typescript: `src/**`, `!@ts-tests` | ast-grep advise<br>applies where `astro >=5.0.0` (npm) declared<br>advice, never blocks |
| `typescript/astro/use-astro-image` | A local image in an .astro file (a relative src, or an imported image's .src) goes through <Image /> or <Picture /> from astro:assets, which sizes, optimises and lazy-loads it; a plain <img> ships the original file and shifts the layout. | any: `**/*.astro` | grep advise `<img[[:space:]][^>]*src=("\.\.?/\|'\.\.?/\|"/src/\|'/src/\|\{[A-Za-z_$][A-Za-z0-9_$]*\.src\})`<br>advice, never blocks |
| `typescript/astro/zod-from-astro-zod` | Astro 6 imports z from astro/zod, not from astro:content or astro:schema (both deprecated): import { z } from "astro/zod". | typescript | ast-grep forbid<br>applies where `astro >=6.0.0` (npm) declared |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/astro/verify` | Checking an Astro change type-checks, builds and renders, with astro check, astro build and astro preview. | on-demand | The task changes the code, templates or configuration of an Astro site. | wherever its pack is |

### typescript/astro/react

React components as Astro islands.

Detected by: a dependency on `@astrojs/react` (npm).
Child of `typescript/astro`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- React components in Astro render to static HTML; they become interactive only with a `client:*` directive (`client:load`, `client:idle`, `client:visible`, `client:only="react"`).
- Hooks and event handlers run only in hydrated islands.
- Props passed to a hydrated island must be serializable.

No rules of its own.

### typescript/aws-cdk

AWS CDK apps in TypeScript.

Detected by: a dependency on `aws-cdk-lib` (npm); or a file matching `cdk.json`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- AWS CDK: `RemovalPolicy.DESTROY` and `autoDeleteObjects: true` delete data with the stack: use them only where losing the data is intended; `cdk.context.json` is committed, never git-ignored.
- cdk-nag findings are fixed rather than suppressed: a changed file may not add `NagSuppressions.add…Suppressions` calls.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/aws-cdk/context-committed` | cdk.context.json is not git-ignored in a CDK app (cdk.json present); CDK caches context lookups there, and it is committed so synth stays deterministic. | any | check lint: a shell script of 1 lines (when `.gitignore`, `**/.gitignore` or `cdk.json` changes) |
| `typescript/aws-cdk/nag-suppressions` | A changed file does not add cdk-nag suppressions (NagSuppressions.add…Suppressions calls, also under an import alias); fix the finding instead. | typescript | ast-grep no-increase |
| `typescript/aws-cdk/removal-policy-destroy` | RemovalPolicy.DESTROY and autoDeleteObjects: true in a Bucket's props: they let cdk destroy (or a replacement) delete the data; keep them to throwaway stacks. | typescript | ast-grep advise (where `$E`, `$B`: types engine, §15)<br>advice, never blocks |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/aws-cdk/pulumi-migration` | Moving an AWS CDK app to Pulumi from its synthesized templates, until the Pulumi preview shows no change. | on-demand | The task is to migrate an AWS CDK app or stack to Pulumi. | wherever its pack is |

### typescript/aws-lambda

AWS Lambda Node.js handlers.

Detected by: a dependency on one of `@types/aws-lambda` (npm), `aws-lambda` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- AWS Lambda: handlers are `async (event, context) => result` and return or throw; callback handlers (a `Callback` parameter, `context.callbackWaitsForEmptyEventLoop`) are not used: the Node.js 24 runtime does not run them.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/aws-lambda/no-callback-handler` | No callback-style Lambda handler: no parameter annotated with aws-lambda's Callback and no context.callbackWaitsForEmptyEventLoop; the Node.js 24 runtime no longer runs callback handlers, async handlers work on every runtime. | typescript | ast-grep forbid (where `$C`: types engine, §15) |

### typescript/aws-s3

AWS SDK v3 S3 client.

Detected by: a dependency on one of `@aws-sdk/client-s3` (npm), `@aws-sdk/s3-presigned-post` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- AWS S3: uploads set no `public-read` / `public-read-write` ACL; objects are served through CloudFront or presigned GET URLs.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/aws-s3/no-public-acl` | No public-read / public-read-write ACL on S3 uploads (PutObjectCommand, CreateMultipartUploadCommand, CopyObjectCommand inputs, createPresignedPost Fields / Conditions): new buckets enforce bucket-owner ownership, so the request fails, or the object becomes public; serve it through CloudFront or presigned GET URLs. | typescript | ast-grep advise (where `$C`: types engine, §15)<br>advice, never blocks |

### typescript/bcrypt

bcrypt / bcryptjs password hashing.

Detected by: a dependency on one of `bcrypt` (npm), `bcryptjs` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- bcrypt / bcryptjs: async code awaits `hash()` / `compare()` / `genSalt()`; the `*Sync` variants block the event loop and are not used in async functions.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/bcrypt/no-sync-hash-in-async` | No hashSync / compareSync / genSaltSync from bcrypt or bcryptjs (default, namespace or named import) in an async function: each call blocks the event loop for about 100 ms; await hash() / compare() / genSalt() instead. | typescript | ast-grep forbid |

### typescript/better-auth

Better Auth server configuration (CSRF, cookies, trusted origins).

Detected by: a dependency on `better-auth` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Better Auth: CSRF / origin checks and Secure cookies stay on (no `disableCSRFCheck: true`, no `useSecureCookies: false`); `trustedOrigins` lists real origins, never `"*"` or the request's own `Origin` header.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/better-auth/no-csrf-disable` | No disableCSRFCheck: true and no useSecureCookies: false in betterAuth({...}) (also under an import alias): they turn off the CSRF / origin check and the Secure cookie flag. | typescript | ast-grep forbid |
| `typescript/better-auth/schema-check` | Better Auth's own schema check passes (better-auth check schema --config <the file of role @better-auth-config>: the CLI of the auth package; its adapter drives it from 1.7.6, the first release with the command, and reports an older one not enforced): every table and field the config's plugins write exists in the Prisma client, the Drizzle schema or, with another adapter, the local database. A check that cannot run is reported, never passed. | any: `**/*.ts`, `**/*.tsx`, `**/*.mts`, `**/*.cts`, `**/*.js`, `**/*.jsx`, `**/*.mjs`, `**/*.cjs`, `**/*.prisma` | check migration: a shell script calling `forge_do better-auth schema-check`, `forge_role_files`, `forge_fact` (timeout 180 s) |
| `typescript/better-auth/trusted-origins` | trustedOrigins in betterAuth({...}) has no "*" entry and is not a function returning the request's own Origin header (alone, or with a ?? / \|\| fallback): it is the CSRF and redirect allowlist. | typescript | ast-grep forbid |

### typescript/bullmq

BullMQ queues and workers.

Detected by: a dependency on `bullmq` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- BullMQ: the ioredis connection of a `Worker` is created with `maxRetriesPerRequest: null` (blocking commands must not fail after retries).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/bullmq/worker-connection` | A BullMQ Worker whose connection is an inline new IORedis(…) passes maxRetriesPerRequest: null in that client's options; otherwise blocking commands fail after the retries and the worker stops processing jobs. | typescript | ast-grep forbid (where `$W`, `$R`: types engine, §15) |

### typescript/bun

Bun is the package manager.

Detected by: the fact `js.pm` is `bun`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Bun is the package manager. Tests that import from `bun:test` run with `bun test`. A change to them adds no `.skip`, `.only`, `.todo`, `.failing`, `.if`/`.skipIf`/`.todoIf` and no mocks (`mock`, `mock.module`, `spyOn`), and does not reduce their `expect` calls.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/bun/lock-sync` | bun.lock matches the package.json files; a stale lock is updated with bun install --lockfile-only --ignore-scripts (checked with bun install --frozen-lockfile --lockfile-only, which installs nothing; Bun 1.1.43 and later). | any | check codegen: `forge_lock bun` (when `**/package.json`, `bun.lock`, `bun.lockb` or `bunfig.toml` changes) |
| `typescript/bun/no-conditional-expect` | Assertions run on every path of a test that imports from bun:test: no expect() only in a catch block, a .catch() callback or one branch of an if, where the test passes without asserting anything. Assert the outcome directly (await expect(p).rejects.toThrow(), expect(() => f()).toThrow()), or assert the condition first (expect(r.success).toBe(true)) and then branch. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep forbid |
| `typescript/bun/no-exit-zero` | A file that imports from bun:test never calls process.exit(0): the run reports success whatever the tests did. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `**/__mocks__/**`, `**/test-utils.*`, `**/test-helpers.*`, `!@e2e-tests` | ast-grep forbid |
| `typescript/bun/no-fewer-expects` | Assertions are not removed from tests that import from bun:test. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep no-decrease |
| `typescript/bun/no-matcher-override` | expect.extend in a file that imports from bun:test does not redefine a built-in matcher (toBe, toEqual, toStrictEqual, toMatchObject, toThrow, …): every assertion using it would then pass. Give a custom matcher its own name. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep forbid |
| `typescript/bun/no-mock-increase` | A bun:test file may not gain mocks (mock(), mock.module(), spyOn(), jest.fn / vi.fn, also through an import alias such as import { mock as m }); test through the real code or a fake at the boundary. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/bun/no-new-skip` | Tests that import from bun:test are not skipped, made conditional, marked failing or todo, or focused with .only. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/bun/no-pass-with-no-tests` | Running bun test with --pass-with-no-tests needs confirmation; it turns a missing or mistyped test file into a pass. | any | guard ask: command `{name: bun, sub: [test], flags_any: [--pass-with-no-tests]}` |
| `typescript/bun/no-shell-raw` | Bun Shell escapes what it interpolates: no { raw: … } in a $`…` command, and no Bun.spawn/spawnSync of sh, bash or zsh -c with a command built from values (both bypass the escaping: command injection). Interpolate the values, or pass them as argv. | typescript | ast-grep forbid (where `$TAG`, `$SPAWN`: types engine, §15) |
| `typescript/bun/no-snapshot-update` | Updating bun test snapshots (-u, --update-snapshots) needs confirmation; the snapshots are part of the reviewed expectations. | any | guard ask: command `{name: bun, sub: [test], flags_any: [-u, --update-snapshots]}` |
| `typescript/bun/no-tautological-expect` | Assertions in tests that import from bun:test test something. No expect() on a literal, such as expect(true).toBe(true). | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | ast-grep forbid |
| `typescript/bun/no-test-edits` | Tests in bun:test files that existed at the start of the turn are not changed (anything in them, formatting aside) or removed by Claude; adding tests is fine. Checked at Stop. | typescript: `**/*.test.*`, `**/*_test.*`, `**/*.spec.*`, `**/*_spec.*`, `!@e2e-tests` | check lint: a shell script calling `forge_test_edits` |
| `typescript/bun/release-age` | Bun installs only versions published at least 3 days ago (bunfig.toml [install] minimumReleaseAge >= 259200), so a compromised release is caught before it lands. Packages that must update sooner go in minimumReleaseAgeExcludes. A change is held only to a setting it made missing or weak. | any | keys `install.minimumReleaseAge` at-least in `bunfig.toml` |
| `typescript/bun/test-setup-ratchet` | bunfig.toml keeps what makes hidden test problems fail: a changed bunfig.toml may not drop the no-network file from [test] preload or turn off [test] randomize (random test order). Fix the test that depends on the network or the order; turning either off is the user's decision: ask them. | any: `**/bunfig.toml` | grep no-decrease `no-network\.[cm]?[jt]s\|^[[:space:]]*randomize[[:space:]]*=[[:space:]]*true` |
| `typescript/bun/test` | Tests that import from bun:test pass (bun test on those files). | typescript | check test: a shell script calling `forge_do bun test-files` |
| `typescript/bun/text-lockfile` | No binary bun.lockb; Bun's lock file is the text bun.lock, which reviews and merges read (bun install --save-text-lockfile --frozen-lockfile, then delete bun.lockb). | any | check lint: a shell script of 2 lines (when `**/bun.lockb` or `**/package.json` changes) |
| `typescript/bun/trusted-deps` | No new trustedDependencies entries in package.json: each one lets that package run its install scripts. The user trusts packages, not Claude. | any | keys `trustedDependencies` no-new-entries in `**/package.json` |

### typescript/clerk

Clerk authentication in web and mobile apps.

Detected by: a dependency on one of `@clerk/nextjs` (npm), `@clerk/clerk-react` (npm), `@clerk/react` (npm), `@clerk/react-router` (npm), `@clerk/remix` (npm), `@clerk/tanstack-react-start` (npm), `@clerk/astro` (npm), `@clerk/vue` (npm), `@clerk/nuxt` (npm), `@clerk/express` (npm), `@clerk/fastify` (npm), `@clerk/backend` (npm), `@clerk/clerk-js` (npm), `@clerk/expo` (npm), `@clerk/clerk-expo` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/clerk/clerk-e2e-auth` | Signing in to a Clerk app from Playwright or Cypress with Clerk's testing helpers, to drive or test its signed-in pages. | on-demand | The task drives the app in a browser, or tests it end to end, on pages that need a signed-in user.<br>The task writes or fixes end-to-end tests that sign in or sign up, or that fail at signing in. | wherever its pack is |

### typescript/cloudflare-workers

Cloudflare Workers projects (wrangler).

Detected by: a dependency on `wrangler` (npm); or a file matching `wrangler.toml`, `wrangler.json`, `wrangler.jsonc`.
Child of `typescript`: active only where it is.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/cloudflare-workers/env-types-generated` | The wrangler types output (file role @wrangler-types) was generated from the current wrangler config: wrangler types <file> --check (wrangler 4.153.0 and later), which compares the config hash the file records. Regenerate with wrangler types after changing a binding. | any | check codegen: a shell script calling `forge_do wrangler codegen-check`, `forge_role_files` (when `@wrangler-config` or `@wrangler-types` changes)<br>applies where `wrangler >=4.153.0` (npm) declared |
| `typescript/cloudflare-workers/no-ctx-destructure` | The Workers ExecutionContext is not destructured (const { waitUntil } = ctx): a method taken off it loses its this and throws Illegal invocation when called. Call ctx.waitUntil(...) on the context. | typescript | ast-grep forbid (where `$C`: types engine, §15) |
| `typescript/cloudflare-workers/no-pass-through-on-exception` | No ctx.passThroughOnException(); it fails open to the origin and hides the error. Handle errors with try/catch and return a response; a proxy in front of an origin may keep it on purpose. | typescript | ast-grep advise (where `$C`: types engine, §15)<br>advice, never blocks |

### typescript/cloudflare-workers/stripe

Stripe on Cloudflare Workers (async webhook verification).

Detected by: a dependency on `stripe` (npm).
Child of `typescript/cloudflare-workers`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Stripe on Workers: webhooks are verified with `await stripe.webhooks.constructEventAsync(body, signature, secret)` (SubtleCrypto is async only; `constructEvent` throws there).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/cloudflare-workers/stripe/constructevent-async` | In a Workers project, Stripe webhooks are verified with await stripe.webhooks.constructEventAsync(…), not constructEvent(…): on Workers Stripe signs with SubtleCrypto, which is async only, so the synchronous call throws. | typescript | ast-grep forbid (where `$S`: types engine, §15) |

### typescript/dependency-cruiser

The project's own dependency-cruiser rules (which modules may import which), as its config declares them.

Detected by: a file matching `.dependency-cruiser.js`, `.dependency-cruiser.cjs`, `.dependency-cruiser.mjs`, `.dependency-cruiser.json`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- The project's dependency-cruiser config (`.dependency-cruiser.*`) declares which modules may import which: read its `forbidden` rules before adding an import across folders.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/dependency-cruiser/rules` | The change keeps the import rules the project's dependency-cruiser config declares: a rule of `error` severity it breaks (an import the rule forbids, a cycle, an orphan it leaves) fails, one of `warn` severity is advice. Change the imports to follow the rule; the rules are the project's, so change them only if the user asks. | any: `**/*.ts`, `**/*.tsx`, `**/*.mts`, `**/*.cts`, `**/*.js`, `**/*.jsx`, `**/*.mjs`, `**/*.cjs`, `**/*.vue`, `**/*.svelte`, `**/package.json`, `**/tsconfig*.json`, `.dependency-cruiser.js`, `.dependency-cruiser.cjs`, `.dependency-cruiser.mjs`, `.dependency-cruiser.json` | check lint: `forge_do depcruise cruise-json` |

### typescript/drizzle

Drizzle ORM schema, drizzle-kit migrations and raw SQL.

Detected by: a dependency on one of `drizzle-orm` (npm), `drizzle-kit` (npm); or a file matching `drizzle.config.*`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Drizzle: drizzle.config.* names the schema files (`schema`), the migrations folder (`out`, default `./drizzle`) and the `dialect`.
- A schema change is followed by `drizzle-kit generate`; the SQL and the metadata it writes are committed together, never written by hand.
- A migration that exists in the base is not modified or deleted; a change goes in a new migration. `drizzle-kit push` needs confirmation; `push --force` is refused.
- Values reach SQL through the `sql` template tag, which binds them; `sql.raw()` is not given a template or concatenation (or a variable built from one).
- `db.delete(t)` and `db.update(t).set(…)` are chained with `.where(…)`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/drizzle/applied-migrations` | Migrations already on the default branch (SQL and snapshots in the drizzle.config out folder) are not modified or deleted; a change goes in a new migration. A migration this branch added and that is not merged yet may still be edited. | any | immutable `@drizzle-migrations` |
| `typescript/drizzle/meta-files` | The migration journal and snapshots (meta/_journal.json, meta/*_snapshot.json) are written by drizzle-kit generate, never edited by hand. | any | permission deny `Edit(**/meta/_journal.json)`<br>permission deny `Edit(**/meta/*_snapshot.json)` |
| `typescript/drizzle/migration-lint` | With the postgresql dialect, new migrations in the out folder do not break the running app during a deploy (no column or table renames, type changes, new required columns or DROP DATABASE); Squawk lints the SQL. | any: `**/*.sql` | check migration: a shell script calling `forge_do squawk lint`, `forge_role_files` (when `**/*.sql` changes)<br>applies where `sql.dialect` is `postgresql` |
| `typescript/drizzle/migration-present` | A change to the Drizzle schema files (drizzle.config schema) that reaches the database comes with a generated migration in the out folder, with its meta/_journal.json and snapshot (drizzle-kit 1.x, <name>/migration.sql with snapshot.json). Relations, types, imports and comments do not count. | any | pair: `@drizzle-schema` changed needs `@drizzle-migrations` matching `**/*.sql` and `@drizzle-migrations` matching `**/meta/_journal.json` or `**/migration.sql` and `@drizzle-migrations` matching `**/meta/*_snapshot.json` or `**/snapshot.json` |
| `typescript/drizzle/no-float-money` | A Drizzle column holding money (named price, amount, total, subtotal, tax, fee, balance or cost) is not a real, doublePrecision, double or float column: a binary float cannot store most cents exactly, so sums drift. Use numeric() / decimal() with a precision and scale, or an integer of minor units (priceCents: integer()). | typescript | ast-grep forbid (where `$F`: types engine, §15) |
| `typescript/drizzle/no-push-force` | No drizzle-kit push --force; it auto-approves the data-loss statements push would otherwise ask about. | any | guard deny: command `{name: drizzle-kit, sub: [push], flags_any: [--force]}` |
| `typescript/drizzle/no-push` | drizzle-kit push changes the database without a migration; it needs confirmation (it is for prototyping, never for a shared or production database); push --force is refused. | any | guard ask: command `{name: drizzle-kit, sub: [push]}` |
| `typescript/drizzle/no-query-in-loop` | A Drizzle query (a QueryPromise: select, insert, update, delete, db.query.*.findMany / findFirst) is not awaited inside a loop body (for, for…of, for…in, while, do) or an async .map / .forEach / .flatMap callback; one query per item is N round trips. Fetch the rows in one query (inArray, a join, with: relations) or batch them. | typescript | ast-grep advise (where `$Q`: types engine, §15)<br>advice, never blocks |
| `typescript/drizzle/no-sql-raw` | No sql.raw() (also under an import alias of drizzle-orm's sql) built from a template with ${} or a concatenation, directly or through a variable declared from one in the same function or module; the sql`...` tag binds values as parameters (sql.identifier() for names). | typescript | ast-grep forbid |
| `typescript/drizzle/ownership-scope` | A Drizzle query selects, updates or deletes by .where(eq(table.id, id)) with an id taken from the request (route params, searchParams, form data), without the owner in the condition and without comparing the record's owner afterwards: any signed-in user can then read or change anyone's row by changing the id (IDOR). Scope it with and(eq(table.id, id), eq(table.userId, currentUserId)) (or the tenant's column), or check the row's owner before using it. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise (where `$EQ`, `$G`: types engine, §15)<br>advice, never blocks |
| `typescript/drizzle/v1-relations` | On drizzle-orm 1.x relations are declared once with defineRelations(schema, (r) => ({ ... })) from drizzle-orm; relations() is not exported there any more (only drizzle-orm/_relations keeps it, for the legacy query API). | typescript | ast-grep forbid<br>applies where `drizzle-orm >=1.0.0-beta.0` (npm) declared |
| `typescript/drizzle/v1-validators` | On drizzle-orm 1.x the schema validators ship with the ORM: import createInsertSchema / createSelectSchema from drizzle-orm/zod (or drizzle-orm/valibot, /typebox, /arktype), not from the separate drizzle-zod package. | typescript | ast-grep forbid<br>applies where `drizzle-orm >=1.0.0-beta.0` (npm) declared |
| `typescript/drizzle/write-with-where` | A Drizzle delete(table) or update(table).set(…) on a database or transaction is chained with .where(…); without it every row of the table is deleted or updated. | typescript | ast-grep forbid (where `$DB`: types engine, §15) |

### typescript/effect

Effect programs (Effect.gen generators).

Detected by: a dependency on `effect` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Effect: inside `Effect.gen`, effects are composed with `yield*`; `Effect.runPromise` / `runSync` / `runFork` run only at the edge of the program, never inside a generator.
- Failures are typed: `yield* Effect.fail(new MyError())` (a `Data.TaggedError`), not `throw`, inside `Effect.gen`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/effect/no-run-inside-gen` | No Effect.runPromise / runSync / runFork (or their Exit / With variants) inside an Effect.gen generator: a nested runtime breaks interruption, context and tracing; compose with yield* instead. | typescript | ast-grep forbid |
| `typescript/effect/no-throw-in-gen` | No throw directly in an Effect.gen generator (nested non-generator functions aside): a thrown error becomes a defect, not a typed failure; use yield* Effect.fail(...) with a tagged error. | typescript | ast-grep forbid |

### typescript/electron

Electron desktop apps.

Detected by: a dependency on `electron` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/electron/electron-cdp-drive` | Driving the Electron app under development through its Chrome DevTools port, to see and use its windows as a person does. | on-demand | The task changes what a window of the desktop app shows or how a person interacts with it.<br>The task reproduces or checks a bug in the desktop app's interface. | wherever its pack is |

### typescript/elysia

Elysia routes (request body validation).

Detected by: a dependency on `elysia` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Elysia: a `post` / `put` / `patch` handler that reads `body` declares a `body` schema in its options (`{ body: t.Object(…) }`), so the body is validated and typed.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/elysia/body-schema` | An Elysia post / put / patch handler that destructures body passes a body schema in its options argument (t.Object(…), a Standard Schema); otherwise body is unvalidated input. | typescript | ast-grep forbid (where `$APP`: types engine, §15) |

### typescript/eslint

ESLint 9 and later (flat config) with typescript-eslint.

Detected by: a dependency on `eslint >=9.0.0` (npm); or a file matching `eslint.config.js`, `eslint.config.mjs`, `eslint.config.cjs`, `eslint.config.ts`, `eslint.config.mts`, `eslint.config.cts`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- ESLint 9+ reads only the flat config `eslint.config.*`: ignores go in its `ignores`, globals in `languageOptions.globals`; `.eslintrc*`, `.eslintignore` and `/* eslint-env */` comments are not used.
- ESLint warnings on added lines are fixed like errors. The type-aware typescript-eslint rules (`no-unsafe-*`, `no-unnecessary-condition`, …) need `parserOptions.projectService`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/eslint/flat-config-only` | No .eslintrc* or .eslintignore files; ESLint 9 reads only eslint.config.*, so they configure nothing (move ignores to the config's ignores). | any | check lint: a shell script of 2 lines (when `.eslintrc`, `.eslintrc.*`, `**/.eslintrc`, `**/.eslintrc.*`, `.eslintignore` or `**/.eslintignore` changes) |
| `typescript/eslint/lint` | ESLint passes on the added lines with no error and no warning (eslint --max-warnings=0 on the changed files; the whole project in CI). | typescript | check lint: `forge_do eslint lint .` (fails on warnings) |
| `typescript/eslint/no-eslint-env` | No /* eslint-env */ comments; flat config ignores them (ESLint 10 reports them as errors). Declare globals in the config's languageOptions.globals. | typescript | grep forbid `/\*[[:space:]]*eslint-env` |
| `typescript/eslint/ts-version` | The typescript package that typescript-eslint resolves has the compiler API (TypeScript below 6.1); TypeScript 7 ships none, so typescript-eslint cannot parse with it. | any | check lint: a shell script calling `forge_do node eval` (when `**/package.json`, `pnpm-lock.yaml`, `package-lock.json`, `yarn.lock` or `bun.lock` changes) |
| `typescript/eslint/type-checked` | typescript-eslint's type-aware rules that Biome has no equivalent for are errors: no any flowing through assignments, calls, member access, returns and arguments; return await in try; no unbound methods, misused spreads, array delete or for-in over arrays; template expressions, promise rejections and catch callbacks typed; no unnecessary assertions or conditions; no object literal assertions. They need parserOptions.projectService and TypeScript 6 or older. | typescript | tool eslint `@typescript-eslint/no-unsafe-assignment`<br>tool eslint `@typescript-eslint/no-unsafe-call`<br>tool eslint `@typescript-eslint/no-unsafe-member-access`<br>tool eslint `@typescript-eslint/no-unsafe-return`<br>tool eslint `@typescript-eslint/no-unsafe-argument`<br>tool eslint `@typescript-eslint/return-await`<br>tool eslint `@typescript-eslint/unbound-method`<br>tool eslint `@typescript-eslint/no-misused-spread`<br>tool eslint `@typescript-eslint/no-array-delete`<br>tool eslint `@typescript-eslint/no-for-in-array`<br>tool eslint `@typescript-eslint/restrict-template-expressions`<br>tool eslint `@typescript-eslint/prefer-promise-reject-errors`<br>tool eslint `@typescript-eslint/use-unknown-in-catch-callback-variable`<br>tool eslint `@typescript-eslint/no-unnecessary-type-assertion`<br>tool eslint `@typescript-eslint/no-unnecessary-condition`<br>tool eslint `@typescript-eslint/consistent-type-assertions` |

### typescript/expo

Expo apps (React Native with the Expo SDK).

Detected by: a dependency on `expo` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/expo/agent-cli` | Reading an Expo project's SDK state and its SDK-versioned docs with Expo's agent CLI, and running the app, in Expo Go when it can. | on-demand | The task adds or changes screens, navigation, native modules or packages of an Expo app.<br>The task uses an Expo SDK API or library whose behaviour depends on the SDK version. | wherever its pack is |
| `typescript/expo/expo-sdk-bump` | Upgrading the Expo SDK with the Expo CLI, then reading which packages it changed and checking the project with expo-doctor. | on-demand | The task upgrades the Expo SDK, or the React Native version an Expo app uses. | wherever its pack is |

### typescript/express

Express applications (sessions).

Detected by: a dependency on `express` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Express sessions: `express-session` cookie options and `cookie-session` options never set `secure: false` or `httpOnly: false` literally (an environment-dependent value is fine).
- Behind a proxy, `trust proxy` (Express) is a hop count, the proxy subnets or a function, not `true`.
- (when `express >=5.0.0` (npm) declared) Express 5 (path-to-regexp 8): a wildcard is named (`/*splat`, `/{*splat}`), an optional segment is `{...}`; no `?`, `+`, `(…)` in paths.
- (when `express >=5.0.0` (npm) declared) Express 5: `req.query` is a getter (keep parsed input in `res.locals`); async handlers need no wrapper (not `express-async-errors`); `res.sendStatus(n)`, not `res.send(n)`; no `res.redirect("back")`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/express/no-async-errors` | No express-async-errors with Express 5: it patches Express 4's router, which Express 5 no longer has, and Express 5 already passes a rejected promise of a handler to next(err). | typescript | ast-grep forbid<br>applies where `express >=5.0.0` (npm) declared |
| `typescript/express/no-async-handler` | express-async-handler and express-promise-router are redundant with Express 5, which passes a rejected promise of a handler to next(err); use plain async handlers and express.Router(). | typescript | ast-grep advise<br>applies where `express >=5.0.0` (npm) declared<br>advice, never blocks |
| `typescript/express/no-permissive-trust-proxy` | app.set("trust proxy", true) on an Express app trusts every X-Forwarded-For hop, so the client sets req.ip (IP rate limits and logs are spoofable); give the hop count, the proxy subnets or a function. | typescript | ast-grep advise (where `$A`: types engine, §15)<br>advice, never blocks |
| `typescript/express/no-req-query-assign` | No assignment to req.query or to a property of it on an Express 5 request: req.query is a getter that parses the query string again on each read, so the assignment is lost (or throws). Keep parsed input in res.locals or a typed variable. | typescript | ast-grep forbid (where `$R`: types engine, §15)<br>applies where `express >=5.0.0` (npm) declared |
| `typescript/express/no-v4-response-signatures` | No Express 4 response signatures that Express 5 changed: res.send(<number>) sends the number as a JSON body with status 200 (use res.sendStatus(n) or res.status(n).send(...)), and res.redirect("back") redirects to a path named back (use req.get("Referrer") \|\| "/"). | typescript | ast-grep forbid (where `$R`: types engine, §15)<br>applies where `express >=5.0.0` (npm) declared |
| `typescript/express/path-syntax-v5` | Express 5 route paths (path-to-regexp 8) have no unnamed * (write /*splat or /{*splat}) and no ?, +, !, (, ), [ or ] (an optional segment is {...}, e.g. /file{.:ext}): Express 5 throws on them when the route is registered. | typescript | ast-grep forbid (where `$R`: types engine, §15)<br>applies where `express >=5.0.0` (npm) declared |
| `typescript/express/session-cookie-flags` | No literal secure: false or httpOnly: false in the cookie options of express-session's session({ cookie: {...} }) or in cookie-session's cookieSession({...}) (default imports, any local name): a literal false turns the protection off in every environment; set it from the environment if needed. | typescript | ast-grep forbid |
| `typescript/express/types-match` | @types/express (and @types/express-serve-static-core) has the major version of express in the same package.json: v4 types on Express 5 hide every Express 5 change from the typecheck. | any | keys `{dependencies,devDependencies,optionalDependencies}.express` same-major in `**/package.json` |

### typescript/fastify

Fastify 5 plugins and route schemas.

Detected by: a dependency on `fastify >=5.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Fastify 5: a plugin is `async (instance, opts)` or `(instance, opts, done)`, never async with `done`.
- Route schemas (`body`, `querystring`, `params`, `headers`, `response.<code>`) are full JSON Schemas (`{ type: "object", properties: … }`) or a schema builder's output; the v4 shorthand property map is removed.
- `trustProxy` is a hop count, the proxy addresses or a function, not `true`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/fastify/full-json-schema` | In a Fastify route schema, body, querystring, params, headers and each response status are a full JSON Schema ({type: "object", properties: …}) or a schema builder's result, not a v4 shorthand map of properties: Fastify 5 removed the shorthand, and the route fails at ready() (FST_ERR_SCH_VALIDATION_BUILD … unknown keyword), which tsc does not see. | typescript | ast-grep forbid (where `$F`: types engine, §15) |
| `typescript/fastify/no-permissive-trust-proxy` | trustProxy: true in Fastify({...}) (fastify's default or named import, any local name) trusts every X-Forwarded-For hop, so the client sets request.ip (IP rate limits and logs are spoofable); give the hop count, the proxy addresses or a function. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/fastify/plugin-style` | A Fastify plugin is either async (instance, opts) or (instance, opts, done), never an async function with a third parameter: Fastify 5 rejects it at ready() (FST_ERR_PLUGIN_INVALID_ASYNC_HANDLER), which tsc does not see. | typescript | ast-grep forbid (where `$F`: types engine, §15) |

### typescript/graphql-codegen

GraphQL Code Generator (generated types up to date).

Detected by: a dependency on `@graphql-codegen/cli` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- GraphQL Code Generator writes the generated types: after changing the schema, a `.graphql` document or a `gql` operation, run `graphql-codegen` and commit its output; generated files are never edited by hand.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/graphql-codegen/up-to-date` | The files GraphQL Code Generator writes match the schema and the operations (graphql-codegen --check): regenerate after a change, never edit them by hand. | any: `**/*.graphql`, `**/*.gql`, `**/*.ts`, `**/*.tsx`, `**/*.mts`, `**/*.cts`, `**/*.js`, `**/*.jsx`, `**/*.mjs`, `**/*.cjs`, `codegen.yml`, `codegen.yaml`, `codegen.json`, `.graphqlrc*` | check codegen: a shell script calling `forge_do graphql-codegen codegen-check` |

### typescript/graphql-yoga

GraphQL Yoga servers (error masking).

Detected by: a dependency on `graphql-yoga` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- GraphQL Yoga: error masking stays on (no `maskedErrors: false`); errors meant for clients are thrown as `GraphQLError`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/graphql-yoga/masked-errors` | No maskedErrors: false in createYoga({...}) (graphql-yoga, also under an import alias): unexpected resolver errors then reach clients with their messages and internals; throw GraphQLError for errors meant for clients. | typescript | ast-grep forbid |

### typescript/hono

Hono routes (request validation, CORS).

Detected by: a dependency on `hono` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Hono: request data is validated by middleware on the route, `zValidator("json" | "query" | "form" | "param", schema)` from `@hono/zod-validator` or `validator()` from `hono/validator`, and read back with `c.req.valid("json")` etc., which is typed.
- In files that import from `hono` or `@hono/*`, `c.req.json()`, `c.req.parseBody()`, `c.req.formData()`, `c.req.query()` and `c.req.queries()` (also on a destructured `req`) are used only when passed straight to a schema (`Schema.parse(await c.req.json())`).
- `cors()` with `credentials: true` names its origins; never `origin: "*"` or a function returning the origin it receives (`(origin) => origin`, `o => o ?? ""`) with credentials.
- `raw()` from `hono/html` is not built from a template or concatenation (or a variable built from one); the `html` tag escapes values.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/hono/cors-credentials-wildcard` | cors() with credentials true names its allowed origins. A function that returns the origin it is given (alone or with a ?? / \|\| fallback, as an expression or a return) lets any site make credentialed requests; origin "*" with credentials is refused by browsers. | typescript | ast-grep forbid<br>deprecated: replaced by `typescript/cors-credentials-wildcard` |
| `typescript/hono/jwt-alg` | Hono's jwt() middleware names the algorithm it accepts, jwt({ secret, alg: "HS256" }): without alg, a token signed with another algorithm than the key is meant for may be accepted (algorithm confusion), and current Hono requires it. | typescript | ast-grep forbid (where `$F`: types engine, §15) |
| `typescript/hono/no-raw-interpolation` | No raw() from hono/html (also under an import alias) given a template with ${}, a concatenation or a variable declared from one in the same function or module: raw() inserts its text unescaped (XSS); the html`...` tag escapes values. | typescript | ast-grep forbid |
| `typescript/hono/validate-input` | Hono handlers read the body and query through a validator middleware (zValidator, validator) and c.req.valid(), or pass the read straight to a schema (Schema.parse(await c.req.json()), safeParse, parseAsync, valibot's parse(Schema, …)); not c.req.json(), parseBody(), formData(), query() or queries() whose result is used unvalidated. The request may come from c.req or a destructured ({ req }) parameter. | typescript | ast-grep forbid |

### typescript/inngest

Inngest functions, events and their durable steps.

Detected by: a dependency on `inngest` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/inngest/inngest-dev-server` | Running Inngest functions on the local dev server, sending them events and reading their runs, steps and outputs. | on-demand | The task adds or changes an Inngest function, its steps, its triggers or its flow control.<br>The task debugs an Inngest function that fails, retries or is stuck. | wherever its pack is |

### typescript/jest

Jest runs and test integrity.

Detected by: a dependency on `jest` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Jest. A change to its tests adds no `.skip`, `.only`, `.todo`, `.failing`, `xit`/`xtest`/`xdescribe`, `fit`/`fdescribe` and no mocks (`jest.mock`, `jest.doMock`, `jest.spyOn`, `jest.fn`), and does not reduce their `expect` calls.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/jest/await-async-expect` | An expect(promise).resolves / .rejects assertion is awaited or returned (await expect(p).rejects.toThrow(...)): otherwise the test ends before it settles and passes whatever the promise does. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/jest/config-file` | The Jest config (test paths, coverage thresholds, setup files) decides which tests run and what passes: editing it needs the user's confirmation. | any | permission ask `Edit(**/jest.config.*)` |
| `typescript/jest/no-conditional-expect` | Assertions run on every path of a test: no expect() only in a catch block, a .catch() callback or one branch of an if, where the test passes without asserting anything. Assert the outcome directly (await expect(p).rejects.toThrow(NotFound), expect(() => f()).toThrow(NotFound)), assert the condition first (expect(r.success).toBe(true)) and then branch, or count the assertions (expect.assertions(1)). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/jest/no-exit-zero` | Test, setup and mock files never call process.exit(0): the run reports success whatever the tests did. | typescript: `@ts-tests`, `**/__mocks__/**`, `**/test-utils.*`, `**/test-helpers.*`, `**/jest.setup.*`, `!@e2e-tests` | ast-grep forbid |
| `typescript/jest/no-fewer-expects` | Assertions are not removed from Jest tests. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-decrease |
| `typescript/jest/no-matcher-override` | expect.extend does not redefine a built-in matcher (toBe, toEqual, toStrictEqual, toMatchObject, toThrow, …): every assertion using it would then pass. Give a custom matcher its own name. | typescript: `@ts-tests`, `**/jest.setup.*`, `**/__mocks__/**` | ast-grep forbid |
| `typescript/jest/no-mock-increase` | A Jest test file may not gain mocks: jest.mock, jest.doMock, jest.spyOn, jest.fn, also through an import alias (import { jest as j } from "@jest/globals"); test through the real code or a fake at the boundary. jest.replaceProperty and process.env changes are not counted: they set configuration for a test. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/jest/no-new-skip` | Jest tests are not skipped (.skip, xit, xtest, xdescribe), left as todo, marked failing, or focused (.only, fit, fdescribe). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/jest/no-pass-with-no-tests` | Running Jest with --passWithNoTests needs confirmation; it turns a missing or mistyped test file into a pass. | any | guard ask: command `{name: jest, flags_any: [--passWithNoTests]}` |
| `typescript/jest/no-snapshot-update` | Updating Jest snapshots (-u, --updateSnapshot) needs confirmation; the snapshots are part of the reviewed expectations. | any | guard ask: command `{name: jest, flags_any: [-u, --updateSnapshot]}` |
| `typescript/jest/no-tautological-expect` | Assertions test something. No expect() on a literal, such as expect(true).toBe(true). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/jest/no-test-edits` | Changing a Jest test that existed at the start of the turn (anything in it, formatting aside, input data, .each tables and control flow included), or removing it, needs approval; adding tests is fine. Edits ask when made, unapproved changes are blocked at Stop. Changed test support code (helpers, jest.mock factories, __mocks__, test utils) is reported once. | typescript: `@ts-tests`, `**/__mocks__/**`, `**/test-utils.*`, `**/test-helpers.*`, `**/jest.setup.*`, `!@e2e-tests` | check lint: `forge_test_edits` |
| `typescript/jest/no-test-env-branch` | Application code does not branch on whether it runs under Jest (JEST_WORKER_ID, NODE_ENV === "test", which Jest sets). | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests`, `!jest.config.*`, `!jest.setup.*` | ast-grep forbid |
| `typescript/jest/no-test-path-pattern` | Jest 30 filters test files with --testPathPatterns; the old --testPathPattern flag is rejected by it, in package.json scripts and in commands. | any: `**/package.json` | grep forbid `--testPathPattern([^s]\|$)`<br>guard deny: command `{name: jest, flags_any: [--testPathPattern]}`<br>applies where `jest >=30.0.0` (npm) declared |
| `typescript/jest/run` | Tests pass. | typescript | check test: `forge_do jest test` (timeout 300 s) |
| `typescript/jest/setup-ratchet` | Jest's config keeps what makes hidden test problems fail: a changed jest.config.* or package.json "jest" key may not drop the no-network setup file from setupFiles or turn off randomize (random test order). Fix the test that depends on the network or the order; turning either off is the user's decision: ask them. | any: `**/jest.config.*`, `**/package.json` | grep no-decrease `no-network\.[cm]?[jt]s\|["']?randomize["']?[[:space:]]*:[[:space:]]*true` |
| `typescript/jest/snapshot-stale` | Output-producing code changed but its snapshots did not: a source file whose added lines hold a string literal in an expression or an object literal key (not an import, a type annotation, an interface or a type alias), imported by a test that uses toMatchSnapshot, toMatchFileSnapshot, toMatchInlineSnapshot or golden files (testdata/), while no .snap, __snapshots__ or testdata file changed in the turn. Run the snapshot tests with inputs that exercise the new output and update them. Checked at Stop; it blocks once per turn, then accepts. | typescript: `!@ts-tests`, `!@e2e-tests`, `!**/*.d.ts` | check lint: `forge_advise forge_snapshot_stale`<br>advice, never blocks |
| `typescript/jest/untested-change` | A turn that changes application code also adds or updates a test, or says why none is needed; advisory, it blocks Stop once per turn. | typescript: `!@ts-tests`, `!@e2e-tests`, `!**/*.d.ts`, `!**/*.config.*` | pair: the rule's files changed needs `**/tests/**`, `**/test/**`, `**/__tests__/**`, `**/e2e/**`, `**/test_*.py`, `**/*_test.py`, `**/conftest.py`, `**/*.test.*`, `**/*.spec.*` (advice)<br>advice, never blocks |

### typescript/jsonwebtoken

jsonwebtoken (verification options).

Detected by: a dependency on `jsonwebtoken` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- jsonwebtoken: `jwt.verify(token, key, { algorithms: ["HS256"] })` names its algorithms (never `none`) and keeps expiry checks (no `ignoreExpiration: true`); `decode()` does not verify and is not used for trust decisions.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/jsonwebtoken/no-decode-trust` | jsonwebtoken's decode() does not verify the signature; use verify() whenever the claims decide anything (identity, permissions, expiry). | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/jsonwebtoken/verify-algorithms` | jsonwebtoken's verify(token, key, options) gets an options object with an algorithms list that does not contain 'none' (or an options variable), and no ignoreExpiration: true; sign() gets no algorithm: 'none'. Without a fixed list the token's own header picks the algorithm (algorithm confusion). | typescript | ast-grep forbid |

### typescript/knip

The project's own knip (unused files, exports and dependencies), as its config sets it up.

Detected by: a file matching `knip.json`, `knip.jsonc`, `.knip.json`, `.knip.jsonc`, `knip.config.{ts,js,mjs,cjs,mts,cts}`, `knip.{ts,js}`; or a line matching `^\s*"knip"\s*:\s*\{` in a file matching `package.json`.
Child of `typescript`: active only where it is.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/knip/unused` | Nothing the change touches or leaves behind is unused, as the project's knip reports it with its own config (unused files, exports, types and dependencies; unlisted or unresolved imports): use it where the request needs it, otherwise remove it. An issue type the project's knip `rules` set to `warn` is advice. | any: `**/*.ts`, `**/*.tsx`, `**/*.mts`, `**/*.cts`, `**/*.js`, `**/*.jsx`, `**/*.mjs`, `**/*.cjs`, `**/*.vue`, `**/*.svelte`, `**/*.astro`, `**/package.json`, `knip.json`, `knip.jsonc`, `.knip.json`, `.knip.jsonc`, `knip.config.*`, `knip.ts`, `knip.js` | check lint: `forge_do knip unused` |

### typescript/kysely

Kysely query builder (raw SQL, whole-table writes).

Detected by: a dependency on `kysely` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Kysely: values reach SQL through the sql`...` tag, which binds them, and names through `sql.ref()` / `sql.id()` / `sql.table()`; `sql.raw()` and `sql.lit()` are not built from a template or concatenation (unescaped).
- `deleteFrom()` and `updateTable()` chains have a `where…()` before `execute()`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/kysely/no-query-in-loop` | A Kysely query's execute() / executeTakeFirst() / executeTakeFirstOrThrow() is not awaited inside a loop body (for, for…of, for…in, while, do) or an async .map / .forEach / .flatMap callback; one query per item is N round trips. Fetch the rows in one query (where … in, a join) or insert an array of values. | typescript | ast-grep advise (where `$B`: types engine, §15)<br>advice, never blocks |
| `typescript/kysely/no-sql-raw` | No Kysely sql.raw() / sql.lit() built from a template with ${} or a concatenation, directly or through a variable declared from one in the same function or module (Kysely documents both as unescaped: SQL injection); use the sql`...` tag, which binds values, and sql.ref() / sql.id() for names. | typescript | ast-grep forbid (where `$CALL`: types engine, §15) |
| `typescript/kysely/write-with-where` | A Kysely deleteFrom(table) / updateTable(table) chain executed with execute*() has a where…(); without it the whole table is deleted or updated. | typescript | ast-grep advise (where `$DB`: types engine, §15)<br>advice, never blocks |

### typescript/langchain

LangChain.js (legacy chains and agents).

Detected by: a dependency on one of `langchain` (npm), `@langchain/core` (npm), `@langchain/classic` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- `langchain-1` (when `langchain >=1.0.0` (npm) declared) LangChain 1: agents are built with `createAgent` from `langchain` (and LangGraph); `LLMChain`, `ConversationChain`, `RetrievalQAChain`, `AgentExecutor` and the like are legacy (`@langchain/classic`).
- `langchain-1` (when `@langchain/core >=1.0.0` (npm) declared) LangChain 1: agents are built with `createAgent` from `langchain` (and LangGraph); `LLMChain`, `ConversationChain`, `RetrievalQAChain`, `AgentExecutor` and the like are legacy (`@langchain/classic`).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/langchain/no-legacy-chains` | No new imports of LLMChain, ConversationChain, RetrievalQAChain, ConversationalRetrievalQAChain, initializeAgentExecutorWithOptions or AgentExecutor from @langchain/classic or langchain/chains / langchain/agents: LangChain 1 moved them to @langchain/classic as legacy; build agents with createAgent from langchain. | typescript | ast-grep advise<br>advice, never blocks |

### typescript/library

An npm library's public exports (deprecations).

Detected by: the project publishes a library to npm.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- This project is an npm library: its public API is what the entry points in `package.json` `exports` (and `main`, `module`, `types`) export.
- An exported name is not removed or renamed outright: it stays exported as a `/** @deprecated Use <new name> */` alias; removing it, even in a major version, is the user's decision: ask them. An export turned into an alias of a renamed export carries that JSDoc tag.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/library/deprecation-shim` | A name exported by a package entry point (package.json exports, main, module, types, mapped from dist/ to src/; export * followed through relative modules) in the base is still exported, and a name that became an alias of another export (export const old = renamed, export { renamed as old }) carries a /** @deprecated */ JSDoc comment on that export. A major version bump does not allow a removal by itself: removing a name is the user's decision: ask them. | typescript: `!@ts-tests`, `!@e2e-tests` | check lint: `forge_public_api_ts` (when `**/*.ts`, `**/*.tsx`, `**/*.mts`, `**/*.js`, `**/*.mjs` or `package.json` changes) |
| `typescript/library/exports-map` | A published package (not private) declares its entry points in package.json exports, not only main, module or types; reported where main, module or types is added. | any: `**/package.json` | check lint: a shell script calling `forge_do node eval` |
| `typescript/library/types-condition-first` | In package.json exports, a conditions object lists "types" first: TypeScript takes the first condition that matches, so a "types" after "import", "require" or "default" is never read and the package's types do not resolve. | any: `**/package.json` | check lint: a shell script calling `forge_do node eval` |

Extensions (§6.4; code: `crates/forge-extensions/src/typescript/library`):

| Extension | What it decides | Reads | Called by |
|---|---|---|---|
| `forge_public_api_ts` | Names the package's entry points export keep being exported, or carry @deprecated when they became aliases. | roles `@test-files` | `typescript/library/deprecation-shim` |

### typescript/mastra

Mastra agents, tools and workflows.

Detected by: a dependency on one of `@mastra/core` (npm), `mastra` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/mastra/mastra-dev-studio` | Running Mastra agents and workflows locally, through the dev server's API and Studio or a short script, and reading their results. | on-demand | The task adds or changes a Mastra agent, tool or workflow.<br>The task debugs a Mastra agent or workflow that fails or answers wrongly. | wherever its pack is |

### typescript/mcp

Model Context Protocol servers (TypeScript SDK).

Detected by: a dependency on one of `@modelcontextprotocol/sdk` (npm), `@modelcontextprotocol/server` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- MCP: a server on the stdio transport writes only JSON-RPC to stdout; logs go to stderr (`console.error`), and a file importing `StdioServerTransport` has no `console.log` / `info` / `debug` or `process.stdout.write`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/mcp/no-new-v1-sdk` | A package that starts using the MCP TypeScript SDK depends on the v2 packages (@modelcontextprotocol/server, @modelcontextprotocol/client), not on the v1 @modelcontextprotocol/sdk; packages already on v1 keep it until they migrate. | any: `**/package.json` | check lint: a shell script calling `forge_pkg_deps` |
| `typescript/mcp/stdio-no-stdout` | A file that imports StdioServerTransport (@modelcontextprotocol/sdk/server/stdio.js or @modelcontextprotocol/server) writes nothing to stdout: no console.log / info / debug, no process.stdout.write; stdout carries the JSON-RPC stream and any print corrupts it. Log with console.error (stderr). | typescript | ast-grep forbid |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/mcp/sdk-v2-codemod` | Moving code from the MCP TypeScript SDK 1 to 2 with its codemod, then finishing what it marks. | on-demand | The task is to upgrade or migrate a project from version 1 to version 2 of the MCP TypeScript SDK. | `@modelcontextprotocol/sdk <2.0.0` (npm) declared |

### typescript/mikro-orm

MikroORM configuration and schema commands.

Detected by: a dependency on `@mikro-orm/core` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- MikroORM: each request works in its own context (`RequestContext` middleware or `em.fork()`); `allowGlobalContext: true` is set only in tests.
- Schema changes go through migrations (`migration:create`, `migration:up`); `schema:drop --run`, `schema:fresh --run`, `schema:update --run` and `migration:fresh` need confirmation.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/mikro-orm/migration-present` | Entity changes come with a migration: once the migrations have run on the local database (mikro-orm migration:up), mikro-orm migration:check finds no schema change. | typescript | check migration: `forge_do mikro-orm migrate && forge_do mikro-orm migrations-check` (timeout 180 s)<br>applies where `db.host` is `local` |
| `typescript/mikro-orm/no-global-context` | No allowGlobalContext: true in the options of MikroORM.init(…), new MikroORM(…) or defineConfig(…) (bindings imported from @mikro-orm/*) outside test files: one identity map is then shared across requests (data leaks, stale entities); use RequestContext or em.fork(). | typescript: `!**/*.test.*`, `!**/*.spec.*`, `!**/__tests__/**`, `!e2e/**` | ast-grep forbid |
| `typescript/mikro-orm/schema-guard` | Claude asks before mikro-orm schema:drop --run or schema:fresh --run (also -r, and the mikro-orm-esm bin); they wipe the database schema, and the database they reach may not be a disposable one. | any | guard ask: command `{name: [mikro-orm, mikro-orm-esm], sub: ['schema:drop\|schema:fresh'], flags_any: [--run, -r]}` |
| `typescript/mikro-orm/schema-update` | mikro-orm schema:update --run (changes the schema without a migration) and migration:fresh (drops the database and reruns every migration) need confirmation. | any | guard ask: command `{name: [mikro-orm, mikro-orm-esm], sub: ['schema:update'], flags_any: [--run, -r]}` or `{name: [mikro-orm, mikro-orm-esm], sub: ['migration:fresh']}` |

### typescript/mongoose

Mongoose models and queries (operator injection, server-side JavaScript).

Detected by: a dependency on `mongoose` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Mongoose: request input (`req.body`, `req.query`, `req.params`) is validated or passed through `sanitizeFilter()` before it reaches a filter or update; it is never passed whole (operator injection).
- No `$where` (server-side JavaScript); use query operators or `$expr`.
- (when `mongoose >=9.0.0` (npm) declared) Mongoose 9: an update pipeline (an array) needs `{ updatePipeline: true }` on the call or `mongoose.set("updatePipeline", true)`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/mongoose/no-query-in-loop` | A Mongoose query or aggregation (Model.find, findOne, findById, countDocuments, updateOne, aggregate, …) is not awaited inside a loop body (for, for…of, for…in, while, do) or an async .map / .forEach / .flatMap callback; one query per item is N round trips. Fetch the documents in one query ($in, populate, $lookup) or use bulkWrite. | typescript | ast-grep advise (where `$Q`: types engine, §15)<br>advice, never blocks |
| `typescript/mongoose/no-request-filter` | A request's body, query or params (Express or Fastify) is not passed whole as the filter or update of a Mongoose find / findOne / findOneAndUpdate / findOneAndDelete / findOneAndReplace / updateOne / updateMany / deleteOne / deleteMany / countDocuments / replaceOne: a client sends {"password": {"$ne": null}} (operator injection). Validate it first, or wrap it in sanitizeFilter(). | typescript | ast-grep forbid (where `$M`, `$R`: types engine, §15) |
| `typescript/mongoose/no-where-operator` | No $where in a query passed to a Mongoose model or query, and no .$where(): it runs JavaScript on the database server (injection, denial of service) and is deprecated in MongoDB 8; use query operators or $expr. | typescript | ast-grep forbid (where `$M`: types engine, §15) |
| `typescript/mongoose/update-pipeline` | Mongoose 9 rejects an update pipeline (an array) in updateOne, updateMany, findOneAndUpdate or findByIdAndUpdate unless the call passes { updatePipeline: true } or the app sets mongoose.set("updatePipeline", true); pass the option, or check the global setting. | typescript | ast-grep advise (where `$M`: types engine, §15)<br>applies where `mongoose >=9.0.0` (npm) declared<br>advice, never blocks |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/mongoose/query-plan` | Reading how MongoDB runs a query (its plan, the index used, keys and documents examined) with explain. | on-demand | The task is to make a MongoDB query faster or to find why it is slow.<br>The task adds or changes a MongoDB index. | wherever its pack is |

### typescript/msw

Mock Service Worker (msw) in tests.

Detected by: a dependency on `msw` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- The msw server of the tests starts with `server.listen({ onUnhandledRequest: "error" })`, so a request no handler covers fails the test instead of reaching the network.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/msw/unhandled-error` | An msw server is started with onUnhandledRequest: "error" (or a function deciding it), so a request no handler covers fails the test instead of passing through to the network. | typescript | ast-grep advise (where `$S`: types engine, §15)<br>advice, never blocks |

### typescript/nestjs

NestJS controllers, validation pipes and DTOs.

Detected by: a dependency on one of `@nestjs/core` (npm), `@nestjs/common` (npm).
Child of `typescript`: active only where it is.
Switches off biome `lint/style/useImportType` where active: a DTO imported with import type erases design:paramtypes, so ValidationPipe stops validating the body; Biome's own docs advise turning useImportType off with decorators.
Switches off oxlint `typescript(consistent-type-imports)` where active: a DTO imported with import type erases design:paramtypes, so ValidationPipe stops validating the body; oxlint reports a DTO used only as a decorated parameter's type even with emitDecoratorMetadata.

Context (in `.claude/rules/forge-*.md`, §7):

- NestJS: the global `ValidationPipe` is created with `whitelist: true` (and `forbidNonWhitelisted: true`), so undeclared body fields never reach a handler.
- `@Body()`, `@Query()` and `@Param()` without a pipe argument are typed with a DTO class (class-validator decorators), not `any`, `unknown`, `object`, inline object types or `Record<…>`, since only classes are validated.
- A nested DTO property has `@ValidateNested()` together with `@Type(() => Child)` from class-transformer.
- Controllers throw `HttpException` subclasses (`NotFoundException`, `BadRequestException`, …), not a plain `Error`.
- On the Express platform (Nest 11), route paths use path-to-regexp 8 syntax: `*splat` / `{*splat}`, optional segments `{...}`.
- A DTO used as a `@Body()`, `@Query()` or `@Param()` type is imported as a value, never with `import type` / `{ type X }` (that erases it from the decorator metadata and turns validation off).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/nestjs/config-get-or-throw` | A secret read from ConfigService (a key naming a secret, password, token, API key or private key) uses getOrThrow(), not get(): get() returns undefined for a missing variable and the app starts with an empty secret. | typescript: `**/*`, `!@ts-tests` | ast-grep forbid (where `$C`: types engine, §15) |
| `typescript/nestjs/dto-is-class` | A parameter decorated @Body(), @Query() or @Param() (from @nestjs/common, without a pipe argument) is typed with a DTO class: no type, any, unknown, object, an inline object type or Record<…> reaches the handler unvalidated, since ValidationPipe validates class types only. | typescript | ast-grep forbid |
| `typescript/nestjs/dto-not-type-import` | The type of a @Body(), @Query() or @Param() parameter (from @nestjs/common) is not imported with import type / { type X }: a type-only import erases the class from design:paramtypes, and ValidationPipe then validates nothing. Import the DTO as a value. | typescript | ast-grep forbid |
| `typescript/nestjs/express-path-syntax` | On Nest 11's Express platform (path-to-regexp 8), route paths in @Get/@Post/.../@All() and in forRoutes() have no unnamed * (write *splat or {*splat}) and no ?, +, !, (, ), [ or ] (an optional segment is {...}): Nest converts the old syntax with a warning, Express 5 itself rejects it. | typescript | ast-grep advise (where `$D`, `$C`: types engine, §15)<br>applies where `@nestjs/platform-express >=11.0.0` (npm) declared<br>advice, never blocks |
| `typescript/nestjs/http-exception` | A method of a @Controller() class (from @nestjs/common) throws an HttpException subclass (NotFoundException, BadRequestException, …), not a plain Error, which becomes a generic 500. An Error thrown inside a try block is not concerned: it is caught there. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/nestjs/same-major` | The NestJS core packages (@nestjs/common, core, testing, microservices, websockets and the platform-* adapters) in one package.json are on the same major version: mixed majors load two copies of the DI container and fail at runtime. Upgrade them together. | any: `**/package.json` | check lint: a shell script calling `forge_pkg_deps` (when `**/package.json` changes) |
| `typescript/nestjs/validate-nested-type` | A property decorated @ValidateNested() (class-validator) also has @Type(() => X) (class-transformer); without it the nested value stays a plain object and is not validated. | typescript | ast-grep forbid |
| `typescript/nestjs/validation-pipe-forbid-non-whitelisted` | new ValidationPipe({...}) sets forbidNonWhitelisted: true, so a request with undeclared fields is rejected (400) instead of silently stripped. | typescript | ast-grep advise (where `$N`: types engine, §15)<br>advice, never blocks |
| `typescript/nestjs/validation-pipe-whitelist` | new ValidationPipe({...}) sets whitelist: true; without it, body fields the DTO does not declare (role, isAdmin) reach the handler (mass assignment). | typescript | ast-grep forbid (where `$N`: types engine, §15) |

### typescript/nextjs

Next.js 16 App Router.

Detected by: a dependency on `next >=16.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Next.js 16 App Router. Request APIs (`params`, `searchParams`, `cookies()`, `headers()`, `draftMode()`) are async: await them.
- Components are Server Components unless the file starts with `'use client'`.
- Request interception lives in `proxy.ts` (not `middleware.ts`).
- `revalidateTag(tag, "max")` takes a cacheLife profile; `updateTag(tag)` in a Server Action gives read-your-writes.
- Remote images are allowed with `images.remotePatterns` naming the hosts (no `*` / `**` hostname); `dangerouslyAllowSVG` needs a `contentSecurityPolicy`.
- `next lint` no longer exists and `next build` does not lint: run the project's own linter.
- Server Actions and route handlers (`app/**/route.ts`) are public endpoints: validate their input with a schema and check who is calling.
- `NEXT_PUBLIC_` variables are inlined into the browser bundle; none is named like `*SECRET*`, `*PRIVATE*`, `*PASSWORD*`, `*SERVICE_ROLE*` or `*DATABASE_URL*`.
- `'use cache'` code never calls `cookies()`, `headers()` or `draftMode()`; `redirect()`, `notFound()` and friends are not called inside `try` unless the catch calls `unstable_rethrow(e)`.
- `typescript.ignoreBuildErrors` is never set; every parallel route `@slot` has a `default.tsx`; metadata uses the Metadata API, not `next/head`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/nextjs/cookie-flags` | A session, auth or token cookie set with cookies().set() or a NextResponse's cookies.set() states httpOnly: true, secure and sameSite in its options (neither httpOnly nor secure a literal false): without them scripts can read it, it travels over plain HTTP, or it rides cross-site requests. Pass { httpOnly: true, secure: process.env.NODE_ENV === "production", sameSite: "lax" } (or a shared options object). | typescript | ast-grep forbid |
| `typescript/nextjs/cookies-set-in-render` | cookies().set() and .delete() are not called while rendering a page, layout, template or default (Next.js throws: cookies can only be modified in a Server Action or route handler); move them into a 'use server' function or a route handler. | typescript: `app/**/page.*`, `app/**/layout.*`, `app/**/template.*`, `app/**/default.*`, `src/app/**/page.*`, `src/app/**/layout.*`, `src/app/**/template.*`, `src/app/**/default.*` | ast-grep forbid |
| `typescript/nextjs/dal-server-only` | A module that imports a database client (Prisma, a Drizzle driver, Kysely, pg, postgres, mysql2, Neon, libsql, better-sqlite3, mongodb, mongoose) starts with import "server-only", so a Client Component that imports it, directly or through another module, fails the build instead of shipping database code and secrets to the browser. Add import "server-only" at the top. | typescript: `!@ts-tests`, `!@e2e-tests`, `!@generated-clients`, `!@prisma-migrations`, `!@drizzle-migrations`, `!**/*.config.*`, `!**/*.d.ts`, `!scripts/**`, `!prisma/**`, `!drizzle/**`, `!**/seed.*`, `!**/seeds/**`, `!**/seed/**`, `!**/app/**/{page,layout,template,default,loading,not-found,forbidden,unauthorized,route,opengraph-image,twitter-image,icon,apple-icon,sitemap,robots,manifest}.*`, `!**/{proxy,middleware,instrumentation}.*` | ast-grep forbid |
| `typescript/nextjs/error-boundary-client` | error.tsx and global-error.tsx are Client Components: the file starts with 'use client' (error boundaries need client state; without it the build fails). Add 'use client' as the first line. | typescript: `app/**/error.*`, `src/app/**/error.*`, `app/global-error.*`, `src/app/global-error.*` | ast-grep forbid |
| `typescript/nextjs/global-error-html` | global-error.tsx replaces the root layout when it renders, so it returns its own <html> and <body>. Wrap its content in <html><body>…</body></html>. | tsx: `app/global-error.*`, `src/app/global-error.*` | ast-grep forbid |
| `typescript/nextjs/image-remote-patterns-strict` | images.remotePatterns has no hostname "*" or "**": the image optimizer would fetch from any host (an open proxy). Name the hosts. | typescript: `next.config.*` | ast-grep forbid |
| `typescript/nextjs/image-unsafe-options` | images.dangerouslyAllowSVG: true only with a contentSecurityPolicy next to it (SVG can carry scripts), and no images.dangerouslyAllowLocalIP: true (the optimizer would fetch from the internal network). | typescript: `next.config.*` | ast-grep forbid |
| `typescript/nextjs/internal-link` | An <a href="/…"> to a page of the app reloads the whole document. Use next/link's <Link href="/…">, which navigates on the client and prefetches the route. API routes, files (/report.pdf) and download links stay <a>. | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/mutation-revalidates` | A Server Action that writes through Prisma or Drizzle also refreshes what the user sees: without updateTag(), revalidateTag(), revalidatePath(), refresh() or a redirect(), cached pages keep showing the old data. Call updateTag(tag) (read-your-writes) or revalidatePath(path) after the write. | typescript: `!@ts-tests`, `!@e2e-tests` | ast-grep advise (where `$CALL`, `$DB`: types engine, §15)<br>advice, never blocks |
| `typescript/nextjs/next-font` | Google Fonts are not loaded with a <link href="https://fonts.googleapis.com/css…"> in JSX: it is a render-blocking request to a third party at every visit. Use next/font/google (const inter = Inter({ subsets: ["latin"] }) and inter.className), which self-hosts the font at build time. | tsx | ast-grep forbid |
| `typescript/nextjs/no-dynamic-io` | next.config does not set experimental.dynamicIO: Next.js 16 replaced it with the top-level cacheComponents: true, and next build stops on the old key. | typescript: `next.config.*` | ast-grep forbid<br>applies where `next >=16.0.0` (npm) declared |
| `typescript/nextjs/no-ignore-build-errors` | next.config does not set typescript.ignoreBuildErrors: true; next build would ship code that does not type-check. Fix the errors. | typescript: `next.config.*` | ast-grep forbid |
| `typescript/nextjs/no-img-element` | No <img> in a Next.js app: use next/image, which sizes, lazy-loads and optimises the image (LCP and layout shift). | tsx | tool biome `lint/performance/noImgElement`<br>tool eslint `@next/next/no-img-element`<br>tool oxlint `next(no-img-element)` |
| `typescript/nextjs/no-inline-action-secret-closure` | An inline 'use server' function does not use a token, secret, API key or password from the component around it: the values a Server Action closes over are sent to the browser (encrypted) and back with every call. Read the secret inside the action (from process.env or the server-side session) instead of closing over it. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/no-legacy-image-config` | No next/legacy/image and no images.domains. Use next/image and images.remotePatterns. | typescript | ast-grep forbid |
| `typescript/nextjs/no-next-head-in-app` | No next/head or next/document under app/; they do nothing in the App Router. Export metadata or generateMetadata instead. | typescript: `app/**`, `src/app/**` | ast-grep forbid |
| `typescript/nextjs/no-next-router` | No next/router. Use next/navigation. | typescript | ast-grep forbid |
| `typescript/nextjs/no-pages-data` | No getServerSideProps or getStaticProps in the App Router. Fetch in Server Components. | typescript: `app/**`, `src/app/**` | ast-grep forbid |
| `typescript/nextjs/no-public-secret-env` | Secrets are never NEXT_PUBLIC_ variables, which are inlined into the browser bundle. | typescript | ast-grep forbid |
| `typescript/nextjs/no-redirect-in-try` | redirect(), permanentRedirect(), notFound(), forbidden() and unauthorized() from next/navigation are not called in a try block whose catch does not call unstable_rethrow(error): they throw, and the catch would swallow the navigation. Call them after the try. | typescript | ast-grep forbid |
| `typescript/nextjs/no-request-apis-in-use-cache` | cookies(), headers() and draftMode() from next/headers are not called inside a 'use cache' function or file (an error at run time); read them outside and pass the values in. | typescript | ast-grep forbid |
| `typescript/nextjs/no-search-params-authz` | An access decision is not read from the URL: searchParams / params values such as isAdmin, admin, authorized, loggedIn or skipAuth are set by whoever writes the link. Decide from the server-side session (auth(), getSession(), a DAL check of the user's role). | typescript | ast-grep forbid |
| `typescript/nextjs/no-sync-scripts` | No synchronous <script src> in JSX; it blocks rendering. Use next/script (or async / defer). | tsx | tool biome `lint/performance/noSyncScripts`<br>tool oxlint `next(no-sync-scripts)` |
| `typescript/nextjs/open-redirect` | redirect() and permanentRedirect() are not given a URL taken straight from the request (searchParams, formData.get(), a ?next= / callbackUrl value) without a check: anyone can link to your site with ?next=https://evil.example and the user lands there. Accept only same-site paths (starts with "/" and not "//", or new URL(next, base).origin === base) or look the target up in an allowlist. | typescript | ast-grep forbid (where `$X`: types engine, §15) |
| `typescript/nextjs/parallel-route-default` | Every parallel route slot (an @folder under app/) has a default.tsx (or .ts, .jsx, .js); next build fails without it in Next.js 16. | any: `app/**`, `src/app/**` | check lint: a shell script of 4 lines |
| `typescript/nextjs/proxy-exports` | proxy.ts exports proxy (or a default export), not middleware, and no runtime segment config: Next.js 16 looks for the proxy export, and a proxy always runs on Node.js. | typescript: `proxy.ts`, `src/proxy.ts` | ast-grep forbid |
| `typescript/nextjs/proxy-not-middleware` | middleware.ts is renamed to proxy.ts in Next.js 16. | typescript: `middleware.ts`, `src/middleware.ts` | ast-grep forbid |
| `typescript/nextjs/rate-limit-sensitive-actions` | A login, sign-up, password-reset, verification or email-sending Server Action is rate limited (by IP or account), or it can be brute-forced or used to spam. Check a limiter before the work (const { success } = await ratelimit.limit(ip); limiter.consume(key)), unless the auth library it calls limits these endpoints itself. | typescript: `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/revalidate-tag-profile` | revalidateTag takes a cacheLife profile (revalidateTag(tag, "max")); use updateTag(tag) in Server Actions for read-your-writes. | typescript | ast-grep forbid |
| `typescript/nextjs/root-metadata` | The root layout exports metadata (or generateMetadata) with at least a title and description: without it every page ships with no <title> and no description. Add export const metadata: Metadata = { title: …, description: … }. | typescript: `app/layout.*`, `src/app/layout.*` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/route-handler-auth` | A POST, PUT, PATCH or DELETE route handler is a public endpoint; the proxy or a page's check does not stand in for it. Check the session and the caller's right to act inside the handler (auth(), getSession(), currentUser(), a requireUser() helper), verify a webhook's signature (constructEvent, Webhook(…).verify, timingSafeEqual), or list the public route under the nextjs-public-endpoints file role. | typescript: `app/**/route.*`, `src/app/**/route.*`, `!@nextjs-public-endpoints` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/route-handler-validate` | A route handler's request.json() or request.formData() is client input of any shape, and this handler parses nothing. Validate it with a schema before use (Schema.safeParse(await request.json()), parse, parseAsync, valibot's parse(Schema, …)), then use the parsed value. | typescript: `app/**/route.*`, `src/app/**/route.*` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/security-headers` | next.config sets a Content-Security-Policy (with X-Content-Type-Options, Referrer-Policy and frame-ancestors) in async headers() for every route (source: "/(.*)"), so an injected script cannot run or the app be framed. Add headers() to the config, or ignore this if proxy.ts sets a nonce-based CSP. | typescript: `next.config.*` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/server-action-auth` | A Server Action (an exported async function of a 'use server' file, or an inline 'use server' function) is a public endpoint anyone can POST to directly; a page's or proxy's auth check does not cover it. Check the session and the caller's right to act inside the action (auth(), getSession(), currentUser(), a requireUser() helper, a DAL function that does it), or list public action files under the nextjs-public-endpoints file role. | typescript: `!@nextjs-public-endpoints`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/server-action-return-dto` | A Server Action does not return a database row straight from Prisma (create, update, upsert, delete, find…) or Drizzle (.returning(), select(), query.….findFirst/findMany): the return value is serialized to the browser, every column included (password hashes, tokens, internal fields). Return only what the UI needs: a select / columns / returning({…}) of those fields, or a plain object built from the row. | typescript: `!@ts-tests`, `!@e2e-tests` | ast-grep forbid (where `$CALL`, `$DB`: types engine, §15) |
| `typescript/nextjs/server-action-validate-input` | A Server Action's FormData or object argument comes straight from the client (anyone can POST any value; TypeScript types do not exist at runtime), and this action parses nothing. Validate it with a schema before use (Schema.safeParse(Object.fromEntries(formData)), parse, parseAsync, valibot's parse(Schema, …)), then use the parsed value. | typescript: `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/nextjs/stable-cache-imports` | Import cacheLife and cacheTag from next/cache, not unstable_cacheLife or unstable_cacheTag (to be removed; no @deprecated tag shows it). | typescript | ast-grep forbid |
| `typescript/nextjs/update-tag-actions-only` | updateTag() and refresh() from next/cache work only in a Server Action; called while rendering a page or layout, in a route handler or in the proxy, they throw. Call them in a 'use server' function; a route handler uses revalidateTag(tag, "max") instead. | typescript: `app/**/{page,layout,template,default,loading,not-found,route}.*`, `src/app/**/{page,layout,template,default,loading,not-found,route}.*`, `{proxy,middleware}.*`, `src/{proxy,middleware}.*` | ast-grep forbid<br>applies where `next >=16` (npm) declared |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/nextjs/bundle-analyze` | Measuring what JavaScript each Next.js route sends to the browser with next analyze, before and after a change. | on-demand | The task is to reduce the JavaScript a Next.js app sends to the browser or its bundle size.<br>The task is to find which modules or dependencies make a Next.js route's client bundle large. | `next >=16.4.0` (npm) declared |
| `typescript/nextjs/cache-components-adoption` | Turning on cacheComponents in a Next.js app route by route, with the instant-false codemod and next dev. | on-demand | The task is to enable or adopt Cache Components (cacheComponents) in a Next.js app.<br>The task moves Next.js routes onto Cache Components, such as removing their opt-outs from it. | `next >=16.3.0` (npm) declared |
| `typescript/nextjs/dev-check` | Asking a running next dev server for its compile errors, runtime errors, logs and routes through /_next/mcp. | on-demand | The task changes a Next.js app's pages, layouts, components, server actions or route handlers.<br>The task is to find why a Next.js page or route errors at runtime. | `next >=16.3.0` (npm) declared |

### typescript/nextjs/cache-components

Next.js with cacheComponents enabled ('use cache', cacheLife, cacheTag).

Detected by: a line matching `^\s*cacheComponents\s*:\s*true\b` in a file matching `next.config.{js,mjs,cjs,ts,mts}`.
Child of `typescript/nextjs`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Next.js runs with `cacheComponents: true`. Data is cached with the `'use cache'` directive plus `cacheLife()` and `cacheTag()` from `next/cache`, not with `unstable_cache`.
- Route segment config exports (`dynamic`, `revalidate`, `fetchCache`, `experimental_ppr`) fail `next build` in this mode: use `'use cache'` and `cacheLife()` instead, and `<Suspense>` around what reads request data.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/nextjs/cache-components/no-segment-config` | With cacheComponents, route files under app/ export no dynamic, revalidate, fetchCache or experimental_ppr (next build rejects them); use 'use cache' with cacheLife(). | typescript: `app/**`, `src/app/**` | ast-grep forbid |
| `typescript/nextjs/cache-components/no-unstable-cache` | With cacheComponents, cache with the 'use cache' directive and cacheTag() / cacheLife(), not unstable_cache from next/cache. | typescript | ast-grep advise<br>advice, never blocks |

### typescript/nextjs/react

React Server and Client Components in the App Router.

Detected by: a dependency on `react >=19.0.0` (npm).
Child of `typescript/nextjs`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- State, effects, context, refs and event handlers need a Client Component; keep `'use client'` at the leaves.
- Server Actions are async functions in a file or function marked `'use server'`.
- A `'use client'` file reads only `NEXT_PUBLIC_*` and `NODE_ENV` from `process.env` and exports no async component; a `'use server'` file exports only async functions.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/nextjs/react/client-env-public-only` | A 'use client' file reads only NEXT_PUBLIC_ variables and NODE_ENV from process.env; any other variable is undefined in the browser. Read it in a Server Component and pass the value down. | typescript | ast-grep forbid |
| `typescript/nextjs/react/client-hooks` | Client-only React hooks in app/ need a 'use client' file (custom hooks named use… are exempt). | typescript: `app/**`, `src/app/**` | ast-grep forbid |
| `typescript/nextjs/react/no-async-client-component` | No async component in a 'use client' file; Client Components cannot be async. Fetch in a Server Component, or use a hook. | tsx | tool biome `lint/correctness/noNextAsyncClientComponent`<br>tool oxlint `next(no-async-client-component)` |
| `typescript/nextjs/react/no-server-in-client` | Client Components do not import server-only modules (server-only, node built-ins, next/headers, next/root-params, the Prisma client). | tsx: `app/**`, `src/app/**`, `components/**`, `src/components/**` | ast-grep forbid |
| `typescript/nextjs/react/no-ssr-false-in-server` | dynamic(..., { ssr: false }) from next/dynamic is used only in a 'use client' file; in a Server Component it is a build error. Wrap it in a Client Component. | typescript: `app/**`, `src/app/**` | ast-grep forbid |
| `typescript/nextjs/react/server-functions-async` | A 'use server' file exports only async functions (and types): no sync function, class, or literal value such as export const LIMIT = 10 (a build error). Move constants to another module. | typescript | ast-grep forbid |

### typescript/node

Node.js runtime APIs and how TypeScript runs on Node.

Detected by: a dependency on `@types/node` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- TypeScript runs through the project's own runner (its package.json scripts), not `ts-node`, which is unmaintained and rejected in package.json.
- `node:vm` is not a security boundary: never use it to run untrusted code.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/node/esm-globals` | An ES module (.mts / .mjs, or a .ts / .js file under a package.json with "type": "module") uses no CommonJS globals: no __dirname / __filename (import.meta.dirname / import.meta.filename, Node 20.11+), no require() (import, or createRequire), no module.exports or exports.x (export). @types/node declares them, so tsc accepts them, but they throw ReferenceError when the module runs. | typescript: `@esm-modules` | ast-grep forbid (where `$G`: types engine, §15) |
| `typescript/node/fetch-timeout` | fetch() gets a signal (signal AbortSignal.timeout(ms)); the platform fetch has no overall timeout, so a stalled server hangs the request forever. | typescript | ast-grep advise (where `$F`: types engine, §15)<br>advice, never blocks |
| `typescript/node/no-ecb-cipher` | No ECB mode in createCipheriv/createDecipheriv (equal plaintext blocks give equal ciphertext blocks); use an authenticated mode such as aes-256-gcm. | typescript | ast-grep forbid (where `$F`: types engine, §15) |
| `typescript/node/no-shell-interpolation` | No shell command built from values. exec/execSync get a constant command; pass values as an argv array to execFile or spawn, without shell true. | typescript | ast-grep forbid (where `$EXEC`, `$SPAWN`: types engine, §15) |
| `typescript/node/no-sync-fs-in-async` | No node:fs *Sync call inside an async function; await node:fs/promises instead (a sync call blocks the event loop for every request). | typescript | ast-grep advise (where `$F`: types engine, §15)<br>advice, never blocks |
| `typescript/node/no-ts-node` | No ts-node, in package.json (scripts or dependencies) or run directly; it is unmaintained since 2023 and breaks on modern ESM. Run TypeScript with node file.ts (type stripping) or tsx. | any: `**/package.json` | grep forbid `(^\|[^A-Za-z0-9_@/-])ts-node([^A-Za-z0-9_-]\|$)`<br>guard deny: command `{name: [ts-node, ts-node-esm, ts-node-script]}` |
| `typescript/node/no-vm-sandbox` | Importing node:vm is reported for review; it is not a security boundary, so code from users or the network must not run in it. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/node/path-traversal` | A file path built with path.join or path.resolve from request input (query, body, params) is confined before it is read, written, sent or deleted: ../ segments or an absolute path escape the base folder. Resolve it and check that path.relative(base, resolved) does not start with .. (or startsWith(base + path.sep)), or keep only path.basename() of the input. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/node/ssrf-user-url` | A server-side request (fetch, axios, got, ky, http.request) does not go to a URL taken from the request (query, body, params, form data) unless the host is checked first: otherwise a caller can reach internal services and cloud metadata. Parse it with new URL() and compare its hostname or origin to an allowlist before the call. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/node/weak-crypto` | createHash/createHmac with md5 or sha1 only for checksums, never for passwords, tokens or signatures: use sha256 or better (and scrypt or argon2 for passwords). | typescript | ast-grep advise (where `$F`: types engine, §15)<br>advice, never blocks |

### typescript/node-test

Node's built-in test runner (node:test) and test integrity.

Detected by: a line matching `(from[ \t]*\|require\([ \t]*)["']node:test["']` in a file matching `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**/*.*`, `**/__tests__/**`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Tests that import from `node:test` run with `node --test`. A change to them adds no `.skip`, `.todo`, `.only`, no `{ skip }`, `{ todo }` or `{ only }` options and no mocks (`mock.fn`, `mock.method`, `mock.module`), and does not reduce their `assert` calls.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/node-test/no-conditional-assert` | Assertions run on every path of a test that imports from node:test: no assert only in a catch block, a .catch() callback or one branch of an if, where the test passes without asserting anything. Assert the outcome directly (await assert.rejects(p, NotFound), assert.throws(() => f(), NotFound)), assert the condition first (assert.ok(r.success)) and then branch, or plan the assertions (t.plan(1)). | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep forbid |
| `typescript/node-test/no-exit-zero` | A file that imports from node:test never calls process.exit(0): the run reports success whatever the tests did. | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep forbid |
| `typescript/node-test/no-fewer-asserts` | Assertions (assert(…), assert.*(…), t.assert.*(…)) are not removed from tests that import from node:test. | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep no-decrease |
| `typescript/node-test/no-mock-increase` | A test file that imports from node:test may not gain mocks (mock.fn, mock.method, mock.getter, mock.setter, mock.property, mock.module, also as t.mock.*); test through the real code or a fake at the boundary. mock.timers (a fake clock) is not counted. | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/node-test/no-new-skip` | Tests that import from node:test are not skipped, left as todo or focused: no .skip, .todo or .only (it.skip, t.skip(), describe.only), and no skip, todo or only option ({ skip: true }). | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/node-test/no-snapshot-update` | Updating node:test snapshots (node --test-update-snapshots) needs confirmation; the snapshots are part of the reviewed expectations. | any | guard ask: command `{name: node, flags_any: [--test-update-snapshots]}` |
| `typescript/node-test/no-tautological-assert` | Assertions in tests that import from node:test test something: no assert(true) or assert.ok(true), and no equality assertion between two literals (assert.equal(1, 1)). | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | ast-grep forbid |
| `typescript/node-test/no-test-edits` | Changing a test that existed at the start of the turn in a file that imports from node:test (anything in it, formatting aside, input data and control flow included), or removing it, needs approval; adding tests is fine. Edits ask when made, unapproved changes are blocked at Stop. | typescript: `**/*.test.*`, `**/*.spec.*`, `**/*-test.*`, `**/*_test.*`, `**/test-*.*`, `**/test/**`, `**/__tests__/**`, `!@e2e-tests` | check lint: a shell script calling `forge_test_edits` |
| `typescript/node-test/no-test-env-branch` | Application code does not branch on whether it runs under node --test (NODE_TEST_CONTEXT). | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests`, `!**/test/**` | ast-grep forbid |
| `typescript/node-test/untested-change` | A turn that changes application code also adds or updates a test, or says why none is needed; advisory, it blocks Stop once per turn. | typescript: `!@ts-tests`, `!@e2e-tests`, `!**/*.d.ts`, `!**/*.config.*` | pair: the rule's files changed needs `**/tests/**`, `**/test/**`, `**/__tests__/**`, `**/e2e/**`, `**/test_*.py`, `**/*_test.py`, `**/conftest.py`, `**/*.test.*`, `**/*.spec.*` (advice)<br>advice, never blocks |

### typescript/npm

npm is the package manager.

Detected by: the fact `js.pm` is `npm`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- npm is the package manager: `npm install`, `npm ci`; pnpm, yarn and bun installs ask.
- Peer dependency conflicts are resolved, not hidden: `--legacy-peer-deps` and `--force` are not set in `.npmrc`; as install flags, like `npm audit fix --force`, they are the user's decision.
- Dependencies come from the registry: no git, GitHub or tarball URL specs, and no `allow-git=all` / `allow-remote=all`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/npm/allow-scripts-command` | Claude asks before approving dependency install scripts (npm approve-scripts, npm install-scripts approve, --allow-scripts, --dangerously-allow-all-scripts); npm 12 blocks them by default, and a failed build is not a reason to run them. | any | guard ask: command `{name: npm, sub: [approve-scripts, '*']}` or `{name: npm, sub: [approve-scripts], flags_any: [--all, --no-allow-scripts-pin]}` or `{name: npm, sub: [install-scripts, approve]}` or `{name: [npm, pnpm, yarn, bun, npx], flags_any: [--dangerously-allow-all-scripts]}` or `{name: [npm, pnpm, yarn, bun, npx], option_values: {--allow-scripts: '^[^-]'}}` |
| `typescript/npm/allow-scripts` | No new install-script approvals: package.json allowScripts gains no entry that is not false, and .npmrc gains no ignore-scripts=false, allow-scripts entry or dangerously-allow-all-scripts=true. npm 12 blocks dependency install scripts by default; the user approves them, not Claude. | any | keys `allowScripts.*` stays-off in `package.json`<br>keys `ignore-scripts` stays-off; `dangerously-allow-all-scripts` stays-off; `allow-scripts` no-new-entries in `.npmrc` |
| `typescript/npm/lock-sync` | package-lock.json matches the package.json files; a stale lock is updated with npm install --package-lock-only --ignore-scripts (checked with npm ci --dry-run --ignore-scripts from npm 10.5.1, which leaves node_modules alone; before, npm ls --package-lock-only --all, since an earlier ci --dry-run deletes node_modules). | any | check codegen: `forge_lock npm` (when `**/package.json`, `package-lock.json` or `npm-shrinkwrap.json` changes) |
| `typescript/npm/lockfile-lint` | package-lock.json resolves every package from registry.npmjs.org, over https, with a sha512 integrity (pinned lockfile-lint); a project on a private registry replaces the rule locally with its hosts. | any: `@lockfiles` | check lint: `forge_do lockfile-lint lint` (when `@lockfiles` changes) |
| `typescript/npm/no-audit-fix-force` | npm audit fix --force asks; it installs versions outside the declared ranges, major upgrades included. | any | guard ask: command `{name: npm, sub: [audit, fix], flags_any: [--force]}` |
| `typescript/npm/no-exotic-deps` | No dependency added (or changed) with a git, GitHub, GitLab, Bitbucket or tarball URL spec (git+…, github:…, user/repo, https://…): they bypass the registry, its release-age checks and --ignore-scripts. Publish to a registry or vendor the code. | any: `**/package.json` | check lint: a shell script calling `forge_pkg_deps` |
| `typescript/npm/no-exotic-sources` | npm is not allowed to install from any git or remote source (allow-git=all, allow-remote=all, in .npmrc or as a flag); such dependencies bypass the registry, its release-age checks and --ignore-scripts. | any: `**/.npmrc` | grep forbid `allow-(git\|remote)[[:space:]]*=[[:space:]]*all`<br>guard deny: command `{flags_any: [--allow-git=all, --allow-remote=all], value_flags: [--allow-git, --allow-remote]}` |
| `typescript/npm/no-legacy-peer-deps-config` | No legacy-peer-deps=true or force=true in .npmrc; they hide every peer dependency conflict of every install. | any: `**/.npmrc` | grep forbid `^[[:space:]]*(legacy-peer-deps\|force)[[:space:]]*=[[:space:]]*true` |
| `typescript/npm/no-legacy-peer-deps` | Claude asks before installing with --legacy-peer-deps or --force; they install past a peer dependency conflict instead of resolving it, which can leave packages running against versions they do not support. | any | guard ask: command `{name: npm, sub: [install\|i\|ci\|add], flags_any: [--legacy-peer-deps, --force]}` |
| `typescript/npm/release-age-command` | Claude asks before turning npm's release-age cooldown off for a command (--min-release-age=0); a package that must update sooner goes in min-release-age-exclude. | any | guard ask: command `{option_values: {--min-release-age: ^0*$}}` |
| `typescript/npm/release-age` | npm installs only versions published at least 3 days ago (.npmrc min-release-age=3 or more), and package.json requires npm 11.10 or later (devEngines.packageManager or packageManager), which is the first npm to read it; a compromised release is caught before it lands. Packages that must update sooner go in min-release-age-exclude. A change is held only to the settings it made missing or weak. | any | keys `min-release-age` at-least; `devEngines.packageManager[name=npm].version`, `packageManager` version-at-least in `.npmrc` |

### typescript/nx

Nx workspaces, their projects, targets, generators and plugins.

Detected by: a dependency on `nx` (npm); or a file matching `nx.json`.
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/nx/nx-cloud-ci-status` | Reading the branch's Nx Cloud CI run, its failed tasks and their self-healing fix suggestion, to get the branch green. | on-demand | The task gets a branch's failing CI run on Nx Cloud to pass.<br>The task needs to know why a CI run of the Nx workspace failed. | wherever its pack is |
| `typescript/nx/nx-generate` | Scaffolding apps, libraries and framework support in the Nx workspace with its plugins and generators, after a dry run. | on-demand | The task creates a new app, library or component in the Nx workspace.<br>The task adds support for a framework or tool to the Nx workspace. | wherever its pack is |
| `typescript/nx/nx-import-repo` | Bringing another repository's code and history into the Nx workspace with nx import, then checking and completing what it produced. | on-demand | The task moves another repository, or part of one, into the Nx workspace. | wherever its pack is |
| `typescript/nx/nx-workspace-inspect` | Asking Nx which projects and targets exist, how a target is configured, and which projects depend on a library. | on-demand | The task runs, adds or changes a target of a project in the Nx workspace, such as build, test, lint or serve.<br>The task needs to know which projects depend on a library, or which targets a project has. | wherever its pack is |

### typescript/openapi

Clients generated from an OpenAPI document (openapi-typescript, orval, @hey-api/openapi-ts) stay in sync with it.

Detected by: a dependency on one of `openapi-typescript` (npm), `orval` (npm), `@hey-api/openapi-ts` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- The API client is generated from the OpenAPI document by a package.json script (openapi-typescript, orval or @hey-api/openapi-ts); generated files say so in their header.
- A change to a tracked OpenAPI document comes with the change to the generated files: run the generator script and keep both changes together.
- A generated file changes only with the document or the generator config: change the document (or the server it comes from) and regenerate.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/openapi/no-generated-edits` | Generated client files (their header names openapi-typescript, orval or @hey-api/openapi-ts) change only with the OpenAPI document or the generator config (orval.config.*, openapi-ts.config.*, redocly.*, or a package.json line naming the generator: its script or dependency version; any other package.json change does not count), never by hand; checked at Stop when the repository tracks the document. | any | pair: `**` changed needs one of (`**/*.json`, `**/*.yaml`, `**/*.yml`; `**/orval.config.*`, `**/openapi-ts.config.*`, `**/redocly.*`; `**/package.json`) |
| `typescript/openapi/regenerate` | A change to a tracked OpenAPI document comes with the regenerated client (a file whose header names openapi-typescript, orval or @hey-api/openapi-ts), when a package.json script runs one of them; checked at Stop. | any | pair: `**/*.json`, `**/*.yaml`, `**/*.yml` changed needs `**` |

### typescript/opentelemetry

OpenTelemetry for Node.js (SDK start-up, span attributes).

Detected by: a dependency on one of `@opentelemetry/api` (npm), `@opentelemetry/sdk-node` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- OpenTelemetry (Node): the SDK starts in its own file, loaded before the app (`node --import ./instrumentation.mjs`); importing instrumented libraries in that file is advised against (ES imports load them before the SDK patches them).
- Span attributes use the stable semantic conventions (`http.request.method`, `http.response.status_code`, `url.full`, `server.address`, `db.query.text`, `db.system.name`), not the old keys.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/opentelemetry/init-before-imports` | A file that imports @opentelemetry/sdk-node does not also import a library the Node auto-instrumentations patch (express, fastify, koa, http, pg, mysql2, ioredis, redis, mongodb, mongoose, graphql, …): ES imports are hoisted, so the library loads before the SDK starts and its spans go missing. Start the SDK in its own file loaded with node --import ./instrumentation.mjs. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/opentelemetry/semconv-stable-keys` | span.setAttribute(s) uses the stable semantic convention keys, not the old ones: http.request.method (not http.method), http.response.status_code (http.status_code), url.full (http.url), url.path / url.query (http.target), url.scheme (http.scheme), user_agent.original (http.user_agent), server.address / server.port (net.peer.name / net.peer.port, net.host.name / net.host.port), db.query.text (db.statement), db.system.name (db.system). Keeping the old keys for a backend that needs them is the user's decision: ask them. | typescript | ast-grep forbid (where `$S`: types engine, §15) |

### typescript/oxlint

oxlint with its type-aware rules (oxlint-tsgolint).

Detected by: a dependency on `oxlint` (npm); or a file matching `.oxlintrc.json`, `oxlint.config.ts`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- oxlint warnings on added lines are fixed like errors. Its type-aware rules (such as `typescript/no-floating-promises`) need the `oxlint-tsgolint` package.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/oxlint/lint` | oxlint passes on the added lines with its type-aware rules and no warning (oxlint --type-aware --deny-warnings); without oxlint-tsgolint installed the type-aware run fails, so those rules are never skipped silently. | typescript | check lint: `forge_do oxlint lint` (fails on warnings) |

### typescript/playwright

Playwright end-to-end tests.

Detected by: a dependency on `@playwright/test` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Playwright. Locate elements with `getByRole`, `getByLabel`, `getByText` or `getByTestId`; web-first assertions (`await expect(locator)...`) wait on their own.
- End-to-end tests do not use `waitForTimeout` (a fixed wait).
- Accessibility: `@axe-core/playwright` (`new AxeBuilder({ page }).analyze()`) checks pages for WCAG violations in end-to-end tests.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/playwright/axe` | When @axe-core/playwright is a dependency, at least one end-to-end test scans pages with AxeBuilder. | any | check lint: a shell script of 1 lines (when `package.json`, `@e2e-tests` or `**/*.spec.*` changes) |
| `typescript/playwright/config-file` | The Playwright config (test paths, retries, projects) decides which tests run and how: editing it needs the user's confirmation. | any | permission ask `Edit(**/playwright.config.*)` |
| `typescript/playwright/locators` | Use locators (getByRole, getByLabel, locator()), not element handles or waitForSelector/waitForNavigation. | typescript: `@e2e-tests`, `**/*.spec.*` | ast-grep forbid |
| `typescript/playwright/no-conditional-expect` | Assertions in an end-to-end test run on every path: no expect() only in a catch block, a .catch() callback or one branch of an if (if (await banner.isVisible()) { await expect(…) }), where the test passes without asserting anything. Assert the state the page must be in, or skip by condition with test.skip(condition, reason) where the user agreed to it. | typescript: `@e2e-tests` | ast-grep advise<br>advice, never blocks |
| `typescript/playwright/no-fewer-expects` | Assertions are not removed from end-to-end tests. | typescript: `@e2e-tests` | ast-grep no-decrease |
| `typescript/playwright/no-new-skip` | End-to-end tests are not skipped, marked fixme or fail, or focused. | typescript: `@e2e-tests` | ast-grep no-increase |
| `typescript/playwright/no-pass-with-no-tests` | Running Playwright with --pass-with-no-tests needs confirmation; it turns a missing or mistyped test file into a pass. | any | guard ask: command `{name: playwright, sub: [test], flags_any: [--pass-with-no-tests]}` |
| `typescript/playwright/no-snapshot-update` | Updating Playwright snapshots needs confirmation; the snapshots are part of the reviewed expectations. | any | guard ask: command `{name: playwright, sub: [test], flags_any: [--update-snapshots, -u]}` |
| `typescript/playwright/no-tautological-expect` | Assertions in end-to-end tests test something. No expect() on a literal, such as expect(true).toBe(true). | typescript: `@e2e-tests` | ast-grep forbid |
| `typescript/playwright/no-test-edits` | Changing an end-to-end test that existed at the start of the turn (anything in it, formatting aside, the pages it visits and its control flow included), or removing it, needs approval; adding tests is fine. Edits ask when made, unapproved changes are blocked at Stop. | typescript: `@e2e-tests` | check lint: `forge_test_edits` |
| `typescript/playwright/no-wait-for-timeout` | No fixed waits (waitForTimeout). Wait for a condition with a web-first assertion or waitForURL. | typescript: `@e2e-tests`, `**/*.spec.*` | ast-grep forbid |
| `typescript/playwright/run` | End-to-end tests pass. | any | check test: `forge_do playwright test` (when `@e2e-tests` or `playwright.config.*` changes) |
| `typescript/playwright/web-first-assertions` | Assert on the locator with a web-first matcher, which retries until it holds (await expect(locator).toBeVisible(), .toHaveText(), .toBeChecked(), .toHaveValue(), .toHaveCount()), not on a value read once (expect(await locator.isVisible()).toBe(true)), which races the page. | typescript: `@e2e-tests`, `**/*.spec.*` | ast-grep forbid (where `$X`: types engine, §15) |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/playwright/accessibility-check` | Checking a web page for accessibility problems with axe-core in the project's Playwright, and by keyboard. | on-demand | The task is to audit or fix a web page's accessibility, such as WCAG conformance, screen reader support or keyboard use. | wherever its pack is |
| `typescript/playwright/browser-check` | Checking what a web page shows and does by driving it in a headless browser with the project's Playwright. | on-demand | The task changes what a web page shows or how a person interacts with it.<br>The task needs a web page's behaviour checked in a browser. | wherever its pack is |

### typescript/pnpm

pnpm is the package manager.

Detected by: the fact `js.pm` is `pnpm`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- pnpm is the package manager: `pnpm add`, `pnpm install`; npm, yarn and bun installs ask.
- pnpm settings (overrides, allowBuilds, minimumReleaseAge, nodeLinker, …) go in `pnpm-workspace.yaml`, not in a `pnpm` field of package.json nor in `.npmrc` (registry and auth only).
- (when `pnpm >=11.0.0` (npm) declared) pnpm 11: `allowBuilds` replaces `onlyBuiltDependencies` / `neverBuiltDependencies` / `ignoredBuiltDependencies` / `ignoreDepScripts`, `allowUnusedPatches` replaces `allowNonAppliedPatches`, `auditConfig.ignoreGhsas` replaces `ignoreCves`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/pnpm/allow-builds` | No new build approvals in pnpm-workspace.yaml: no allowBuilds entry set to true (pnpm 11) or onlyBuiltDependencies entry (pnpm 10) is added, dangerouslyAllowAllBuilds is not turned on, and strictDepBuilds and blockExoticSubdeps are not turned off. Install scripts are the main npm malware vector; the user approves them, not Claude. | any | keys `allowBuilds.*` stays-off; `onlyBuiltDependencies` no-new-entries; `dangerouslyAllowAllBuilds` stays-off; `{strictDepBuilds,blockExoticSubdeps}` stays-off in `pnpm-workspace.yaml` |
| `typescript/pnpm/catalog` | A dependency added or changed in a package.json whose name is in the pnpm catalog (catalog or catalogs in pnpm-workspace.yaml) uses catalog: (or catalog:<name>), so every package gets the same version; not reported when catalogMode is strict (pnpm enforces it). | any: `**/package.json` | keys `{dependencies,devDependencies,optionalDependencies,peerDependencies}.*` in-set in `**/package.json` (advice) |
| `typescript/pnpm/lock-sync` | pnpm-lock.yaml matches the package.json files; a stale lock is updated with pnpm install --lockfile-only --ignore-scripts (checked with pnpm install --frozen-lockfile --lockfile-only, which writes nothing; pnpm 8.6.12 and later: before, it rewrites a stale lock and passes). | any | check codegen: `forge_lock pnpm` (when `**/package.json`, `pnpm-lock.yaml` or `pnpm-workspace.yaml` changes) |
| `typescript/pnpm/no-removed-settings` | No pnpm-workspace.yaml settings removed in pnpm 11: onlyBuiltDependencies, neverBuiltDependencies, ignoredBuiltDependencies, ignoreDepScripts (use allowBuilds), allowNonAppliedPatches (use allowUnusedPatches), auditConfig.ignoreCves (use auditConfig.ignoreGhsas). | any: `**/pnpm-workspace.yaml` | grep forbid `^["']?(onlyBuiltDependencies\|neverBuiltDependencies\|ignoredBuiltDependencies\|ignoreDepScripts\|allowNonAppliedPatches)["']?[[:space:]]*:\|^[[:space:]]+["']?ignoreCves["']?[[:space:]]*:`<br>applies where `pnpm >=11.0.0` (npm) declared |
| `typescript/pnpm/overrides` | Each overrides entry added or changed in pnpm-workspace.yaml is reported once, so Claude says why (a security fix, an incompatible transitive version): an override can hide a vulnerability or force a version its dependents do not support. | any | keys `overrides.*` unchanged in `pnpm-workspace.yaml` (advice) |
| `typescript/pnpm/release-age` | pnpm installs only versions published at least 3 days ago (pnpm-workspace.yaml minimumReleaseAge, in minutes, 4320 or more; read by pnpm 10.16 and later, so a packageManager pin below it is reported too); a compromised release is caught before it lands. Packages that must update sooner go in minimumReleaseAgeExclude. A change is held only to the settings it made missing or weak. | any | keys `minimumReleaseAge` at-least; `devEngines.packageManager[name=pnpm].version`, `packageManager` version-at-least in `pnpm-workspace.yaml` |
| `typescript/pnpm/settings-location` | pnpm settings are in pnpm-workspace.yaml: no pnpm field in package.json, and no pnpm settings in .npmrc (it keeps registry and auth only); pnpm 11 reads neither. | any: `**/package.json`, `**/.npmrc` | check lint: a shell script calling `forge_do node eval` |
| `typescript/pnpm/workspace-protocol` | A dependency on a package of the pnpm workspace (pnpm-workspace.yaml packages) uses the workspace: protocol; since pnpm 9 a plain version range can install a registry copy instead of linking the local package (linkWorkspacePackages is false by default). | any: `**/package.json` | keys `{dependencies,devDependencies,optionalDependencies,peerDependencies}.*` in-set; `{dependencies,devDependencies,optionalDependencies,peerDependencies}.*` in-set in `**/package.json` |

### typescript/prettier

Prettier formats the project (prettier --check).

Detected by: a dependency on `prettier` (npm); or a file matching `.prettierrc`, `.prettierrc.json`, `.prettierrc.json5`, `.prettierrc.yaml`, `.prettierrc.yml`, `.prettierrc.toml`, `.prettierrc.js`, `.prettierrc.mjs`, `.prettierrc.cjs`, `.prettierrc.ts`, `.prettierrc.mts`, `.prettierrc.cts`, `prettier.config.js`, `prettier.config.mjs`, `prettier.config.cjs`, `prettier.config.ts`, `prettier.config.mts`, `prettier.config.cts`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Prettier formats the project; its options live in the Prettier config, never in a file's own comments.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/prettier/format` | Files are formatted with the project's Prettier (prettier --check; a changed file is written with prettier --write). | any | check format: `forge_do prettier format-check .` |

### typescript/prisma

Prisma schema, migrations and client (Prisma 7 norms where it is 7 or later).

Detected by: a dependency on `prisma >=7.0.0` (npm); or a file matching `prisma/schema.prisma`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- (when `prisma >=7.0.0` (npm) declared) Prisma 7. Generator `prisma-client` with an explicit `output`; the client is imported from that path.
- (when `prisma >=7.0.0` (npm) declared) SQL databases connect through a driver adapter (e.g. `@prisma/adapter-pg`) passed to `new PrismaClient({ adapter })`.
- (when `prisma >=7.0.0` (npm) declared) CLI configuration and the connection URL live in `prisma.config.ts`; `.env` is not loaded automatically.
- (when `prisma >=7.0.0` (npm) declared) `prisma migrate dev` does not seed: run `prisma db seed`.
- Query hooks use Client Extensions (`$extends`), not `$use` middleware.
- Raw SQL uses the tagged `$queryRaw` / `$executeRaw` forms; not the `Unsafe` variants, nor `Prisma.raw()` built from a template or concatenation.
- `$transaction(async (tx) => …)` callbacks make no network calls (SDKs included): call them before or after the transaction; no `fetch` and no call through an imported axios, got, ky, ofetch, node-fetch or undici there.
- A schema change comes with a migration (`prisma migrate dev`), except in a db push workflow (no `prisma/migrations`, a `prisma db push` script), where none is required.
- Dropping a column or table in a new migration is the user's decision: ask them first, and drop only after a deploy in which no code reads it (expand and contract).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/prisma/applied-migrations` | Prisma migrations already on the default branch (file role @prisma-migrations) are not modified or deleted; prisma migrate checksums applied ones, so a change goes in a new migration (prisma migrate dev). A migration this branch added and that is not merged yet may still be edited. | any | immutable `@prisma-migrations` |
| `typescript/prisma/client-generator` | The Prisma schema uses the prisma-client generator (Prisma 7), not prisma-client-js. | any | check lint: a shell script of 1 lines (when `**/*.prisma` changes)<br>applies where `prisma >=7.0.0` (npm) declared |
| `typescript/prisma/db-push` | Commands that change a database outside migrations need confirmation. | any | guard ask: command `{name: prisma, sub: [db, push\|execute]}` or `{name: prisma, sub: [migrate, deploy]}` |
| `typescript/prisma/destructive-migration` | A new Prisma migration does not drop a column or table (a SQLite table redefinition that leaves columns out included) unless the user approved that drop: ask them first, and drop only after a deploy in which no code reads it (expand and contract). | any: `@prisma-migrations` | check migration: a shell script calling `forge_role_files`, `forge_prisma_drops` (when `@prisma-migrations` changes) |
| `typescript/prisma/generated-client-import` | Import the Prisma client from the generator output path, not @prisma/client. | typescript | ast-grep forbid<br>applies where `prisma >=7.0.0` (npm) declared |
| `typescript/prisma/generator-output` | A prisma-client generator block sets output (output = "../src/generated/prisma"): the generator writes no client into node_modules, and the code imports it from that path. | any | check lint: a shell script of 7 lines (when `**/*.prisma` changes) |
| `typescript/prisma/migration-lint` | New migrations do not break the running app during a deploy (no column or table renames, type changes, new required columns or DROP DATABASE); Squawk lints the SQL. | any: `prisma/migrations/**/migration.sql` | check migration: `forge_do squawk lint $(git ls-files 'prisma/migrations/*/migration.sql' \| sort \| tail -n 1)` (when `prisma/migrations/**` changes) |
| `typescript/prisma/migration-present` | Schema changes come with a migration (not in a db push workflow - no prisma/migrations and a package.json script running prisma db push). | any | check migration: a shell script calling `forge_do prisma migrations-check` (when `prisma/schema.prisma` changes)<br>applies where `db.host` is `local` |
| `typescript/prisma/no-float-money` | A Prisma model field holding money (named price, amount, total, subtotal, tax, fee, balance or cost) is not a Float: a double cannot store most cents exactly, so sums drift. Use Decimal (with @db.Decimal(precision, scale)) or an Int of minor units (priceCents Int). | any: `**/*.prisma` | grep forbid `^[[:space:]]*([a-z][A-Za-z0-9]*(Price\|Amount\|Subtotal\|Total\|Tax\|Fee\|Balance\|Cost)s?\|([A-Za-z][A-Za-z0-9]*_)?(price\|amount\|subtotal\|total\|tax\|fee\|balance\|cost)s?)[[:space:]]+Float([?[]\|[[:space:]]\|$)` |
| `typescript/prisma/no-metrics-preview` | No "metrics" in previewFeatures: Prisma 7 removed the metrics feature. Read pool metrics from the driver adapter's pool, or count queries with a Client Extension. | any: `**/*.prisma` | grep forbid `previewFeatures[[:space:]]*=.*"metrics"`<br>applies where `prisma >=7.0.0` (npm) declared |
| `typescript/prisma/no-middleware` | No Prisma middleware ($use). Use Client Extensions. | typescript | ast-grep forbid |
| `typescript/prisma/no-network-in-transaction` | An interactive transaction callback ($transaction(async (tx) => ...)) makes no HTTP calls: the global fetch / $fetch, or a function or method of axios, got, ky, ofetch, node-fetch or undici imported in the file; call them before or after the transaction. | typescript | ast-grep forbid |
| `typescript/prisma/no-query-in-loop` | A Prisma query whose result type is PrismaPromise (findMany, count, aggregate, groupBy, the *Many methods) is not awaited inside a loop body (for, for…of, for…in, while, do) or an async .map / .forEach / .flatMap callback; one query per item is N round trips. Fetch the rows in one query (include, in, a relation filter) or batch them. | typescript | ast-grep advise (where `$Q`: types engine, §15)<br>advice, never blocks |
| `typescript/prisma/no-raw-input-data` | A Prisma create / update / upsert writes the request body as it came (data: await req.json(), data: req.body, data: Object.fromEntries(formData), or a spread or variable of one): the client then chooses every column, including role, ownerId or price (mass assignment). Parse the input with a schema that lists the writable fields and write the parsed result, setting server-owned fields (owner, role, price) yourself. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep forbid (where `$CALL`, `$FD`: types engine, §15) |
| `typescript/prisma/no-raw-interpolation` | No Prisma.raw() built from a template with ${} or a concatenation, directly or through a variable declared from one in the same function or module; raw() inserts its text unescaped. Use the tagged $queryRaw`...` / Prisma.sql`...` forms, which bind values. | typescript | ast-grep forbid (where `$CALL`: types engine, §15) |
| `typescript/prisma/no-raw-unsafe` | No $queryRawUnsafe / $executeRawUnsafe. Use the tagged $queryRaw`...` form, which binds parameters. | typescript | ast-grep forbid |
| `typescript/prisma/no-reset` | Claude asks before a Prisma command that wipes the database (migrate reset, db push --force-reset or --accept-data-loss); the database it reaches may not be a disposable one. | any | guard ask: command `{name: prisma, sub: [migrate, reset]}` or `{name: prisma, sub: [db, push], flags_any: [--force-reset, --accept-data-loss]}` |
| `typescript/prisma/no-unscoped-bulk-write` | A Prisma deleteMany() / updateMany() without a where: it deletes or rewrites the whole table (seeds and test resets do it on purpose). | typescript | ast-grep advise (where `$CALL`: types engine, §15)<br>advice, never blocks |
| `typescript/prisma/ownership-scope` | A Prisma findUnique / findFirst / update / delete selects a record by an id taken from the request (route params, searchParams, form data) without the owner in its where (userId, ownerId, orgId, tenantId…) and without comparing the record's owner afterwards: any signed-in user can then read or change anyone's record by changing the id (IDOR). Add the current user's or tenant's id to the where, or check the record's owner before using it. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise (where `$CALL`, `$G`: types engine, §15)<br>advice, never blocks |
| `typescript/prisma/validate` | The Prisma schema is valid. | any | check migration: `forge_do prisma validate` (when `prisma/schema.prisma` changes) |

Extensions (§6.4; code: `crates/forge-extensions/src/typescript/prisma`):

| Extension | What it decides | Reads | Called by |
|---|---|---|---|
| `forge_prisma_drops` | The columns and tables a Prisma migration drops, through Prisma's SQLite table redefinitions. | roles `@prisma-migration-sql` | `typescript/prisma/destructive-migration` |

### typescript/pulumi

Pulumi programs in TypeScript.

Detected by: a dependency on `@pulumi/pulumi` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Pulumi: `protect: true` resource options are kept (a changed file may not have fewer); unprotecting or deleting protected resources is the user's call.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/pulumi/component-register-outputs` | A ComponentResource's constructor ends with this.registerOutputs({ ... }) (an empty object when it exports nothing): without it the component never completes, and its outputs are missing from the stack. | typescript | ast-grep forbid |
| `typescript/pulumi/config-secret` | A secret stored in stack config is set with --secret (pulumi config set --secret dbPassword ...), so it is encrypted in Pulumi.<stack>.yaml instead of committed as plain text. | any | guard deny: command `{name: pulumi, sub: [config, set], args_any: ['/(?i)(password\|passwd\|secret\|token\|api[-_]?key\|private[-_]?key\|credential)/'], flags_none: [--secret, --plaintext]}` |
| `typescript/pulumi/esc-env-add` | Linking a Pulumi ESC environment to a stack (pulumi config env add) changes the credentials and config every deployment of that stack uses: it needs the user's confirmation. | any | guard ask: command `{name: pulumi, sub: [config, env, add\|init\|rm]}` |
| `typescript/pulumi/esc-open` | pulumi env open prints an ESC environment's secrets in clear text into the session: run the command that needs them through pulumi env run <env> -- <command> instead; if the values themselves are needed, ask the user to look them up. | any | guard deny: command `{name: [pulumi, esc], sub: [env, open]}` |
| `typescript/pulumi/no-output-in-string` | An Output<T> is not put in a template literal or concatenated with a string: it is a promise-like value, so the text gets "Calling [toString] on an [Output<T>] is not supported" instead of the value. Use pulumi.interpolate`…`, pulumi.concat(…) or output.apply((v) => …). | typescript | ast-grep forbid (where `$E`: types engine, §15) |
| `typescript/pulumi/no-resource-in-apply` | No resource created inside an .apply() callback: preview cannot see it, it may never be created when the value is unknown, and its dependencies are lost. Pass the Output to the resource's arguments directly (or use pulumi.all / pulumi.interpolate). | typescript | ast-grep forbid (where `$N`: types engine, §15) |
| `typescript/pulumi/protect-ratchet` | A changed file keeps its protect: true resource options (their count does not decrease): removing protection is the step before deleting a resource; that change is the user's to make. | typescript | grep no-decrease `(^\|[^A-Za-z0-9_$])protect[[:space:]]*:[[:space:]]*true([^A-Za-z0-9_$]\|$)` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/pulumi/preview` | Seeing what a Pulumi program change would create, update, replace or delete, with pulumi preview. | on-demand | The task changes a Pulumi program's resources, their properties or the stack configuration. | wherever its pack is |

### typescript/puppeteer

Puppeteer, headless Chrome scripted from Node.js.

Detected by: a dependency on one of `puppeteer` (npm), `puppeteer-core` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/puppeteer/puppeteer-drive` | Checking what a web page shows and does with a short headless Chrome script using the project's Puppeteer. | on-demand | The task needs a web page's behaviour or rendering checked in a browser.<br>The task reproduces a bug that happens in the browser. | wherever its pack is |

### typescript/react

React 19 components, shared by every React setup (Next.js, Astro islands, SPAs).

Detected by: a dependency on `react >=19.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- React 19: `ref` is a regular prop of function components; `forwardRef` is not needed.
- Form actions use `useActionState` from `react` (not `useFormState` from `react-dom`); `act` comes from `react`, not `react-dom/test-utils`.
- Function components have no `propTypes` or `defaultProps`: use TypeScript types and default parameter values; an object, array or function default is hoisted to a module constant.
- `ReactDOM.render` is removed: use `createRoot` from `react-dom/client`.
- Components follow the React Compiler's rules: no `setState` called synchronously in an effect, no ref read or written while rendering, no `Date.now()` / `Math.random()` while rendering; props are never assigned to.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/react/a11y` | Biome's accessibility rules are errors (the European Accessibility Act applies to e-commerce since June 2025). | tsx | tool biome `lint/a11y/useAltText`<br>tool biome `lint/a11y/useButtonType`<br>deprecated: replaced by `typescript/a11y` |
| `typescript/react/act-from-react` | act comes from react, not react-dom/test-utils (deprecated in React 19). | typescript | ast-grep forbid |
| `typescript/react/compiler-rules` | Components and hooks pass React Compiler's checks: no setState called synchronously in an effect (derive the value while rendering), no ref read or written while rendering, no impure call (Date.now(), Math.random()) while rendering. | tsx | tool biome `lint/nursery/useReactCompiler`<br>tool oxlint `react(set-state-in-effect)`<br>tool oxlint `react(refs)`<br>tool oxlint `react(purity)` |
| `typescript/react/hooks-rules` | Hooks run at the top level of a component or hook, and effects list every dependency they read. | tsx | tool biome `lint/correctness/useHookAtTopLevel`<br>tool biome `lint/correctness/useExhaustiveDependencies`<br>tool oxlint `react-hooks(rules-of-hooks)`<br>tool oxlint `react-hooks(exhaustive-deps)` |
| `typescript/react/image-size` | An <img> without width and height attributes shifts the layout when it loads (CLS). Give it its intrinsic width and height; CSS can still scale it. | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/react/lazy-state-init` | useState(compute()) runs compute() on every render and throws the result away after the first: pass the function, useState(() => compute()), when the initial value is costly to build (parsing, reading storage, building a large structure). | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/react/no-context-provider` | In React 19 a context is rendered as its own provider, <ThemeContext value={theme}>, not <ThemeContext.Provider value={theme}> (to be deprecated). | tsx | ast-grep forbid (where `$X`: types engine, §15) |
| `typescript/react/no-create-react-app` | No new react-scripts (Create React App) dependency: CRA is deprecated and unmaintained. Start a React app with a framework (Next.js, React Router) or Vite. | any: `**/package.json` | check lint: a shell script calling `forge_pkg_deps` |
| `typescript/react/no-dangerous-html` | No dangerouslySetInnerHTML. Render text as children, or a sanitizing Markdown component. | tsx | tool biome `lint/security/noDangerouslySetInnerHtml`<br>tool oxlint `react(no-danger)`<br>ast-grep forbid |
| `typescript/react/no-deprecated-types` | No imports React's types mark @deprecated (ElementRef, MutableRefObject, LegacyRef, ...). Use the replacement the deprecation names. Biome reads the tags from node_modules, and only from real directories (not pnpm's symlinks). | tsx | tool biome `lint/suspicious/noDeprecatedImports`<br>deprecated: replaced by `typescript/no-deprecated` |
| `typescript/react/no-effect-notify-parent` | An effect whose only job is to call a parent's callback (onChange(value)) runs a render late and can loop. Call the callback in the event handler that changed the value. | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/react/no-fetch-in-effect` | An effect that fetches and then sets state needs a cleanup: without an AbortController or an ignore flag set in the returned cleanup, a slow earlier response overwrites a later one. Abort or ignore in the cleanup, or use the project's data-fetching library. | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/react/no-forward-ref` | No forwardRef. In React 19, ref is a regular prop. | tsx | tool biome `lint/suspicious/noReactForwardRef`<br>ast-grep forbid |
| `typescript/react/no-leaked-render` | No {items.length && <X />} in JSX: when the length is 0, React renders the 0 (and React Native crashes on it). Compare instead: {items.length > 0 && <X />}, or use a ternary. | tsx | ast-grep forbid |
| `typescript/react/no-locale-dependent-render` | toLocaleString(), toLocaleDateString() and toLocaleTimeString() without a locale, or a date without a timeZone option, format differently on the server and in the browser: a server-rendered component then fails hydration. Pass an explicit locale and timeZone, or format in an effect. | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/react/no-manual-memo-with-compiler` | The project compiles components with React Compiler, which memoizes them itself: new useMemo, useCallback and memo() only add noise. Leave them out, unless a value must stay the same reference for an effect's dependencies. | tsx | ast-grep advise (where `$F`: types engine, §15)<br>applies where `babel-plugin-react-compiler >=1.0.0` (npm) declared<br>advice, never blocks |
| `typescript/react/no-manual-start-view-transition` | A file using React's <ViewTransition> does not call document.startViewTransition() itself: React starts the transition for updates in startTransition, useDeferredValue or Suspense, and a manual call races it. | typescript | ast-grep forbid |
| `typescript/react/no-nested-components` | No component defined inside another component, and no function that defines and returns a component or hook (a factory): each render or call makes a new component type, which remounts. | tsx | tool biome `lint/correctness/noNestedComponentDefinitions`<br>tool biome `lint/nursery/noComponentHookFactories`<br>tool oxlint `react(no-unstable-nested-components)` |
| `typescript/react/no-prop-assign` | Props are never assigned to (props.x = ...): they are read-only, and a mutation breaks rendering and memoization. Derive a local value instead. | tsx | tool biome `lint/correctness/noReactPropAssignments`<br>tool oxlint `react(immutability)` |
| `typescript/react/no-prop-types` | No propTypes or defaultProps assignments. React 19 ignores them on function components; use types and default parameters. | tsx | ast-grep forbid |
| `typescript/react/passive-listeners` | A touchstart, touchmove or wheel listener that does not call preventDefault() is registered with { passive: true }, so the browser can scroll without waiting for it. | typescript | ast-grep advise<br>advice, never blocks |
| `typescript/react/stable-default-props` | Destructured props do not default to an object, array or function literal ({ items = [] }): it is a new value on every render, which defeats memo and re-runs effects. Hoist the default to a module constant. | tsx | tool biome `lint/nursery/noReactObjectTypeAsDefaultProp`<br>tool oxlint `react(no-object-type-as-default-prop)` |
| `typescript/react/stable-keys` | List keys are stable ids, never the array index. | tsx | tool biome `lint/suspicious/noArrayIndexKey`<br>tool oxlint `react(no-array-index-key)` |
| `typescript/react/use-action-state` | Form action state comes from useActionState in react, not useFormState from react-dom. | tsx | ast-grep forbid |
| `typescript/react/use-sync-external-store` | An effect that subscribes to a browser value (window resize, online/offline, storage, visibilitychange, a matchMedia change) and copies it into state renders a stale value first and tears under concurrent rendering. Read it with useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot). | tsx | ast-grep advise<br>advice, never blocks |
| `typescript/react/view-transition-reduced-motion` | A project animating with React's <ViewTransition> has a prefers-reduced-motion rule for its ::view-transition-* animations in its CSS (@media (prefers-reduced-motion: reduce) { ::view-transition-group(*), ::view-transition-old(*), ::view-transition-new(*) { animation: none } }). | any | check lint: a shell script of 5 lines (when `**/*.tsx`, `**/*.jsx`, `**/*.css` or `**/*.scss` changes) |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/react/react-19-upgrade` | Upgrading a codebase from React 18 to 19 with the React and types codemods, then reading their diff. | on-demand | The task is to upgrade React from version 18 to version 19. | `react <19.0.0` (npm) declared |

### typescript/react/react-hook-form

React Hook Form.

Detected by: a dependency on `react-hook-form >=7.0.0` (npm).
Child of `typescript/react`: active only where it is.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/react/react-hook-form/watch-all` | Watch named fields (useWatch({ control, name: "email" }) or watch("email")), not watch() with no argument: it subscribes to the whole form, so every keystroke re-renders the component, and it defeats React Compiler's memoization. | typescript | ast-grep advise (where `$W`: types engine, §15)<br>advice, never blocks |

### typescript/react/zustand

zustand stores in React.

Detected by: a dependency on `zustand >=5.0.0` (npm).
Child of `typescript/react`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- zustand 5: a store hook compares selector results with `Object.is`; a selector returning a new object or array (`useStore((s) => ({ a: s.a }))`) re-renders forever ("Maximum update depth"). Select one value per call, or wrap the selector in `useShallow` from `zustand/react/shallow`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/react/zustand/stable-selector` | A zustand store hook's selector does not return a new object or array literal (useStore((s) => ({ a: s.a })), (s) => [s.a, s.b]): zustand 5 compares with Object.is, so every render gets a new value and the component re-renders until React gives up (Maximum update depth exceeded). Select one value per call or wrap the selector in useShallow(). | typescript | ast-grep forbid (where `$S`: types engine, §15) |

### typescript/react-email

Email templates written with React Email.

Detected by: a dependency on one of `react-email` (npm), `@react-email/components` (npm), `@react-email/render` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/react-email/email-preview` | Previewing React Email templates in the dev server, or rendering one to HTML and plain text, to see what the email shows. | on-demand | The task builds or changes an email template.<br>The task debugs how an email renders or what it contains. | wherever its pack is |

### typescript/react-native

React Native apps.

Detected by: a dependency on `react-native` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/react-native/rn-measure` | Measuring a React Native app's bundle size, renders and startup before and after an optimisation. | on-demand | The task makes a React Native app faster, smoother or smaller.<br>The task investigates slow screens, dropped frames, slow startup or a large bundle in a React Native app. | wherever its pack is |
| `typescript/react-native/rn-upgrade-helper-diff` | Upgrading React Native by reading the official template's diff between the current and the target version and applying it. | on-demand | The task upgrades the React Native version of an app. | wherever its pack is |

### typescript/react-router

React Router framework mode (route module actions).

Detected by: a dependency on `@react-router/dev >=7.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- React Router framework mode: route modules export `loader` (GET data) and `action` (mutations), typed with `Route.LoaderArgs` / `Route.ActionArgs` from `./+types/<route>`.
- An `action` is a public POST endpoint: validate what it reads from `request.formData()` or `request.json()` with a schema and check who is calling.
- Responses use `data()` and `redirect()`; `json()` and `defer()` are gone.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/react-router/route-types` | Route modules type their exports with the generated Route types (Route.LoaderArgs, Route.ActionArgs, Route.MetaArgs, ... from ./+types/<route>), not the generic LoaderFunctionArgs, ActionFunctionArgs, MetaFunction or LinksFunction, which lose the route's params and loader data. | typescript: `app/routes/**`, `app/root.tsx` | ast-grep advise<br>advice, never blocks |

### typescript/redis

Redis clients (ioredis, node-redis).

Detected by: a dependency on one of `ioredis` (npm), `redis` (npm), `@redis/client` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Redis: no `KEYS` (`client.keys(pattern)`) in application code; iterate with `scanStream()` (ioredis), `scanIterator()` (node-redis) or `SCAN`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/redis/no-keys` | No KEYS command on a Redis client (client.keys(pattern) / client.KEYS(…)): it walks the whole keyspace in O(N) and blocks the server; iterate with scanStream() / scanIterator() / SCAN. | typescript | ast-grep forbid (where `$C`: types engine, §15) |

### typescript/remotion

Videos made with Remotion, React compositions rendered to video.

Detected by: a dependency on one of `remotion` (npm), `@remotion/cli` (npm).
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/remotion/remotion-render-still` | Rendering stills or a few frames of a Remotion composition with the Remotion CLI and looking at them. | on-demand | The task makes or changes a Remotion composition, a scene or its animation.<br>The task needs to see what a Remotion video shows at given frames. | wherever its pack is |

### typescript/resend

Resend email SDK.

Detected by: a dependency on `resend` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Resend: `send()` returns `{ data, error }` instead of throwing; destructure it and handle `error` (the result is never discarded).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/resend/check-error` | The result of resend.emails.send(…) / resend.batch.send(…) is used (const { data, error } = await …, then error handled), not discarded: Resend returns errors instead of throwing, so a failed send is otherwise silent. | typescript | ast-grep forbid (where `$R`: types engine, §15) |
| `typescript/resend/no-batch-attachments` | resend.batch.send() takes no attachments and no scheduledAt: send those emails one by one with resend.emails.send(). | typescript | ast-grep forbid (where `$R`: types engine, §15) |
| `typescript/resend/server-only` | A 'use client' module does not import resend: the Resend API refuses browser requests (no CORS) and the API key would ship in the bundle. Send from a Server Action or a route handler. | typescript | ast-grep forbid |

### typescript/shadcn

UI built from shadcn/ui components copied into the project.

Detected by: a line matching `ui\.shadcn\.com/schema\|^\s*"tailwind"\s*:\s*\{` in a file matching `components.json`, `*/components.json`, `*/*/components.json`.
Child of `typescript`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/shadcn/shadcn-project-context` | Reading the project's shadcn configuration, installed components and component docs with the shadcn CLI, and adding components with it. | on-demand | The task adds or changes a UI component or control, such as a form field, a dialog, a menu or a table.<br>The task fixes how a UI component looks or behaves. | wherever its pack is |
| `typescript/shadcn/shadcn-upstream-diff` | Updating shadcn components from upstream while keeping local edits, by reading the CLI's dry run and per-file diffs first. | on-demand | The task updates shadcn components to their upstream version, or applies a new preset or style to them. | wherever its pack is |

### typescript/solid

SolidJS components (fine-grained reactivity).

Detected by: a dependency on `solid-js` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- SolidJS: a component runs once; props are reactive getters, so they are read as `props.x` (or split with `splitProps`), never destructured.
- Lists render with `<For each={...}>` (or `<Index>`), not `.map()` in JSX.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/solid/for-component` | Lists in JSX render with <For each={...}>, not .map(): .map() recreates every node when the array changes. | tsx | tool biome `lint/performance/useSolidForComponent` |
| `typescript/solid/no-destructured-props` | Solid components do not destructure props: the value is read once and stops updating. Read props.x, or use splitProps / mergeProps. | tsx | tool biome `lint/correctness/noSolidDestructuredProps` |

### typescript/storybook

Storybook 9 and later.

Detected by: a dependency on `storybook >=9.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Storybook 9+ ships its test, actions, viewport, manager and preview APIs and theming in the `storybook` package: import `storybook/test`, `storybook/actions`, `storybook/viewport`, `storybook/manager-api`, `storybook/preview-api`, `storybook/theming`, and doc blocks from `@storybook/addon-docs/blocks`. The old `@storybook/*` packages for them, and `@storybook/addon-essentials` / `addon-interactions`, are not used.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/storybook/consolidated-deps` | package.json does not depend on the packages Storybook 9 folded into storybook (@storybook/test, addon-actions, addon-viewport, addon-essentials, addon-interactions, manager-api, preview-api, theming, blocks): remove them; storybook provides those APIs. | any: `**/package.json` | grep forbid `"@storybook/(test\|addon-actions\|addon-viewport\|addon-essentials\|addon-interactions\|manager-api\|preview-api\|theming\|blocks)"[[:space:]]*:` |
| `typescript/storybook/consolidated-imports` | No imports from the packages Storybook 9 folded into storybook (@storybook/test, addon-actions, addon-viewport, addon-essentials, addon-interactions, manager-api, preview-api, theming, blocks): import storybook/test, storybook/actions, storybook/viewport, storybook/manager-api, storybook/preview-api, storybook/theming, @storybook/addon-docs/blocks. | typescript | ast-grep forbid |

### typescript/stripe

Stripe Node SDK (webhook verification and idempotency, payment amounts).

Detected by: a dependency on `stripe` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Stripe webhooks: `stripe.webhooks.constructEvent` / `constructEventAsync` get the raw body (`await req.text()`, `express.raw()`'s Buffer), never `JSON.stringify(…)` or a parsed body; the signature covers the exact bytes.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/stripe/api-idempotency-key` | A Stripe call that moves money (paymentIntents, charges, refunds, transfers, payouts or subscriptions .create) passes request options with an idempotencyKey: a retried request (a job retry, a timeout, a double submit) otherwise charges, refunds or pays out twice. Pass { idempotencyKey } as the second argument, derived from the operation it performs (the order or refund id), never a fresh random value. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep forbid (where `$S`: types engine, §15) |
| `typescript/stripe/no-charges-api` | New payments go through PaymentIntents (stripe.paymentIntents.create) or Checkout Sessions, not the legacy Charges API (stripe.charges.create), which cannot handle 3D Secure / SCA authentication. | typescript | ast-grep forbid (where `$S`: types engine, §15) |
| `typescript/stripe/no-client-price` | The amount or unit_amount given to a Stripe create or update call comes from the request (its JSON or form body, its query): a client can then pay what it chooses. Look the price up on the server (the product in the database, or a Stripe Price id) and send only the item and quantity from the client. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise (where `$S`: types engine, §15)<br>advice, never blocks |
| `typescript/stripe/no-created-ordering` | A Stripe event's created timestamp is not compared to order or deduplicate events: Stripe does not deliver events in order, and created has a one-second resolution, so several events share it. Deduplicate on event.id, and for the current state of an object read it back from the API (or compare the object's own fields) instead of trusting event order. | typescript: `**/*`, `!@ts-tests` | ast-grep forbid (where `$E`: types engine, §15) |
| `typescript/stripe/no-payment-method-types` | Stripe calls do not pass payment_method_types (except card_present / interac_present for Terminal): leave it out so the payment methods enabled in the Dashboard apply (dynamic payment methods), or use automatic_payment_methods. | typescript | ast-grep forbid (where `$S`: types engine, §15) |
| `typescript/stripe/webhook-idempotent` | A Stripe webhook handler that verifies the event with webhooks.constructEvent / constructEventAsync never reads the event's id: Stripe delivers an event more than once, so a handler that is not idempotent fulfils an order or credits an account twice. Record event.id as processed (a unique row written in the same transaction as the effect) and skip an id already seen. | typescript: `**/*`, `!@ts-tests` | ast-grep advise (where `$S`: types engine, §15)<br>advice, never blocks |
| `typescript/stripe/webhook-raw-body` | The payload given to stripe.webhooks.constructEvent / constructEventAsync is the raw request body (text or Buffer), not JSON.stringify(…), await req.json() or a variable declared from one in the same function: the signature is computed over the exact bytes Stripe sent, so a re-serialised body never verifies. | typescript | ast-grep forbid (where `$S`: types engine, §15) |
| `typescript/stripe/webhook-verify-signature` | A Stripe event is not taken from the parsed request body (await req.json(), req.body or JSON.parse(…) typed as Stripe.Event): anyone can post a forged event to the endpoint. Read the raw body and verify it with stripe.webhooks.constructEvent / constructEventAsync and the endpoint's signing secret. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep forbid |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/stripe/webhooks-local` | Sending real Stripe test events to a local webhook handler with the Stripe CLI. | on-demand | The task builds, changes or debugs a Stripe webhook handler. | wherever its pack is |

### typescript/svelte

Svelte 5 components (runes).

Detected by: a dependency on `svelte >=5.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Svelte 5 components use runes: `$props()`, `$state()`, `$derived()`, `$effect()`, event attributes (`onclick`), snippets and `{@render}`.
- Legacy syntax (`export let`, `$:`, `on:click`, `<slot>`, `$$props`, `createEventDispatcher`, `beforeUpdate` / `afterUpdate`, `svelte/legacy`) is not used: it compiles silently in legacy mode.
- `{@html}` renders unescaped HTML and is not used; render text, or sanitise in one component.
- `{#each}` blocks have a key (`{#each items as item (item.id)}`); no `{@debug}` tag is left in.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/svelte/each-key` | An {#each} block has a key ({#each items as item (item.id)}), so Svelte can track each item instead of patching in place. | any: `**/*.svelte` | tool biome `lint/nursery/useSvelteRequireEachKey` |
| `typescript/svelte/no-at-html` | No {@html ...} in .svelte files; it renders unescaped HTML (XSS). Render the content as text, or sanitise it in one component. | any: `**/*.svelte` | grep forbid `\{@html[[:space:]]` |
| `typescript/svelte/no-debug-tags` | No {@debug} tag is left in a .svelte file: it pauses the browser's devtools on every update. | any: `**/*.svelte` | tool biome `lint/nursery/noSvelteAtDebugTags` |
| `typescript/svelte/runes-only` | Svelte components use runes, not legacy syntax that silently switches the component to legacy mode: no export let ($props()), $: ($derived / $effect), on:event (onevent), <slot> or $$slots ({@render}), $$props / $$restProps, createEventDispatcher (callback props), beforeUpdate / afterUpdate ($effect.pre / $effect), svelte/legacy. | any: `**/*.svelte` | grep forbid `^[[:space:]]*\$:[[:space:]]\|^[[:space:]]*export[[:space:]]+let[[:space:]]\|[[:space:]]on:[a-zA-Z]+[\|=>[:space:]]\|<slot([[:space:]/>]\|$)\|\$\$(slots\|props\|restProps)\|createEventDispatcher\|(beforeUpdate\|afterUpdate)[[:space:]]*[,}(]\|['"]svelte/legacy['"]` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/svelte/docs` | Reading the current Svelte and SvelteKit documentation and checking a component with the Svelte team's CLI. | on-demand | The task writes or changes Svelte components or SvelteKit code using APIs whose current form needs checking. | wherever its pack is |

### typescript/svelte/kit

SvelteKit configuration.

Detected by: a dependency on `@sveltejs/kit` (npm).
Child of `typescript/svelte`: active only where it is.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/svelte/kit/external-redirect` | SvelteKit 3: redirect() to a literal http(s):// URL passes a third argument ({ external: true } or an allowlist of origins); without it SvelteKit 3 throws on an external location. | typescript | ast-grep forbid (where `$F`: types engine, §15)<br>applies where `@sveltejs/kit >=3.0.0` (npm) declared |
| `typescript/svelte/kit/load-returns-serializable` | A server load (+page.server.ts, +layout.server.ts) returns data devalue can serialize: no functions and no class instances (Date, Map, Set, URL, RegExp and BigInt are fine). Return plain data, and keep behaviour in the component or a universal load. | typescript: `**/+page.server.ts`, `**/+layout.server.ts`, `**/+page.server.js`, `**/+layout.server.js` | ast-grep forbid |
| `typescript/svelte/kit/no-app-stores` | No imports of $app/stores (deprecated since SvelteKit 2.12, removed in 3): use page, navigating and updated from $app/state. | any: `**/*.svelte`, `**/*.ts`, `**/*.js`, `**/*.mts`, `**/*.mjs` | grep forbid `(from\|import)[[:space:]]*\(?[[:space:]]*["']\$app/stores["']`<br>applies where `@sveltejs/kit >=2.12.0` (npm) declared |
| `typescript/svelte/kit/no-csrf-off` | svelte.config does not turn off SvelteKit's CSRF protection: no csrf.checkOrigin: false, no "*" in csrf.trustedOrigins. Name the trusted origins. | typescript: `svelte.config.*` | ast-grep forbid |
| `typescript/svelte/kit/no-env-modules` | No imports of $env/static/private, $env/static/public, $env/dynamic/private or $env/dynamic/public on SvelteKit 3 (deprecated): import from $app/env/private or $app/env/public. | any: `**/*.svelte`, `**/*.ts`, `**/*.js`, `**/*.mts`, `**/*.mjs` | grep forbid `(from\|import)[[:space:]]*\(?[[:space:]]*["']\$env/(static\|dynamic)/(private\|public)["']`<br>applies where `@sveltejs/kit >=3.0.0` (npm) declared |
| `typescript/svelte/kit/no-module-state-from-request` | Server code does not keep per-request data (cookies, locals, the user, the session) in a module-level variable: a server module is shared by every request, so the next request reads another user's data. Keep it in event.locals or return it from load. | typescript: `**/hooks.server.ts`, `**/hooks.server.js`, `**/+*.server.ts`, `**/+*.server.js`, `**/lib/server/**` | ast-grep forbid |
| `typescript/svelte/kit/no-shared-module-state` | A shared module (src/lib) does not export mutable module-level state (export let, or a $state object) that components write per user: on the server one module instance serves every request, so one user's data leaks into another's page. Put such state in a context (setContext) or pass it from load. | typescript: `src/lib/**`, `!src/lib/server/**`, `!@ts-tests` | ast-grep advise<br>advice, never blocks |

### typescript/t3-env

Environment variables validated with t3-env (createEnv).

Detected by: a dependency on one of `@t3-oss/env-core` (npm), `@t3-oss/env-nextjs` (npm), `@t3-oss/env-nuxt` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Environment variables are read through the validated `env` object of the env module (`createEnv`), never `process.env` elsewhere; tool config files (`*.config.*`) are exempt.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/t3-env/no-process-env` | No process.env outside the env module (env.ts, env.mjs) and tool config files; import the validated env instead. | typescript | tool biome `lint/style/noProcessEnv`<br>tool oxlint `node(no-process-env)` |

### typescript/tailwind

Tailwind CSS 4 utilities and configuration.

Detected by: a dependency on `tailwindcss >=4.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Tailwind CSS 4: configuration lives in CSS (`@import "tailwindcss"`, `@theme`); a `tailwind.config.*` is read only when a CSS file loads it with `@config`.
- Utilities removed in v4 generate nothing and are not used: `bg-opacity-*` and the other `*-opacity-*` (use `bg-black/50`), `flex-shrink-*` / `flex-grow-*` (`shrink-*` / `grow-*`), `overflow-ellipsis` (`text-ellipsis`), `decoration-slice` / `decoration-clone` (`box-decoration-*`).
- A `<style>` block in a `.vue`, `.svelte` or `.astro` file, or a CSS module, that uses `@apply` starts with `@reference "<path to the main CSS>"`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/tailwind/apply-reference` | A .vue, .svelte or .astro file, or a CSS module, that uses @apply also has @reference (or @import "tailwindcss"): Tailwind 4 builds these stylesheets on their own, and @apply fails with 'Cannot apply unknown utility class'. | any: `**/*.vue`, `**/*.svelte`, `**/*.astro`, `**/*.module.css` | check lint: a shell script of 8 lines |
| `typescript/tailwind/config-referenced` | A tailwind.config.js, .ts, .mjs or .cjs at the root is loaded by a CSS file with @config: Tailwind 4 ignores it otherwise, without a word. Add @config, or move the theme to @theme and delete the file. | any: `tailwind.config.*`, `**/*.css` | check lint: a shell script of 7 lines (when `tailwind.config.*` or `**/*.css` changes) |
| `typescript/tailwind/no-double-wrapped-color` | A CSS variable that already holds a full color (--primary: hsl(220 90% 56%) or oklch(...)) is used as var(--primary), not wrapped again in hsl(var(--primary)), which makes an invalid color. | any: `**/*.css`, `**/*.pcss`, `**/*.scss` | check lint: a shell script of 20 lines (when `**/*.css`, `**/*.pcss` or `**/*.scss` changes) |
| `typescript/tailwind/no-removed-utilities` | No Tailwind 3 utilities removed in v4, which generate nothing: *-opacity-N (bg-black/50), flex-shrink-* and flex-grow-* (shrink-*, grow-*), overflow-ellipsis (text-ellipsis), decoration-slice and decoration-clone (box-decoration-*). | any: `**/*.tsx`, `**/*.jsx`, `**/*.vue`, `**/*.svelte`, `**/*.astro`, `**/*.html`, `**/*.css` | grep forbid `(^\|[^a-zA-Z0-9-])((bg\|text\|border\|divide\|ring\|placeholder)-opacity-[0-9]+\|flex-(shrink\|grow)(-[0-9]+)?\|overflow-ellipsis\|decoration-(slice\|clone))([^a-zA-Z0-9:-]\|$)` |
| `typescript/tailwind/no-tailwind-directives` | Tailwind CSS 4 is loaded with @import "tailwindcss", not the v3 directives @tailwind base, @tailwind components and @tailwind utilities. | any: `**/*.css`, `**/*.pcss`, `**/*.scss`, `**/*.vue`, `**/*.svelte`, `**/*.astro` | grep forbid `^[[:space:]]*@tailwind[[:space:]]+(base\|components\|utilities\|variants\|screens)` |
| `typescript/tailwind/plugin-directive` | A Tailwind CSS 4 plugin (@tailwindcss/typography, @tailwindcss/forms, daisyui, ...) is loaded in the CSS with @plugin "<name>", not with @import (which imports nothing usable) or a plugins entry in a tailwind.config no CSS loads. | any: `**/*.css`, `**/*.pcss`, `**/*.scss` | grep forbid `^[[:space:]]*@import[[:space:]]+(url\()?['"](@tailwindcss/(typography\|forms\|aspect-ratio\|container-queries\|line-clamp)\|daisyui\|tailwindcss-animate\|tailwind-scrollbar\|flowbite/plugin)['"]` |

### typescript/tanstack-router

TanStack Router's generated route tree.

Detected by: a dependency on one of `@tanstack/react-router` (npm), `@tanstack/solid-router` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- TanStack Router: `routeTree.gen.ts` is generated from the routes directory (by the bundler plugin or `tsr generate`) and is never edited by hand; change the route files instead.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/tanstack-router/no-generated-edits` | routeTree.gen.ts is generated from the route files and never edited by hand (TanStack Router's default generatedRouteTree name); edit the routes and regenerate. | any | permission deny `Edit(**/routeTree.gen.ts)` |

### typescript/temporal

Temporal TypeScript SDK workflows (deterministic sandbox).

Detected by: a dependency on `@temporalio/workflow` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Temporal: workflow code runs in a deterministic sandbox. A file importing `@temporalio/workflow` imports no Node built-ins and no `@temporalio/activity` / `client` / `worker`; activities are reached through `proxyActivities<typeof activities>()` with `import type * as activities`.
- In workflows, `uuid4()` from `@temporalio/workflow` replaces `crypto.randomUUID()`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/temporal/workflow-determinism` | A workflow file (one with a value import of @temporalio/workflow) imports no Node built-in (fs, path, os, crypto, http, https, net, tls, dns, child_process, worker_threads, cluster, node:*) nor @temporalio/activity, client or worker, by import or require(), and calls no crypto.randomUUID() / getRandomValues(): workflow code runs in a deterministic sandbox bundle, where they fail to bundle or break replay. Activities are called through proxyActivities<typeof activities>() with an import type; uuid4() comes from @temporalio/workflow. | typescript | ast-grep forbid |

### typescript/testing-library

React Testing Library.

Detected by: a dependency on `@testing-library/react` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Hooks are tested with `renderHook` from `@testing-library/react` (`@testing-library/react-hooks` is for React 16 and 17, and is not used).
- Async queries are awaited, `findBy*` replaces `waitFor` + `getBy*`, queries go through `screen`, `waitFor` callbacks have no side effects, no needless `act()` and no DOM node access.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/testing-library/lint` | In ESLint projects, eslint-plugin-testing-library's rules are errors: async queries are awaited, waitFor callbacks have no side effects, findBy instead of waitFor + getBy, queries through screen, no unnecessary act(), no DOM node access. | typescript: `@ts-tests` | tool eslint `testing-library/await-async-queries`<br>tool eslint `testing-library/no-wait-for-side-effects`<br>tool eslint `testing-library/prefer-find-by`<br>tool eslint `testing-library/prefer-screen-queries`<br>tool eslint `testing-library/no-unnecessary-act`<br>tool eslint `testing-library/no-node-access` |
| `typescript/testing-library/no-container-queries` | A test queries what the user sees through screen (getByRole, getByLabelText, getByText), not render()'s container with querySelector / querySelectorAll: a CSS selector ties the test to the markup and passes for elements no user can reach. | typescript: `@ts-tests` | ast-grep advise (where `$R`: types engine, §15)<br>advice, never blocks |
| `typescript/testing-library/no-empty-wait-for` | waitFor() is given an assertion to retry (await waitFor(() => expect(...).toBe(...))), not an empty callback, which passes at once and only waits a tick. Wait for what the test expects, or use a findBy query. | typescript: `@ts-tests` | ast-grep forbid |
| `typescript/testing-library/no-hooks-lib` | No imports from @testing-library/react-hooks (React 16 and 17 only); renderHook comes from @testing-library/react. | typescript | ast-grep forbid |
| `typescript/testing-library/no-manual-cleanup` | Tests do not import or call Testing Library's cleanup(): it runs after each test on its own with Jest and Vitest globals (Vitest without globals: import @testing-library/react/vitest or set globals: true). | typescript: `@ts-tests`, `**/setupTests.*`, `**/vitest.setup.*`, `**/jest.setup.*` | tool eslint `testing-library/no-manual-cleanup`<br>ast-grep forbid |

### typescript/trpc

tRPC procedures (input validation, authorization, errors).

Detected by: a dependency on `@trpc/server` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- tRPC: a procedure that takes input declares `.input(<schema>)` (Zod or another validator) and reads it from `input`; the schema is not `z.any()`, `z.unknown()`, a check-less `z.custom()`, a `z.record()` of `z.any()` or a cast-only function.
- Errors thrown in a procedure are `TRPCError` with a `code` (`NOT_FOUND`, `FORBIDDEN`, `BAD_REQUEST`, …); a plain `Error` is sent as INTERNAL_SERVER_ERROR, so a resolver does not `throw new Error()` / `throw Error()` (outside a `try` block).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/trpc/input-validate` | A procedure's .input() validates. No .input(z.any()), .input(z.unknown()), .input(z.custom<T>()) without a check, .input(z.record(..., z.any())) or a function that only casts its argument. | typescript | ast-grep forbid |
| `typescript/trpc/trpc-error` | A procedure resolver (the function passed to .query(), .mutation() or .subscription(), in a file importing @trpc/server or taking tRPC's { ctx, input } options) throws TRPCError with a code, not a plain Error, with or without new (it reaches the client as INTERNAL_SERVER_ERROR). An Error thrown inside a try block is not concerned: it is caught there. | typescript | ast-grep forbid |

### typescript/turbo

Turborepo (2 and later) runs the workspace's tasks.

Detected by: a file matching `turbo.json`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Turborepo 2: tasks are under `tasks` in `turbo.json` (not `pipeline`), and env mode stays strict.
- Every environment variable the code reads is declared in `turbo.json` `env` (per task) or `globalEnv`, so it is part of the cache key.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/turbo/declared-env` | Every environment variable read through process.env is declared in turbo.json (env or globalEnv); an undeclared one is not part of the cache key, so a cached build can carry another environment's value. | typescript | tool biome `lint/suspicious/noUndeclaredEnvVars` |
| `typescript/turbo/no-env-loose-flag` | Claude asks before running turbo with --env-mode=loose; it hides which variables a task needs (declare them in env or passThroughEnv instead), and a cached result may then depend on variables turbo does not hash. | any | guard ask: command `{name: turbo, flags_any: [--env-mode=loose], value_flags: [--env-mode]}` |
| `typescript/turbo/no-env-loose` | turbo.json keeps the strict env mode (no "envMode": "loose"): in loose mode tasks see every variable and the cache ignores the undeclared ones. | any: `**/turbo.json` | grep forbid `"envMode"[[:space:]]*:[[:space:]]*"loose"` |
| `typescript/turbo/tasks-key` | turbo.json declares its tasks under tasks; Turborepo 2 rejects the old pipeline key. | any: `**/turbo.json` | grep forbid `"pipeline"[[:space:]]*:` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `typescript/turbo/bundled-docs` | Reading the Turborepo documentation shipped with the installed turbo, which matches its version. | on-demand | The task changes Turborepo configuration, task pipelines, caching or filters.<br>The task changes how a Turborepo monorepo runs in CI. | `turbo >=2.11.5` (npm) declared |

### typescript/typeorm

TypeORM data sources, raw queries, query builders and schema commands.

Detected by: a dependency on `typeorm` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- TypeORM: schema changes go through migrations (`migration:generate`, `migration:run`); `synchronize: true` and `dropSchema: true` are not set; `schema:sync`, `schema:drop` and `migration:revert` are the user's decision.
- Raw `.query()` takes its values as parameters (`query(sql, [values])`); query builder conditions and orderings use `:name` parameters, never `${}` or concatenation.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/typeorm/migration-present` | Entity changes come with a migration: once the migrations have run on the local database, TypeORM's migration:generate --check finds no schema change. | typescript | check migration: a shell script calling `forge_role_files`, `forge_role`, `forge_do` (timeout 180 s)<br>applies where `db.host` is `local` |
| `typescript/typeorm/migration-revert` | typeorm migration:revert runs the last migration's down() against the database; it needs confirmation. | any | guard ask: command `{name: [typeorm, typeorm-ts-node-esm, typeorm-ts-node-commonjs], sub: ['migration:revert']}` |
| `typescript/typeorm/no-qb-where-interpolation` | No TypeORM query builder where / andWhere / orWhere / having / andHaving / orHaving / orderBy / addOrderBy whose condition is a template with ${}, a concatenation or a variable declared from one; use :name parameters with their values. | typescript | ast-grep forbid (where `$QB`: types engine, §15) |
| `typescript/typeorm/no-query-in-loop` | A TypeORM Repository or EntityManager call (find, findOne, findOneBy, count, save, update, delete, query, …) is not awaited inside a loop body (for, for…of, for…in, while, do) or an async .map / .forEach / .flatMap callback; one query per item is N round trips. Fetch the rows in one query (In([...]), relations, a join) or save an array. | typescript | ast-grep advise (where `$R`: types engine, §15)<br>advice, never blocks |
| `typescript/typeorm/no-raw-query-interpolation` | No TypeORM .query() (DataSource, EntityManager, QueryRunner, Repository) whose SQL is a template with ${}, a concatenation or a variable declared from one in the same function or module; pass the values as parameters (query(sql, [values])). | typescript | ast-grep forbid (where `$R`: types engine, §15) |
| `typescript/typeorm/no-synchronize` | No literal synchronize: true or dropSchema: true in new DataSource({...}), TypeOrmModule.forRoot({...}) or the object a TypeOrmModule.forRootAsync useFactory returns: schema auto-sync alters and drops columns, dropSchema wipes the database at every start; schema changes go through migrations. | typescript | ast-grep forbid (where `$D`: types engine, §15) |
| `typescript/typeorm/schema-sync-guard` | Claude asks before typeorm schema:sync or schema:drop (any typeorm bin, typeorm-ts-node-esm / -commonjs included); they change or wipe the schema without a migration (a sync drops columns it does not find in the entities), and the database they reach may not be a disposable one. | any | guard ask: command `{name: [typeorm, typeorm-ts-node-esm, typeorm-ts-node-commonjs], sub: ['schema:sync\|schema:drop']}` |
| `typescript/typeorm/synchronize-expression` | synchronize or dropSchema set from an expression in new DataSource({...}), TypeOrmModule.forRoot({...}) or a forRootAsync useFactory result is on whenever that expression is true, possibly in production; prefer false and migrations everywhere. | typescript | ast-grep advise (where `$D`: types engine, §15)<br>advice, never blocks |

### typescript/upstash-ratelimit

Upstash rate limiting (@upstash/ratelimit).

Detected by: a dependency on `@upstash/ratelimit` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Upstash Ratelimit: `limit()` never throws; its result is checked (`const { success } = await ratelimit.limit(id)`), never discarded.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/upstash-ratelimit/check-limit` | The result of ratelimit.limit(id) is used and its success checked, not discarded: limit() never throws, so a bare call (awaited or not) rate-limits nothing. | typescript | ast-grep forbid (where `$RL`: types engine, §15) |

### typescript/vite

Vite builds and serves the app.

Detected by: a dependency on `vite` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- `VITE_` variables are inlined into the client bundle: secrets never get the prefix (no name with SECRET, PRIVATE, PASSWORD, SERVICE_ROLE or DATABASE_URL gets it, in code or `.env` files).
- `define` in `vite.config.*` never inlines the whole `process.env`, and `server.allowedHosts` / `preview.allowedHosts` list hosts instead of `true`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/vite/no-define-process-env` | define in vite.config.* does not inline the whole process.env ("process.env": process.env or JSON.stringify(process.env)): every server variable, secrets included, would land in the client bundle. Define the variables you need, or use import.meta.env. | typescript: `**/vite.config.*` | ast-grep forbid |
| `typescript/vite/no-open-dev-host` | No server.allowedHosts: true or preview.allowedHosts: true in vite.config.*; it lets any site reach the dev server through DNS rebinding. List the hosts. | typescript: `**/vite.config.*` | ast-grep forbid |
| `typescript/vite/no-public-secret-env-file` | No VITE_ variable named as a secret (SECRET, PRIVATE, PASSWORD, SERVICE_ROLE, DATABASE_URL) in .env files; Vite inlines VITE_ variables into the client bundle. | any: `.env`, `.env.*`, `**/.env`, `**/.env.*` | grep forbid `^[[:space:]]*(export[[:space:]]+)?VITE_[A-Z0-9_]*(SECRET\|PRIVATE\|PASSWORD\|SERVICE_ROLE\|DATABASE_URL)` |
| `typescript/vite/no-public-secret-env` | Secrets are never VITE_ variables, which Vite inlines into the client bundle (import.meta.env.VITE_… named with SECRET, PRIVATE, PASSWORD, SERVICE_ROLE or DATABASE_URL). | typescript | ast-grep forbid |

### typescript/vitest

Vitest runs and test integrity.

Detected by: a dependency on `vitest` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- (when `vitest >=4.0.0` (npm) declared) Vitest 4. Several test setups are `test.projects` in `vitest.config.*`; a `vitest.workspace.*` file is ignored. Parallelism is set with `maxWorkers`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/vitest/config-file` | The Vitest config (test paths, coverage thresholds) decides which tests run and what passes: editing it needs the user's confirmation. | any | permission ask `Edit(**/vitest.config.*)` |
| `typescript/vitest/no-conditional-expect` | Assertions run on every path of a test: no expect() only in a catch block, a .catch() callback or one branch of an if, where the test passes without asserting anything. Assert the outcome directly (await expect(p).rejects.toThrow(), expect(() => f()).toThrow()), or assert the condition first (expect(r.success).toBe(true)) and then branch. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/vitest/no-exit-zero` | Test, setup and mock files never call process.exit(0): the run reports success whatever the tests did. | typescript: `**/*.test.*`, `**/*.spec.*`, `**/__tests__/**`, `**/__mocks__/**`, `**/test-utils.*`, `**/test-helpers.*`, `**/vitest.setup.*`, `!e2e/**` | ast-grep forbid |
| `typescript/vitest/no-fewer-expects` | Assertions are not removed from tests. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-decrease |
| `typescript/vitest/no-jest-api` | A Vitest test uses vi (vi.fn(), vi.mock(), vi.spyOn(), vi.useFakeTimers()), not the jest object, which Vitest does not define. | typescript: `@ts-tests`, `**/vitest.setup.*`, `**/setupTests.*` | ast-grep forbid |
| `typescript/vitest/no-matcher-override` | expect.extend does not redefine a built-in matcher (toBe, toEqual, toStrictEqual, toMatchObject, toThrow, …): every assertion using it would then pass. Give a custom matcher its own name. The receiver is Vitest's expect by its type, whatever it is called. | typescript: `@ts-tests`, `**/vitest.setup.*`, `**/__mocks__/**` | ast-grep forbid (where `$E`: types engine, §15) |
| `typescript/vitest/no-mock-increase` | A test file may not gain mocks: vi.mock, vi.doMock, vi.spyOn, vi.fn, also through an import alias (import { vi as v }); test through the real code or a fake at the boundary. vi.stubEnv and vi.stubGlobal are not counted: they set configuration for a test, like pytest's monkeypatch. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/vitest/no-new-skip` | Tests are not skipped, made conditional, left as todo or focused with .only. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/vitest/no-pass-with-no-tests` | Running Vitest with --passWithNoTests needs confirmation; it turns a missing or mistyped test file into a pass. | any | guard ask: command `{name: vitest, flags_any: [--passWithNoTests]}` |
| `typescript/vitest/no-shuffle-opt-out` | Test suites do not opt out of the random test order ({ shuffle: false } on a describe or test): a test that only passes in one order shares state with another; give each its own. Opting out is the user's decision: ask them. | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep no-increase |
| `typescript/vitest/no-snapshot-update` | Updating Vitest snapshots needs confirmation; the snapshots are part of the reviewed expectations. | any | guard ask: command `{name: vitest, flags_any: [-u, --update]}` |
| `typescript/vitest/no-tautological-expect` | Assertions test something. No expect() on a literal, such as expect(true).toBe(true). | typescript: `@ts-tests`, `!@e2e-tests` | ast-grep forbid |
| `typescript/vitest/no-test-edits` | Changing a test that existed at the start of the turn (anything in it, formatting aside, input data, .each tables and control flow included), or removing it, needs approval; adding tests is fine. Edits ask when made, unapproved changes are blocked at Stop. Changed test support code (helpers, vi.mock factories, __mocks__, test utils) is reported once. | typescript: `@ts-tests`, `**/__mocks__/**`, `**/test-utils.*`, `**/test-helpers.*`, `**/vitest.setup.*`, `!@e2e-tests` | check lint: `forge_test_edits` |
| `typescript/vitest/no-test-env-branch` | Application code does not branch on whether it runs under Vitest. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests`, `!vitest.config.*`, `!vitest.setup.*` | ast-grep forbid |
| `typescript/vitest/no-workspace-file` | No vitest.workspace file. Vitest 4 ignores it silently; declare test.projects in vitest.config instead. | any | check lint: `! git ls-files 'vitest.workspace.*' \| grep .` (when `vitest.*` changes) |
| `typescript/vitest/run` | Tests pass. | typescript | check test: `forge_do vitest test` (timeout 300 s) |
| `typescript/vitest/setup-ratchet` | Vitest's config keeps what makes hidden test problems fail: a changed config may not drop the no-network setup file from test.setupFiles or turn off test.sequence.shuffle (random test order). Fix the test that depends on the network or the order; turning either off is the user's decision: ask them. | any: `**/vitest.config.*`, `**/vite.config.*` | grep no-decrease `no-network\.[cm]?[jt]s\|shuffle:[[:space:]]*true` |
| `typescript/vitest/snapshot-stale` | Output-producing code changed but its snapshots did not: a source file whose added lines hold a string literal in an expression or an object literal key (not an import, a type annotation, an interface or a type alias), imported by a test that uses toMatchSnapshot, toMatchFileSnapshot, toMatchInlineSnapshot or golden files (testdata/), while no .snap, __snapshots__ or testdata file changed in the turn. Run the snapshot tests with inputs that exercise the new output and update them. Checked at Stop; it blocks once per turn, then accepts. | typescript: `!@ts-tests`, `!@e2e-tests`, `!**/*.d.ts` | check lint: `forge_advise forge_snapshot_stale`<br>advice, never blocks |
| `typescript/vitest/untested-change` | A turn that changes application code also adds or updates a test, or says why none is needed; advisory, it blocks Stop once per turn. | typescript: `!@ts-tests`, `!@e2e-tests`, `!**/*.d.ts`, `!**/*.config.*` | pair: the rule's files changed needs `**/tests/**`, `**/test/**`, `**/__tests__/**`, `**/e2e/**`, `**/test_*.py`, `**/*_test.py`, `**/conftest.py`, `**/*.test.*`, `**/*.spec.*` (advice)<br>advice, never blocks |

### typescript/vue

Vue 3 single-file components (vue-tsc, v-for keys, v-html).

Detected by: a dependency on `vue >=3.0.0` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Vue 3 with `<script setup lang="ts">` single-file components; `vue-tsc` type-checks `.vue` files (tsc does not).
- Templates: an element with `v-for` binds a `:key` that uses its item, no `v-if` with `v-for` on one element, directives have their value.
- Refs are read with `.value` in script code (never as a condition or operand), and `setup()` does not destructure its props (`toRefs(props)` instead).
- `v-html` and `:innerHTML` are not used in `.vue` files: they render unescaped HTML. Render text with `{{ }}`, or sanitise in one dedicated component.
- Vue 2 template syntax is not used (Vue 3 ignores it): `v-model:prop` instead of `.sync`, `v-slot` / `#name` instead of `slot-scope`, no `.native`, key names instead of key codes.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/vue/no-setup-props-destructure` | setup() does not destructure its props parameter: the destructured values are read once and lose reactivity (use props.x, toRefs(props) or toRef(props, "x")). | any: `**/*.vue`, `**/*.ts`, `**/*.mts`, `**/*.cts` | tool biome `lint/correctness/noVueSetupPropsReactivityLoss` |
| `typescript/vue/no-v-html` | No v-html or :innerHTML in .vue files; they render unescaped HTML (XSS). Render text with {{ }}, or sanitise in one dedicated component. | any: `**/*.vue` | grep forbid `(^\|[[:space:]])(v-html\|:innerHTML\|v-bind:innerHTML)[[:space:]]*=` |
| `typescript/vue/no-vue2-template-syntax` | No Vue 2 template syntax, which Vue 3 compiles without a word and ignores: the .sync modifier (v-model:prop), slot-scope (v-slot / #name), the .native modifier, numeric key codes (@keyup.enter). | any: `**/*.vue` | grep forbid `[[:space:]](:\|v-bind:)[a-zA-Z-]+\.sync[[:space:]]*=\|[[:space:]]slot-scope[[:space:]]*=\|[[:space:]](@\|v-on:)[a-zA-Z-]+(\.[a-z]+)*\.native([.=[:space:]]\|$)\|[[:space:]](@\|v-on:)key(up\|down\|press)\.[0-9]+` |
| `typescript/vue/ref-value` | A ref is read through .value in script code: a ref used as an operand, a condition or a template-literal value is the Ref object itself (always truthy), which vue-tsc reports only for arithmetic. | any: `**/*.vue`, `**/*.ts`, `**/*.mts`, `**/*.cts` | tool biome `lint/nursery/noVueRefAsOperand` |
| `typescript/vue/typecheck` | The project passes vue-tsc, which type-checks .vue files (vue-tsc --build for a tsconfig with references). Skipped until nuxt prepare has written .nuxt/ in a Nuxt project. | any: `**/*.vue`, `**/*.ts`, `**/*.tsx`, `**/*.mts` | check typecheck: a shell script calling `forge_do vue-tsc typecheck-build`, `forge_do vue-tsc typecheck` |
| `typescript/vue/v-for-key` | An element with v-for in a .vue template binds :key, so Vue can track each item instead of patching in place. | any: `**/*.vue` | tool biome `lint/correctness/useVueVForKey`<br>deprecated: replaced by `typescript/vue/valid-templates` |
| `typescript/vue/valid-templates` | Vue templates are valid, as Biome checks them with html.experimentalFullSupportEnabled: v-for binds :key and has a valid expression, no v-if with v-for on one element, v-bind / v-on / v-if / v-else / v-else-if / v-html / v-text with what they need, and a valid root <template>. | any: `**/*.vue` | tool biome `lint/correctness/useVueVForKey`<br>tool biome `lint/correctness/noVueVIfWithVFor`<br>tool biome `lint/correctness/useVueValidVBind`<br>tool biome `lint/correctness/useVueValidVOn`<br>tool biome `lint/correctness/useVueValidVIf`<br>tool biome `lint/correctness/useVueValidVElse`<br>tool biome `lint/correctness/useVueValidVElseIf`<br>tool biome `lint/correctness/useVueValidVHtml`<br>tool biome `lint/correctness/useVueValidVText`<br>tool biome `lint/correctness/useVueValidTemplateRoot`<br>tool biome `lint/nursery/useVueValidVFor` |

### typescript/vue/nuxt

Nuxt server routes and runtime config.

Detected by: a dependency on `nuxt >=3.0.0` (npm).
Child of `typescript/vue`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Nuxt: server routes in `server/api/` and `server/routes/` read input with h3's validated helpers, `readValidatedBody(event, schema.parse)`, `getValidatedQuery(event, schema.parse)`, `getValidatedRouterParams(event, schema.parse)`; `readBody`, `readFormData`, `readMultipartFormData`, `getQuery`, `getRouterParams` and `getRouterParam` under `server/` are used only when passed straight to a schema (`Schema.parse(await readBody(event))`).
- `runtimeConfig.public` is sent to the browser: no key there names a secret, private key, password, credential, token, API or access key, service role, DSN or database URL (unless it says publishable, public, anon or site key); secrets stay at the top level of `runtimeConfig`.
- In `.vue` files, `import.meta.client` / `.server` / `.dev`, never `process.client` / `.server` / `.dev`.
- No module-level `ref()` / `reactive()` in `composables/` or `utils/` (shared by every SSR request): `useState("key", …)` instead.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/vue/nuxt/no-process-flags` | In .vue files, use import.meta.client, .server, .browser and .dev, not process.client, process.server, process.browser or process.dev (deprecated in Nuxt; .ts files get the deprecation from tsc). | any: `**/*.vue` | grep forbid `(^\|[^.a-zA-Z0-9_$])process\.(client\|server\|browser\|dev)([^a-zA-Z0-9_$]\|$)` |
| `typescript/vue/nuxt/no-public-secret` | runtimeConfig.public is sent to the browser; no key there names a secret, private key, password, credential, token, API key, access key, service role, DSN or database URL (keys that say publishable, public, anon or site are allowed: those values are meant for the browser). | typescript: `nuxt.config.*` | ast-grep forbid |
| `typescript/vue/nuxt/no-shared-module-state` | No ref(), reactive(), shallowRef() or shallowReactive() at module level in composables/ or utils/: on the server it is shared by every request (one user's data leaks to another). Use useState('key', ...) or create it inside the composable. | typescript: `composables/**`, `app/composables/**`, `utils/**`, `app/utils/**` | ast-grep forbid |
| `typescript/vue/nuxt/server-validate` | Nuxt server handlers read input with readValidatedBody, getValidatedQuery or getValidatedRouterParams and a schema, or pass the read straight to a schema (Schema.parse(await readBody(event)), safeParse, parseAsync); not readBody, readFormData, readMultipartFormData, getQuery, getRouterParams or getRouterParam whose result is used unvalidated. | typescript: `server/**` | ast-grep forbid |

### typescript/vue/pinia

Pinia stores in Vue.

Detected by: a dependency on `pinia` (npm).
Child of `typescript/vue`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Pinia: state and getters destructured from a store lose reactivity; destructure `storeToRefs(useStore())` (actions can be destructured from the store itself).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/vue/pinia/store-to-refs` | State and getters destructured from a Pinia store go through storeToRefs(); a plain destructure copies the values and loses reactivity (actions may be destructured directly, so this is advice). | typescript | ast-grep advise (where `$F`: types engine, §15)<br>advice, never blocks |

### typescript/yarn

Yarn (Berry, 2 and later) is the package manager.

Detected by: the fact `js.yarn` is `berry`.
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Yarn (Berry) is the package manager: `yarn add`, `yarn install`; npm, pnpm and bun installs ask.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/yarn/lock-sync` | yarn.lock matches the package.json files; a stale lock is updated with yarn install --mode=update-lockfile, Yarn 3 and later (checked with yarn install --immutable --mode=skip-build, Yarn 2.4 and later; it fails instead of changing the lock file). | any | check codegen: `forge_lock yarn` (when `**/package.json`, `yarn.lock` or `.yarnrc.yml` changes) |
| `typescript/yarn/release-age` | Yarn installs only versions published at least 3 days ago (.yarnrc.yml npmMinimalAgeGate, in minutes, 4320 or more, or a duration such as 3d from Yarn 4.11; read by Yarn 4.10 and later, so a packageManager pin below it is reported too); a compromised release is caught before it lands. Packages that must update sooner go in npmPreapprovedPackages. A change is held only to the settings it made missing or weak. | any | keys `npmMinimalAgeGate` at-least; `devEngines.packageManager[name=yarn].version`, `packageManager` version-at-least in `.yarnrc.yml` |
| `typescript/yarn/scripts-ratchet` | Install scripts stay a decision of the user: .yarnrc.yml enableScripts is not turned on (Yarn 4 defaults it to false), and no package.json dependenciesMeta entry gains built: true. | any | keys `enableScripts` stays-off in `.yarnrc.yml`<br>keys `dependenciesMeta.*.built` stays-off in `**/package.json` |

### typescript/zod

Zod validation at boundaries.

Detected by: a dependency on `zod` (npm).
Child of `typescript`: active only where it is.

Context (in `.claude/rules/forge-*.md`, §7):

- Zod validates untrusted input at boundaries; types derive from schemas with `z.infer<typeof Schema>`.
- (when `zod >=4.0.0` (npm) declared) Zod 4: string formats are top-level (`z.email()`, `z.uuid()`, `z.url()`, `z.iso.datetime()`), not `z.string().email()` and the like.
- (when `zod >=4.0.0` (npm) declared) Zod 4: custom messages use the single `error` parameter (not `message`, `required_error`, `invalid_type_error` or `errorMap`).
- (when `zod >=4.0.0` (npm) declared) Zod 4: object strictness is `z.strictObject()` and `z.looseObject()`; errors are read with `error.issues`, `z.treeifyError()`, `z.flattenError()`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `typescript/zod/error-param` | Zod 4 custom messages use the single error parameter ({ error }), not message, required_error, invalid_type_error or errorMap. | typescript | ast-grep forbid<br>applies where `zod >=4.0.0` (npm) declared |
| `typescript/zod/function-input-output` | Zod 4 function schemas take their arguments and result in one call, z.function({ input: [z.string()], output: z.number() }), then .implement(fn); the z.function().args().returns() chain is gone. | typescript | ast-grep forbid (where `$F`: types engine, §15)<br>applies where `zod >=4.0.0` (npm) declared |
| `typescript/zod/no-coerce-boolean` | No z.coerce.boolean(): it applies Boolean(), so every non-empty string, "false" and "0" included, parses as true (an env var or a query flag set to false turns the feature on). Parse string flags with z.stringbool() (Zod 4), or with z.enum(["true", "false"]).transform((v) => v === "true") on Zod 3. | typescript | ast-grep forbid (where `$CALL`: types engine, §15) |
| `typescript/zod/no-deep-partial` | Zod 4 has no .deepPartial(). Make the nested fields optional where they are declared, or apply .partial() to each nested object schema. | typescript | ast-grep forbid (where `$S`: types engine, §15)<br>applies where `zod >=4.0.0` (npm) declared |
| `typescript/zod/no-loose-request-schema` | A Zod schema that parses request input (a JSON or form body, search params) keeps unknown keys (.passthrough(), z.looseObject() or .catchall(…)): the parsed object then carries any field the client adds, and spreading it into a database write lets the client set role, ownerId or price (mass assignment). Use z.object() (it strips unknown keys) or z.strictObject() / .strict() to reject them. | typescript: `**/*`, `!@ts-tests`, `!@e2e-tests` | ast-grep advise (where `$CALL`, `$R`, `$FD`: types engine, §15)<br>advice, never blocks |
| `typescript/zod/record-key-value` | Zod 4's z.record() takes the key schema and the value schema, z.record(z.string(), z.number()); the one-argument form is gone. Use z.partialRecord() for optional enum keys. | typescript | ast-grep forbid (where `$F`: types engine, §15)<br>applies where `zod >=4.0.0` (npm) declared |
| `typescript/zod/v4-string-formats` | Zod 4 string formats are top-level (z.email(), z.uuid(), z.iso.datetime()), not z.string().email(). | typescript | ast-grep forbid (where `$S`: types engine, §15) |
