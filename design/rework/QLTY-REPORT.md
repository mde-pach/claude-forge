# qlty report: the baseline's findings on the final rework

The first qlty report was run on commit ef5b3112, before the rework's last rounds. This report runs the same tool
(qlty 0.677.0) with the same configuration (`.qlty/qlty.toml`) on the final commit of `forge/rework`, and says what
became of each finding. The ledger rows named below are in `design/rework/SIMPLIFY.md`.

## Summary

| Measure | ef5b3112 | Final |
|---|---:|---:|
| Smells, all code | 347 | 3, all kept (see "Kept smells") |
| Product functions over cognitive complexity 18 | 136 | 0 |
| Highest cognitive complexity, product | 133 | 17 |
| Cognitive complexity, 99th percentile, product | 42 | 15 |
| Longest product function | 343 lines | 123 lines |
| Script functions over cognitive complexity 18 | 13 (highest 223) | 0 (highest 15) |
| Product functions | 3,052 | 3,529 |
| Product lines (simplicity.py), before and after the last round | 76,084 | 76,822 |

CI now runs `design/rework/qlty_gate.py` (installed by qlty's own action). It fails on any smell not listed in
`design/rework/qlty-kept.md`, and on a kept row that no longer matches a smell.

The cost: clearing qlty's per-file complexity limit split many files by responsibility. Each new file brings a module
header, imports and `mod` lines, so the last round (Q.1 to Q.5) added about 740 product lines (+1%), while the code
inside the functions got shorter.

## The findings

| # | Finding at ef5b3112 | Final state | Rows |
|---|---|---|---|
| 1 | Each enforcement kind is handled in 8–13 files across six crates | Resolved: 4 files in 2 crates (the pack model and its loader in forge-packs, one job table in forge-check). A kind is a registration. | 4.x, D.x |
| 2 | The pack loader converts each file kind in a few giant functions (`rule` 133, `compile_tools` 120) | Resolved: model types deserialize themselves; the loader is split per file kind (`load/code.rs`, `data.rs`, `packs.rs`, `found.rs`, `items/*`, `support/*`); no loader function is over 17 | D.17, Q.3 |
| 3 | Run planning is one triple-nested function (`prepare` 96) | Resolved: `prepare` is 15, and `run.rs` is split into `run/{steps, base, added, plan, unit_data, jobs, finish}` | D.19, Q.1 |
| 4 | The pack test harness is a second execution path | Resolved: a case runs through `forge check`'s own path. The harness keeps only what a test needs: it builds each case's git repository. `pack.rs` is split into `pack/{test, rules, project, install, files, judge, policy}` | D.18, Q.4 |
| 5 | Three copies of code, one already diverged | Resolved: one key-path implementation, one `Change` type (forge-sdk), the jsonc/command copy is gone. No duplicated code is left | D.20, D.16, Q.1 |
| 6 | Hand-written TypeScript scanner beside a compiled-in grammar | Kept the scanner, rejected the swap: the grammar gave different answers in thousands of positions over 291 `.d.ts` files. The scanner itself is now split (`typescript/tsscan/{mod, names, members}`) around one comment- and string-aware iterator, checked equal to the old one on 1,688 files | L.2, Q.4 |
| 7 | The measuring scripts are the most complex code in the tree (`analyse_rust` 223) | Resolved: codemap is a command plus 14 step modules, simplicity.py reads Cargo.toml with `tomllib` and its schema measure is `schema_usage.py`; outputs are byte-identical to before | G.6, Q.5 |
| 8 | One unmaintained transitive dependency (unsafe-libyaml) | Rejected: informational advisory, no known vulnerability, reached only through ast-grep-config; revisit when ast-grep moves off serde_yaml | G.7 |
| 9 | Small lint items | Resolved: the Dockerfile pins its image and packages, the script lint is clean, the mascot's intended word split is marked. `"use strict"` stays in the npm shim, which is CommonJS | G.5, G.8 |

The report's "Noise" section needed no change. Its one complexity example, `text_of` in the report renderer, is now
one method per line type in `forge-app/src/report/text.rs`.

## Kept smells

`design/rework/qlty-kept.md` holds three rows:

- `similar-code` in `forge-apply/src/artifact.rs` (`Desired`) and `forge-capabilities/src/deliver.rs` (`Delivery`).
  These are two unrelated structs. Both are lists of documented `Vec` fields, so they look alike to qlty, but there is
  no shared code to merge.
- `function-parameters` on the test `s04_96_a_hook_permission_matches_as_claude_code_reads_the_rule`. It is an rstest
  case table with three values per case, which qlty counts as six parameters.

## Bugs found during the rework

- A crash on Linux in tree-sitter-bash's scanner, which reads glibc's `isdigit` table out of bounds on a character past
  U+00FF after `{`. forge-guard leaves such a line to its own tokenizer. The upstream fix is tree-sitter-bash PR #348.
- ESLint 10 read Forge's own config layer as a project config.
- A JSON include could not find its table.
- An accept glob matched only the first of a finding's paths.
- A `Tool(spec)` permission did not match other tools.
- The hook refused the agent `pack dump`.

## How to rerun

```console
$ qlty smells --all --include-tests --sarif > smells.sarif
$ python3 design/rework/qlty_gate.py
$ qlty metrics --all --functions
```
