import json
V=[]
def v(claim,verdict,evidence,why): V.append(dict(claim=claim,verdict=verdict,evidence=evidence,why=why))
C='confirmed';R='refuted';U='unsure'
# ---- multi concepts
v("M0 text of a JSON value: keypath::text owner, copies read/json.rs:26, pattern.rs:24, keys.rs:166 as_text, setup/edit.rs:135 shown, served.rs:189, action/tool.rs:236, sdk.rs:181, shell.rs:187, yaml.rs:276",C,
 "keypath.rs:11 `Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => format!(\"{f:.0}\")`, `Value::Null => String::new()`; read/json.rs:26 `Value::Number(n) => Some(n.to_string()) ... _ => None`; keys.rs:166 `let as_text = |v| match v { Value::String(s) => s.clone(), other => other.to_string() }`; served.rs:189 `_ => String::new()` for Bool; shell.rs:188 `Some(Value::Null) | None => String::new(), Some(other) => other.to_string()`; yaml.rs:281 `Value::Array(_) | Value::Object(_) => \"?\"`",
 "All turn a JSON value into its text; answers differ for 1.0 (\"1\" vs \"1.0\"), null (\"\"/\"null\"/None) and true (served.rs code \"\"). Also missed copy: forge-model roles/source.rs:62 items() `Value::Bool(_) | Value::Number(_) => vec![v.to_string()]`.")
v("M0 DIFF: keys enforcement {setup} for TOML setup key `timeout = 30.0` says \"30.0\" while {value} says \"30\"",R,
 "forge-packs reads pack YAML with forge_core::yaml::parse_strict (wire/mod.rs:231); yaml.rs:360 float(): `if f.fract() == 0.0 && f.abs() <= SAFE { return Value::Number((f as i64).into()) }`",
 "A setup step's `30.0` is written in pack YAML, so it is already the integer 30 when keys.rs as_text renders it: {setup} says \"30\", the same as keypath::text of the TOML 30.0. The other M0 differences stand.")
v("M0 DIFF float 1e15: keypath::text gives \"1000000000000000.0\" while YAML reads 1e15 as integer",C,"keypath.rs:16 bound `f.abs() < 1e15` (exclusive) falls to n.to_string(); yaml.rs:360 SAFE = 2^53","A TOML/JSON 1e15 float prints with .0, a YAML 1e15 is an integer and prints bare.")
v("M1 JSON number of a whole float: YAML 1.0 -> 1, TOML/JSONC keep 1.0; a key atom `equals: 1` holds on YAML and not on TOML",C,
 "yaml.rs:360 float() integerises; toml_doc.rs:50 `toml::Value::Float(f) => serde_json::Number::from_f64(f)`; jsonc.rs:262 `serde_json::from_str(...)` keeps 1.0; forge-model eval/atoms.rs:212 `KeyTest::Equals(e) => e == v`",
 "serde_json Number equality distinguishes PosInt(1) from Float(1.0), so the atom fails on a TOML `x = 1.0`. Defect.")
v("M2 placeholder names: values.rs:240 copy ignores {{..}}; unit_data.rs:130 shell_roles split; config.rs:230 lone_placeholder accepts whitespace",C,
 "template.rs:21 `if template[s..].starts_with(\"{{\") { i = ...find(\"}}\") ...; continue; }`; values.rs:241 loop has no `{{` case; unit_data.rs:131 `script.split(\"{role:\").skip(1).filter_map(|s| s.split_once('}')...)`; config.rs:231 `.filter(|n| !n.contains(['{', '}']))`",
 "Traced: values::placeholders(\"{{name}}\") -> [\"name\"]; shell_roles(\"{{role:docs}}\") -> [\"docs\"], shell_roles(\"{role: x}\") -> [\" x\"]; lone_placeholder(\"{a b}\") -> Some(\"a b\"). All differ from template::parts.")
v("M3 template filled by pairs: str::replace copies in servers.rs:405/402/435, audit.rs:299, environments.rs:340, pack/project.rs:57/165, pair.rs:173, config/mod.rs:352, commit.rs:45, propose.rs:118/186/212",C,
 "servers.rs:405 `vars.iter().fold(w.to_owned(), |t, (k, v)| t.replace(&format!(\"{{{k}}}\"), v))`; audit.rs:299 `s.replace(\"{stem}\", &stem).replace(\"{file}\", &shown)`; commit.rs:45 `t.replace(\"{check}\", &check)`; propose.rs:186 `t.replace(\"{why}\", &joined)`",
 "Each fills {name} placeholders; chained replace re-reads filled values (package \"x{version}\" -> \"x1.2.3\"; stem \"a{file}\" -> \"a<path>\") and fills inside {{..}}, where template::fill fills once and keeps {{..}} literal.")
v("M3 DIFF: related.rs:192 files_via lacks {module}, related.rs:34 has it",C,
 "related.rs:37 `(\"module\", &module)` in template(); related.rs:194 fill pairs `file, dir, name, stem` only",
 "Confirmed, with the precision that the two read different pack fields (a data's RelatedRule.related vs the related enforcement's templates): the same path-template vocabulary is filled with different placeholder sets.")
v("M4 segments of a JSON pointer: three unescapers, JsonEdit::key without unescape, two escapers",C,
 "edit.rs:37 `pointer.split('/').skip(1).map(|p| p.replace(\"~1\", \"/\").replace(\"~0\", \"~\"))`; support.rs:544 same; config/mod.rs:306 same; setup.rs:43 `self.pointer.trim_start_matches('/').replace('/', \".\")`; issues.rs:173 and config/mod.rs:353 escape",
 "pointer /a~1b: unescapers -> [\"a/b\"], JsonEdit::key -> \"a~1b\"; keys.rs:174 keys the setup value under that key. Also missed: a segment holding '.' (`/a.b`) becomes two dotted segments in JsonEdit::key.")
