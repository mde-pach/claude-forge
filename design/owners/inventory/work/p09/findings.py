import json, sys
E = "crates/forge-extensions/src/"
def e(p): return E + p
out = []
def F(code, family, concept, at, others, what, evidence, severity, inp=""):
    d = dict(code=code, family=family, concept=concept, at=at, others=others, what=what, evidence=evidence, severity=severity)
    if inp: d["input"] = inp
    out.append(d)

F("DUP", "project-facts", "whether a unit publishes a Python library", e("python/condor.rs:334"),
  ["crates/forge-model/src/facts.rs:279", "packs/python/ecosystem.yaml:100", e("python/condor.rs:341")],
  "condor re-decides the `library` project fact (03.37) that forge-model owns from the python ecosystem's `libraries` entry, and answers differently: it looks for manage.py only at the unit top (pack: **/manage.py) and requires classifiers (pack: classifiers OR published: pypi). A library judged an application makes unused public functions/classes blocking errors; the reverse hides them.",
  "let published = doc.as_ref().is_some_and(publishes) && !unit.is_file(\"manage.py\");  /  let public = !classifiers.is_empty() && ...",
  "defect",
  "pyproject.toml with [project] name, [build-system], no classifiers, and a CI workflow uploading to PyPI (engine: library; condor: application, an unused public function blocks); or a site with src/site/manage.py (engine: not a library; condor: library, its unused public classes are advice only)")

F("DUP", "documents-config", "logical records and stages of a Dockerfile", e("docker/nonroot.rs:108"),
  ["crates/forge-check/src/exec/records.rs:17", "packs/docker/data/dockerfile.yaml:1", e("docker/nonroot.rs:78")],
  "docker-nonroot re-reads Dockerfile records (continuations, comments, FROM stages) with its own regexes while the engine's records grep reads the same syntax from the data dockerfile.yaml. They differ on CRLF: nonroot strips \\r before testing the continuation, the engine's `continued: '\\\\[ \\t]*$'` does not match `\\\\\\r`.",
  "let line = raw.strip_suffix('\\r').unwrap_or(raw); ... regex!(r\"\\\\\\s*$\").find(line)",
  "drift", "Dockerfile with CRLF line endings `RUN apt-get update \\\\\\r\\n && apt-get install -y x\\r\\n`: one record for nonroot, two for the engine's records rules")

F("INV2", "git-change-turn", "findings the change caused against a base run, by key", e("python/whole.rs:40"),
  ["crates/forge-check/src/exec/action/check.rs:157", "crates/forge-check/src/exec/mod.rs:413", e("python/condor.rs:150"), e("python/import_linter.rs:185")],
  "Pack code re-implements attribution against a base rerun by key (06.83, owned by forge-check's attribute_by_key/drop_seen) for condor and import-linter, plus a moved-code rule for deleted files the engine does not have. Two owners of 'what the change caused'.",
  "let elsewhere = beyond_base(others, &mut base_n); // moved code: what is left of the base in files the change deleted",
  "drift")

F("DUP", "git-change-turn", "tree as it was at the base", e("python/whole.rs:105"),
  ["crates/forge-check/src/base_tree.rs:149", e("openapi/specs.rs:142")],
  "Two extension copies write a base tree (whole::base_tree for import-linter, inline in openapi breaking) while forge-check owns the base tree (08.44). They differ: the extension copies only the unit's listed files (+ deleted ones keep() takes), not untracked files nor the environments the engine links.",
  "if let Some(text) = call.before(f)? { let path = dest.join(f); ... std::fs::write(&path, text)",
  "drift", "import-linter whose root package imports a module generated into an untracked, non-ignored file: the engine's base tree has it, the extension's does not, so the base run reports differently")

F("DUP", "ecosystems", "PEP 503 normal form of a name", e("supply_chain/new_deps/pypi.rs:22"),
  ["crates/forge-ecosystems/src/python/mod.rs:48"],
  "new-deps normalises names itself instead of the python ecosystem's `pep503` names code.",
  "regex!(r\"[-_.]+\").replace_all(n, \"-\").to_lowercase()",
  "drift")

