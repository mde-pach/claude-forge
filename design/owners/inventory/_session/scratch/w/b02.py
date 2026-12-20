from h import *
Y="crates/forge-core/src/yaml.rs:360 float(): `if f.fract() == 0.0 && f.abs() <= SAFE { return Value::Number((f as i64).into()) }` and pack YAML is read with forge_core::yaml::parse_strict (forge-packs wire/mod.rs:231)"
# V19/V23
fix_f('text of a JSON value','DUP','crates/forge-core/src/keypath.rs:11',
 {"what":"Five other functions decide the text of a JSON value and give different answers (read::json::text, pattern.rs, roles/source.rs items render a whole float 1.0 as \"1.0\" where keypath::text gives \"1\"; null is \"\", \"null\" or None). keys.rs setup_values and setup/edit.rs shown render pack-YAML setup values, where whole floats are already integers, so they differ from keypath::text only on null."},
 "ver/g02 refuted M0 DIFF (TOML setup `timeout = 30.0`: {setup} \"30.0\" vs {value} \"30\") and F34 (shell {setting.timeout} 30.0): "+Y+"; crates/forge-check/src/exec/keys.rs:166 as_text is applied only to setup step values (keys.rs:171-173) and shell.rs:187 `setting.` reads forge.yaml settings, both YAML. The other M0 differences (JSON tool report 1.0, null) stand.",["V19","V23"])
fix_f('text of a JSON value','DUP','crates/forge-check/src/exec/keys.rs:166',
 {"input":"a null setup value: keypath::text '', as_text 'null' (a whole float such as 3.0 never reaches as_text: setup values come from pack YAML, where it is already the integer 3)"},
 "ver/g02 refuted M0 DIFF: "+Y+"; keys.rs:171-173 apply as_text only to SetupStep Toml/Json values from the catalog.",["V19"])
fix_f('keys and values a setup step writes','DUP','crates/forge-check/src/exec/keys.rs:166',
 {"input":"a null setup value: keypath::text '', as_text 'null' (a whole float such as 3.0 never reaches as_text: setup values come from pack YAML, where it is already the integer 3)"},
 "ver/g02 refuted M0 DIFF: "+Y+"; keys.rs:171-173 apply as_text only to SetupStep Toml/Json values from the catalog.",["V19"])
fix_f('text of a JSON value','DUP','crates/forge-apply/src/setup/edit.rs:135',
 {"input":"value null: shown -> \"null\", keypath::text -> \"\" (a whole float 1.0 does not reach shown: setup values come from pack YAML, where it is already an integer)"},
 "Same mechanism as the refuted ver/g02 M0 DIFF: crates/forge-apply/src/setup/edit.rs:154,170,182 call shown() only on setup step values (pack YAML), and "+Y+".",["V19"])
# CRLF V20/V24/V54/V61/V63
fix_f('logical records of a Dockerfile','DUP','crates/forge-extensions/src/docker/nonroot.rs:108',
 {"what":"docker-nonroot re-reads Dockerfile records (continuations, comments, FROM stages) with its own regexes while the engine's records grep reads the same syntax from the data dockerfile.yaml. They differ on whitespace other than space/tab after the backslash (nonroot `\\\\\\s*$`, data `\\\\[ \\t]*$`) and on blank lines inside a continuation; CRLF does not differ (str::lines strips the \\r)."},
 "ver/g02 M36, g07 M33, g09 M45 and F64 refuted the CRLF difference: crates/forge-check/src/exec/records.rs:20 `for (i, line) in text.lines().enumerate()` and Rust str::lines strips a trailing \\r, so `RUN a \\\\\\r\\n` is read as `RUN a \\\\` which `\\\\[ \\t]*$` matches; nonroot.rs:111 strip_suffix('\\r') is redundant. Drift (F64's defect severity) is the right severity.",["V20","V24","V54","V61","V63"])
# V21/V26
drop_f('data entry <data>.<key>','DUP','crates/forge-check/src/exec/action.rs:204',
 "ver/g02 refuted M25 DIFF and F97: crates/forge-packs/src/load/mod.rs:169-179 data_entry refuses at load `\"{s:?} is not <data>.<key>\"` and `\"the data {name} has no key {key} (02.54)\"`, called for every WrittenFrom::Data and keep (load/support/tool.rs:313-321), so an undeclared data never reaches the run and forge-check Null vs SDK SdkError is not observable. The remaining copy is already the DUP drift at action.rs:205 ('Copies agree today because load refuses the bad form') and the reachable null case is the DUP drift at action/tool.rs:238.",["V21","V26"])
none("V22","Already corrected: record 'whether a value reads as on' carries the TOML inputs (`xfail_strict = \" yes\"` string, `xfail_strict = 1`) the verdict names, not the refuted setup.cfg trailing-space input (crates/forge-core/src/ini.rs:162 `.trim()`).")
none("V25","Already corrected: record 'include paths a config names' finding DUP drift crates/forge-tools/src/config/dialect.rs:711 now uses `import other from \"./.forge/tools/eslint.config.mjs.orig\";`, not the refuted `// import ...` comment line (dialect.rs:713 `(t.starts_with(\"import \") || t.contains(\"require(\")) && ...`).")
drop_f('value of an ini key','DEAD','crates/forge-core/src/ini.rs:91',
 "ver/g02 refuted F37: Ini::get has two product callers, crates/forge-apply/src/setup/edit.rs:104 `ini.as_ref().and_then(|i| i.get(section, &k.to_lowercase()))` and edit.rs:161 `i.get(&e.section, &k.to_lowercase())`.",["V27"])
none("V28","Refuted F93 (config::holds has no outside caller) is not in the ledger: the VIS smell crates/forge-tools/src/config/mod.rs:10 lists 14 items and holds is not among them; crates/forge-apply/src/diff/includes.rs:76 `forge_tools::config::holds(found.as_ref(), value)` is its outside caller.")
none("V29","Refuted 'Units::parent is dead' is not in the ledger (no DEAD finding names Units::parent or units.rs parent); crates/forge-app/src/environments.rs:79 `std::iter::successors(Some(unit.id()), |id| units.parent(*id))` is a caller.")
none("V30","Refuted M2 difference (unknown ecosystem: normalise vs depends_on) is not in the ledger: record 'normalised package name' is multi-same with no differences; only the DUP smell crates/forge-check/src/manifest.rs:30 (string scan vs EcosystemId) remains, as the verdict keeps.")
none("V31","Refuted M20 difference is not in the ledger: record 'whether a run-time condition holds in a unit' is multi-same with no differences; its DR2/DR7 smells at crates/forge-app/src/wiring.rs:108 describe the Debug-keyed false-on-miss design the verdict keeps.")
