<!-- Generated from the built-in packs by crates/forge-packs/tests/spec_tables.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-packs --test spec_tables -->

## 13. Packs and rules: `docs`

### docs

Documentation kept in step with the code it describes.

Detected by: a file matching `**/docs/**/*.{md,mdx,rst}`, `**/doc/**/*.{md,mdx,rst}`, `README*`, `packages/*/README*`.

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `docs/adr-immutable` | An accepted architecture decision record already on the default branch (file role @adr, adr-tools' .adr-dir) is not rewritten; only its status may change (superseded, deprecated), and a new decision goes in a new ADR that supersedes it. Advisory, it blocks Stop once per turn. | any: `@adr` | immutable `@adr` whose base copy matches its content test, but for the lines its compare leaves out (advice)<br>advice, never blocks |
| `docs/changed-identifiers` | When a turn removes, renames or changes the existing definition of a public name (a function, class, exported declaration, option or parameter) that the docs reference as code (a code span, a fenced block, a qualified name like Settings.timeout), and changes no doc, the mentions are shown; a name only added, or a word of the prose, never counts. Advisory, it blocks Stop once per turn. | any: `**/*.{py,pyi,ts,tsx,mts,cts,js,jsx,mjs,cjs}`, `!@python-tests`, `!**/tests/**`, `!@ts-tests`, `!@e2e-tests` | check lint: `forge_advise forge_docs_mentions`<br>advice, never blocks |

Extensions (§6.4; code: `crates/forge-extensions/src/docs`):

| Extension | What it decides | Reads | Called by |
|---|---|---|---|
| `forge_docs_mentions` | Doc lines that name identifiers the change removed (a heuristic advice). | builtin data `docs_mentions`; roles `@test-files`, `@docs` | `docs/changed-identifiers` |

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `docs/code-over-stale-docs` | When project instruction files and the existing code disagree, follow the code and report the gap. | inject | The agent's last answer or a file it read shows that CLAUDE.md, AGENTS.md or project docs describe a convention that differs from the one the existing code follows.<br>The task asks the agent to work in a repository whose instruction file is known to be out of date. | wherever its pack is |