F("DUP", "ecosystems", "dependency names a pyproject.toml declares", e("supply_chain/new_deps/pypi.rs:106"),
  ["packs/python/ecosystem.yaml:71", "packs/python/poetry/ecosystem.yaml:13", "packs/python/uv/ecosystem.yaml:21", e("supply_chain/new_deps/pypi.rs:11"), e("supply_chain/new_deps/pypi.rs:15"), e("supply_chain/new_deps/pypi.rs:19")],
  "The keys holding a pyproject's dependencies (project.dependencies, optional-dependencies.*, dependency-groups.*, tool.uv.dev-dependencies, Poetry tables, skip python) are pack data of the python/poetry/uv ecosystems; new-deps hard-codes a second list. A manager added to the packs (pdm, hatch) is read by the engine and not by new-deps.",
  "const REQUIREMENT_KEYS: &[&str] = &[\"project.dependencies\", \"project.optional-dependencies.*\", \"dependency-groups.*\", \"tool.uv.dev-dependencies\"];",
  "drift")

F("DUP", "ecosystems", "dependencies of a package.json", e("supply_chain/new_deps/npm.rs:12"),
  ["packs/typescript/ecosystem.yaml:40"],
  "package.json dependency sections hard-coded beside the typescript ecosystem's dependency reads.",
  "const NPM_SECTIONS: &[&str] = &[\"dependencies\", \"devDependencies\", \"optionalDependencies\", \"peerDependencies\"];",
  "drift")

F("DUP", "ecosystems", "name a PEP 508 requirement names", e("supply_chain/new_deps/pypi.rs:126"),
  ["crates/forge-ecosystems/src/python/requirements.rs:91", e("python/pinned_requirements.rs:38")],
  "Three PEP 508 name readers: forge-ecosystems Requirement::parse, new-deps requirement_name and pinned-requirements' regex. requirement_name drops a `name @ url` requirement, Requirement::parse keeps its name.",
  "if s.split(';').next().unwrap_or(\"\").contains('@') { return None; }",
  "drift")

F("DUP", "ecosystems", "how a requirements file's entries are read", e("python/pinned_requirements.rs:54"),
  ["crates/forge-ecosystems/src/python/requirements.rs:107"],
  "pinned-requirements filters requirement lines itself (# and - lines) instead of the ecosystem's requirements_lines (which also strips ' #' comments, URLs and `name @ url`).",
  "text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('-'))",
  "drift")

F("DUP", "notes-text-output", "whole days of a cooldown in a message", e("supply_chain/new_deps/mod.rs:189"),
  [e("supply_chain/new_deps/mod.rs:199"), e("supply_chain/new_deps/pypi.rs:193"), e("supply_chain/new_deps/npm.rs:171")],
  "The same cooldown is rendered in days by two roundings: PyPI half-to-even, npm half-up.",
  "days_half_even(run.cooldown)  /  days_half_up(run.cooldown)",
  "defect", "with: {cooldown_seconds: 216000} (2.5 days): PyPI finding says 'less than 2 days ago', npm finding says 'less than 3 days ago'")

F("LIT", "other", "seconds in a day", e("supply_chain/new_deps/mod.rs:210"), [e("supply_chain/new_deps/mod.rs:37")],
  "parse_iso8601 writes 86_400 inline though DAY is defined in the same file; calendar arithmetic (ISO 8601, civil dates) lives in pack code with no forge-core owner.",
  "let mut secs = days_from_civil(n(1), n(2), n(3)) * 86_400 + n(4) * 3600 + n(5) * 60 + n(6);", "smell")

F("DUP", "ecosystems", "whether a name matches a scope wildcard (@scope/*)", e("docker/compose/services.rs:123"),
  ["crates/forge-ecosystems/src/typescript/mod.rs:36", "crates/forge-sdk/src/ecosystem.rs:87"],
  "The `@scope/*` wildcard rule is the ecosystem's NamesCode::wildcard (scope_prefix); TestLanguage re-implements it.",
  "self.declares.iter().any(|d| match d.strip_suffix('*') { Some(prefix) if prefix.ends_with('/') => name.starts_with(prefix), _ => d == name })",
  "drift")

