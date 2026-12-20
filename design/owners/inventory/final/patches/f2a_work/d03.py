from lib import *
none('crates/forge-packs/src/model/items.rs:126',"Legit: `pub enum Severity { Error, Advice }` (items.rs:126) is the pack format's severity, owner of \"how bad a rule's finding is\", and a hand mirror of core's output severity (crates/forge-core/src/output.rs:17): copy in 'SDK mirror of core output kinds'. Owner of one.")
S='crates/forge-tests/src/fixtures.rs:251'
merge(S,'agent text of a TODO finding',['test TODO message'],
 "fixtures.rs:260 `pub const TODO_MSG: &str = \"No TODO left in code.\";` ('The agent text of a TODO finding') is both records' subject; TODO_RULE at fixtures.rs:251 repeats it in `description: No TODO left in code.`. The declared text owns it, the rule fixture copies it, so fixtures.rs:251 owns only 'TODO rule fixture'.",
 kinds={'crates/forge-tests/src/fixtures.rs:260':'owner',S:'copy'},extra={"owner_should":"crates/forge-tests/src/fixtures.rs:260","status":"multi-same"})
S='crates/forge-tests/src/fixtures.rs:272'
merge(S,'agent text of a NOTE finding',['test NOTE message'],
 "fixtures.rs:272 `pub const NOTE_MSG: &str = \"Notes are better kept in the tracker.\";` ('The agent text of a NOTE finding') and NOTE_RULE fixtures.rs:263 `description: Notes are better kept in the tracker.`: one text; the declared constant owns it, the rule copies it.",
 kinds={S:'owner','crates/forge-tests/src/fixtures.rs:263':'copy'},extra={"owner_should":"crates/forge-tests/src/fixtures.rs:272","status":"multi-same"})
setkinds(S,'rule fixture of the test suite',{'crates/forge-tests/src/fixtures.rs:260':None,S:None},
 "fixtures.rs:260 `pub const TODO_MSG: &str = \"No TODO left in code.\";` and fixtures.rs:272 `pub const NOTE_MSG: &str = ...` are message texts, not fixtures 'building a rule or policy item'; they belong to the agent-text records only.")
setkinds(S,'product texts restated in tests',{'crates/forge-tests/src/fixtures.rs:260':None,S:None},
 "TODO_MSG (fixtures.rs:260) and NOTE_MSG (fixtures.rs:272) restate the test pack's own descriptions (fixtures.rs:251 `description: No TODO left in code.`, :263), not a product text; they are not copies of any product constant.")
none('crates/forge-tests/src/fixtures.rs:260',"Resolved at items fixtures.rs:251/272: fixtures.rs:260 TODO_MSG now owns 'agent text of a TODO finding' (merged with 'test TODO message') and is in no other record.")
S='crates/forge-apply/src/setup/edit.rs:12'
merge(S,'config text with keys set',['TOML text with keys added'],
 "'TOML text with keys added' (owner none) is the TOML case of 'config text with keys set' (owner none): every TOML site edit.rs:12/:31, pytest_settings/file.rs:168/:268, test_runners/edit.rs:111, config/dialect.rs:299 is already in or of the same kind as the latter's list. edit.rs:12 `fn toml_add(t: &mut Table, keys: &Map<String, Value>)` with `(Some(_), _) => {}` re-implements it and owns only 'project value never changed'.",
 kinds={S:'copy'},extra={"status":"multi-differ"})
none('crates/forge-app/src/apply/round.rs:140',"Legit: `pub(super) fn shown(p: &SetupProposal)` owns the setup-proposal display and renders changes by calling `crate::report::unified::unified(&c.path.to_string(), ...)` itself instead of crates/forge-app/src/report/sources/mod.rs:177 change_lines, which adds ' (this machine, not committed)' to machine paths: a real differing copy of 'a change as forge diff shows it'. Owner of one.")
S='crates/forge-check/src/exec/keys/ops/entries.rs:29'
setkinds(S,'whether a word is written as an option',{S:None},
 "entries.rs:29 `fn words(s: &str, value_flags: &[String])` never asks whether a word looks like an option: it tests membership `value_flags.iter().any(|f| f == w[i])`; crates/forge-guard/src/line/mod.rs:255 `w.starts_with('-') && w.len() > 1` is not re-implemented here.")
