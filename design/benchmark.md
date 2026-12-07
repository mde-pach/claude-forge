# Benchmark targets

Latency targets for Forge's hooks. They are benchmark targets, not specification behaviours (R0 resolution 39): the
behaviour suite asserts behaviours only (D5), and these are measured by the benchmark on a release build, warm (hook
cache built, a turn snapshot taken), after `forge apply`, on a quiet machine. "Forge overhead" is the hook process's
wall time less the time the project's tools ran. The run budgets (45 s after an edit, 300 s at Stop and commit,
1800 s for the full report) are policy and stay in the specification (spec 08.6).

| Hook | Target |
|---|---|
| PreToolUse Bash, guard decision (a deny) | p99 ≤ 10 ms |
| PreToolUse Bash, guard + snapshot | p99 ≤ 50 ms |
| PreToolUse Edit of a test (test-edit lookup) | p99 ≤ 10 ms |
| PreToolUse Read (internals refusal) | p99 ≤ 10 ms |
| PreToolUse of an MCP server's tool | p99 ≤ 10 ms |
| PreToolUse Grep (behaviour policies counting it) | p99 ≤ 10 ms |
| UserPromptSubmit | p99 ≤ 50 ms |
| UserPromptSubmit with capability selection (digest, one selector call to a local stub, rendering), whole hook | p99 ≤ 80 ms |
| SessionStart | p99 ≤ 200 ms |
| PostToolUse Edit (Python), Forge overhead | median ≤ 30 ms, p99 ≤ 45 ms; total median ≤ 1 s |
| Stop, Forge overhead | median ≤ 300 ms, p99 ≤ 450 ms |
| After-edit pattern enforcements (the Python packs' ast-grep rules, one file) | median < 500 ms |
| Type service, one answer after an edit, warm | median < 300 ms |
| PermissionRequest, SessionEnd, Notification | none (reviewer time dominates; the others check nothing) |

The previous measurements (Apple M2, 2026-10/12) are in the old spec's `08-hooks.md` §8.11 (`git show d380549a:design/old-spec/08-hooks.md`).
