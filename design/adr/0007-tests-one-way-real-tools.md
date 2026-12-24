# 7. Tests run one way, against real tools, through the binary

Status: accepted (owner, 2026-12-05)

Amended (2026-12-23): a crate's own `tests/` directory holds what the binary cannot show, on that crate's API: load
refusals, races in one process, the values of pure functions. No library crate has a test in `src/`, unit or doc
(ARCHITECTURE.md invariant 8, checked by `scripts/ci/architecture.py`). The pack cases run in CI on Linux only, because some need
Docker; everything else runs on both systems.

Decided (2026-12-24): the crates' in-memory tests stay. They are quick, and one table runs a function over the many
cases the spec lists. One may be written only for:
- a pure function whose cases the spec lists (a condition, a command line read by the guard, a version, a template);
- a pack file the load refuses, with where and what it says;
- a race inside one process.

Anything a person or an agent sees (a command's output, a hook's answer, a file Forge writes) is tested through the
binary, and so is one case of each behaviour a table covers. A test that needs pack files loads them with
`forge-test-packs`: the bundled packs, the code the binary is built with, and the harness's `Pack`.

## Context
804 tests in 78 executables took 67 s to build and 351 s to run, mostly reinstalling tools per test; most reached
into internals and changed with 62 % of source commits.

## Decision
Behaviour tests only, through the binary and the hook protocol, named after spec behaviours. One command runs
everything: no fakes, tiers or skipped tests. Real pinned tools are downloaded once into a shared cache and reused.
Library crates have no unit tests or doctests (amended above).

## Consequences
Two test binaries in `forge-tests`; the old tests are deleted. Internal refactors don't touch tests.