none(S+'#args',"entries.rs:29 stays owner of 'text split as the assertion splits' and copy in \"a command's arguments read through its option vocabulary\": pairing a value flag with its next word `if value_flags.iter().any(|f| f == w[i]) && i + 1 < w.len()` is what crates/forge-guard/src/line/args.rs:80 owns.")
none('crates/forge-app/src/project.rs:154',"Legit: Loaded::project (project.rs:154) owns 'forge.yaml and the personal file' and rebuilds the bases inline `let bases = Bases::project(root.clone(), claude_dir(world)?, world.home.machine_record(&repo));` as project.rs:68 places() also does: a real copy in \"a level's bases and repository id\". Owner of one.")
none('crates/forge-app/src/check.rs:432',"Legit: json_report (check.rs:432) owns the run-status words and serialises notes by hand `json!({\"kind\": n.kind, \"rule\": n.subject..., \"text\": n.text})` while crates/forge-core/src/output.rs:273 Note serialises `#[serde(rename = \"about\")] pub subject`: a differing copy of the note's stored form. Owner of one.")
S='crates/forge-model/src/plan.rs:270'
setkinds(S,'whether a rule judges a path',{S:None},
 "plan.rs:270 `pub fn at_path(&self, facts, path) -> Option<&RuleInUnit<'c>> { let unit = facts.units().of_path(path); self.units.iter().find(|u| u.unit == unit) }` picks the unit's RuleInUnit; it never tests the rule's scope (globs, roles), which crates/forge-model/src/plan/scope.rs:132 and crates/forge-check/src/change.rs:214 decide. Not an implementation of that record; it owns only 'a rule in the unit holding a path'.",
 extra={"owner_now":"crates/forge-model/src/plan/scope.rs:132"})
S='crates/forge-app/src/report/sources/rules.rs:164'
merge(S,'display of a deferred condition',["a rule's condition left to the run, as a line"],
 "Both own only rules.rs:164 `fn deferred(&self, r: &PlannedRule<'c>) -> Option<String>` ('A rule's condition left to the run (03.13): its deferred atoms'), the spec's display of a deferred condition. One concept.",
 kinds={S:'owner'})
none(S+'#runtime',"rules.rs:164 stays copy in 'whether a run-time condition holds in a unit': it re-judges a machine fact itself ('A machine fact is judged on this machine, as `not_applicable` does') beside crates/forge-check/src/run/plan.rs:151.")
none('crates/forge-services/src/types/service/mod.rs:192',"Legit: Service::server (mod.rs:192) owns \"a slot's running server\" and words its own refusals `return Err(format!(\"the type service has no {lang} language\"));` and turns `self.supervise(lang, &label)` refusals into strings itself, beside crates/forge-services/src/types/service/host.rs:208 and crates/forge-services/src/error.rs:87: real copies. Owner of one.")
S='crates/forge-app/src/check.rs:412'
merge(S,'accept entry suggestion',['accept entry suggested for a finding'],
 "Both own check.rs:412 `fn accept_suggestion(r: &RunResult, with_heading: bool) -> String` ('11.29: the accept entries that would set aside each blocking finding'). One concept.",kinds={S:'owner'})
none(S+'#holds',"check.rs:412 stays copy in 'whether an accept entry holds a finding': it writes `{rule: .., file: <path>}` or `{rule: .., text: <message>}` by its own reading of what holds, mirroring crates/forge-model/src/decisions.rs:181 `fn holds(a: &Accept, finding: &Finding)`.")
S='crates/forge-model/src/activation.rs:156'
merge(S,'activation of a child pack',['activation of a pack without when','no inheritance from parent pack'],
 "activation.rs:156 `fn by_condition(&self, when, parent_at: Where)` decides in one place: no when -> `PackState::Active { at: parent_at, cause: Cause::Unconditional }` (a pack without when), else `per_unit.holding().and_then(|h| h.intersect(&parent_at))` — the parent's units are the only thing taken from the parent (no inheritance). Three spec items of one concept.",kinds={S:'owner'})
