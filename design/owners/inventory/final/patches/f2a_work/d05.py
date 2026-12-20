from lib import *
S='crates/forge-tests/src/terminal.rs:152'
setkinds(S,'bounded wait for a condition',{S:None},
 "terminal.rs:152 `pub fn press(&mut self, keys: &[Key])` sends each key and sleeps a fixed `std::thread::sleep(Duration::from_millis(40));` ('One read per key'): it polls no condition and has no bound. Not an implementation of a bounded wait; it owns only 'keys pressed'.")
none('crates/forge-tests/tests/forge/s07_decisions/personal_accept_settings.rs:136',"Legit: the test of 07.27 hand-lists the bundled top-level packs in `\"decisions: {t/child: project, code: project, git: project, secrets: project, safety: project, yaml: project}\\n\"` (line 138) instead of crates/forge-tests/src/fixtures.rs:196 bundled_off's `bundled_packs().keys()`: a real copy. Owner of one.")
S='crates/forge-tests/tests/forge/s06_tools/support.rs:28'
setkinds(S,'dated codes of a tool file',{S:None},
 "support.rs:28 `pub(crate) fn bundled_without_provision(id: &str) -> Value` only removes `provision`, `serve` and each operation's `served` (`fields.remove(\"provision\"); fields.remove(\"serve\");`); it reads no code nor its `since`. Not an implementation of dated codes.")
S='crates/forge-app/src/hook/cache.rs:406'
setkinds(S,'session plan cache key',{S:None},
 "cache.rs:406 `pub(crate) fn in_dir(dir: &Path, level: &str) -> PlanCache { PlanCache { file: dir.join(format!(\"{level}.json\")) } }` names the cache file per level; what the plan is keyed by (record bytes, answers) is decided at cache.rs:325/:364/:432, the record's owners.",
 extra={"owner_now":"crates/forge-app/src/hook/cache.rs:325"})
none(S+'#roots',"cache.rs:406 stays owner of 'session plan cache' and copy in 'cache and state roots' (it joins `{level}.json` under the plan directory outside crates/forge-core/src/world/home.rs, the record's recorded difference).")
none('crates/forge-app/src/hook/notes.rs:16',"Legit: `const FILE: &str = \"hooks.json\";` owns 'notes file name' and is a file name joined under the state root outside crates/forge-core/src/world/home.rs, which 'cache and state roots' lists as copies. Owner of one.")
S='crates/forge-extensions/src/support/mod.rs:241'
merge(S,'candidate built by pack code',['candidate at a location'],
 "A candidate is crates/forge-sdk/src/action.rs:459 `pub struct Candidate { location, message, code, severity }` at an action.rs:429 `pub enum Location`; 'candidate at a location' is only builders of it: crates/forge-extensions/src/support/mod.rs:241 `pub(crate) fn candidate(location, message, severity) -> Candidate { Candidate { location, message: message.into(), code: None, severity } }`, :226 at_line, :235 at_file — the same builders crates/forge-check/src/functions/mod.rs:134 `fn at_file` and :139 `fn nowhere` duplicate. One concept owned by the SDK type; the builders are copies.",
 kinds={S:'copy','crates/forge-extensions/src/support/mod.rs:226':'copy','crates/forge-extensions/src/support/mod.rs:235':'copy'},extra={"owner_should":"crates/forge-sdk/src/action.rs"})
none('crates/forge-extensions/src/support/mod.rs:226',"Resolved by the merge at item support/mod.rs:241: at_line is a copy in 'candidate built by pack code' (its own `0 => Location::File` convention) and stays a copy in 'column of a finding relayed by pack code' (it builds Location::Line with no column); owner of nothing.")
none('crates/forge-extensions/src/support/mod.rs:235',"Resolved by the merge at item support/mod.rs:241: `pub(crate) fn at_file` is a copy builder of the SDK candidate; owner of nothing.")
none('crates/forge-sdk/src/action.rs:429',"Legit: `pub enum Location { Line { file, line }, File, Files, Nowhere }` (action.rs:429) owns the pack-code candidate's location and is a mirror of core's crates/forge-core/src/output.rs:26 location without its column: the copy kind in 'column of a finding relayed by pack code' records that difference. Owner of one.")
none('crates/forge-app/src/report/sources/machine.rs:59',"Legit: capabilities() (machine.rs:59) owns the report section and re-decides part of the selector state itself `if world.env.capabilities() == Switch::Off { \"FORGE_CAPABILITIES=off\".to_owned() }` beside crates/forge-capabilities/src/store.rs:86: real copy. Owner of one.")
S='crates/forge-app/src/hook/runtime/mod.rs:140'
merge(S,'capability path at a trigger',['hooks never read key from environment'],
 "05.42 holds because the one place a hook gets the selector key is capabilities_at (runtime/mod.rs:140): `let state = config.as_ref().map(|c| SelectorStore::new(&world.home).state(&c.disclosure()));` then `(Some(c), Some(Ok(SelectorState::On(key)))) => ModelSelector::new(c, key, &world.http)` — no environment read. It is a property of the capability path, not a second concept at the same site.",kinds={S:'owner'})
