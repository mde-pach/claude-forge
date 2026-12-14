# Python setups trial, 2026-12-13: decisions and build ledger

Binary: `forge/ui` at 9d0de746, plus 115dd929 for the re-runs. Each project was cloned from GitHub and reset to its
commit, keeping its own environment. Then, one project at a time: `status`, `apply --yes`, `status`,
`check --all --json`, under a 3 GB watchdog, with `FORGE_DEBUG` counting every process Forge started.

The review page with each issue's walk-through: https://claude.ai/artifact/JKPH88MVEH41AowsttGuGn (v9).
The owner accepted every recommendation on it (2026-12-13): "if it's recommended to fix go, if it's to drop drop".
Each item is built spec first, tested with a synthetic project (never the real repository), committed locally.
Only the new or changed tests run while working; the full suite runs once at the end.

## The setups covered

| Project | Manager / build | Layout | Environment | Units | Also |
|---|---|---|---|---|---|
| requests | setuptools | src | `.venv` | 1 | no type checker declared |
| httpx | hatchling | flat | `venv/` (gitignored) | 1 | mypy in requirements.txt, Dependabot |
| cleo | poetry | src | none | 1 | mypy `pretty = true`, ty declared |
| marko | pdm | flat | none | 1 | flake8 + black + isort, no ruff |
| bakerydemo | requirements | Django/Wagtail | `.venv` | 1 + npm | Docker, compose |
| django-htmx-modal-form | pipenv | Django 3.2 | outside the repo (`pipenv --venv`) | 1 | |
| fastapi-fresh | uv | `backend/` unit | none | root + backend + bun frontend | compose |
| full-stack-fastapi-template | uv | same | root `.venv` | same | |
| click | flit, uv.lock | src | none | root + 10 `examples/*` | mypy `pretty = true` |
| requests 2.20 | Pipfile | py2-era | none | 1 | |
| geopandas | setuptools | flat | none | 1 | large repo |
| langchain | uv, no workspace | 23 libs under `libs/` | none | 23 | each lib has its own config |
| pydantic-ai | uv workspace | root + 8 members | root `.venv` | 9 | |

## Decided items

1. **Files a tool reads.** No exclusion list in Forge. Tools read what git tracks: each tool file says how (natively,
   a flag such as mypy `--exclude-gitignore`, or Forge hands the file list). Generated and vendored files are marked
   with `linguist-generated` / `linguist-vendored` in `.gitattributes`; apply proposes the marks; Forge marks its own
   files (`forge.lock`, `.forge/`).
2. **Workspace declarations.** A member's declarations are its own plus its workspace root's. A tool installed in the
   unit's environment is the project's tool, wherever it is declared.
3. **Type servers.** Identity = tool + version + environment; a unit declaring another version gets its own server.
   Units share one server only when the tool file declares per-folder settings (tested per range); otherwise the
   settings join the identity. A server opens only its units' folders, never the repository root.
4. **Output.** Each operation declares the output it is read in (machine format, or flags overriding the project's
   presentation settings) and Forge always passes it. Served diagnostics become findings through the same typed
   values as the command line, levels included (covers 18: ty hints counted as errors).
5. **Environment sync.** Each manager's pack declares "sync from the lock" (`uv sync --frozen`, `poetry sync`,
   `pdm sync`, `pipenv sync --dev`, `npm ci`, `pnpm install --frozen-lockfile`, `yarn install --immutable`,
   `bun install --frozen-lockfile`); apply proposes it as a setup. No lock: a note only. A unit with no environment
   gets no type check, only the note. A machine note says its real cause and is written once per cause, listing the
   rules it affects (covers 10: "no JavaScript runtime" said for a missing node_modules, 8 times).
6. **Paths.** A reader's output is repository-relative once; nothing re-maps it (the `pkgs/b/pkgs/b` double join).
7. **Data-file linters.** Packs: yamllint (YAML), taplo (TOML), biome (JSON), check-jsonschema (known schemas:
   dependabot, workflows…); actionlint and zizmor stay for workflows. apply validates its writes with them before
   keeping them; its YAML edit locates list items with a parser, not by lines.