setkinds(S,'example activation of nested framework packs',{S:'glue','packs/typescript/react/pack.yaml:1':'owner','packs/typescript/astro/pack.yaml:1':'local'},
 "The example is realised by pack data: packs/typescript/react/pack.yaml:2 `when:` / `dep: {ecosystem: npm, name: react}` (owner_now already packs/typescript/react/pack.yaml:1) and packs/typescript/astro/pack.yaml; activation.rs:156 is the generic mechanism, not its owner.",
 extra={"owner_now":"packs/typescript/react/pack.yaml:1","status":"single"})
merge(S,'units where a condition places something',['units an item applies in'],
 "'units an item applies in' (the units from a condition, the root meaning every unit) is decided in crates/forge-model/src/eval.rs:289 eval_units (`03.3: holding in the root unit is every unit`, `let spreads = ...`) and eval.rs:405 not_false; activation.rs:156 only calls it `judge.eval_units(when, &Where::Units(judged))` then `per_unit.holding()`: a delegate. Same concept as 'units where a condition places something'.",
 kinds={S:'delegate','crates/forge-model/src/eval.rs:289':'local','crates/forge-model/src/eval.rs:405':'owner'},extra={"owner_should":"crates/forge-model/src/eval.rs"})
S='crates/forge-app/src/report/sources/mod.rs:146'
setkinds(S,'status of taken items',{S:'delegate','crates/forge-app/src/report/sources/mod.rs:202':'owner'},
 "mod.rs:146 `fn decided(&self) -> Vec<(Decidable, &Binding)>` lists every active decidable item; the taken/not-taken status is decided at mod.rs:205-209 `for (id, b) in s.decided() { ... personal.push(PersonalLine { id: id.to_string(), taken: matches!(p, PersonSays::Takes(_)) })`. mod.rs:146 feeds it.",
 extra={"owner_now":"crates/forge-app/src/report/sources/mod.rs:202"})
none(S+'#active',"mod.rs:146 stays copy in 'whether an item is active somewhere': for rules/policies it calls `r.is_active()` but for capabilities/catalogues/setups it re-spells crates/forge-model/src/plan.rs:265's body `.filter(|c| c.placement.at().is_some())`.")
S='crates/forge-core/src/lines.rs:10'
merge(S,'lines changed between two texts',['added lines of a changed file'],
 "'added lines of a changed file' has owner_now lines.rs:10 `pub fn hunks(before: &str, now: &str)` (Myers line diff) and one other site, crates/forge-check/src/functions/locks.rs:109 `fn changed_lines(before: &str, now: &str)` ('The lines added or removed between two texts'), already a copy in 'lines changed between two texts'. Same concept.",kinds={S:'owner'})
S='crates/forge-check/src/functions/tests.rs:226'
merge(S,'test-edits engine function',['advice texts of test-edits'],
 "Both single, both own only tests.rs:226 `pub(super) fn test_edits(...)`; the advice texts are literals inside it (`advised(tests, \"These tests existed before this turn and were changed without approval...\"`). One concept.",kinds={S:'owner'})
merge(S,'whether a path is a file of a marked role',['test file a test-edits rule judges'],
 "'test file a test-edits rule judges' has the same owner crates/forge-model/src/facts.rs:324 `pub fn is_marked(&self, marker: RoleMarker, path: &str)` and the same copies (crates/forge-app/src/hook/runtime/mod.rs:312, tests.rs:226 `tests_roles.iter().any(|r| request.roles.get(..)... || r.files.is_match(path))`) as this record: the tests marker is one case of it.",
 kinds={S:'copy'},extra={"status":"multi-differ"})
