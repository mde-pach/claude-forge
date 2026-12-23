# codemap

A static, reproducible map of this repository: how its lines are distributed, and how its Rust functions call
each other. One command takes a snapshot of a revision as JSON; a second one puts any number of snapshots into
one self-contained HTML page, with a selector to view one and compare it with another.

Python 3.11 standard library only. Nothing is built and the checkout is never touched; `refresh` fetches `origin/main`.
`codemap.py` is the command; the modules beside it are its steps, in the order a snapshot runs them: `sources.py`
(a revision's files), `areas.py` and `lines.py` (each file's place and line counts), `cargo.py` (dependencies),
`rust_lexer.py`, `rust_syntax.py`, `rust_uses.py` and `rust_items.py` (a Rust file's functions), `calls.py` and
`call_graph.py` (the call graph), `rust.py` and `rust_measures.py` (the `rust` section), `snapshot.py` and `page.py`.

## Running it

The usual way: compare the local state (the working tree, uncommitted changes included) with `origin/main`, and
run it again whenever the local state has moved:

```sh
python3 scripts/codemap/codemap.py refresh        # out/base.json, out/local.json, out/codemap.html
```

`--base <rev>` compares with another revision. The pieces it runs:

```sh
# a snapshot of the working tree (what `git add -A` would commit)
python3 scripts/codemap/codemap.py snapshot --out scripts/codemap/out/worktree.json

# a snapshot of any revision, read with `git archive` in memory (run `git fetch origin main` first)
python3 scripts/codemap/codemap.py snapshot --rev origin/main --out scripts/codemap/out/origin-main.json

# one page with every snapshot given, in that order (the last is shown first, compared with the first)
python3 scripts/codemap/codemap.py page scripts/codemap/out/origin-main.json scripts/codemap/out/worktree.json \
    --out scripts/codemap/out/codemap.html
```

Without `--out`, `snapshot` writes the JSON to standard output. `--repo DIR` measures another checkout. A snapshot
takes about 4 to 6 seconds.

The same tree always gives the same JSON, byte for byte: keys are sorted, rows are in path order, and the only dates
are the commit's. A snapshot records `schema` (bump it when a measure changes meaning), the tool's version and a hash
of its source (`tool.source_sha256`), and the revision: commit, date, subject, and for the working tree the commit
it sits on and how many paths are uncommitted. Compare snapshots taken with the same schema; a different source hash
means the measures may have moved a little even on the same tree.

## What is measured

**Files.** Every regular file of the revision, except `.claude/` (local agent settings), `scripts/codemap/out/`
(this tool's own output) and the docs build products (`docs/**/node_modules`, `dist`, `.data`). Each file gets:

- an **area**: `crates`, `packs`, `spec`, `docs`, `schemas`, `design`, `ci-config` (`.github`, `.cargo`, `.config`,
  `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `rustfmt.toml`, `.gitignore`...), `e2e`
  (the top-level `tests/`), `fixtures`, `distribution` (`npm`, `python`, `install.sh`), `root-docs` (top-level
  Markdown and `LICENSE`), and `other` for anything else;
- a **group** inside the area: the crate, the spec chapter, the docs or design folder, or for a pack file its
  innermost pack, the nearest folder holding a `pack.yaml`, as a path under `packs/` (`typescript`,
  `typescript/nextjs`, `python/pytest/asyncio`). A pack's own group excludes its sub-packs; the page rolls them up
  into top-level packs on request, and the treemap nests them;
- a **part**: for a crate `src`, `tests`, `build` (`build.rs`), `examples`, `benches`, `manifest`, `readme`,
  `other`; for a pack the kind of file, from the innermost kind folder of its path inside its pack (`rules`, `policies`, `tools`,
  `roles`, `capabilities`, `catalogues`, `setups`, `commands`, `data`, `extensions`), or `pack.yaml`, `ecosystem`, `other`;
- a **kind**, which colours the treemap: Rust product, Rust tests (`tests/` of any crate, and every `.rs` file of a
  crate whose name ends in `-tests`), packs, spec, docs and design, schemas, CI and config, other.

**Lines and bytes**, per file and summed per part, group, area, kind and in total:

- `lines`: as `wc -l` counts them, plus one when the last line has no newline;
- `code`, `comment`, `blank`: they add up to `lines`. Rust is split by a real lexer (strings, raw strings, byte
  strings, chars, lifetimes, nested block comments); doc comments are comments; a line inside a multi-line string is
  code. YAML, TOML, shell, Python and Dockerfiles: a line starting with `#` is a comment. JS, TS, CSS: a line starting
  with `//`, or inside `/* */`. HTML, Astro, SVG: inside `<!-- -->`. Markdown, JSON and anything else: every
  non-blank line is content and counts as code;
- `bytes`: the file size. Binary files (a NUL byte in the first 8 KiB) count bytes only.

**Rust items**, for `.rs` files under `crates/`:

- **functions** with a body: free functions, methods and associated functions (`impl` blocks), default trait
  methods, nested functions. Each records its crate, file and line, `Type::name` label, visibility, whether it
  takes `self`, and a **role**: `test` (a `#[test]`-like attribute: `test`, `tokio::test`, `rstest`, `test_case`),
  `test-support` (other functions in `tests/`, in `#[cfg(test)]` modules or in a `-tests` crate) or `product`;
- **length**: lines from the `fn` keyword to the closing brace, comments and blank lines included (the span);
  also the non-blank lines. A histogram per role and per crate, median, p90, p95, mean, and the 30 longest;
- counts per crate: `struct`, `enum` and `trait` declarations, `impl` blocks (and trait impls), `match`
  expressions, match arms (`=>` tokens, so `macro_rules!` arms count too), the `unsafe` keyword, and each
  `allow(...)`/`expect(...)` lint inside an attribute (including `cfg_attr`).

**Calls**, in each function body (nested functions' bodies belong to them, not to the outer function):

- a call site is `name(`, `Path::name(` (with turbofish allowed) or `.name(`, read on the text with comments and
  string contents removed. Macros `name!(` are not calls (their arguments are still read). A capitalised name is a
  tuple struct or enum variant constructor and is counted apart, not as a call. `fn name(` is a definition;
- a call is **resolved** to definitions by name, then narrowed:
  - by what the caller can see: its own crate and the workspace crates it depends on (transitively; dev
    dependencies for tests); files under a crate's `tests/` only from that crate's tests; `#[cfg(test)]` modules
    only from their own file;
  - `.name(`: methods that take `self`. When the name is also a common standard-library method (`len`, `push`,
    `get`, `iter`, `map`... the `STD_METHODS` list) the call is never counted as resolved, only as ambiguous;
  - `Type::name(` / `Trait::name(`: functions in an `impl` of that type or trait; `Self::` uses the caller's
    impl type; `crate::`, `self::`, `super::` and `forge_x::` narrow to that crate's free functions; another
    lowercase qualifier to free functions whose module path contains it, unless `use` imported it from an external
    crate;
  - bare `name(`: free functions, preferring the caller's file, then the crate a `use` declaration imports the
    name from (none if it comes from an external crate), then the caller's crate;
- one candidate left: **resolved**; several: **ambiguous** (all are kept, each marked as named by an ambiguous
  call); none: **unresolved** (the standard library, external crates, closures, function parameters...).

From that: **fan-in** (resolved call sites and distinct callers of each function, plus ambiguous mentions),
**fan-out** (call sites in each function, split resolved/ambiguous/unresolved, and distinct resolved callees), the
top 30 of each, and a **crate-to-crate matrix** of resolved call sites (calling crate × defining crate), kept
separately for product callers and test callers, with a second matrix for ambiguous calls whose candidates all sit
in one crate.

**Uncalled candidates**: product functions that are not `main`, not a trait method or trait impl method, that no
call site names (resolved or ambiguous), whose name never appears elsewhere as a word not followed by `(` (a function
passed as a value, a `use`, a field or variable of the same name all count as mentions) nor inside a string of an
attribute (`#[serde(default = "name")]`), and, when `pub`, whose name is not mentioned in another crate.

**Dependencies**: from each `crates/*/Cargo.toml` (including `[target.*]` tables), the workspace crates and the
external crates each one uses, split normal/dev/build. Layers: 0 for a crate with no workspace dependency, else one
more than its highest dependency. The reduced edges drop a dependency already implied by a longer path.

## The JSON

Top-level keys: `schema`, `tool`, `rev`, `totals`, `kinds`, `areas` (with `groups` and `parts`), `files` (a table:
`columns` + `rows`), `rust` (`per_crate`, `totals`, `lengths`, `longest`, `fan_in_top`, `fan_in_callers_top`,
`fan_out_top`, `fan_out_product_top`, `match_arms_top`, `uncalled`, `calls`, `matrix`, `functions` as a table with
every function, and `edges`: resolved and ambiguous caller → callee pairs by function id), and `deps`. Tables are
written one row per line, so two snapshots can be diffed. Function ids are positions in path-and-line order: they
are stable within a snapshot, not across snapshots; match functions across snapshots by `file` and `label`.

The page embeds every snapshot except `rust.functions` and `rust.edges`, which are only in the JSON.

Schema history: 1, first version; 2, a pack file's group is its innermost (sub-)pack instead of its top-level pack.

## The "only what stays" view

The page can hide the files that will be gone once the rework is over, in every snapshot alike, and recompute
every line count, table and treemap from the rest. Which files those are is a list of path prefixes in
`transient.txt` beside the script (one per line, `#` comments), read when the page is built: edit it and rebuild
the page, snapshots need not be re-taken. `page --transient FILE` uses another list. The default list is a guess:
`design/rework/`, `design/audit/`, `design/notes/`, the stray `--help/` folder and `scripts/codemap/` itself. No
Rust file is in it, so the Rust measures do not change with the view.

## Known approximations

- **The call graph is lexical, not semantic.** It reads names, not types. A method call cannot see its receiver,
  so `.name(` matches every workspace method of that name; when only one exists it counts as resolved even if the
  receiver is a standard type that happens to have a method of the same name and the name is not in `STD_METHODS`.
  Calls through trait objects and generics resolve to whatever impls share the name (ambiguous) or to none. Calls
  made through closures, function values (`map(Self::f)`), macros that build calls, and `<T as Trait>::f(` are
  missed. A local function shadowing an imported one, re-exports (`pub use`) and glob imports (`use x::*`) can
  misresolve. Use the counts to compare shapes and trends between snapshots, not as exact figures.
- Items are found by brace matching on stripped text: a `{` opens a function when the text since the previous
  `{`, `}` or `;` reads as a `fn` item. A pattern with braces in a parameter list, or a function generated inside
  `macro_rules!` with `$name`, is missed. Bodiless trait method declarations are not counted as functions.
- `struct`, `enum` and `trait` are counted by keyword, so ones inside macro bodies count too; `match` arms are `=>`
  tokens anywhere in the file.
- Comment detection outside Rust is line based: a trailing comment after code is code, a `#` inside a YAML block
  scalar is a comment, and JS regex or template literals are not parsed.
- "Uncalled candidates" leans towards missing dead code rather than flagging live code: any other mention of the
  name, even an unrelated field, hides it. Treat each as a lead to check by hand.
- The working tree snapshot includes untracked files that are not ignored (other than the exclusions above), so it
  moves with whatever is lying in the checkout.
