def addf(c,**f): J[c].setdefault('newf',[]).append(f)
addf('key segments of a JSON pointer',code='DUP',severity='defect',at='crates/forge-packs/src/model/setup.rs:43',others=['crates/forge-apply/src/setup/edit.rs:37','crates/forge-check/src/exec/keys.rs:174'],
 what='JsonEdit::key turns each `/` into `.` without regard to a segment holding `.`: the pointer /a.b (one key `a.b`) becomes the dotted key a.b, which KeyPath reads as a -> b, so forge-check keys the setup value under a key that is not the one written.',
 evidence='self.pointer.trim_start_matches(\'/\').replace(\'/\', ".")',input='setup json step pointer `/a.b`: the edit writes key "a.b"; keys {setup} looks the value up at a -> b and finds nothing',src='ver/g02:missed2')
addf('tool settings as the project has them',code='DUP',severity='defect',at='crates/forge-extensions/src/python/pytest_settings/file.rs:124',others=['crates/forge-tools/src/config/mod.rs:54'],
 what='place_settings parses every table place with toml_doc::parse whatever the file\'s extension; forge-tools holds_part reads the place in the file\'s dialect. A table place in a .json or .yaml file always ends the settings search with nothing.',
 evidence='if forge_core::toml_doc::parse(text).is_err() { return ControlFlow::Break(None); }',input='a pytest config location declared as a table in a .yaml or .json file: settings never seen, the search ends',src='ver/g02:missed3')
addf('at-least requirement on a duration',code='ERR',severity='smell',at='crates/forge-check/src/exec/keys/ops/requirements.rs:70',others=['crates/forge-packs/src/model/keys.rs:271'],
 what='An at_least duration that duration_seconds cannot read falls back silently to the cooldown; the loader validates the text, so the fallback is unreachable for loaded packs and hides a second parser of the same text (DR1).',
 evidence='Some(d) => duration_seconds(d).map_or(cooldown, |s| s as u64),',src='ver/g02:missed6')
addf('at-least requirement on a duration',code='DR13',severity='drift',at='crates/forge-check/src/exec/keys.rs:31',others=['crates/forge-check/src/exec/keys/ops/requirements.rs:69','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:37'],
 what='What `at_least: cooldown` means is an engine constant COOLDOWN_SECONDS (3 days) while the supply-chain pack data carries its own cooldown; the number is policy in two places.',
 evidence='const COOLDOWN_SECONDS: u64 = 3 * 86_400;',src='ver/g09:missed0')
addf('default reason of an off decision',code='DUP',severity='smell',at='crates/forge-app/src/apply/round.rs:58',others=['crates/forge-app/src/forge_yaml.rs:13'],
 what='The decline prompt repeats the DECLINED text as a literal ("empty: declined at forge apply") beside the const it defaults to.',
 evidence='ctx.prompt.ask(&Question::Line("Why decline it? (empty: declined at forge apply)"))',src='ver/g09:missed5')
addf('text of a JSON value',code='DUP',severity='drift',at='crates/forge-apply/src/setup/edit.rs:55',others=['crates/forge-services/src/mcp/mod.rs:145','crates/forge-app/src/forge_yaml.rs:39','crates/forge-app/src/pack/project.rs:46','crates/forge-core/src/json_edit.rs:52'],
 what='A JSON value is written as YAML/JSON text by serde_json in several writers with different error fallbacks (to_string, unwrap_or_else("null"), unwrap_or_default), beside json_edit::value_text.',
 evidence='&e.value.to_string() / serde_json::to_string(v).unwrap_or_else(|_| "null".into())',src='ver/g02:missed4')
addf('{name} template filling',code='DUP',severity='drift',at='crates/forge-apply/src/setup/propose.rs:117',others=['packs/docker/rules/dockerignore.yaml:8','crates/forge-core/src/template.rs:83'],
 what='The placeholder {dir} is filled with a trailing "/" in setup ignore actions and without one in rule companions ("{dir}/.dockerignore"): one placeholder, two meanings, filled by hand outside forge-core::template.',
 evidence='format!("{d}/")',src='ver/g11:missed2')
