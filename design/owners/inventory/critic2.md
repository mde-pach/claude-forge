# Completeness critic, second pass (2026-12-17)

Repository: forge-ui worktree at 7c3c5a72 (read only). Inputs: `close/*` (closers and `.ver.json`), `final/ledger.jsonl` (7,210 records, 3,542 findings, written 12:19), `final/canon.tsv`, `final/stats.json`, `final/accounting.json`, `final/sweep-r*.json`, `final/fresh-r*.jsonl`, `final/r*w/verdicts.jsonl`.
Evidence lists written by this pass are in `inv/critic2/`. The one new confirmed finding is in `inv/critic2/findings.jsonl`.

## Verdict per gap

| Gap | Status | Evidence (command output) |
|---|---|---|
| G1 sweeps converge | **OPEN** | Final blind rounds give fresh r0 = 8 (2 defect, 2 drift), r1 = 18 (7 defect, 3 drift), r2 = 6 (2 defect, 2 drift: `install.sh download source` DRIFT defect, `shell command action environment and placeholders` GAP defect). No round reached 0 new defect or drift. Round r2 repeated r0's modalities (value flow, names-and-bodies, co-change) instead of new ones. The "in-ledger" matches are also unverifiable and at least one is wrong (N4). |
| G2 merged ledger | closed, with errors | One record per concept: 7,210 records, 7,210 unique names, every code in the vocabulary, 0 unknown severities. However, refuted claims are still present (N2), and `stats.json` and `accounting.json` (11:08) predate the r1/r2 merges (stats: 7,198 concepts and 3,510 findings; ledger: 7,210 and 3,542). |
| G3 canonicalisation | **PARTLY OPEN** | `canon.tsv` has 15,158 rows. 1,213 implementation sites are `owner` or `copy` in two or more records, and 304 of them are `owner` in one record and `copy` in another (`critic2/_c2_shared_sites.txt`). Synonym clusters survived. Examples: `directories never scanned as project sources` / `Forge, git and Claude directories never sources` / `directories that are never units` / `paths that are Forge's, git's or Claude Code's own` (all owned at forge-model files.rs:15). Also `.forge directories that are Forge's outputs` / `.forge output directories excluded from plan inputs`, `Forge's release repository` / `download url of Forge releases` / `install.sh download source`, `word text without its quotes` / `single-quote removal` (both at guard lex.rs:105), and `server start lock` / `lock file opened for a lock` / `exclusive lock on a test project install` (release.rs:41 is owner, owner and local respectively). `whether a path is strictly below a directory` is still not in canon (stats `records_not_in_canon`). |
| G4 two-owner pairs | closed | c04: "list 56, items 56, missing [], extra []", 21/21 verdicts confirmed. The pattern recurs in the final ledger, though (N1). |
| G5 unsure verdicts | closed | 65 unsure lines and 65 items in c05-a+b (50 confirmed, 15 refuted). The grouped item "M57-M61, M65-M73" judges each sub-id in its text. One new unsure remains in c07-err-0.ver ("ephemeral launcher with no installed places names an empty place": "not re-read beyond the line"). |
| G6 a-g never inventoried | closed | (a) 129 fns, 195 items = 195 rows. (b) 362 consts: "grep gives 363 lines; 362 items match" (the extra hit is a `const fn`). (c) 53 types. (d) the verifier judged the 4 crate roots the closer skipped (core, ecosystems, extensions, launcher). (e) selector.yaml and triggers.yaml. (f) 199 files, "0 missing, 0 extra". (g) 109 items over 26 ADRs. Residual: 6 of 11 `macro_rules!` definitions have no row anywhere (N6). |
| G7 ERR modality | **PARTLY OPEN** | `gaps/err-0*.txt` cover 1,141 of 1,372 sites, each with one verdict. The other 231 were left out as "already cited", but citation meant a row location, not an ERR verdict. 108 of them have no ERR/DR5/DR7 finding within 3 lines and no three-way verdict (`critic2/_c2_err_unjudged.txt`, e.g. forge-app pack/mod.rs:73 `parse_strict(&text).unwrap_or(Value::Null)`, exec.rs:51). |
| G8 public API | **PARTLY OPEN** | c08 gave 1,837 rows for top-level pub items. Its verifier refuted completeness: "About 1,170 pub methods were never given rows" (core 214, packs 168, model 139, tools 87, sdk 74, apply 53, services 48, capabilities 40, check 33, guard 33, app 20, launcher 5, tests 255). Methods such as triggers.rs:206 `fire` and support.rs:532 `code_places` are VIS causes. |
| G9 error types | closed | "210 type/variant keys; all present among the 233 items". 11 missed, all in the ledger (one at a shifted line, error.rs:21). |
| G10 codes | closed | c10-dr has 16 items (DR1-DR16) and c10-inv has 8 (INV1-INV8). The final ledger has 0 codes outside the vocabulary. |
| G11 spec traceability | closed | "121 of 121 items have one verdict; every untested item has a finding". The 3 refuted "tested-elsewhere" verdicts became missed findings, all in the ledger. |
| G12 concurrency | closed (weak) | 115 items, 37 findings, and the verifier judged 5 more items the closer missed. No completeness claim was recorded. 10 thread sites are named only by their rayon group, not by file:line. |
| G13 perf / DR1 | closed (weak) | 446 items over 10 site kinds (regex, glob, template, version, serde, keypath, catalog-load, hook-fn). No completeness verdict was recorded. 6 of the closer's "fine" items were refuted and filed. |
| G14 modules / names | closed | 226 duplicated type names, 550 module items and 16 dependency-direction items. All 95 wire type definitions have a ledger implementation within 3 lines. |
| G15 second read | closed | ext: 496 items, 0 missing. ts: 700 files, 0 missing. packs: 16 rows the closer's join dropped were judged by the verifier. |
| G16 hygiene | **PARTLY OPEN** | Fixed: 0 DUP without `others`, 0 defects without an input, 0 non-normalised paths. Still open: 2,374 `copy` implementations carry no `same_as` (593 of them in records with `owner_now: none`), and 2 findings have `verdict: unverified` (g02 F86 `config place of a code`, F123 `line of a key in a config text`). Also 38 `multi-*` records list fewer than 2 implementation sites (`_c2_multi_lt2.txt`, e.g. `content lint of Advice-prefixed text`, whose second side output.rs:130 is only in a difference) and 2 `same_as` targets are in no record (`block drift`, `launcher note`). |
| G17 derived docs | closed | The DOC finding is at architecture.py:6 with ci.yml:41. All 13 top-level schema descriptions plus data schemas were compared with spec 01/02/03/07 (2 findings: command, hook-managers). Property-level descriptions were not compared, which the critic did not ask for. |