F("DUP", "git-change-turn", "whether a line of a file is one the change added", e("typescript/snapshot_stale.rs:109"),
  ["crates/forge-sdk/src/action.rs:188"],
  "snapshot-stale re-implements Change::is_added over the LineRanges it fetched itself.",
  "added.iter().any(|r| r.0 <= l && l <= r.1)", "drift")

F("DUP", "ecosystems", "module path of a relative JS/TS specifier", e("typescript/public_api.rs:137"),
  [e("typescript/snapshot_stale.rs:102"), e("typescript/public_api.rs:208"), "crates/forge-ecosystems/src/typescript/types.rs:292"],
  "Four extension-strippers with different extension sets. Js::resolve strips only .js/.jsx/.mjs/.cjs before adding source extensions, so a specifier written with its .ts extension resolves to nothing and the names it re-exports are invisible to public-api-ts; snapshot_stale::stem strips .ts.",
  "let base = regex!(r\"\\.[cm]?jsx?$\").replace(&forge_core::relpath::normalize_rel(&joined)?, \"\").into_owned();",
  "defect", "src/index.ts (package entry) `export * from \"./impl.ts\"`; the change deletes `export function foo` from src/impl.ts: no public-api-ts finding (candidates impl.ts.ts, impl.ts/index.ts never exist)")

F("DUP", "documents-config", "whether a setting reads as on", e("python/pytest_settings/file.rs:74"),
  ["crates/forge-check/src/exec/keys/doc.rs:38"],
  "Two truthy readers with the same word set; the engine's trims and accepts JSON booleans, key_true does neither (its keys are stringified first).",
  "matches!(v.to_lowercase().as_str(), \"true\" | \"1\" | \"yes\" | \"on\")", "drift")

F("DR9", "documents-config", "INI section location and keys", e("python/pytest_settings/file.rs:203"),
  ["crates/forge-apply/src/setup/edit.rs:97", "crates/forge-core/src/ini.rs:51", e("python/pytest_settings/file.rs:213")],
  "A second INI reader: section span by `l.trim() == [section]` (copied from forge-apply's ini_add) and keys by a column-0 regex, case-sensitive, where forge-core's Ini lowercases keys. The settings read through ConfigPlace (forge-core) and the edit's key search can disagree on the same file.",
  "let head = lines.iter().position(|l| l.trim() == header)?;  /  regex!(r\"^([A-Za-z0-9_.-]+)\\s*[=:]\")", "drift",
  "setup.cfg `[tool:pytest]\\nAddopts = -ra` : read as options [-ra] (lowercased), but ini_keys finds no `addopts` and a second `addopts = …` line is inserted")

F("DUP", "apply-writing", "TOML table with keys added", e("python/pytest_settings/file.rs:268"),
  ["crates/forge-apply/src/setup/edit.rs:31", "crates/forge-tools/src/config/dialect.rs:299", e("typescript/test_runners/edit.rs:111"), e("python/pytest_settings/file.rs:168")],
  "Three TOML key-adding editors (pytest settings, test runners, forge-apply's setup step, plus the TOML dialect's set).",
  "let mut t: &mut Table = forge_core::toml_doc::table_mut(doc.as_table_mut(), table.split('.'))?;", "drift")

F("DUP", "apply-writing", "JSON document edited in place keeping its formatting", e("typescript/test_runners/edit.rs:140"),
  ["crates/forge-core/src/json_edit.rs:170", "crates/forge-core/src/json_edit.rs:188", e("typescript/test_runners/edit.rs:193"), e("typescript/test_runners/edit.rs:235")],
  "test-runners edits JSON text by regex (single_end) and bracket insertion, then verifies by reparse, while forge-core's JsonDoc edits spans of the JSONC parse tree. It reads strict JSON only and gives up when a key name occurs twice in the text.",
  "let at = single_end(&format!(r#\"{}\\s*:\\s*\\[\"#, regex::escape(&quoted(key))), &out)?;", "drift",
  "package.json with `\"jest\": {\"setupFiles\": [\"a.js\"]}` and another object also holding a `\"setupFiles\": [...]` key: no edit is proposed (single_end sees two matches)")

