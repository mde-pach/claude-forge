# Completeness critic of the Forge inventory (2026-12-16)

Repository read: forge-ui worktree at 7c3c5a72. Every number below was produced by a command over `inv/` and the repository; the evidence files `inv/_*.txt` hold the full lists.

## What holds (checked by command)

- Every id of the 22 tsv lists (p00-p16, h17, t18-t21; 5,935 functions) has a row in `p1/<batch>.jsonl`, with no ids missing and none duplicated. The one "extra" id per batch is the `id: null` of the type rows.
- Every file of the 29 `.files` lists has a row, except the lib.rs files and test-chapter stubs named below.
- All 959 numbered spec items (`**NN.M**`) have a row in s27.
- Every family has a ledger (g01-g12) and a verification (`ver/g01-g12`).
- No row has an empty concept or family. 4 `copy` rows have no `same_as`, and 2 rows have the invalid family `test`.
- Of the 9 panic or expect sites in product crates, 7 are cited. Of the 43 `Duration` literals, 37 are cited and the other 6 are policy tables.

## Gaps

G1. **The sweeps have not converged.** Fresh findings per blind round were 29 (r0), 28 (r1) and 25 (r2), with 7, 6 and 5 defects. Round r2 reused r0's modalities (types, text, std shapes, entry points) and still found 25 new ones. Under the "no sampling" bar the inventory is not finished.
Close it with more rounds that use new modalities (G7-G14) until one round brings no new defect or drift.

G2. **No merged ledger exists after verification.** The ledgers (`fam/`) were written at 10:24-10:41. The verifications (`ver/`, 10:35-10:57) refute 75 claims, leave 65 unsure and add 95 `missed` items. Three fresh rounds (82 items) and 1,867 batch findings came after. No file reconciles them, so the refuted claims are still in the ledgers and the missed and fresh items appear in no ledger.
Close it with one final ledger that has one record per concept. Each record gives its implementations, its owner now, the owner it should have, its verdict and its source ids. Refuted claims are dropped, and missed and fresh items are merged in.

G3. **Concepts are split across ledgers under different names.** 558 exact concept names appear in more than one ledger, and 23 multi-implementation concepts are judged separately in 2-3 ledgers. Near-synonyms are worse. "Shell quoting of a word" has 4 names across g04, g05, g06, g07 and g09. Paths relative to a repository or unit have about 20 names across g01, g02, g07, g08, g10 and g12. Locks, timeouts, hashes and fingerprints are spread over 4-12 ledgers.
Close it with a global canonicalisation pass over all 9,205 ledger concept names: cluster the synonyms, pick one name and merge the implementations. Only after that can "exactly one owner per concept" be counted.

G4. **28 concepts have two `owner` rows in different files, and no ledger flags them as multi.** The full list is in `_multi_owner_unledgered.txt` (cross-file ones). Examples:
- related files of a file
- whether a path matches a glob list (forge-check sets.rs:74 vs forge-core glob.rs:224)
- what counts as a change of a file
- test edits approved this turn (forge-app turn.rs:209 vs forge-check functions/tests.rs:24)
- note of a kind
- where git runs hooks
- advice shown this turn
- what a run judges
- syntax errors, declarations and deprecations of tsserver vs lsp.rs and types.rs
- who an item binds
- what a form reads
- the load/model pairs for the grep, ast-grep, tool, keys and files enforcements, rule scope and rule fix

Close it by judging each pair as copy, delegate or false owner, with the input for any difference.

G5. **65 verdicts are "unsure", and about 35 of them say "not read" or "not verified".** The list is in `_unsure.txt`. g07 has 26, mostly "Not read": F56, F59, F72, F81, F84, F98, F124, F183, F190, F197, F202, F206, F218, F224, F227, F260, F266, F284, M53, M55, M56, M60, M73, M76. g06 has 10 never verified: M34 regex escaper, M40, M41, M47, M57-M73, F12. These concepts have implementations nobody read.
Close it by reading each side and recording confirmed or refuted with evidence.

