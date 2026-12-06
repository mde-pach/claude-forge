# Brief for agents working on the simplification (design/rework/SIMPLIFY.md)

Forge is a Rust workspace (crates/) plus packs (packs/), a spec (spec/), docs (docs/) and the behaviour tests
(crates/forge-tests). The owner approved a simplification whose goal is the least code and the fewest special
cases: every concept has one implementation, every kind takes the same path, nothing exists for one pack or tool.
The design page is https://claude.ai/artifact/P2pv1nD3hr98V3nsrHNVnQ (you cannot open it; its five rules are below).
Each ledger row names a finding; its full text (file:line evidence, proposed fix) is in design/rework/review/<n>-*.md.

## The five rules
1. Pack data is parsed once, into the type that is also its schema (no `serde_json::from_value` of a section outside
   forge-packs, no private `*Wire` copies, compiled values, behaviour as methods).
2. Each concept has exactly one implementation, in the lowest crate that can own it.
3. A kind is a registration, not a branch (one trait + registry; built-ins register like pack code).
4. The engine knows no tool, language or package manager; Claude Code is known in one host adapter module.
5. A feature exists because packs use it, and does what it says (unused fields/options/code go).

## How to work
- No backward compatibility, no migrations: change in place (Forge has no users yet).
- Never add an env var, flag or knob to the product for tests.
- When you remove or change a behaviour, update in the same change: spec/ (behaviour text; spec numbers are kept
  stable: a removed behaviour's line is deleted, never renumbered), its test in crates/forge-tests (tests are named
  `sNN_M_<slug>`), docs/src/content/docs, the crate README, and design/rework/R0-resolutions.md only if you take a
  decision worth recording (append `NNN. <text>` after the last number; ask the lead if unsure, don't invent).
- Verify with: `cargo build --workspace`, `cargo clippy --workspace --all-targets` (must be clean; workspace lints
  are strict), `cargo fmt --all`, and only the behaviour tests relevant to what you touched:
  `cargo t -E 'test(/^s04_1[0-2]/)'` style filters (`cargo t` builds the binary first). Never run the whole suite.
  Set these for every cargo command: `CARGO_TARGET_DIR=<the dir your prompt names>`,
  `FORGE_TEST_CACHE=/Users/maximedepachtere/project/claude-forge/target/forge-test-cache` (the pinned tools and test
  projects are shared, never copied per agent), `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0` (disk is limited).
  Build into the target dir your prompt names, never the main checkout's `target/`: cargo
  names a path crate's artifacts the same whatever worktree builds it, so a shared dir mixes worktrees' code. Delete
  your target dir when you finish (disk space is limited). Clean up any temp files you create.
- If `cargo t` fails with "unexpected argument '--quiet'", build with `cargo build --profile forge-test -p forge-cli`
  and run `cargo nextest run --workspace -E '<filter>'`. Test names are module paths: never anchor a filter with `^`.
- Measure with `python3 design/rework/simplicity.py --schemas schemas -v`.
- If your worktree is not on `forge/rework`'s latest commit, run `git reset --hard forge/rework` first.
- The scratchpad is shared: put your scratch files in your own subdirectory (`scratchpad/<your target-dir letter>/`)
  and delete only that subdirectory. Never sweep files by pattern. Keep test logs in your target dir.
- Commit your work in your worktree (small commits are fine). Every commit message ends with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Do not push.
- In design/rework/SIMPLIFY.md set each row you finish to `done` (or `rejected: <reason>` when the finding is wrong
  after checking the code; say why in one line). Leave rows you did not finish `open` and say why in your report.
- Report at the end: per ledger row, what you did (files, lines removed) or why not; anything you found that the
  ledger lacks; test commands run and their result.
- Write plainly in comments and docs: short sentences, no marketing words.
