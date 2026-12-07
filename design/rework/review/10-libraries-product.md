# Library audit: product crates (crates/ except forge-tests)

Read-only audit of branch forge/rework, 2026-12-06. Nothing was built and no repository file was edited.
Crate health comes from the crates.io API: latest version, last update, total downloads, licence.
"In tree" means the crate is already in Cargo.lock as a dependency of something else (`cargo tree --offline -i`), so adopting it adds no new crate to the build.

No product module named below has `#[test]` unit tests. Parsing and editing are covered only by behaviour tests in forge-tests, and D.14 plans unit tests for the pure cores (globs, templates, format editors, shell parsing).
So "tests we could drop" mostly means **D.14 tests that never need to be written**. The behaviour tests (s05_81, the s10 removal tests, s11_23) check Forge's own contract and stay.

---

## Ranked adoptions

### 1. jsonc-parser (CST): JSONC reading and byte-span editing. Verdict: adopt partly, after a spike
- **Hand-written code:**
  - `forge-core/src/jsonc.rs` (302 lines): a positional parser that keeps spans.
  - `forge-tools/src/config/json_edit.rs` (292 lines): `JsonDoc` with append, set_absent, remove_item, remove_value, prune and collapse, splicing text by span with inferred indent.
  - The span-based parts of `JsonDialect` in `forge-tools/src/config/dialect.rs:387-545` (about 80 lines).
  - `forge-app/src/pipeline.rs:155`, which uses `parse_tree`.
- **What the crate offers:** `jsonc_parser::cst`, a lossless tree that keeps comments and whitespace. It has get, append, insert, `object_value_or_set`, `remove`, array append and remove, and `to_serde_value`. It infers the file's indent, newline kind and trailing-comma style.
- **Health:** 0.34.2, released 2026-12-04, 14M downloads, MIT. Maintained by dprint/deno. Every dependency is optional, so the cst feature with serde_json adds almost nothing.
- **Fit:**
  - Reading is fully covered.
  - Editing is covered in shape. The docs do not say whether `remove` takes back exactly the comma and whitespace that `append` added.
  - Forge needs `forge apply` removal to give back the original bytes. **This must be settled by a spike:** insert then remove on our fixtures (s05_81, s10 remove), compare bytes.
  - Two more differences:
    - Our `TooDeep` and error kinds differ from the crate's errors (only the message text changes).
    - The CST is `!Send` (Rc). That is fine for single-file edits.
- **Lines deleted:** about 500 of the 670, leaving a thin adapter (`JsonDoc` over the CST, about 120 lines).
- **Tests:** D.14 needs no JSONC parser or editor unit tests. Keep s05_81 and the s10 removal tests.
- **Risk:** medium. The CST's choice of single-line or multi-line output may differ from ours, which changes the bytes Forge writes. Those bytes are pinned only by our own tests, and there is no backward-compatibility constraint.

### 2. tree-sitter TypeScript (via ast-grep-language, in tree): scanning TypeScript by hand. Verdict: adopt, after a spike
- **Hand-written code:** `forge-ecosystems/src/typescript/tsscan.rs` (559 lines). It skips trivia, strings and groups and finds type heads, `name_at`, `top_level_names`, `alias_members`, `heritage`, `in_import` and `key_position`. Word helpers in `forge-ecosystems/src/lsp.rs:136-183` support it.
- **What the crate offers:** a real TypeScript syntax tree with node kinds (`type_alias_declaration`, `extends_clause`, `implements_clause`, `import_statement`, `property_signature`, …) at byte offsets.
  - ast-grep-language is already built with `tree-sitter-typescript` for forge-check and forge-extensions.
  - forge-ecosystems would only add the dependency line.
- **Health:** tree-sitter-typescript 0.23.2, 22M downloads, MIT. The pin comes from ast-grep.
- **Fit:**
  - The positions come from tsserver (byte offsets), and tree-sitter answers node-at-offset directly.
  - Tree-sitter recovers from errors, so partial text still gives a tree.
  - `bindings` (text rewriting, lines 519-559) stays ours.
- **Lines deleted:** about 350, leaving about 200 of queries.
- **Tests:** D.14 needs no scanner unit tests.
- **Risk:** medium. The behaviour must match the ported `types_typescript.mjs` scanners on the existing type-service cases.