G6. **Items never inventoried at all.**
- a) **Trait method declarations (the ports).** 129 function definitions are in no tsv, 99 of them trait signatures. Among them are the hook seam (hook/decide/mod.rs:38-100, about 25 methods), forge-model ports.rs, forge-sdk types.rs and tools.rs, forge-apply setup and desired ports, the forge-tools dialect, and the lsp.rs and typescript types traits. One real function is missing too: `forge-app/src/apply/round.rs:135 command_line`, the concept fresh-r2 calls "command line shown from a unit's directory". List: `_fn_unlisted.txt`.
- b) **Consts and statics.** 362 in product crates, with no rows. 27 are named nowhere in the inventory, for example EDIT_BUDGET, CHANGE_BUDGET and REPORT_BUDGET (check policy.rs:246), the selector HTTP codes and prompt words (capabilities selector.rs:93-160), and REQUIRES, CLASSIFIER, PEP440 and MAPPING (ecosystems python). List: `_consts_unmentioned.txt`.
- c) **53 types in `conv/types.tsv` have no row.** 23 are in forge-check, mostly the policy.rs enums: PhaseMode, RuleSet, AfterFailure, Rewrites, Fixes, AdviceRules, AdviceShown, Relative, Elsewhere, BranchBase, Cap, ByFile, BaseComparison and InEdit, plus outcome Origin and Part, change Request and Ground. 28 are in forge-packs, including the same-named pairs Each ×3, Need ×2, Lock ×2, Names ×2, Installed ×2 and Decision ×2.
- d) **Crate roots.** The 11 lib.rs files (forge-app, apply, capabilities, check, guard, model, packs, sdk, services, tools; apply edit/mod.rs) have no rows. The public API surface was never inventoried (see G8).
- e) **Embedded engine data with no rows:** `crates/forge-capabilities/data/selector.yaml` (endpoint, model pin, key variable, timeout) and `triggers.yaml`, both read by include_str!.
- f) **Files listed in no batch:**
  - tests/e2e-cc (Python, shell and prompts; about 480 lines of harness)
  - .config/nextest.toml, whose filters and test groups name spec test ids (s06_10[12], s06_84-100): a second copy of test grouping
  - .cargo/config.toml
  - install.sh, npm/stage.mjs, npm/claude-forge/bin/claude-forge.js and python/pyproject.toml: distribution concepts (platform, version, download) beside forge-launcher and self_update
  - docs/scripts/check-pages.ts and data.ts
  - the 16 crate READMEs (DOC contradictions unchecked)
  - CONTRIBUTING.md and SPECS.md
  - .qlty/qlty.toml
  - fixtures/samples: 51 files that `git grep` shows referenced from nowhere outside fixtures/, so possibly DEAD
- g) **The 26 ADRs in design/adr were never checked against the code** (for example 0004 one concept one type, 0018 tool table once, 0020 one server lifecycle). An approved design the code has drifted from is a finding.

Close it by adding rows for a-f and running the per-batch prompt on them. For g, add one row per ADR decision with code evidence.

G7. **The error-handling (ERR) modality was never swept.** There are 1,372 sites of `unwrap_or_default()`, `.ok()`, `let _ =`, `unwrap_or(`, `.flatten()` and `Err(_)` in product crates, and 588 are cited nowhere. By crate: forge-packs 127, forge-app 91, forge-check 70, forge-extensions 64, forge-ecosystems 57, forge-tools 45. List: `_errsites.txt`.
Close it with a sweep that gives each site one of three verdicts: legitimate absence, swallowed error (ERR, with the input), or error turned into a default.

G8. **The public API surface (VIS and DR16 `unreachable_pub`) was never swept.** About 114 crate-root re-exports are named by no other crate:
- forge-check: 32 of 61
- forge-model: 28 of 78
- forge-tests: 20 of 41
- forge-capabilities: 11 of 52
- forge-launcher: 6 of 11
- forge-apply, forge-guard and forge-services: 4 each

The count is approximate, from a name search. Only 56 VIS findings exist, and the `unreachable_pub` lint cannot see these because the items are reachable from the root.
Close it with one row per `pub use` or `pub mod` item of each lib.rs, with its external users, and a VIS finding where there are none.

G9. **The error-type modality was never swept.** There are 46 `*Error` types in product crates. forge-cli, forge-ecosystems and forge-tests have no thiserror dependency (DR16: thiserror enums per library crate). Nothing checks whether variants duplicate across crates (fresh-r0 found 4 error-message copies by chance) or whether errors stay typed until the edge (DR7).
Close it with a pass that writes one row per error type and variant, assigns each failure meaning a concept, and records the DR7 and DR16 status of each crate.

G10. **Several codes were never applied, and some codes in use are outside the vocabulary.** INV5 (pack code talks to the engine only through forge-sdk) has 0 findings and was never checked as a code; fresh-r0 touched it twice by chance. DR11 has 0 findings and INV6 has 3.
ARCHITECTURE.md has 16 design rules, not 11, and DR12-DR16 were checked only incidentally:
- DR12 has 1 finding.
- DR13 has 2.
- DR14 overlaps INV4.
- DR15 has none.
- DR16 has 1.