v("M5 segments of a dotted key path: setup.rs:24, tool_config.rs:18, support.rs:545, pytest file.rs:271, test_runners edit.rs:114 split on '.'",C,
 "setup.rs:26 `self.table.split('.').collect()`; tool_config.rs:19 `dotted.split('.').filter(|s| !s.is_empty())`; file.rs:271 `table.split('.')`; edit.rs:114 `.split('.')`; keypath.rs:111 split_top honours quotes",
 "`tool.\"ruff.lint\"` splits into quoted fragments in every copy; `a..b` keeps \"\" in table_path, dropped in split, refused by KeyPath::parse (seg: `an empty segment`).")
v("M6 value at a key path: Dialect::get, at_table, holds_part, replaced_keys, keys::doc::table, shell {setting.}, pypi at_key, condor Config::read, ConfigPlace::read copy KeyPath",C,
 "dialect.rs:106 `key.iter().try_fold(&doc, |at, k| at.get(k))`; doc.rs:16 `t.split('.').try_fold(doc, |v, k| v.get(k))`; pypi.rs:27 at_key; condor.rs:264; action.rs:270; keypath.rs:183 `(Sel::Name(n), Value::Array(a)) => a.iter().filter_map(|i| i.get(n))`",
 "Value::get(&str) on an array gives None, so {\"a\":[{\"b\":1}]} at a.b is [1] for KeyPath and nothing for every try_fold copy; quoted segments are not understood by the copies.")
v("M7 key paths of pack data kept as text and parsed at each consumer with differing failure handling",C,
 "values.rs:259 `pub struct KeyPath(String)`; no KeyPath::parse in crates/forge-packs (grep empty); keys.rs:64 `Err(e) => return Done::skipped(Skip::DoesNotCompile(e))`; ops.rs:97 `filter_map(|k| KeyPath::parse(k).ok())`; ops.rs:133 `let Ok(p) = KeyPath::parse(&c.key) else { return false; }`; ops.rs:159 `return Some(String::new())`",
 "Nothing validates key paths at load, so `a..b` gets six different outcomes at run time.")
v("M8 format of a file by its name: from_extension, of_file, of_config, config-formats data, key_value json->jsonc, ConfigPlace::read",C,
 "values.rs:315 `\"json\" => DataFormat::Json` (no json5, no .npmrc); config-formats.yaml `\"*.json\": jsonc`, `\"*.json5\": jsonc`; sets.rs:254 `DataFormat::Json => DataFormat::Jsonc`; cond.rs:322 `k.format.or_else(|| DataFormat::from_extension(&file))` else issue; action.rs:265 `.toml` else `serde_json::from_str`",
 "tsconfig.json with // comment: key atom (strict Json) fails to parse; keys/pair read jsonc; ConfigPlace::read None. .npmrc and x.json5 unknown to the hard-coded tables. Defect.")
v("M9 whether a value reads as on: truthy vs pytest key_true",C,
 "doc.rs:38 `Value::String(s) => matches!(s.trim().to_lowercase().as_str(), ...)`, `_ => false` for numbers; file.rs:74 `matches!(v.to_lowercase().as_str(), \"true\" | \"1\" | \"yes\" | \"on\")`, keys built at file.rs:155 `J::Bool(b) => b.to_string(), J::Number(n) => n.to_string()`",
 "Confirmed for a TOML string with spaces (INI values are already trimmed by Ini). The DIFF 'JSON true' is not a difference (bool is stringified to \"true\" -> on). Missed difference: a TOML integer `x = 1`: truthy(Number) -> false, key_true(\"1\") -> true.")
v("M10 forge.yaml and personal file of a level: Loaded::project and hook planning configs",C,
 "project.rs:163 `ProjectConfig::parse(...).map_err(|i| refused(&i))`, project.rs:104 `issues.errors().map(ToString::to_string)`; planning.rs:93 `.map_err(|i| HookError::Config(i.to_string()))`; issues.rs:149 Display writes every issue",
 "Same read-and-parse twice; the hook error text includes warnings, the CLI only errors.")
v("M11 decisions of a level copied in hook runtime",C,"project.rs:199 vs planning.rs:108 `Decisions::new(config, personal).map_err(|e| HookError::Config(e.to_string()))`","Agree today; copy.")
v("M12 config note line copied in hook runtime",C,"project.rs:187 `format!(\"{PROJECT_FILE}: {}: {}\", n.pointer, n.message)` vs planning.rs:202 same format","Copy, agree today.")
v("M13 decidable id lookup with not-loaded note copied in PersonalConfig::parse",C,"project.rs:149 `Ok(None) => self.note(pointer, format!(\"no pack or item {key} is loaded\"))` vs project.rs:318 `Ok(None) => out.notes.push(ConfigNote { pointer, message: format!(\"no pack or item {key} is loaded\") })`","Copy, agree today.")
v("M14 decisions added to forge.yaml: forge_yaml::edit vs case_config",C,
 "forge_yaml.rs:97 `// 10.82: an entry whose id the mapping holds replaces it.`; pack/project.rs:45 `decisions.entry(rule.id.to_string()).or_insert_with(|| json!(\"project\"))`; pack/project.rs:46 `Ok(format!(\"{config}\\n\"))`",
 "Two writers of the decisions mapping with opposite rules for a held entry and different layout preservation; literals \"decisions\", \"packs\", \"add\", \"project\" in both.")
v("M15 lines of a YAML key's block: block.rs, forge_yaml.rs, kept_blocks, without_section",C,
 "block.rs:81 `inside = t.is_empty() || t.starts_with('#') || indent_of(l) > own || (own == 0 && t.starts_with(\"- \"))`; forge_yaml.rs:61 `l.starts_with(&head)` with head \"decisions:\"; tool.rs:255 `let top = !line.starts_with([' ', '\\t', '#', '\\n', '\\r'])`, key `.trim_matches(['\"', '\\''])`; mcp/mod.rs:170 `skipping = line.starts_with(key_line) || (skipping && (line.starts_with([' ', '\\t']) || line.is_empty()))`",
 "Each traced: column-0 comment ends without_section; `- a.yml` is a top line with key \"\" in kept_blocks; `decisions :` missed by forge_yaml; quoted key matched only by kept_blocks.")