### 3. strum: tables that map enums to strings. Verdict: adopt
- **Hand-written code:**
  - About 25 `as_str`/`name`/`label`/`key`/`word` match tables, about 80 match arms. Examples: `forge-core/src/output.rs:203-220` (`NoteKind`, which also has `#[serde(rename_all)]`, so the names are written twice); `forge-packs/src/model/items.rs:394, 646`; `forge-packs/src/model/condition.rs:343, 402`; `forge-packs/src/model/code.rs:56`; `forge-packs/src/issues.rs:58`; `forge-packs/src/load/items.rs:896`; `forge-hooks/src/event.rs:66`; `forge-hooks/src/store.rs:107`; `forge-sdk/src/error.rs:21`; `forge-capabilities/src/select.rs:43`; `forge-tools/src/resolve.rs:45`; `forge-guard/src/permission.rs:60`; `forge-services/src/lifecycle.rs:44`; `forge-app/src/report/mod.rs:86`; `forge-app/src/report/build.rs:819`; `forge-check/src/functions/tests.rs:60`; `forge-extensions/src/supply_chain/new_deps.rs:88`.
  - About 10 `Display` impls that only forward to these tables, and 3 hand-kept `pub const ALL: [...]` arrays.
  - String-to-enum matches such as `forge-app/src/self_update.rs:28-35`. That one can also be plain serde `rename_all`.
- **What the crate offers:** `#[derive(IntoStaticStr, Display, EnumString, VariantArray)]` with `#[strum(serialize_all = "kebab-case")]`, taking its names from one attribute.
- **Health:** 0.28.0, 839M downloads, MIT, in tree (jsonschema depends on it, `strum_macros` included).
- **Fit:** exact. Engine-wide names stay in one attribute per enum, next to serde's.
- **Lines deleted:** about 200.
- **Tests:** none are needed for the tables.
- **Risk:** low. It is one more proc-macro, but already compiled.

### 4. Typed records through serde (`toml`, `toml_edit`), already dependencies. Verdict: adopt
- **`forge-apply/src/record.rs`:**
  - The record is written by hand: `q`, `key_list`, `value_line`, `table` and `render_store`, lines 479-567 (about 90 lines).
  - Six `Wire*` structs (157-236) each carry a flattened `other` map only so that `Reader::unknown` can report extra keys.
  - `toml::to_string` on `Serialize` structs with `Vec<…>` fields gives the same `[rules]` tables and `[[files]]` arrays of tables, in field order.
  - The unknown keys are still collected (keep the one flattened map at the top, or use `deny_unknown_fields` and accept only the first error).
  - Spec 10 pins the byte layout. Check what `toml` writes (blank lines between tables) and adjust the spec where only a blank line differs. There is no backward-compatibility constraint.
  - **About 90 lines deleted.**
- **`json_to_toml` is written twice:** `forge-apply/src/setup.rs:156-180` and `forge-tools/src/config/dialect.rs:210-235` (`to_toml`).
  - toml_edit's `serde` feature (`toml_edit::ser::ValueSerializer`) turns a `serde_json::Value` into a `toml_edit::Value`.
  - **About 45 lines deleted.**
- **Risk:** low, but layout differences need checking.

### 5. JSONPath (RFC 9535) as the one key-path language. Verdict: adopt partly; settle the syntax first
- **Hand-written code:** three path languages over JSON values.
  - `forge-check/src/exec/keys/path.rs` (273 lines): `.` segments, quoted names, `*`, `/regex/`, `{a,b}`, `[k=v]`, `[k=*]`, `a|b` alternatives, and match captures.
  - `forge-model/src/doc.rs` `navigate` (about 40 lines): `*` and per-segment `a|b`.
  - `forge-tools/src/read/json.rs:132-180` (`values` and `holds`): `name[]` and `*`.
  - JSON-pointer filling in `forge-tools/src/config/mod.rs:547` and `forge-tools/src/audit.rs:457`.
- **What the crate offers:** a standard query syntax: names, `*`, `[?@.k=='v']` filters, `match()`/`search()` regex functions and unions. Located results (normalized paths) let wildcard matches be read back as the captures.
- **Health:**
  - jsonpath-rust: 1.0.13, released 2026-11, 118M downloads, MIT.
  - serde_json_path: 0.7.2, last release 2025-02, 3.6M downloads, MIT, depends on nom and inventory. The more RFC-faithful of the two, but less active.