F("DR9", "apply-writing", "JS config edited", e("typescript/test_runners/edit.rs:89"),
  ["crates/forge-tools/src/config/dialect.rs:1"],
  "Config dialects say one implementation per format, by its syntax tree, never by searching the text; code_runner edits JS/TS configs by word regexes and the single match of `object`.",
  "let word = |w: &str| Regex::new(&format!(r\"\\b{}\\b\", regex::escape(w))).is_ok_and(|r| r.is_match(t));", "smell")

F("DUP", "notes-text-output", "whether a whole word occurs in a text", e("support/text.rs:20"),
  ["crates/forge-check/src/exec/files/related.rs:44", "crates/forge-ecosystems/src/lsp.rs:264", e("support/text.rs:6")],
  "Word-boundary match exists in three crates with different word characters: the extension counts '$' as a word char, forge-check's related does not.",
  "c.is_ascii_alphanumeric() || c == '_' || c == '$'  /  |c: char| c.is_ascii_alphanumeric() || c == '_'", "drift",
  "text `$user`, word `user`: forge-check has_word true, extension has_word false")

F("DUP", "ecosystems", "files of a dotted Python module", e("python/drf_permissions.rs:137"),
  [e("python/import_linter.rs:236"), "crates/forge-ecosystems/src/python/reach.rs:148", "crates/forge-ecosystems/src/python/reach.rs:131"],
  "Python module → file resolution in three places (drf_permissions module_files/imported, import_linter module_file, forge-ecosystems reach resolve) with different matching rules.",
  "[format!(\"{full}.py\"), format!(\"{full}/__init__.py\")]", "drift")

F("DUP", "ecosystems", "files a `from m import *` may read", e("python/drf_permissions.rs:159"),
  [e("python/import_linter.rs:241")],
  "imported() matches absolute modules by ends_with without a path boundary (import_linter checks `/{n}`), so a module named like the end of another path is followed too.",
  "return files.iter().filter(|c| ends.iter().any(|e| c.ends_with(e.as_str()))).cloned().collect();", "defect",
  "settings.py `from config.base import *`, files config/base.py (no DEFAULT_PERMISSION_CLASSES) and appconfig/base.py setting [\"IsAuthenticated\"]: appconfig/base.py is followed, the default reads as restricted and unguarded views are not reported")

F("DOC", "extensions", "whether settings restrict DEFAULT_PERMISSION_CLASSES", e("python/drf_permissions.rs:182"), [e("support/pyast.rs:30")],
  "The value taken is the last one in breadth-first order (walk is BFS), not the last assignment in the file: a dict value at depth 3 wins over a later subscript assignment at depth 2.",
  "if let Some(v) = walk(&tree).iter().flat_map(permission_values).last() {", "defect",
  "settings.py: `REST_FRAMEWORK = {\"DEFAULT_PERMISSION_CLASSES\": [\"rest_framework.permissions.IsAuthenticated\"]}` then `REST_FRAMEWORK[\"DEFAULT_PERMISSION_CLASSES\"] = [\"rest_framework.permissions.AllowAny\"]`: read as restricted, no view reported")

F("DUP", "units-placement", "files that are no project API (migrations)", e("python/drf_permissions.rs:30"),
  [e("python/public_api.rs:36")],
  "Two checks leave out `migrations/` by the same inline path regex instead of a role.",
  "regex!(r\"(^|/)migrations/\").is_match(p)", "drift")

F("DUP", "extensions", "whether a Python name is private", e("python/condor.rs:102"),
  [e("python/public_api.rs:68"), e("docs/mentions.rs:183")],
  "Three answers: condor treats dunders as public, public-api-py and docs-mentions treat any leading '_' (dunders too) as private.",
  "last.starts_with('_') && !(last.starts_with(\"__\") && last.ends_with(\"__\"))  /  .filter(|n| !n.starts_with('_'))", "drift",
  "a deleted module whose base __all__ = [\"__version__\"]: public-api-py drops it as private (no finding) while condor would count it public")