v("M16 double-quoted string of a text: four serde_json::to_string with differing fallbacks",C,"check.rs:428 `unwrap_or_default()`; forge_yaml.rs:39 same; servers.rs:422 `unwrap_or_else(|_| \"\\\"\\\"\".to_owned())`; test_runners edit.rs:221 `unwrap_or_default()`","Copies; difference unreachable for &str.")
v("M17 indentation width of a line in four places",C,"block.rs:69, forge_yaml.rs:85, condor.rs:310 closure, ini.rs:122 `raw.len() - raw.trim_start().len()`","Copies, agree today.")
v("M18 binding of an item: setup_off and tour pack_bind/rule_bind/confirm copy Decisions::binding",C,
 "decisions.rs:134 binding walks `entries` = item then enclosing packs; project.rs:242 `matches!(self.config.decisions.get(&id), Some(Decision::Off(_)))` own entry only; tour.rs:121 `(None, Some(p)) => self.pack_bind(p), (None, None) => Bind::Project`",
 "setup_off ignores ancestor entries while the plan (plan.rs:464 placements) binds setups through binding. Tour pack_bind re-decides 07.10 inheritance; its Undecided->Project default is the tour's own default answer, so that sub-diff is a UI default rather than a wrong answer.")
v("M18 DIFF: `decisions: {python: {off: legacy}}` -> include of setup python/tools/ruff still proposed and not listed as declined",U,
 "pipeline.rs:178 `Proposal::Include(setup)) => !loaded.setup_off(setup)`; machine.rs:129 `.filter(|i| self.loaded.setup_off(&i.setup))`",
 "setup_off is false for that input, but whether an off pack still produces an Include proposal for its setup depends on desired/includes built from the plan; not traced to an observable proposal.")
v("M19 default reason of an off answer applied twice in tour.rs",C,"tour.rs:285 `then(|| OFF.to_owned())`; tour.rs:735 `Bind::Off(reason.unwrap_or_else(|| OFF.to_owned()))`","Same default applied in two places.")
v("M20 INI sections and keys: Ini::parse vs pytest ini_section/ini_keys and ini_add header locate",C,
 "ini.rs:135 header `inner[..inner.rfind(']')]` accepts trailing comment; ini.rs:161 `stripped[..pos].trim().to_lowercase()`; file.rs:205 `l.trim() == header`; file.rs:216 regex `^([A-Za-z0-9_.-]+)\\s*[=:]` case-sensitive; edit.rs:117 `l.trim() == format!(\"[{section}]\")`",
 "`[tool:pytest]  # c` is a section for Ini but not for the line copies -> ini_add appends a duplicate header (DuplicateSection next read); `Addopts` lowercased by Ini but not found by ini_keys -> second addopts line.")
v("M21 INI text with keys added: ini_add vs ini_with",C,"edit.rs:121-133 inserts before trailing blanks at section end; file.rs:258 `out.insert(head + 1, new_keys.join(\"\\n\"))`","Two INI key adders with different placement and parse handling.")
v("M22 TOML table with keys set: toml_add, TomlDialect::set, toml_with, toml_options, toml_runner, pyproject_deps",C,
 "edit.rs:15 `(Some(_), _) => {}` keeps; dialect.rs:303 `if !same { t.insert(k, ...) }` overwrites; edit.rs:21 `if let Some(x) = value_of(v)` silently skips null; dialect.rs:302 `to_toml(v)?` errors",
 "Confirmed. Precision: toml_runner returns None only when both the setup key and shuffle are already handled (test_runners edit.rs:118-121), not for any held key; it never overwrites.")
v("M23 TOML table at a dotted path: table_mut vs pyproject_deps, toml_remove, lacking",C,"toml_doc.rs:12 `.as_table_mut()`; python/mod.rs:212 `.as_table_like_mut()`; edit.rs:149 `.and_then(Item::as_table)`","Inline tables are handled differently by each walk.")
v("M24 keys and values a file-editing setup step writes: lacking, file_edit, setup_values",C,
 "edit.rs:151 `.filter(|(k, _)| !table.is_some_and(|t| t.contains_key(k)))` top-level only vs toml_add deep merge edit.rs:15; keys.rs:175 `_ => BTreeMap::new()` for Yaml",
 "toml step {tool:{a:1}} on `[tool]\\nb = 2`: lacking [] but toml_add would add tool.a; yaml step yields no setup values in forge-check.")
v("M25 data entry <data>.<key> split in forge-check and SDK port",C,"action.rs:205 `.unwrap_or(serde_json::Value::Null)` for undeclared data; sdk.rs:201 `let all: serde_json::Value = req.data.get(name)?;`; tool.rs:237 `other => other.to_string()` writes \"null\"","Different answers for an undeclared data; both write \"null\" for a missing key.")
v("M26 seconds of a duration unit in four tables",C,"keys.rs:143 `DurationUnit::Days => 86_400`; requirements.rs:39 `\"d\" => 86_400.0`; requirements.rs:16 `secs.is_multiple_of(86_400)`; new_deps/mod.rs:37 `const DAY: u64 = 86_400`","Agree today; drift.")
v("M27 lowest version a range names: versions.rs drops 0.0.0",C,"versions.rs:17 `.lowest().filter(|v| v.to_string() != \"0.0.0\")`; version.rs:117 `self.range.min_version()`","`*`, `<5`, `>=0.0.0` -> None here vs 0.0.0 elsewhere.")
v("M28 version a partial text names: full_version fills 9999, coerce fills 0, loader dotted only",C,
 "versions.rs:68 `c.get(i).map_or(\"9999\", ...)`, regex `^v?(\\d+)(?:\\.(\\d+))?(?:\\.(\\d+))?$`; version.rs:33 coerce `parts.resize(3, 0)`; support/versions.rs:16 dotted check rejects `v`",
 "\"22\" -> 22.9999.9999 vs 22.0.0; \"v2.16\" refused at load; \"ruff 0.4\" None in full_version.")