setkinds(S,'selector state of this machine',{S:'delegate'},
 "runtime/mod.rs:140 asks the owner `SelectorStore::new(&world.home).state(&c.disclosure())` (crates/forge-capabilities/src/store.rs:86) and only maps its answer; a delegate, not a copy.")
none('crates/forge-capabilities/src/triggers.rs:170',"Legit: Triggers::embedded (triggers.rs:170) owns 'capability trigger' loading and repeats the strict-YAML-into-shape pattern `forge_core::yaml::parse_strict(TRIGGERS)` + `TriggersFile::deserialize(parsed).map_err(|e| shape(e.to_string()))` of crates/forge-capabilities/src/config.rs:67 SelectorConfig::parse: copy kind kept. Owner of one.")
S='README.md:1'
setkinds(S,'cargo install recipe',{S:None},
 "README.md:1 is the whole README's first line `# Forge`; the recipe in it is the record's owner README.md:27. Listing the file's line 1 as a second copy double-counts one occurrence.")
S='crates/forge-app/src/project.rs:108'
merge(S,'catalog of a level',['loading a level (catalog, configs, decisions, facts, plan)'],
 "'loading a level (...)' has no owner and its two sites, project.rs:108 `pub(crate) fn catalog(ctx, root: Option<&Path>) -> Result<Catalog, AppError>` and crates/forge-app/src/hook/runtime/planning.rs:71, are both already in 'catalog of a level' (owner project.rs:108, planning.rs:71 copy). Same concept.",kinds={S:'owner'})
S='crates/forge-sdk/src/files.rs:55'
setkinds(S,'file text, none when absent',{S:'copy'},
 "files.rs:55 `pub fn read_text(&self, rel: &str)` re-implements `Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None)` in the SDK, beside the record's owner crates/forge-app/src/project.rs:252; a copy, so the site owns only 'change as pack code reads it'.",
 extra={"owner_now":"crates/forge-app/src/project.rs:252"})
S='crates/forge-check/src/exec/keys.rs:214'
setkinds(S,'where a finding is (location)',{S:'delegate'},
 "keys.rs:214 `fn unparsed` places its finding with the owner's constructor `.at(Location::file(l.path.clone()))` (crates/forge-core/src/output.rs); a delegate, not a copy. It owns only 'changed file that no longer parses, said once'.")
S='crates/forge-check/src/exec/mod.rs:361'
setkinds(S,'changed file that no longer parses, said once',{S:None},
 "mod.rs:361 `pub(crate) fn finding_at(rule, severity, path, line, message) -> Finding` is a generic builder used by pattern.rs:179, astgrep.rs:179 and action/check.rs:90; the unparsed finding is built only at keys.rs:224 `format!(\"cannot be parsed ({first})\")`. Not an implementation of it.",
 extra={"status":"single"})
setkinds(S,'where a finding is (location)',{S:'delegate'},
 "mod.rs:361 builds the location with core's constructors `Some(l) => Location::line(path, l), None => Location::file(path)`: a delegate of crates/forge-core/src/output.rs:36, not a second owner.")
S='crates/forge-model/src/plan.rs:741'
merge(S,'state of an enforcement in a unit',['codes an active pack switches off','codes of a tool enforcement switched on in a unit'],
 "plan.rs:741 `fn effect(&self, e, dir, unit, empty) -> Effect<'c>` computes in one pass the codes active packs switch off (`p.tool_off.iter()...filter(|(_, o)| o.tool == t.tool && t.codes.contains(&o.code))`), the codes left on (`let on: Vec<&'c str> = t.codes.iter()...filter(|c| !off.iter().any(|o| o.code == *c))`) and the resulting state (InEffect / SomeCodes{on, off} / NotInEffect). crates/forge-model/src/plan.rs:206 codes_on only reads that Effect. Three records of one decision.",
 kinds={S:'owner','crates/forge-model/src/plan.rs:206':'local','crates/forge-model/src/plan.rs:176':'local'},extra={"owner_now":S,"owner_should":S})
none('crates/forge-check/src/run/plan.rs:76',"After the merge at item plan.rs:741, scratch_codes (run/plan.rs:76) is a copy in 'state of an enforcement in a unit': it collects `out.entry(t.tool.clone()).or_default().extend(t.codes.iter().cloned())` with no tool_off filtering, and owns only 'lint codes of a scratch run'.")