8. **apply rounds.** Setups are proposed one after another on one in-memory copy for the whole round; each file is
   written once, checked only against the round's starting snapshot.
9. **Type questions (with 19).** Ask only where the answer can be yes (files whose imports reach the package), waits
   that follow the server's progress, abandoned questions cancelled (`$/cancelRequest`), a probe name for an
   expression's type, the server's own reason in "not checked". Settled by experiment, with scaling tests.
   Evidence: geopandas, `python/sqlalchemy/session-context` asked 13,806 matches in 82 files; 20 s wait; the next
   rules timed out behind it.
11. **Tools die with Forge.** The crate `ur-taking-me-with-you` (Linux PDEATHSIG, macOS pipe, Windows job object).
12. **Full report.** Things that are fine are not reported: a before/after rule (`no-increase`) reports nothing in
    the full report (08.28's "listed as advice" goes).
13. **No type checker.** None runs; a setup proposes one. The recommendation comes from the most specific active
    pack, with its reason (Django: mypy + django-stubs); conflicting recommendations are all shown.
14. **Shared runs in the tool runner.** 08.67's sharing moves from job planning into the one tool runner, so every
    caller (rule, extension such as condor, base run) shares identical runs; the rule-level code goes away. Shell
    scripts that start tools go through `forge_do` to be covered.
15. **apply never overwrites.** Create a file only when the feature needs it and nothing doing its job applies (judged
    by the tool's own config lookup, parents included); only add, never rewrite a value; remove only when removing is
    the action; a setup writes only in units where its condition held (no more `pyproject.toml`/`ruff.toml` in
    TypeScript folders, no `ruff.toml` shadowing a parent's `[tool.ruff]`).
17. **editorconfig.** `git/editorconfig` skips files a formatter owns (its description already says so); Forge's
    editorconfig-checker config sets `Disable.IndentSize` unless the project runs the checker itself
    (`.editorconfig-checker.json`, `.ecrc`).

Dropped: 16 (own-package bans, shared TID251 attribution: an edge case, packs can be turned off), 20.

## Build ledger

Order: small and independent first, then the apply chain, then the engine items. Status: todo / doing / done (commit).

| # | Item | Status |
|---|---|---|
| 6 | paths joined once | done |
| 12 | full report silent for before/after rules | done |
| 17 | editorconfig: formatter-owned files, IndentSize | done |
| 8 | apply: one overlay per round | done |
| 15 | apply: create only when needed, never rewrite | done: per-unit `when`; `configured` atom (a setup writing the root's and a member's config in one proposal still writes both) |
| 7 | data-file linter packs; apply validates writes; YAML edit by parser | done: yaml/toml/json packs (yamllint, taplo, check-jsonschema), dependabot schema; setup writes are valid by construction (toml_edit, serde_json, YAML re-read) |
| 4 | forced output; served parity with levels | done: mypy forces plain output; ty reads levels on both paths (parity test); zizmor already forces its format, its "rejects flags" on click not reproduced |
| 14 | shared runs in the tool runner | done: job-level, not in the runner. A tool call's arguments can name its unit (condor anchors `--exclude` at the unit's absolute path; `--shadow-file` paths are unit-relative), so calls from different units never have the same identity, and re-rooting one would change what its paths mean. Instead 08.67 now shares a `whole` extension that declares tools like a `whole` tool op: called once as the top unit, given every judged unit's files, listing and roles, findings cut by owner; its base run is that call's. Test s08_67_d: 3 units, 1 condor run in the full report, 2 (now + base) for a change in two members (3 before in the full report). Shell actions stay per unit: they check the unit itself (py-typed, migration present) |
| 2 | workspace declarations | done: a unit declares what its manifest or its project root's names (06.20); a tool installed in the unit's environment is the project's, declared or not (`declared: true` now only gives 06.20's note). Tests s06_20_a (installed, undeclared: the project's), s06_20_c (member with its own environment gets the note from the root's declaration; fails without). Seen while testing, then fixed (decided 2026-12-14): a member was asked for its own `uv.lock` and `exclude-newer`/`required-version`, which uv reads at the workspace root only. Condition atom `unit: root | project | member` (03 table; 03.3: a condition naming it applies only where it holds, not spread from the root); the lock-sync rules (uv, npm, pnpm, yarn, bun) and python/uv/exclude-newer hold `not: {unit: member}`, uv's lock-sync is due on `**/pyproject.toml`; the setups' lock and cooldown actions follow, gated on those rules. Tests s03_3_b, s03_23_b (fails without the pack change). Not checked: whether npm's `.npmrc` cooldown has the same shape in a member |
| 5 | environment sync setups; no type check without env; notes per cause | done: run atom `environment: <ecosystem>` (03; the managers' own lookup, 03.66); setup and setup-action `when` are judged by apply on this machine (05.67); each manager's tool file has a `sync` op (uv `sync --frozen`, poetry `sync`/`install --sync`/`install` by range, pdm `sync`, pipenv `sync --dev`, npm `ci`, pnpm/bun `install --frozen-lockfile`, yarn ≥2 `install --immutable`; poetry, pdm, pipenv tool files new, path only) and a `<manager>/environment` setup where its lock exists and no environment does; python/typecheck, python/mypy/typecheck, typescript/typecheck have `when: {environment: …}` (status lists them not applicable with the reason; no lock: nothing proposed). Item 10: a type server whose package the lock gives but is not installed says the package's `missing` text (06.123), and the type service's absence is one note per reason listing the rules (08.29). Tests s05_67_e (setup before/after apply, type check after), s06_123_b. Left: Yarn 1 has no sync (yarn.yaml covers ≥2); pdm, pipenv and poetry <1.2 keep packages not in the lock |
| 13 | no checker: none runs; recommendation by most specific pack | done: python/typecheck and python/ty run only where ty is declared (unit or project root; the mypy pack already needs mypy configured or declared); setups python/type-checker (ty, order 21) and python/django/type-checker (mypy + django-stubs, order 20), held where no type checker is declared (ty, mypy, pyright, basedpyright, pyre-check, pytype) — Forge never installs, so both show as waiting lines, Django's first, and declaring any closes them. New setup step `add: {package, version?}` (05.83) for django-stubs. ty counts as the project's when declared or configured (`ty.toml`, `[tool.ty]`). Test s05_83_a. Left: silent-errors' ty codes still run without a declared type checker (a `tool` enforcement has no `when`) |
| 1 | git-tracked reading; linguist marks | done: 06.161, a whole run reads what git lists: native (ruff, ty, black, oxlint, knip, prettier 3, condor, jscpd 5), flag (mypy `--exclude-gitignore` from 1.16, isort `--skip-gitignore` except 5.9.0, jscpd `--gitignore` 3–5), reader `files: scope` (flake8, sqlfluff; the rest already took the rule's files). Setup python/generated-marks (protobuf modules), by the `ignore` action on `.gitattributes`. Forge's own marks (decided 2026-12-14): setup git/forge-marks holds at `unit: root` and its `ignore` names no role (05.93: `per` is optional; without it, one file of the unit), so the first apply proposes it (before, tied to the role of forge.lock, it waited for the file apply writes last). Setup-written, the marks are the project's and `forge remove` leaves them, as for every setup (05.78; out of scope); s10_61 declines it, s10_1 allows apply's `to commit` files (05.76); the marks name `.forge/tools/**` only (the rest of `.forge/` is the team's packs, which a generated mark hides). Being open in nearly every project, the setup made apply plan a second round everywhere, which showed two older bugs, fixed: a round planning again installed nothing, so its installs went unsaid (05.80: each round installs what its plan needs first; s06_99); the plan asked whether a tool is configured in its own config only while apply wrote the release's, so a created per-range config was removed by the next plan (06.159: any release's config counts; s06_159_b applies twice); role git/forge-record marks forge.lock `excluded` (click's 168 editorconfig findings). Tests s06_161 (fails on mypy and flake8 without: flake8 read all of `.venv`), s05_93_b. Left: eslint 9 (flat config reads no .gitignore; its `lint-files` reader serves the change run), biome (`vcs.useIgnoreFile` errors without an ignore file), prettier 2.x, terraform fmt, trivy still walk ignored paths; marks for `@generated` headers need content per file (no action does that); condor's `--exclude` from roles is now redundant |
| 3 | type servers per identity, units' folders only | done: 06.124, a service's servers open one workspace folder (`rootUri`, `workspaceFolders`): the unit's project root's directory when the unit runs in that project's environments, else its own; the folder joins the fingerprint (tool, version, environment and settings already did). Workspace members on one environment keep sharing one server, on the workspace's folder. Deviation: no per-folder-settings declaration in tool files; sharing is limited to one project's units, which the tools read as one project. Test s06_124_d (two projects side by side: a's ty indexes 1 file; 2 when rooted at the repository). The `python_shop` fixture now declares ty and has uv's environment (items 5, 13) |
| 9 | type question scaling (experiment, scaling tests) | done. Experiment (synthetic uv project, sqlalchemy + numpy, python/sqlalchemy/session-context `kind: call`): 40 files × 25 calls → 1.6 s; 320 × 50 trivial calls → 4.3 s, Forge RSS 500 MB; 320 × 50 numpy lines (~112k calls) → 9.4 s, Forge 7.6 s, RSS 774 MB; only app/db.py imports sqlalchemy. Mechanism of geopandas' cascade: one `types` request carries every match of a rule under a fixed 20 s wait (WAITS.question); the service runs jobs one at a time and keeps computing a batch whose client gave up, so the next rules' questions wait behind it. Plan: (a) reach — a match is asked only where the file's imports (project modules followed, installed distributions' requirements followed) reach the package; (b) the client waits while the service's answers progress, within the run's budget; (c) an abandoned request stops between files. Done (b), (c): 06.162 — the service answers `types` file by file and counts the files answered (ping's `answered`); the client waits slice after slice of 20 s while that count grows, within the run's budget; the connection thread sees its asker close (a PEEK) and the service drops the request before its next file. Test s06_162_a (600 files, the asker leaves at once: the count stops below 600, the next question answers in under 2 s; fails without the drop). The progress wait has no end-to-end test: it needs a question longer than 20 s (~2 GB of Forge memory at today's match size). Also fixed on the way: consecutive tool ranges with one migration are one line to move from (05.107; item 1's mypy 1.16 split had removed the move from `mypy>=1.10,<2`); yarn's environment setup holds only on Berry (s05_107_j). Done (d): 06.163, an expression Python cannot bind in place (a comprehension's first iterable, an annotation: the trial's `range(50)`, `.items()`, `Depends()`) is bound to a probe name on its own line before its statement (above decorators); test s06_163_a (fails without). (e) narrowed: what stays unchecked is only what binds nowhere; its note keeps Forge's text (ty's own syntax message is not carried through the SDK's `Found::Unchecked`). Note: ty 1.4.0 gives no typeDefinition for a `range` instance. Done (a): 06.164, reach in forge-ecosystems/python/reach.rs — a question whose specs all name packages is asked of a file only when its imports see one (project modules followed, a distribution's Requires-Dist followed transitively, read from the environment's site-packages); imports kept by file stamp, answers per request (`TypeServer::asking`). Experiment again: 96k matches answered in 351 ms (was 7.6 s), the db.py finding kept. Test s06_164_a (200 files that cannot see the package against the same 200 that can, through a requirement; a project module and a requirement both hold; the blind files under a third of the seeing files' time: 95 ms against 640 ms; without reach 38 s). The same run showed asking each failing binding alone costs one round trip each (20k bindings: 38 s): failing bindings and probes are now named by where their syntax errors fall, each alone only when an error falls in none; test s06_163_b (300 comprehension iterables against 300 plain calls: 74 ms against 166 ms; 10.8× on the old path) |
| 11 | tools die with Forge | done (decided 2026-12-14, after research): no kernel mechanism on macOS (Apple DTS: "nothing like this currently exists"); Linux PDEATHSIG fires on the spawning thread's end; the established pattern (nbdkit/QEMU `--exit-with-parent`, mothership) is a watcher that sees the parent's end and kills the child's group. 08.68: one watcher per Forge process (`forge reap`, hidden; Forge's binary in its own process group), started with the first group, told `+group`/`-group` over a pipe only Forge holds (close-on-exec); at its end (Forge gone, SIGKILL too) it kills the groups still named. Detached starts (services, the launcher's download) are not watched. Language servers already exit at the end of their input (ty's main loop) and get Forge's `processId`. Test s08_68 (SIGKILL; fails without). Start costs < 10 ms warm |

## Re-trial, 2026-12-14

The built items re-run on click, geopandas, pydantic-ai, langchain, the FastAPI template and a fresh copy of it, one
at a time. Each fix below has its spec change and a test that fails without it.

| # | Finding | Status |
|---|---|---|
| R1 | a shared run read only the top unit's files; a reader given none still ran | done (8eeed23f) |
| R2 | ruff's `check` applied the project's `fix = true` during a reading run | done (9ecb6cd7): reading operations pass `--no-fix` |
| R3 | type questions about a package the server cannot import answered "no" | done (3080957b): 06.164, not asked, one note per reason; test s06_164_b |
| R4 | a fact condition spread from a uv root into a project beside it (wrong manager) | done (9198931f): 03.3, conditions naming a `facts` atom do not spread; test s03_3_c |
| R5 | one type service per unit (22 ty, 21 ruff, 23 services on langchain, 4 GB) | done (6780bfd5): drift from the approved design, built as approved: one host per repository, one instance per server and folder; a server entry's `root: unit \| repository` (ruff: repository). langchain 2.5 GB, ruff ×1; tests s06_124_e, s06_124_f |
| R6 | apply's JSON edits in a package not formatted by the project's Biome | done (5264d95c): the package's `node_modules` held only Vite's cache and was taken as its install; 03.67 `holds` may be a pattern, npm's environment needs a package (`holds: "*"`); test s10_13_b |
| R7 | apply created ruff.toml in TypeScript packages under a Python root | done (f553d00f): 05.67, a setup open in a unit and units under it is proposed in the top one; the others are judged again next round; test s05_67_f |
| R8 | json/valid flags JSONC files (asv.conf.json with `//` comments) | proposed, not built: needs a JSONC parser; check-jsonschema reads JSON5 only with the `json5` package beside it, which provisioning cannot add today (engine change) |
| R9 | a served ruff request of 3,211 files never answered | not reproduced on the one-host build: 3,201 files answered in 384 ms (synthetic project) |
| R10 | a second apply rewrote backend/pyproject.toml | not reproduced: second apply on the template is up to date |
| obs | python/project-table on a virtual uv workspace root | done (76bb0a6e): the rule does not hold there; pack case no_match[2] |
| obs | "add ruff's include by hand" said twice | done (735c6494): 05.80, said once however many rounds find it; test s05_87_b |
| obs | a service started by a killed check stays | as designed: the 30 min idle stop keeps it for the next consumer |
| obs | pydantic-ai Stop builds ~5 wheels | as designed while the members' pyproject.toml are among the turn's changes (04.76 `when_changed`) |
| new | a commit check runs `ruff format --stdin` once per staged file (3,201 processes, ~25 s of 28 s) | to discuss |

## Seen, cause not investigated

- langchain apply: `uv lock` could not resolve (`python >= 3.15`); should Forge run `uv lock` where there was no lock?
- fastapi-fresh: `backend (npm): no environment found` for a Python-only folder (probably the root bun workspace).
- pydantic-ai: `status` reported the type service "started again" after apply.
- FastAPI template: a test run's import failure read as 7 findings "in <module>".
- marko: Forge's ANN codes give 660 findings on an unannotated codebase.
- S105 on Django's `SECRET_KEY`.