F("INV7", "paths-files", "directories condor never scans", e("python/condor.rs:282"),
  ["crates/forge-model/src/files.rs:15", "crates/forge-app/src/hook/snapshot.rs:20"],
  "Pack code hard-codes Claude Code's `.claude/worktrees` and Forge's `.forge`; the engine's never-sources are `.forge`, `.git`, `.claude` (whole). Host knowledge outside forge-app's host module, and a different set.",
  ".chain(anchored(\".claude/worktrees\")).chain(anchored(\".forge\"))", "drift",
  ".claude/agents/hook.py calling a project function: engine never treats it as a source, condor scans it and the function's only caller hides its dead code")

F("DOC", "extensions", "where pack code reads the repository", e("support/mod.rs:6"),
  [e("supply_chain/new_deps/npm.rs:61")],
  "The support module says an extension reads only views of the unit and base copies, never outside; npm_registries opens a FileView of the repository root.",
  "let repo = FileView::new(&call.req.root);", "smell")

F("KNOB", "extensions", "registry base URL replaced by an env var", e("supply_chain/new_deps/mod.rs:55"),
  ["packs/supply-chain/data/new-deps.yaml:4"],
  "The data documents FORGE_REGISTRY_PYPI/NPM as existing for 'the tests'; no test sets them (pack tests reach the real registries). A knob for tests, stale doc.",
  "registries: pypi: {url: \"https://pypi.org\", env: FORGE_REGISTRY_PYPI}  # (a mirror; the tests)", "smell")

F("DUP", "project-facts", "whether a YAML file is a Kubernetes manifest", e("kubernetes/manifests.rs:83"),
  ["packs/kubernetes/pack.yaml:2"],
  "The pack's activation decides what a manifest is by kind/API-group lists, explicitly not 'any YAML with apiVersion and kind'; the extension uses exactly that looser rule.",
  "api |= l.starts_with(\"apiVersion:\"); kind |= l.starts_with(\"kind:\");", "drift",
  "catalog-info.yaml `apiVersion: backstage.io/v1alpha1\\nkind: Component` next to a changed deployment.yaml: passed to kube-linter as a Kubernetes manifest")

F("DR8", "extensions", "what a kubeconform resource result becomes", e("kubernetes/helm/lint.rs:100"), [],
  "kubeconform's message prefixes, status words and a `.k8s.io` API-group heuristic are matched in Rust; DR8 puts a tool's text quirks in its tool data.",
  "\"statusError\" if msg.starts_with(\"could not find schema\") => { ... group.ends_with(\".k8s.io\")", "smell")

F("DR8", "extensions", "broken contracts of lint-imports' report", e("python/import_linter.rs:261"), [],
  "lint-imports' prose report is parsed by a 51-line state machine in Rust (`Broken contracts`, dashes, `-` entries).",
  "let start = lines.iter().position(|l| l.trim() == \"Broken contracts\")?;", "smell")

F("DUP", "paths-files", "nearest ancestor directory holding a file of a set", e("support/env_template.rs:74"),
  [e("kubernetes/helm/lint.rs:49"), e("kubernetes/manifests.rs:87"), e("terraform/tflint.rs:115"), "crates/forge-model/src/units.rs:189", "crates/forge-app/src/hook/scope.rs:95"],
  "The same ancestors(dir_of(f)).find(...) lookup written four times in the crate and twice in the engine.",
  "ancestors(dir_of(file)).find_map(|d| charts.iter().find(|c| **c == d).copied())", "smell")

F("DUP", "notes-text-output", "quoted strings of a text", e("python/alembic/fk_index.rs:115"),
  [e("python/alembic/mod.rs:15")],
  "Two quoted-string regexes in the same pack: one keeps empty strings, the other drops them.",
  "regex!(r#\"[\"']([^\"']*)[\"']\"#)  /  regex!(r#\"[\"']([^\"']+)[\"']\"#)", "drift")

