# 7. Tests run one way, against real tools, through the binary

Status: accepted (owner, 2026-12-05)

Superseded in part: a fact of one crate may be tested on that crate's API, in its `tests/` directory (spec/README.md).
Library crates still have no unit tests or doctests in `src/`. The pack cases run in CI on Linux only, because some need
Docker; everything else runs on both systems.

## Context
804 tests in 78 executables took 67 s to build and 351 s to run, mostly reinstalling tools per test; most reached
into internals and changed with 62 % of source commits.

## Decision
Behaviour tests only, through the binary and the hook protocol, named after spec behaviours. One command runs
everything: no fakes, tiers or skipped tests. Real pinned tools are downloaded once into a shared cache and reused.
Library crates have no unit tests or doctests.

## Consequences
Two test binaries in `forge-tests`; the old tests are deleted. Internal refactors don't touch tests.