- **Fit:**
  - `a|b` (the first path that exists) stays ours, as a list of paths in YAML.
  - The `[k=*]` index becomes `[*]` plus a filter.
  - Regexes become I-Regexp, not fancy-regex. Lookaround would be lost, so check whether any pack uses it.
  - Every pack's key paths change syntax. That is allowed (no users), but it is pack churn.
- **Lines deleted:** about 300, and one owner.
- **Tests:** D.14 needs no path-parser unit tests.
- **Risk:** medium. If the owner prefers the current syntax, keep ours but make `keys/path.rs` the single owner (review 7.1 / 2.3). Most of the gain is having one owner, not the crate.

### 6. imara-diff for `forge diff` (already a dependency). Verdict: adopt
- **Hand-written code:** `forge-app/src/report/unified.rs` (86 lines) computes the longest common subsequence in a full n×m table and prints hunks by hand. This is O(n·m) time and memory: two 10k-line files make a 400 MB table.
- **What the crate offers:** imara-diff 0.2.0 is already used by forge-check (`change.rs`). It ships `Diff::unified_diff`, `UnifiedDiffConfig` and `BasicLineDiffPrinter` (`imara-diff-0.2.0/src/unified_diff.rs`).
- **Lines deleted:** about 70. This also fixes the quadratic cost.
- **Also:** review 5.9's "lines the change added, computed three ways" (`pinned_requirements.rs:31-45`, `docs/mentions.rs:267-290`) should sit on the same imara-diff owner.
- **Risk:** low. Hunk grouping may differ slightly. s11_23 checks the shape.

### 7. rustix (already a direct dependency of forge-cli) and std `File::lock` for processes and locks. Verdict: adopt
- **Hand-written code:**
  - Because of `unsafe_code = "deny"`, Forge spawns the `kill` binary:
    - `forge-core/src/world/proc.rs:361-369` (`kill -KILL -- -pgid`)
    - `forge-check/src/interrupt.rs:140`
    - `forge-services/src/lock.rs:20-23` (`kill -0 pid` as a liveness probe)
  - `forge-services/src/lock.rs` (61 lines) is a lock directory holding a pid file. It takes over the lock when the holder is dead and polls in a sleep loop.
- **What the crate offers:**
  - rustix has a safe `rustix::process::kill_process_group(pid, Signal::KILL)` and `test_kill_process`. It is already in tree (tempfile and tar depend on it, and forge-cli uses it for termios).
  - std `File::lock` and `try_lock` are already used for the store and release locks (`forge-hooks/src/store.rs:193`, `forge-launcher/src/download.rs:102`, `forge-tools/src/provision.rs:684`). The OS releases these locks when the process dies, so stale-lock takeover goes away.
- **Lines deleted:** about 45. The bigger gain is no subprocess per kill or probe, and no dependence on `kill` being on PATH. That needs rustix as a forge-core dependency, which fits the World port.
- **Risk:** low.

### 8. jsonschema's typed error kinds (already a dependency). Verdict: adopt
- **Hand-written code:** `forge-packs/src/wire/mod.rs:166-223` (`report`):
  - It detects anyOf/oneOf failures by English message text ("not valid under any of the schemas listed in the 'anyOf'").
  - It runs `validator.evaluate` a second time to find the branch errors.
  - It parses `additionalProperties` keys out of the message by splitting on quotes.
  - It filters `is not of type "null"` by message suffix (review 1.16).
- **What the crate offers:** jsonschema 0.60.2's `ValidationErrorKind::AnyOf { context: Vec<Vec<ValidationError>> }` and `OneOfNotValid { context }` already carry each branch's errors (`jsonschema-0.60.2/src/error.rs:259, 319`). `AdditionalProperties { unexpected }` and `Type { .. }` are typed.
- **Lines deleted:** about 40. Upgrades no longer break on message wording.
- **Risk:** low.

### 9. rayon: three hand-written thread pools. Verdict: adopt partly
- **Hand-written code:**
  - `forge-core/src/parallel.rs` (26 lines): a strided map.
  - `forge-app/src/pack.rs:690-718`: a queue pool with streaming emit.
  - `forge-check/src/run.rs:751-773`: chunks of `cores` jobs with a barrier per chunk, so each chunk waits for its slowest job.
  - These are review 2.20's three pools.