v("M29 capture of a pattern: role_config does not trim",C,"entries.rs:73 `.trim().to_owned()`; versions.rs:35 `x.as_str().trim()`; require.rs:122 `.trim()`; role_config.rs:155 `Some(m.as_str().to_owned())`","Copies; trim differs.")
v("M30 first alternative of the first key path copied in keys.rs:234 and require.rs:114",C,"ops.rs:36 `k.split('|').next()`; keys.rs:232 `k.split('|').next().unwrap_or(k)`; require.rs:114 `a.keys.first()?.split('|').next()?`","Copies; naive split ignores KeyPath::split_top's quoting.")
v("M31 texts of a value: has_any, names_of, fill {entry.x}, roles items",C,"ops.rs:138 `Value::Object(o) => o.keys().cloned().collect()`; requirements.rs:166 `Value::Null | Value::Object(_) => Vec::new()`; ops.rs:166 `v => vec![text(v)]`; source.rs:58 `filter_map(Value::as_str)`","Each traced as stated.")
v("M32 same-major hit built twice",C,"versions.rs:139-145 and versions.rs:172-178 build the same six `.var(...)` chain","Copy within a file.")
v("M33 text without comment-only lines: strip vs Lines::read closure",C,"sets.rs:97 `!prefixes.iter().any(|p| t.starts_with(p.as_str()))`; sets.rs:124 same closure","Copy, agree today.")
v("M34 line ranges of a block: Block::ranges re-derives BlockEnd::opened/closes",C,"files.rs:236 opened / 247 closes; files.rs:260 ranges re-implements Through/Until/Balance","Agree today; drift.")
v("M35 whether a path or its file name matches name globs: comment_prefixes copies Matching::is_match",C,"files.rs:93 `g.is_match(path) || g.is_match(name)`; data.rs:264 `g.is_match(name) || g.is_match(path)`","Copy, agree today.")
v("M36 logical records and stages of a Dockerfile: nonroot copies the engine's records",C,"records.rs:17 records(); nonroot.rs:108 records(); nonroot.rs:78 stages()","Same syntax read twice (one from pack data, one hard-coded).")
v("M36 DIFF: CRLF Dockerfile gives one record for nonroot and two for the engine",R,
 "records.rs:20 `for (i, line) in text.lines().enumerate()`; Rust str::lines splits on \\n and strips a trailing \\r",
 "The engine never sees the \\r: `RUN apt-get update \\\\\\r\\n` becomes `RUN apt-get update \\\\`, which `\\\\[ \\t]*$` matches. Both read one record. The second DIFF (comments in a continuation dropped by both) is right.")
v("M37 line of a key in a config text: new_deps line_of vs keys::doc::locate",C,"new_deps/mod.rs:176 `text.split('\\n').position(pat)`; npm.rs:143 `line_of(&text, |l| l.contains(&quoted))` with quoted `\"{key}\"`; doc.rs:56 `format!(r#\"\"{n}\"\\s*:\"#)`","bundleDependencies [\"lodash\"] line matches the contains test first.")
v("M38 optional user YAML configuration file: selector config, downloads mirror, triggers, test reader",C,
 "config.rs:67 load: NotFound -> shipped, parse_strict, deserialize; http.rs:154 mirror(): NotFound -> None, parse_strict, deserialize, scheme check; selector.rs(tests):34 `line.strip_prefix(&format!(\"{field}:\"))...trim_matches('\"')`",
 "The read-optional-YAML pattern is written twice; the test reader keeps a trailing `# note`. The http-endpoint difference is a scheme rule on one file and not the other (the selector checks it per call, per F11), so that sub-diff is a missing load check rather than the same question answered differently.")
v("M39 JSON value of a TOML text: self_update parses with toml::from_str .ok()",C,"self_update.rs:30 `let value: toml::Value = toml::from_str(&text).ok()?;`","Bypasses toml_doc::parse and swallows the error.")
v("M40 JSON value of a plain YAML scalar: schema_usage.py PyYAML loader",C,"schema_usage.py:115-118 strips PyYAML bool resolvers and adds only true/false","Only booleans are aligned; null/octal rules of YAML 1.1 remain in PyYAML.")
v("M41 Forge version a repository pins: launcher read_pin vs record reader vs harness",C,"pin.rs:107 `pin_value(text).ok_or_else(|| LockError::NoPin {...})`, pin_value `line.strip_prefix(PIN_KEY)`; record.rs:406 TOML; tests record.rs:58 `line.trim_start().starts_with(\"forge = \")`","Quoted key refused by launcher; `forge=\"1.2.3\"` missed by the harness, which inserts a second key.")
v("M42 path of Forge's layer of a tool: own_layer, forge_layer, include_edits, include_layer",C,"config/mod.rs:135 `join(FORGE_LAYERS, layer_file(...))`; :160 `format!(\"{FORGE_LAYERS}/{}\", i.file)`; :459 same; desired/tools.rs:157 `format!(\"{}/{}\", config::FORGE_LAYERS, inc.file)`","Four spellings; agree for include tools.")
v("M43 personal directory spelled three times",C,"config/mod.rs:21 `\".forge/personal/tools\"`; project.rs:24 `\".forge/personal/forge.yaml\"`; desired/tools.rs:347 `\".forge/personal/.gitignore\"`","Agree today.")
v("M44 config place a tool reads: config::location/holds_part vs keys config_places/picked/holds vs ConfigPlace::read",C,
 "keys.rs:148 `always: l.always || l.ends_search`; tree.rs:158 holds `l.doc.as_ref().is_some_and(|d| !d.is_null())`; config/mod.rs:58 `.is_some_and(Value::is_object)`; config/mod.rs:84 `if l.ends_search { return None; }`",
 "Each difference traced as stated.")