The batches also used 14 codes outside the vocabulary: PACKDUP 102, PACKDRIFT 101, ARCHGAP 43, ENGINE 25, DOCDRIFT 20, SPECDUP 18, SPECCONFLICT 16, SPECCODE 15, CIGAP 14, ARCHWRONG 11, SPECGAP 5, TESTHOOK 1, DR12-DR16.
Close it with a rule-by-rule pass that, for each INV and DR (1-16), says where it is enforced (clippy, script, test), gives every violating site, or states "none, checked by <command>". Then map the extra codes onto the vocabulary in the final ledger.

G11. **Spec-to-test traceability is not done.** 121 of 959 spec items have no test named `sNN_MMM_*`: 06 has 39, 01 has 32, 08 has 16, 12 has 12. The ledgers mention untested items about 15 times. List: `_spec_untested.txt`.
Close it by giving each untested item one of three marks: definitional (no behaviour), behaviour tested under another id, or behaviour untested (a gap finding).

G12. **The concurrency and lifecycle modality is only partial.** The product crates have 21 thread spawns and 159 sync primitives (Mutex, OnceLock, LazyLock, atomics), and concurrent hook processes share state files. Fresh-r1 found "concurrent update of a shared state file" and "exclusive lock on a cache directory" late and by chance.
Close it with a sweep of every shared on-disk state file and lock. For each, record its writers, whether the write is atomic, its lock, and the race input.

G13. **Performance and parse-at-use (DR1) were never swept.** "Performance" appears 5 times in the inventory. Regexes are compiled at the point of use from pack data and fail silently with `.ok()?`:
- check keys/doc.rs:67
- ecosystems python/types.rs:38
- extensions docker/nonroot.rs:38, terraform/tflint.rs:138 and typescript test_runners/edit.rs:226
- ops/requirements.rs:32-53, which compiles three regexes on every call

This is both a DR1 problem (compile at load) and an ERR problem. Nothing checks how often the hook path reloads the catalog, recomputes the plan or re-reads files.
Close it by listing every parse, compile or read of pack data after load and every per-call recomputation on the hook path, with an owner at load for each.

G14. **Module structure and naming were not swept as a modality.**
- 17 type names reused across modules are adjudicated nowhere: EnvEntry, Fixes, KeyAtom, Lookup, Needs, Preferred, Publish, Replacement, RuleTests, SandboxEntry, Sealed, Side, Stdin, TestDep, ToolOff, Versions, WrittenFile. Most are forge-packs model/ against wire/ pairs, where "model types that are their wire format" (fresh-r0) was found only once.
- No pass judged whether module boundaries match concepts (forge-packs model/, wire/ and load/; support/ and util-style modules).
- No pass judged module-level dependency direction inside crates.

Close it with a model-against-wire pairing table (one row per pair, saying whether the model adds meaning) and a per-crate module map with each module's concept.

G15. **Some areas are under-represented** (findings per 1,000 lines):

| Area | Lines | Findings per 1,000 lines |
|---|---|---|
| forge-packs | 15.5k | 7.8 |
| forge-tests/tests | 19.7k | 8.4 |
| forge-extensions | 6.5k | 9.5 |
| packs/typescript | 19.4k | 5.6 |
| packs/kubernetes | | 5.9 |
| packs/python | | 6.8 |
| forge-core/tests | 0.5k | 2.0 |
| Other product crates (comparison) | | 14-18.5 |

The densest areas for comparison are forge-tools (18.5), forge-apply (16.7) and forge-app (16.5). forge-packs is the largest product crate and has half the density, and 28 of its types and 127 of its error sites are unread (G6c, G7).
Close it with a second full-read pass of forge-packs (load/, model/ and wire/), forge-extensions and packs/typescript, by a different reader.

G16. **Data hygiene.**
- 24 DUP findings have no `others`.
- 6 defects have no input (d28: the INV8, capabilities.mdx, writing-packs.mdx and architecture.py Cargo readers, codemap areas, forge.lock readers).
- 261 `same_as` references point at lines inside no inventoried function (types or consts, so unverifiable by id).
- Some `same_as` values are non-normalised paths (`crates/forge-capabilities/src/../data/triggers.yaml`, `forge-packs/src/load/../wire/mod.rs`).

Close it by fixing these records while building the final ledger (G2).

G17. **Generated or derived documents are only partly checked.** schemas/ (14k lines) is guarded by `crates/forge-packs/tests/schemas.rs` (s02_50) and is not a second owner. But nobody checked its description texts, which come from the wire doc comments, against the spec. The CI comment at ci.yml:40 and architecture.py:6 say an "`schemas` example" writes the directory, and no example exists (a DOC finding that is not recorded).
Close it by recording that DOC finding and comparing the schema descriptions with the spec definitions for the 12 file kinds.