F("DUP", "extensions", "body of a top-level Python function", e("python/alembic/fk_index.rs:165"),
  [e("support/pyast.rs:54"), e("python/condor.rs:302"), e("python/env_example.rs:63")],
  "Python bodies read by text in fk_index (and condor's in_class_body, env_example's body_lines) though the crate has a syntax-tree reader. The text reader ends the body at any column-0 line, including inside a triple-quoted string.",
  "if regex!(r\"^[^ \\t#]\").is_match(line) { break; }", "defect",
  "upgrade(): `op.add_column(\"t\", sa.Column(\"user_id\", sa.Integer, sa.ForeignKey(\"users.id\")))` then `op.execute(\"\"\"\\nCREATE INDEX ix_t_user ON t (user_id)\\n\"\"\")`: the body stops at the CREATE INDEX line, user_id is reported as unindexed")

F("DOC", "extensions", "revision range a revision's upgrade covers", e("python/alembic/squawk.rs:101"), [],
  "Any tuple/list down_revision is taken as a merge revision and skipped, a one-element tuple included; the docs say merge revisions are left out.",
  "if down.starts_with('(') || down.starts_with('[') { return None; }", "defect",
  "revision with `down_revision = (\"0001\",)`: not linted by squawk although it is no merge")

F("ERR", "documents-config", "project's condor config", e("python/condor.rs:261"), [],
  "A pyproject.toml that does not parse reads as no config: the project's [tool.condor]/[tool.vulture] excludes and paths are dropped without a note, and library() reads it as an application.",
  "let Some(doc) = pyproject.and_then(|t| forge_core::toml_doc::parse(&t).ok()) else { return Config::default(); };", "smell")

F("ERR", "ecosystems", "newest version a range allows", e("supply_chain/new_deps/npm.rs:119"), [e("supply_chain/new_deps/npm.rs:164")],
  "A range VersionRange cannot parse becomes None, which npm_findings reports as 'no published version matches'.",
  "let range = VersionRange::parse(range).ok()?;", "smell")

F("ERR", "extensions", "candidates of public-api-ts", e("typescript/public_api.rs:27"), [],
  "A package.json that does not parse ends the check with no finding and no note; a base package.json that does not parse silently falls back to the current one.",
  ".and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(pkg)", "smell")

F("DUP", "report-status", "response for a tool call the runner skipped", e("support/mod.rs:77"),
  ["crates/forge-check/src/functions/locks.rs:88"],
  "A ToolAnswer::Skipped becomes `ran(no candidates).with_note(n)` in extensions but `ActionResponse::skipped(note.text)` in engine functions: the same tool outcome gives a ran rule in one and a skipped rule in the other.",
  "ExtError::Skipped(n) => ActionResponse::ran(Vec::new(), Attribution::ByFile).with_note(n),", "drift")

F("DUP", "git-change-turn", "text of a file at the base", e("support/mod.rs:149"),
  ["crates/forge-check/src/functions/mod.rs:109"],
  "Two base readers over the same request: Call::before returns the current text for an unchanged file, forge-check functions' Moments::base returns None for it (in_base holds only changed paths).",
  "(Some(_), false) => self.read(rel),  /  c.in_base.iter().any(|p| p == path).then(|| read(&c.base_copies.join(path))).flatten()", "drift",
  "unchanged file a.py in a change run: extension before(\"a.py\") = its text; engine function base(\"a.py\") = None")

F("DUP", "notes-text-output", "1-based line number of an index", e("support/text.rs:25"),
  ["crates/forge-packs/src/model/files.rs:492", "crates/forge-check/src/exec/records.rs:21", "crates/forge-check/src/exec/pattern.rs:130", "crates/forge-tools/src/read/lines.rs:57", e("supply_chain/new_deps/mod.rs:177")],
  "u32::try_from(i + 1) line conversion written in five places; new_deps does not use the crate's own line_no.",
  "text.split('\\n').position(pat).map_or(0, |i| u32::try_from(i + 1).unwrap_or(u32::MAX))", "smell")