- **What the crate offers:** `par_iter().map().collect()` (ordered, re-raises panics), work stealing, and `scope`/`spawn` with a channel for streaming.
- **Health:** 1.12.0, 726M downloads, MIT/Apache. rayon and rayon-core would be new; crossbeam-deque and crossbeam-epoch are already in tree through ignore.
- **Lines deleted:** about 60. The barrier inefficiency in forge-check goes too.
- **Risk:** low. The jobs spawn processes. rayon's pool size equals the core count, as now.

### 10. tempfile (in tree; move it from forge-tests to a normal dependency) for atomic writes. Verdict: adopt partly
- **Hand-written code:** `forge-core/src/fs.rs:31-107` (`unique_sibling`, which seeds its randomness from `RandomState`; `TempPath`; `write_atomic_mode`).
- **What the crate offers:** `tempfile::Builder::new().permissions(..).tempfile_in(dir)`, then `persist(path)`, plus `tempdir_in` for `TempPath`'s directory use.
- **Lines deleted:** about 40.
- **Risk:** low. Check that `Mode::Keep` (copying the old file's mode) still works; that stays as about 3 lines of ours.

### 11. percent-encoding (in tree, via ureq and jsonschema) for `file://` URIs. Verdict: adopt
- **Hand-written code:**
  - `forge-ecosystems/src/lsp.rs:84-120` (`uri`, `path_of`). Its decoding is lossy for bytes that are not UTF-8.
  - `forge-services/src/client.rs:23-35` (a second `uri`).
- **What the crate offers:** `utf8_percent_encode` with an `AsciiSet`, and `percent_decode`.
- **Lines deleted:** about 35, and one owner.
- **Risk:** low.

### 12. The ESLint flat-config dialect through tree-sitter (in tree). Verdict: adopt partly
- **Hand-written code:** `forge-tools/src/config/dialect.rs:631-715, 882-924` (`closing`, `export_span`, `import_paths`, `module_candidates`), about 130 lines of scanning JavaScript text by hand.
- **What the crate offers:** the TypeScript/TSX grammar from ast-grep-language parses JavaScript too. `export_statement`, `array` and `import_statement` nodes give the spans.
- **Lines deleted:** about 80.
- **Risk:** low to medium. forge-tools gains an ast-grep dependency, but it is already compiled for the workspace.

### 13. Small replacements
- **`forge-tools/src/serve.rs:193-236`** (`first_match` and `wildcard`) is a third glob implementation (review 3.12).
  - Either use `forge_core::glob` against a directory listing, or the `glob` crate (0.3.4, 789M downloads, MIT/Apache, no dependencies), whose results come sorted.
  - About 40 lines. **Adopt; prefer our own glob, which keeps one dialect.**
- **lsp-server (0.10.0, 2026-10, rust-analyzer, MIT/Apache)** for LSP framing and typed messages:
  - `read_frame`/`write_frame` (`forge-services/src/rpc.rs:20-61`), the LSP side of `Incoming`, and about 20 hand-built `json!({"jsonrpc":"2.0",…})` messages in `hub/service.rs`, `mcp.rs` and `rpc.rs`.
  - About 60-80 lines.
  - Fit is partial: the tsserver protocol stays ours. The crate is built for servers, but `Message::read`/`write` work on either side. A body that is not JSON becomes an error, where ours becomes null. It brings crossbeam-channel and log.
  - **Adopt partly / optional.** The bigger win is review 6.9's single supervised-child relay. Three serde structs of our own (about 25 lines) would give most of the typing without the crate.
- **`forge-launcher/src/pin.rs:160-181`** (`is_exact_semver`, 20 lines). The `semver` crate (1.0.28, 1.3B downloads, no dependencies) is strict semver 2.0.
  - **Optional.** Only if the launcher may take a new crate; otherwise keep.

---

## Already-depended crates that are under-used

| Where | What | Fix |
|---|---|---|
| `[workspace.dependencies]` | **globset, blake3, include_dir, libc, rmp-serde and wait-timeout are declared but no crate uses them** (checked every `crates/*/Cargo.toml`) | Delete the 6 lines |
| `forge-app/src/report/unified.rs` | Hand-written LCS diff while imara-diff is in the workspace | Use `unified_diff` (item 6) |
| `forge-apply/src/record.rs` | TOML written by hand while `toml` serializes | Use serde (item 4) |
| `setup.rs` and `dialect.rs` | `json_to_toml` written twice | Use toml_edit's `serde` feature (item 4) |
| `forge-packs/src/wire/mod.rs` | jsonschema errors judged by message text | Use typed `ValidationErrorKind` (item 8) |
| `forge-services/src/lock.rs` | pid-dir lock plus `kill -0` while std `File::lock` is used elsewhere | Use `File::lock` (item 7) |
| forge-cli's rustix | Used only for termios; `kill` is spawned as a process | Use `rustix::process` (item 7) |
| forge-extensions saphyr | A second YAML stack beside `forge_core::yaml` (review 5.17) | Use `forge_core::yaml`, then drop `saphyr` from the workspace |
| tempfile | Only a dev dependency, while `fs.rs` writes its own temp-and-rename | Item 10 |
| ast-grep-language (TS grammar) | Not used where TypeScript or JavaScript is scanned by hand | Items 2 and 12 |
| ignore/walkdir (in tree) | Four hand-written repository walks (`forge-extensions` support/walk.rs, `openapi/specs.rs`, `forge-ecosystems/src/typescript/types.rs:636`, …) | First choice (review 5.2): use the engine's `listing`, delete the walks. If one walk must stay, use `ignore::WalkBuilder` (standard hidden and gitignore rules) |

---

## Keep ours (with the reason)

| Code | Crate weighed | Why keep |
|---|---|---|
| `forge-core/src/ini.rs` (158 lines) | rust-ini, configparser | The spec says "as Python's configparser reads it": `[DEFAULT]` inheritance, lowercased keys, indented continuation lines, duplicate refusal. rust-ini has no continuations or DEFAULT inheritance, and neither crate keeps formatting for `ini_add`. |
| `forge-core/src/yaml.rs` (273 lines) | saphyr, serde_yaml successors | Already a thin policy layer on saphyr-parser events: refuses anchors, tags and duplicates with line numbers, and resolves the YAML 1.2 core schema. No crate offers this strict mode. |
| YAML edited by hand in 5 places: `setup.rs:464` yaml_add, `edit/block.rs:114-157`, `forge-services/src/mcp.rs:148-186` settings_text, `forge-app/src/forge_yaml.rs` (113 lines), `dialect.rs:547-625` (about 250 lines in all) | yaml-edit 0.3.6 (lossless and rowan-based, but Apache-2.0, 450k downloads, one maintainer, 8 releases in 4 months; removal byte-exactness undocumented) | Too young to own the removal guarantee. Gather the five into one YAML dialect (review 6.7) and revisit yaml-edit later with a byte round-trip spike. |
| `forge-core/src/glob.rs` (257 lines, compiled to fancy-regex) | globset, wax | The spec's hidden-segment rule (a wildcard never enters a `.` segment unless that segment is written literally, 03.16) is not expressible in globset. Keep it, and delete the unused globset dependency. |
| `forge-core/src/shell.rs` (16 lines) | shlex::try_quote | 16 lines; not worth a dependency. |
| `forge-core/src/relpath.rs` (32 lines) | path-clean, normpath | Tiny, and its exact `..` semantics are documented. The review's issue is the 3 extra copies (5.15, 6.14), not the owner. |
| `forge-core/src/version.rs` | semver | It already delegates to nodejs-semver (npm ranges are the pack syntax). Good use. |
| `forge-core/src/world/git.rs` (git CLI) | gix | gix adds hundreds of crates and a long build, and working-tree status and diff support is incomplete. The CLI wrapper is 300 lines. |
| `forge-core/src/world/http.rs` | reqwest | Already ureq, used properly (limits, proxy, platform verifier). |
| `forge-core/src/world/proc.rs` (process groups, timeouts) | process-wrap, wait-timeout | It is World-port specific (env snapshot, colour policy, ETXTBSY retry). Only the `kill` spawning should go (item 7). The polling wait is fine; wait-timeout is unused and should be deleted. |
| forge-guard `line/lex.rs` and the option walkers | brush-parser, conch, lexopt | tree-sitter-bash is already the parser. The hand lexer is the deliberate conservative fallback for syntax errors (04.108), which a strict parser would just reject. lexopt has no word indices, no `+` options and no single-dash long options, all of which foreign commands need. Do review 6.1's single tokenizer in our code (about 60 lines). |
| Templates (8 fillers) | leon, minijinja, strfmt | The real cost is having 8 owners. One `{name}` owner is about 30 lines. Shell or pointer escaping and whole-word list expansion (`{args}`) are not in leon, and minijinja changes the syntax. |
| `forge-sdk/src/version.rs` PEP 440/508 by regex (about 60 lines) | pep508_rs, pep440_rs (last releases 2025-01 and 2024-12; upstream moved into uv's internal crates) | Forge only needs a requirement's "lowest admitted version" as a lenient approximation. Adopt pep440_rs only if wrong answers appear (`!=`, `<`, local versions). |
| Lockfile and manifest readers (uv.lock, pnpm-lock, package-lock, yarn, bun, Pipfile.lock) | Lockfile crates | Each is 10-25 lines over toml, yaml or json values. A crate per format adds more than it removes. |
| `forge-tools/src/provision.rs` and the launcher download | self_update | Pinned releases with sha256 checks, locks and a mirror are Forge-specific. The fix is review 3.8 (one installer), not a crate. |
| MCP relay (`forge-services/src/mcp.rs`) | rmcp | Pulls in a tokio async stack for a line relay. |
| `forge-core/src/world/home.rs` | directories, etcetera | Its layout is the spec's, read through the Env port. Those crates read the process environment directly, which breaks the World-port rule. |
| `forge-core/src/ids.rs` id macro | nutype | 60 lines of macro; another proc-macro saves little. |
| Report text (`forge-app/src/report`) | comfy-table, tabled | It prints no tables, only headings and lists. |
| kv-lines readers (`keys/doc.rs`, `forge-model/src/doc.rs`) | dotenvy | Their semantics are Forge's (`key[]` lists, duplicates become lists). Gather the two copies into one owner (review 7.1). |
| `forge-launcher/src/pin.rs` reading the first key by hand | toml | Deliberate (spec 12.21): it must not break when the rest of the record changes. |
| Templating in packs, the hook JSON protocol | n/a | Both already use serde. |

---

## Summary table

| # | Finding | Crate | Lines out (approx.) | New crates | Verdict |
|---|---|---|---|---|---|
| 1 | JSONC parser and span editor | jsonc-parser (cst) | 500 | 1 (no required dependencies) | Adopt partly, after a byte round-trip spike |
| 2 | TypeScript declaration scanner | tree-sitter-typescript via ast-grep-language | 350 | 0 | Adopt, after a spike |
| 3 | Three key-path languages | jsonpath-rust or serde_json_path | 300 | 1-3 | Adopt partly (syntax decision); otherwise keep one owner of ours |
| 4 | Enum-to-string tables | strum | 200 | 0 (in tree) | Adopt |
| 5 | Record TOML by hand; `json_to_toml` twice | toml and toml_edit serde | 135 | 0 | Adopt |
| 6 | O(n·m) unified diff | imara-diff | 70 | 0 | Adopt |
| 7 | Hand-written ESLint config scanner | tree-sitter (in tree) | 80 | 0 | Adopt partly |
| 8 | LSP framing and JSON-RPC by hand | lsp-server | 60-80 | 2 (lsp-server, log) | Optional; own serde structs are enough |
| 9 | Three thread pools | rayon | 60 | 2 | Adopt partly |
| 10 | Spawning `kill`; pid-dir lock | rustix and std `File::lock` | 45 | 0 | Adopt |
| 11 | Atomic write temp names | tempfile | 40 | 0 | Adopt partly |
| 12 | Schema errors read from message text | jsonschema typed kinds | 40 | 0 | Adopt |
| 13 | Third glob in serve.rs | `forge_core::glob` (or glob) | 40 | 0 | Adopt (our glob) |
| 14 | `file://` URI encoding twice | percent-encoding | 35 | 0 (in tree) | Adopt |
| 15 | Strict semver check in launcher | semver | 20 | 1 | Optional |
| 16 | Unused workspace dependencies | n/a | 6 manifest lines | -6 | Delete |
| n/a | INI, strict YAML, globs, git, guard lexer, templates, PEP 440, lockfiles, provisioning, MCP, home | various | n/a | n/a | Keep (reasons above) |

**Total if every adopt and adopt-partly item is taken:** about 1,900 product lines out, with almost no new crates (jsonc-parser and rayon are the only new ones in the main set). Items 1, 2 and 4-6 make up about 1,200 of those lines and need no change to pack syntax. Item 3 is the only one that changes what pack authors write.

**Order:**
1. Do the no-risk items first: 4, 5, 6, 10, 12, 14, 16.
2. Then spike 1 and 2 against the s05_81, s10 and type-service cases.
3. Settle 3 together with review 7.1/2.3's single owner for config documents.