## Checks asked of this pass

- **Refuted claims absent from the ledger: FAILS.** Records keep claims their verifiers refuted:
  - `value of an ini key`: DEAD smell "Ini::get is called only by forge-core's own tests" (ini.rs:91). Refuted by ver/g02 F37, and the code shows product callers at forge-apply setup/edit.rs:104 and :160.
  - `lexical normal form of a path`: DUP **defect** at relpath.rs:50 with input `"../a"`. Refuted by ver/g01 F106: "normal() is only given cwd.join(f), an absolute path … no input shows a defect".
  - `name \`Level\` across crates`: NAME smell. Refuted by close/c08-api.ver ("a re-export of the very item … forge-cli renames it because of its own bin-local type").
  - `whether a directory holds an entry` and `activatable environments of the root unit`: DUP drift "activate checks holds with is_file". Refuted by ver/g01 F38 and M64: "different fields … no copy and no defect".
  - Differences refuted by ver/g01 but still in records:
    - `paths a tool call names`: the D1 `~/notes.md` → "repo_path None, the mirror copies a file that does not exist" (actually `Some("~/notes.md")`, nothing mirrored); the D2 `~/proj/pyproject.toml` → "repo_path None"; the D3 relative `a.txt` (dead branch, no input). The DUP defect and drift inputs restate D1 and D2.
    - `changed paths of the working tree`: the `.git/x` half of the D3 difference.
    - `entries of a directory matching a one-name glob`: input `.*.pth` (M55 D1).
  - `accounting.json` labels refuted close/c10-dr#34 (DR5) as "in record". It is absent from the ledger, but the label is wrong.
- **multi-\* records have owner_should and enforce: FAILS on 3, and is nominal on ~325.**
  - Placeholders: `index of the spec chapters` (enforce `?`), `repository root of the docs scripts` (`?`) and `trial name of a pack test case` (`-`).
  - 325 multi records have an enforce that names no mechanism: "Shared data", "One rule", "Shared utils", "Harness helper", "None beyond the LSP map". stats.json counts 313 of the 1,173 multi records among its 558 `enforce_names_no_mechanism`. List: `critic2/_c2_multi_nomech.txt`.
- **Every defect has an input: holds** (0 of 354+ defects lack one). Some inputs are refuted, though (see above).

## Gaps the first critic did not name