F("DUP", "notes-text-output", "line of a key in a JSON text", e("supply_chain/new_deps/npm.rs:144"),
  ["crates/forge-check/src/exec/keys/doc.rs:47"],
  "The dependency's line is the first line containing `\"name\"` anywhere; the engine's locate requires `\"name\"\\s*:`.",
  "let line = line_of(&text, |l| l.contains(&quoted));", "defect",
  "package.json with `\"keywords\": [\"react\"]` above `\"dependencies\": {\"react\": \"^19.0.0\"}` adding react: the finding points at the keywords line")

F("LIT", "paths-files", "run files of a given name", e("supply_chain/new_deps/mod.rs:172"), [],
  "`node_modules` literal in pack code; installed-package directories are the ecosystem's install layout.",
  "!f.split('/').any(|p| p == \"node_modules\")", "smell")

F("DUP", "notes-text-output", "major-version hint and test-files role", e("python/public_api.rs:23"),
  [e("typescript/public_api.rs:18"), e("docs/mentions.rs:20"), e("python/drf_permissions.rs:23"), e("python/public_api.rs:20"), e("typescript/public_api.rs:15"), e("kubernetes/helm/lint.rs:14"), e("kubernetes/manifests.rs:20")],
  "Identical constants repeated per module: MAJOR text (2), role test-files (4), role helm-charts (2).",
  "const MAJOR: &str = \"if the removal is intended for a major version, ask the user to accept this change\";", "smell")

F("DUP", "extensions", "whether a test compares output with snapshots", e("typescript/snapshot_stale.rs:79"), [e("typescript/snapshot_stale.rs:82")],
  "Two near-identical regexes differ only by `Inline` in the snapshot matcher.",
  "toMatch(File|Inline)?Snapshot\\(  /  toMatch(File)?Snapshot\\(", "smell")

F("NAME", "extensions", "whether a settings field has a default", e("support/env_template.rs:18"), [e("python/env_example.rs:6"), e("typescript/env_example.rs:4")],
  "An enum named `Default` shadows the prelude's Default trait in every module importing it.",
  "pub(crate) enum Default { Required, Defaulted }", "smell")

F("NAME", "paths-files", "unit's Python files", e("python/public_api.rs:270"), [e("python/drf_permissions.rs:14")],
  "A helper shared by drf_permissions lives in public_api; its home is the shared python module (whole.rs) or support.",
  "use super::public_api::python_files;", "smell")

F("DR4", "extensions", "meaning carried by booleans and parallel Options", e("docker/compose/services.rs:115"),
  [e("support/pyast.rs:98"), e("typescript/test_runners/mod.rs:64"), e("docker/compose/setup.rs:35"), e("typescript/test_runners/mod.rs:77")],
  "by_line: bool, Assign.aug: bool, Runner.create: bool carry modes; Modules.extras/package are two Options both settable (modules then added both as extras and as packages), Edits.object/created/table Options by config kind.",
  "pub(super) by_line: bool,  /  extras: Option<String>, package: Option<String>", "smell")

F("DR4", "extensions", "kube-linter operation of kube-manifests", e("kubernetes/manifests.rs:36"), [e("kubernetes/manifests.rs:43")],
  "A `with.op` that can only be `lint`: an option with one value, bound and ignored.",
  "let Op::Lint = with.op;", "smell")

F("DUP", "paths-files", "temporary file of a call written", e("terraform/tflint.rs:155"),
  [e("kubernetes/helm/lint.rs:78"), e("python/alembic/squawk.rs:60"), e("python/condor.rs:221"), e("python/whole.rs:116"), e("openapi/specs.rs:148"), "crates/forge-core/src/fs.rs:29"],
  "create_dir_all/write + map_err to ExtError::Write repeated in six places; tflint's create_dir is a local helper the others do not use, and none goes through forge-core's fs.",
  "std::fs::create_dir_all(&cache).map_err(|source| ExtError::Write { path: cache.clone(), source })?;", "smell")

F("DUP", "paths-files", "unit files outside skipped directories", e("python/condor.rs:212"), [e("support/mod.rs:191")],
  "condor's `skipped` closure is a copy of Call::listed_where's.",
  "let skipped = |f: &str| skip.iter().any(|d| f.starts_with(&format!(\"{d}/\")));", "smell")