v("M45 whether a module imports a path: import_paths (tree) vs imports (text) vs include last-import",C,"dialect.rs:713 `(t.starts_with(\"import \") || t.contains(\"require(\")) && t.contains(path.trim_start_matches(\"./\"))`; dialect.rs:636 `text.lines().filter(|l| !names_path(l) ...)`","`.orig` import line is dropped by remove_include.")
v("M46 spread line the ESLint dialect adds written three times",C,"dialect.rs:741 `const SPREAD: &str = \"\\n  ...forge,\\n\"`; dialect.rs:578 `\"{head}{sep}\\n  ...forge,\\n{}\"`; dialect.rs:637 `l.trim() != \"...forge,\"`","Agree today.")
v("M47 JSON text of a value: json_text, write, EslintFlat write, value_text",C,"dialect.rs:333 `serde_json::to_string(v).unwrap_or_default()`; dialect.rs:556 `to_string_pretty(value).map_err(...Unwritable)`","Three error fallbacks.")
v("M48 JSON config with keys set: json_runner strict JSON beside JsonDoc",C,"test_runners edit.rs:141 `let before: Value = serde_json::from_str(text).ok()?;`","A // comment stops json_runner; JsonDoc reads JSONC.")
v("M49 key path under the table a config is found in: under() re-runs location",C,"desired/tools.rs:109 `match config::location(spec, root, dir) { Some(found) if found.file == file => ...` vs config/mod.rs:404 targets keeps `found.within`","Copy confirmed (the within is recomputed instead of carried).")
v("M49 DIFF: a file targets() chose that location() from its directory does not return first -> empty table",U,
 "config/mod.rs:73-90 location walks dirs upward checking locations in the same order at each dir",
 "A location found from a subdirectory at dir X is the first holding one in X in the same order, so location(X) returns it too; no input found where they diverge (only the create branch, where the table is empty anyway).")
v("M25 DIFF: undeclared data name -> forge-check Null (file gets \"null\") vs SDK SdkError; missing key -> \"null\"",R,
 "forge-packs load/mod.rs:169 data_entry: `if !self.names.data.get(&name).is_some_and(|entries| entries.contains_key(key)) { self.issues.error(..., \"the data {name} has no key {key} (02.54)\") }`, called for every WrittenFrom::Data and keep at load/support/tool.rs:313-321",
 "A catalog cannot hold a reader naming an undeclared data or a missing key, so neither difference is observable; the two run-time splits remain copies (and the Null fallback is unreachable, DR1/DEAD). The only reachable case is a key whose value is null, which writes the text \"null\".")