- **N1. The two-owner pattern reappears inside the final ledger.** 140 records have status `single` but `owner`/`copy` implementations in two or more files, and none is judged as copy, delegate or layering (`critic2/_c2_single_multifile.txt`). Examples:
  - `download failure`: forge-core http.rs `HttpError` vs forge-tools provision.rs:154 `ProvisionError::Checksum`.
  - `audit status of a rule in a unit`: forge-app audit.rs vs forge-tools audit.rs.
  - `environments of a unit`: forge-app environments.rs vs forge-tools unit.rs.
  - `directory of a test project`: app install.rs `TEST_PROJECT_HASH_LEN` vs core home.rs.
  - `dry run of a setup command`: round.rs vs remove.rs.
  - `SessionStart git context limits`: budgets.rs vs events.rs.

  Many are model/wire/load layers, which are fine, but none is judged.
- **N2. Refuted claims persist** (listed above). The assembly dropped refuted findings only when the finding's `src` named the refuted id. Findings merged without `src` (`src: None`) and differences were never filtered.
- **N3. Concepts overlap after canonicalisation** (G3 row above). 304 sites are owner in one record and copy in another. Until those are merged, "exactly one owner per concept" cannot be counted.
- **N4. Sweep matches are untraceable, and one is wrong.** All 274 `in-ledger` verdicts (r0 90, r1 88, r2 96) carry no record id and no reason.
  - Re-matching by code and location leaves 12 without a same-code finding near any cited site.
  - Reading those 12 found one real miss: **s0-01 `untyped-packages` is a GAP defect absent from the ledger**, now confirmed in `critic2/findings.jsonl`. The python pack declares the setting, spec 07 and the docs show it, and nothing reads it. The fresh counts behind G1 are therefore undercounts.
- **N5. Accounting by co-location.** `accounting.json` counts 1,693 source findings as accounted because a record citing their source has findings in the same file. For 39 of them, no finding of that code exists in that file (`critic2/_c2_loose.txt`; most are old codes such as PACKDRIFT mapped to another code). 726 `fam/` ones cannot be resolved to content at all. The sweep and fresh rounds r1 and r2 are outside the accounting (built at 11:08).
- **N6. Macros were never inventoried.** 6 of 11 `macro_rules!` definitions have no row in p1, close or the ledger: forge-core ids.rs:193 `path_methods!` and :210 `item_methods!`, forge-packs catalog.rs:36 `by_id!`, load/cond.rs:48 `named!`, model/data.rs:203 `engine_data!`, and forge-sdk registry.rs:34 `contracts!`. The methods they generate are invisible to the fn lists that G6a and G8 used. forge-packs build.rs was also declared "out of src scope" by c15-packs.ver, although it has 5 ledger implementations.

## Still open, and what closes each

1. **G1**: run blind rounds with modalities not used yet, such as:
   - spec item → code path, behaviour by behaviour
   - docs pages against code
   - pack-declared settings and data names against their readers
   - CLI flag against effect
   - test assertion against spec text

   Each `in-ledger` verdict must name the record and the finding. Stop at the first round with 0 new defect or drift.
2. **N2**: re-run assembly filtering on every refuted verdict, including M-level differences and `src: None` findings. Drop or correct the 8 listed claims, then re-verify by grepping the ledger for each refuted id and input.
3. **G3/N3**: merge the 304 owner-vs-copy sites and the synonym clusters named above, and add `whether a path is strictly below a directory` to canon. Then recount "one owner per concept".
4. **N1**: judge each of the 140 `single` records with owners in several files as layering, delegate or copy. Set status `multi-*` with differences where they are copies.
5. **G7**: give the 108 cited-but-unjudged error sites the three-way verdict (legit absence / swallowed / defaulted). Re-read the 1 remaining unsure c07 item.
6. **G8**: add one row per pub associated item (about 1,170 methods and consts of pub types), with external users and a VIS finding where only the defining crate calls it.
7. **G16**:
   - give `same_as` to the 2,374 copy rows (or an explicit `same_as: none` where no owner exists)
   - verify the 2 `unverified` findings
   - complete implementations for the 38 multi records with fewer than 2 sites
   - replace the 3 placeholder enforce/owner_should values and the ~325 mechanism-less enforce texts with a named mechanism (test id, clippy lint, CI script, load refusal, visibility)
   - regenerate `stats.json` and `accounting.json` from the 12:19 ledger, including the sweep and fresh rounds r1 and r2
8. **N4**: re-match the 274 in-ledger sweep verdicts with a record id, and merge s0-01 (`critic2/findings.jsonl`) into the ledger.
9. **N5**: replace "record sources + same file" accounting with content matching (same code or mapped code, same site). Resolve the 39 weak ones and the 726 unresolvable `fam/` ones.
10. **N6**: add rows for the 6 macro definitions and for the items they generate, and bring forge-packs build.rs into scope.

G4, G5, G6, G9, G10, G11, G12, G13, G14, G15 and G17 are closed. G12 and G13 are closed without a recorded completeness check.