F("DUP", "packs-loading-model", "language of a path by its extension", e("docs/mentions.rs:49"),
  ["packs/python/ecosystem.yaml:121", "packs/typescript/ecosystem.yaml:86"],
  "Extension → language tables duplicated in pack code while the packs declare languages' files.",
  "\"py\" | \"pyi\" => Some(Lang::Python), \"ts\" | \"tsx\" | ...", "drift")

F("DUP", "notes-text-output", "position of the bracket closing an opening one", e("python/alembic/fk_index.rs:124"),
  ["crates/forge-ecosystems/src/python/imports.rs:15", "crates/forge-ecosystems/src/typescript/tsscan/mod.rs:86"],
  "Bracket matching with strings skipped written again.", "fn close_of(s: &[u8], p: usize) -> usize {", "smell")

F("DUP", "extensions", "ToolFinding to candidate at its line", e("openapi/specs.rs:98"),
  [e("kubernetes/manifests.rs:69"), e("terraform/tflint.rs:104")],
  "Mapping a reader's finding (file, line, message, code) to a candidate repeated in three checks with small variations (code kept or not, nowhere when no file).",
  "let mut c = call.at_line(f.file.as_deref().unwrap_or_default(), f.line.unwrap_or(0), f.message); c.code = f.code;", "smell")

F("VIS", "extensions", "statement of a body as Python sees it", e("support/pyast.rs:42"), [],
  "pub(crate) but used only inside pyast.", "pub(crate) fn stmt<'r>(n: N<'r>) -> N<'r> {", "smell")

F("DUP", "documents-config", "values at a dotted key with * wildcards", e("supply_chain/new_deps/pypi.rs:27"),
  ["crates/forge-core/src/keypath.rs:100", e("python/condor.rs:264")],
  "forge-core's keypath is 'the one key-path language'; new-deps writes its own dotted walk with `*`, condor a third by try_fold. keypath reads a name on a list per item; at_key does not.",
  "(\"*\", Value::Object(o)) => o.values().collect(), (k, Value::Object(o)) => o.get(k).into_iter().collect(),", "drift")

F("DR9", "documents-config", "YAML merge keys", e("docker/compose/services.rs:218"), ["crates/forge-core/src/yaml.rs:100"],
  "YAML `<<` merge semantics applied by the compose code on top of forge-core's lenient reader (which resolves aliases but not merges); one reader per format.",
  "let bases: Vec<&Value> = match m.get(\"<<\") {", "smell")

F("DUP", "extensions", "compose services gathered for a language", e("docker/compose/setup.rs:57"), [e("docker/compose/advice.rs:32")],
  "advice and setup gather third-party services differently: advice from the @compose role, deduplicated by name; setup from data compose.files, not deduplicated, so the proposal can name a service twice.",
  "all.extend(data.third_party_services(&text, &settings));", "defect",
  "unit with compose.yaml and docker-compose.yml both defining service `db: {image: postgres:16}`: proposal text 'add … for the Compose services db and db'")

F("SIZE", "extensions", "what an ALTER TABLE does to columns", e("typescript/prisma_drops.rs:111"), [e("typescript/test_runners/edit.rs:140"), e("python/import_linter.rs:261")],
  "Reader::alter (49 lines), json_runner (49), import_linter::parse (51) are near the size bar with several nested branches.", "fn alter(&mut self, file: &mut File<'_>, s: &Statement, u: &str) {", "smell")

F("LIT", "extensions", "framework names in pack code", e("python/drf_permissions.rs:268"),
  [e("python/public_api.rs:184"), e("python/public_api.rs:193"), e("typescript/public_api.rs:209"), e("typescript/snapshot_stale.rs:36")],
  "DRF view base names, deprecation decorator and warn names, build directory names and snapshot path names are inline regex/literal tables rather than the pack's data (next framework = data, zero Rust).",
  "r\"^(APIView|GenericAPIView|(List|Create|...)APIView|ViewSet|GenericViewSet|ModelViewSet|ReadOnlyModelViewSet|ViewSetMixin)$\"", "smell")

with open(sys.argv[1], "w") as fh:
    for d in out:
        fh.write(json.dumps(d) + "\n")
print(len(out))