# ---- defect / drift findings
F=[
("F0 DUP drift forge_yaml.rs:54 vs pack/project.rs:21 decisions editors",C,"forge_yaml.rs:97-107 replaces a held entry; pack/project.rs:45 `or_insert_with(|| json!(\"project\"))`","Two writers of forge.yaml decisions; input traced."),
("F3 DUP drift str::replace template fills (audit, servers, environments, pack/project, pair, config, commit, propose) vs template::fill",C,"audit.rs:299 `s.replace(\"{stem}\", &stem).replace(\"{file}\", &shown)`; servers.rs:405 fold of replace; commit.rs:45 replace {check}","Re-reading of filled values and {{..}} filling traced."),
("F4 INV2 drift setup_off reads raw forge.yaml decision instead of the plan's binding",C,"project.rs:242 `matches!(self.config.decisions.get(&id), Some(Decision::Off(_)))`; plan.rs:466 setups placed with `placer.placements(decisions, ...)` giving a binding","The re-decision is real; the stated observable outcome (include still proposed) is not traced to an actual proposal (see M18 DIFF unsure)."),
("F5 DUP drift hook planning configs copies Loaded::project",C,"planning.rs:93 vs project.rs:163","Copy; error rendering differs."),
("F6 DUP drift hook decisions copies Loaded::decisions",C,"planning.rs:108-114 vs project.rs:199-206","Copy."),
("F7 DUP drift 07.13 note line written twice",C,"planning.rs:202 `format!(\"{file}: {}: {}\", n.pointer, n.message)`; project.rs:187","Copy."),
("F8 INV1 drift forge.yaml wire keys as literals in pack/project.rs",C,"pack/project.rs:33 `obj.entry(\"packs\")`, :35 `entry(\"add\")`, :43 `entry(\"decisions\")`","Wire shape spelled outside forge-packs."),
("F9 DUP drift JSON pointer unescape x3, escape x2, JsonEdit::key without unescape",C,"edit.rs:37; support.rs:544; config/mod.rs:306; setup.rs:43; issues.rs:173; config/mod.rs:353","Traced; see M4."),
("F10 DUP drift YAML block line editors block.rs vs forge_yaml.rs (and kept_blocks)",C,"forge_yaml.rs:60-61 `let head = format!(\"{DECISIONS}:\"); ... l.starts_with(&head)`; block.rs:95 key_line `strip_prefix(key).is_some_and(|r| r.trim_end().starts_with(':'))`","`decisions :` appended a second time by forge_yaml; block.rs matches it."),
("F13 DUP defect file format by name: from_extension vs config-formats data vs key_value",C,"sets.rs:254-258; cond.rs:322; values.rs:315; config-formats.yaml","Inputs traced (.npmrc None, tsconfig.json strict JSON for key atoms)."),
("F14 DUP drift keys config_places folds ends_search into always; holds non-null vs holds_part object",C,"keys.rs:148 `always: l.always || l.ends_search`; tree.rs:159; config/mod.rs:58","Both inputs traced."),
("F15 DUP drift versions.rs lowest drops 0.0.0",C,"versions.rs:17","See M27."),
("F18 DUP drift a value's texts taken three ways",C,"ops.rs:138, requirements.rs:166, ops.rs:166","See M31."),
("F21 DUP drift truthy vs key_true (the copy)",C,"doc.rs:41 vs pytest file.rs:75","Same word set re-decided."),
("F21 input: setup.cfg `xfail_strict = yes ` with a trailing space -> key_true off",R,"ini.rs:162 `let v = stripped[pos + 1..].trim().to_owned();`; INI settings reach key_true through ConfigPlace::read -> Ini::items","INI values are trimmed by forge-core's Ini, so key_true sees \"yes\" -> on. The difference needs a TOML string (`xfail_strict = \" yes\"`), or a TOML integer 1 (truthy off, key_true on)."),
("F22 DUP drift seconds per unit in four tables",C,"requirements.rs:39, :16, keys.rs:143, new_deps/mod.rs:37","Agree today."),
("F23 DR1 drift key paths parsed per run with differing failure handling",C,"keys.rs:64 DoesNotCompile; ops.rs:97 filter_map ok; ops.rs:133 false; requirements.rs:144 filter_map","No load validation (no KeyPath::parse in forge-packs)."),
("F30 DUP defect placeholder scanners: shell_roles, values::placeholders, lone_placeholder vs template::parts",C,"unit_data.rs:131; values.rs:241; template.rs:21","Each input traced."),
("F31 DUP drift tour pack_bind/rule_bind/confirm re-decide nearest-entry inheritance",C,"tour.rs:121-133, tour.rs:233 `self.own[i] = if parent.as_ref() == Some(&b) { None } else { Some(b) }`","Inheritance re-decided in forge-cli."),
("F32 INV2 drift tour answered/front/default decisions in forge-cli",C,"tour.rs:662-668 `let decided = own.is_some() || pack.parent.is_some_and(|p| self.answered[p]); ... .find(|i| !self.answered[*i])`","Decision logic in the edge crate."),
("F33 DUP drift OFF default applied twice",C,"tour.rs:285, tour.rs:735","See M19."),
("F34 DUP defect text of a JSON value copies",C,"keypath.rs:11, keys.rs:166, edit.rs:135, read/json.rs:26, pattern.rs:24, served.rs:189, tool.rs:236, sdk.rs:181, shell.rs:188","See M0; 1.0 and null differ."),
("F34 input: shell {setting.timeout} of settings {timeout: 30.0} gives \"30.0\"",R,"unit settings come from forge.yaml (YAML, parse_strict); yaml.rs:360 float() integerises whole floats","A YAML 30.0 is the integer 30, so shell.rs prints \"30\", the same as keypath::text. Only a float from TOML/JSON (not a forge.yaml setting) shows the difference."),
("F35 DUP drift whole float to JSON decided three ways",C,"yaml.rs:360; toml_doc.rs:50; keypath.rs:16","See M1."),
("F38 DR3 defect regex segment cannot carry a filter",C,"keypath.rs:143 `Some((b, f)) if !b.ends_with('/') || b.len() == 1 =>`","`/^tool\\./[name=x]` falls to `_ => (part, None)` and is a literal name; module doc line 2 allows a filter on each segment."),
("F39 DOC defect jsonc unterminated block comment accepted, BOM skipped anywhere",C,"jsonc.rs:171 `None => self.i = self.b.len(),`; jsonc.rs:174 BOM branch inside the skip loop","`{} /* x` parses as {}."),
("F40 DUP drift nonroot vs engine records (the copy)",C,"nonroot.rs:108 records(); records.rs:17","Same Dockerfile syntax read twice."),
("F40 input: CRLF continuation gives one record for nonroot, two for the engine",R,"records.rs:20 `text.lines()`","str::lines strips the \\r before a \\n, so `\\\\[ \\t]*$` matches; both give one record."),
("F41 DR9 drift pytest ini_section/ini_keys second INI reader",C,"file.rs:205, file.rs:216; ini.rs:161 lowercases","Addopts input traced: second addopts line inserted."),
("F43 DUP drift new-deps at_key and condor try_fold beside keypath",C,"pypi.rs:27-40; condor.rs:264","Copies; a name on a list differs."),
("F45 DR9 drift launcher read_pin second forge.lock reader",C,"pin.rs:107 `pin_value(text).ok_or_else(...)`; pin_value `line.strip_prefix(PIN_KEY)`","Quoted key refused."),
("F49 DUP drift Block::ranges re-derives BlockEnd",C,"files.rs:260-280 vs files.rs:236-256","Agree today."),
("F50 DUP drift dotted splits beside KeyPath",C,"setup.rs:26; tool_config.rs:19; support.rs:545","See M5."),
("F51 DUP drift PersonalConfig::parse copies Parsing::decision",C,"project.rs:313-319 vs project.rs:148-153","Copy."),
("F54 INV4 drift DialectKind::of_config hard-codes JS/TS as ESLint flat",C,"tool_config.rs:55 `matches!(ext, \"js\" | \"mjs\" | \"cjs\" | \"ts\" | \"mts\" | \"cts\").then_some(DialectKind::EslintFlat)`","Tool knowledge in the model; used by diff/includes.rs:74."),
("F57 DUP drift .forge/tools/<file> spelled four times",C,"config/mod.rs:136,162,459; desired/tools.rs:157","See M42."),
("F58 DUP drift imports() by text vs import_paths by tree",C,"dialect.rs:711-714; dialect.rs:534","`.orig` input confirmed."),
("F58 input: comment line `// import from ./.forge/tools/eslint.config.mjs` is dropped",R,"dialect.rs:713 `(t.starts_with(\"import \") || t.contains(\"require(\")) && ...`","A trimmed `// import ...` does not start with \"import \" and has no require(, so imports() is false for it."),
("F69 DUP drift schema_usage.py PyYAML loader beside forge-core yaml",C,"schema_usage.py:115-118","Only booleans aligned."),
("F70 DUP drift toml_edit used directly in four crates; key-adding editors disagree",C,"edit.rs:12; dialect.rs:299; file.rs:268; test_runners edit.rs:111; python/mod.rs:206","See M22 (toml_runner nuance)."),
("F71 INV6 drift forge.yaml written with std::fs::write outside the ChangeSet",C,"forge_yaml.rs:138 `std::fs::write(path, text).map_err(|e| AppError::io(path, e))?;`","Not atomic, not through write.rs."),
("F72 DUP defect lacking checks top-level keys only; setup_values misses yaml",C,"edit.rs:151; keys.rs:175 `_ => BTreeMap::new()`","Both inputs traced."),
("F74 NAME defect yaml_add None reported as `it is not YAML`",C,"edit.rs:54 `.ok_or_else(|| \"it is not YAML\".to_owned())`; edit.rs:79 `let items = doc.get(list).and_then(Value::as_array)?;`","Valid YAML lacking the list gets 'it is not YAML'."),
("F77 DUP drift TOML tables walked by hand beside table_mut",C,"python/mod.rs:209; dialect.rs:671","See M23."),
("F81 DUP drift comment_prefixes re-implements Matching::is_match",C,"data.rs:264 vs files.rs:93","Copy."),
("F84 DUP defect ConfigPlace::read strict JSON vs holds_part dialect",C,"action.rs:265-269 vs config/mod.rs:57","tsconfig.json with // comment and .yaml table place traced."),
("F85 DUP drift mcp_entry recomputes pin template vars",C,"servers.rs:388-405 vs provision.rs:704-720 package_vars","Same (package, version, runtime) of a pin, filled by replace."),
("F97 ERR defect reader writes from a missing data entry get \"null\"",R,"load/mod.rs:169-180 data_entry refuses a missing data or key at load; load/support/tool.rs:313","The stated input (data `tools.missing`) cannot load. Remaining reachable case: a present key whose value is null still writes the text \"null\" (tool.rs:238 `other => other.to_string()`)."),
("F98 DUP drift <data>.<key> split in forge-check and SDK",C,"action.rs:204; sdk.rs:199","Copy confirmed; the stated difference for an undeclared data is unreachable after load validation (load/mod.rs:169)."),
("F99 DUP defect ini_add header locate vs Ini",C,"edit.rs:117 `l.trim() == format!(\"[{section}]\")`; ini.rs:135 header parse","`[flake8]  # lint` -> duplicate header, DuplicateSection on next read."),
("F100 DUP defect without_section ends at a column-0 comment",C,"mcp/mod.rs:170","Traced: `  python:` stays and a second `languages:` is appended."),
("F101 DUP drift harness pin_version_at third lock reader",C,"tests record.rs:58 `line.trim_start().starts_with(\"forge = \")`; :66 `lines.insert(0, ...)`","`forge=\"1.2.3\"` gets a second key."),
("F103 DUP drift json_runner strict JSON beside JsonDoc",C,"test_runners edit.rs:141","See M48."),
("F104 DUP drift .forge/personal spelled three times",C,"config/mod.rs:21; project.rs:24; desired/tools.rs:347","See M43."),
("F108 DUP drift full_version fourth partial-version reader",C,"versions.rs:65-70","See M28."),
("F110 DUP drift new_deps line_of second key locator",C,"new_deps/mod.rs:176; npm.rs:143","See M37."),
("F118 ERR defect write_settings reads an unreadable settings file as empty",C,"mcp/mod.rs:183 `let before = std::fs::read_to_string(path).unwrap_or_default();` then write_atomic","Invalid UTF-8 or unreadable file is replaced by Forge's section."),
("F134 LIT drift `cooldown` word literal",C,"requirements.rs:69 `Some(\"cooldown\") | None => cooldown`","Literal present; also an unparsable duration silently falls back to cooldown (`duration_seconds(d).map_or(cooldown, ...)`)."),
]
for c,vd,e,w in F: v(c,vd,e,w)
# ---- smells sample
S=[
("F1 SIZE forge_yaml::edit 69 lines",C,"forge_yaml.rs:54-124","71 lines with nested loops."),
("F2 DUP quoting with different fallbacks",C,"check.rs:428; servers.rs:422","See M16."),
("F16 DUP first_key inlined",C,"keys.rs:232; require.rs:114","See M30."),
("F17 DUP capture idiom four times",C,"versions.rs:35; entries.rs:73; require.rs:122; role_config.rs:155","See M29."),
("F19 DUP dotted walk in shell.rs",C,"shell.rs:187 `key.split('.').try_fold(s, |v, k| v.get(k))`","Copy."),
("F20 DUP comment-line test twice in sets.rs",C,"sets.rs:97, sets.rs:124","Copy."),
("F24 DR1 <data>.<key> validated then re-split at run time",C,"load/mod.rs:169 returns (DataName, String) used only to push r.data; action.rs:205 re-splits","Confirmed."),
("F26 DR5 catch-all over SetupStep in setup_values",C,"keys.rs:175 `_ => BTreeMap::new()`","Confirmed; it hides Yaml."),
("F27 LIT bare 9999",C,"versions.rs:68 `map_or(\"9999\", ...)`","Confirmed."),
("F28 DR8 kept_blocks line-scans YAML in engine code",C,"tool.rs:253-266","Confirmed."),
("F36 DUP self_update toml::from_str .ok()",C,"self_update.rs:30","Confirmed."),
("F37 DEAD Ini::get only called by forge-core tests",R,"forge-apply setup/edit.rs:104 `i.get(section, &k.to_lowercase())` and edit.rs:161 `i.get(&e.section, &k.to_lowercase())`","Ini::get has two product callers."),
("F42 ERR condor unparsable pyproject reads as no config",C,"condor.rs:261 `let Some(doc) = pyproject.and_then(|t| forge_core::toml_doc::parse(&t).ok()) else { return Config::default(); };`","Confirmed."),
("F46 DEAD Decisions::added has no caller",C,"decisions.rs:155; grep `added()` over crates finds no caller","Confirmed."),
("F47 ERR consumer schema that does not compile disables the check",C,"load/data.rs:97 `schema.and_then(|s| jsonschema::validator_for(&s).ok()) else { return }`","Confirmed."),
("F62 NAME missing layer file reported as NoDialect",C,"config/mod.rs:518 `personal_layer_path(...).ok_or_else(|| RenderError::NoDialect(spec.id.clone()))`","Confirmed."),
("F64 DR4 list: bool converted at each site to ListForm",C,"config/mod.rs:462,545,595 `ListForm::of(inc.list)`","Confirmed."),
("F73 ERR ini_add appends every key to an unparsable INI",C,"edit.rs:100 `Ini::parse(text).ok()` then filter is_none -> all missing","Confirmed."),
("F75 LIT YAML child indent 2",C,"block.rs:123 `child_indent(&all, at, end).unwrap_or(2)`","Confirmed at this site; forge_yaml.rs:95 `indent.unwrap_or(2)` too."),
("F79 VIS resolve_plain and kill_group pub without outside caller",C,"yaml.rs:295 used only at yaml.rs:211; proc.rs:502 used only in proc.rs","Confirmed."),
("F82 SIZE KeyAssert::try_from 123 lines",C,"keys.rs:366 to about 489","Confirmed."),
("F83 VIS Block::ranges, code_keys pub used only in forge-packs",C,"files.rs:487 only caller of ranges; load/checks.rs:186 only caller of code_keys","Confirmed for the two checked."),
("F87 NAME ResolvedTool.personal_layer also holds Forge's layer",C,"resolve.rs:63 doc `else Forge's layer where the project has no config`; config/mod.rs:141 run_layer","Confirmed."),
("F88 VIS ListForm::of no caller outside forge-tools",C,"grep ListForm outside crates/forge-tools: none","Confirmed."),
("F93 VIS config::holds no caller outside forge-tools",R,"forge-apply diff/includes.rs:76 `forge_tools::config::holds(found.as_ref(), value)`","It has an outside caller; pub is needed."),
("F95 VIS read::json::values no outside caller",C,"grep `json::values` outside forge-tools: none","Confirmed."),
("F106 ERR json_text error to empty string",C,"dialect.rs:333 `serde_json::to_string(v).unwrap_or_default()`","Confirmed (unreachable for Value in practice)."),
("F118-related F122 ERR holds_part reads unparsable config as not holding",C,"config/mod.rs:58 `.and_then(|k| k.dialect().read(text).ok())`","Confirmed."),
("F125 ERR pytest TOML place that does not parse ends the search with nothing",C,"pytest file.rs:124 `if forge_core::toml_doc::parse(text).is_err() { return ControlFlow::Break(None); }`","Confirmed; also runs for a table place in a non-TOML file."),
("F130 DEAD SelectorConfig derives Serialize, nothing serialises it",C,"config.rs:40 `#[derive(Debug, Clone, PartialEq, Eq, Serialize)]`; no serde_json::to_* of it in crates","Confirmed by grep."),
("F131 LIT no-loosen compares \"ignore\"",C,"values.rs:106 `Some(\"ignore\") => None`","Confirmed (line 106, not 98)."),
("F140 DR1 personal setup decision refused at Decisions::new not at parse",C,"decisions.rs:94-98","Confirmed."),
("F141 DR5 confirm() catch-all over rows",C,"tour.rs:252 `_ => Step::Stay`","Confirmed."),
]
for c,vd,e,w in S: v(c,vd,e,w)
missed=[
"COPY text of a JSON value: crates/forge-model/src/roles/source.rs:62 items() `Value::Bool(_) | Value::Number(_) => vec![v.to_string()]` is a further copy not listed in M0 (1.0 -> \"1.0\" where keypath::text gives \"1\").",
"DIFFERENCE truthy vs key_true not in the ledger: a TOML integer `xfail_strict = 1` -> forge-check doc.rs:41 truthy(Number) = false (only Bool and String count), pytest file.rs:155 stringifies to \"1\" -> key_true = true.",
"DEFECT JsonEdit::key (crates/forge-packs/src/model/setup.rs:43) also splits a pointer segment holding '.': pointer `/a.b` (one key `a.b`) becomes dotted key `a.b` = two segments, so forge-check keys.rs:174 keys the setup value under a path KeyPath reads as a -> b.",
"DEFECT pytest place_settings (crates/forge-extensions/src/python/pytest_settings/file.rs:124) parses every table place with toml_doc::parse whatever its extension: a table place in a .json or .yaml file always Breaks with None (search ends, settings unseen), while forge-tools holds_part reads it in its dialect.",
"COPY YAML text of a JSON value written as JSON in several writers: forge-apply setup/edit.rs:55 yaml_add `&e.value.to_string()`, forge-services mcp/mod.rs:145 `serde_json::to_string(v).unwrap_or_else(|_| \"null\")`, forge-app forge_yaml.rs:39 serde_json::to_string(reason), forge-app pack/project.rs:46 `format!(\"{config}\\n\")` (whole document as JSON); no owner for 'YAML scalar text of a value'.",
"DRIFT M25/F97: the reachable remainder is a declared data key whose value is null: forge-check action/tool.rs:238 and forge-tools sdk.rs:184 write the text \"null\" into the reader's file (keypath::text would give \"\"); the Null fallback for a missing data/key in action.rs:205 is unreachable after load/mod.rs:169 and is dead code.",
"ERR at_least (crates/forge-check/src/exec/keys/ops/requirements.rs:70): an `at_least` duration that duration_seconds cannot read falls back silently to the cooldown (`duration_seconds(d).map_or(cooldown, ...)`) instead of being refused at load.",
]
out={"verdicts":V,"missed":missed}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g02-documents.json','w'),indent=1,ensure_ascii=False)
import collections
print(len(V),collections.Counter(x['verdict'] for x in V),len(missed))
