import json
def D(i,*a): return {'input':i,'answers':list(a)}
M={}
def m(k,**kw): M.setdefault(k,{}).update(kw)
A='crates/forge-apply/src/'; P='crates/forge-packs/src/'; AP='crates/forge-app/src/'; C='crates/forge-core/src/'; T='crates/forge-tests/src/'

m('.forge directories the loader reads', status='single', owner_now=P+'source.rs:21', owner_should='forge_packs::load::layout',
  kinds={P+'source.rs:21':'owner',P+'source.rs:102':'local',AP+'project.rs:118':'delegate'},
  enforce='PROJECT_DIRS derived from the one ItemKind table in load/layout (see "pack item directory of a kind"); const private to forge-packs')
m('Claude Code permission rules', status='single', owner_now=A+'desired/mod.rs:119', owner_should='forge_app::host',
  kinds={A+'desired/mod.rs:119':'owner'},
  enforce='forge-app host hands forge-apply typed permission rules (a host-built value); CI pattern check: no "Bash(" / "Edit(" literal outside crates/forge-app/src/host')
m("Forge's own file names", status='multi-same', owner_now='none', owner_should='forge_core::layout',
  differences=[],
  enforce='One forge-core layout module with FORGE_DIR, PROJECT_FILE, SHARED_RECORD, RULES_DIR consts; PROJECT_ASKS built with format! from them; CI pattern check for the bare literals ".forge", "forge.yaml", "forge.lock" in crates/*/src outside that module')
m('INI text with keys added', status='multi-differ', owner_now='none', owner_should='forge_core::ini',
  differences=[D('a [pytest] section holding `Timeout = 5`, adding key timeout', A+'setup/edit.rs:97: ini_add sees it (lowercased lookup through forge_core::ini) and adds nothing','crates/forge-extensions/src/python/pytest_settings/file.rs:240: ini_with uses an exact-case regex and adds a second timeout key'),
               D('a key the section lacks', A+'setup/edit.rs:97: appended at the section end','crates/forge-extensions/src/python/pytest_settings/file.rs:240: inserted right after the header'),
               D('a header written `[pytest] ; comment`', A+'setup/edit.rs:117: header not found by trim()==\"[section]\", a duplicate section appended', C+'ini.rs: the parser accepts the header')],
  enforce='forge-core Ini gets set_absent(section,key,value) on the parsed document; pack code reaches it through forge-sdk; CI pattern check: no INI section regex in crates/forge-extensions or forge-apply')
m('JSON pointer of a wire field', status='multi-differ', owner_now='none', owner_should='forge_core::keypath',
  differences=[D('a json setup step pointer `/paths/@app~1*`', A+'setup/edit.rs:37: the edit writes key `@app/*` under paths (pointer unescaped)', P+'model/setup.rs:43 / crates/forge-tools/src/config/mod.rs:306: the advice and forge-check say `paths.@app~1*` (escape kept)')],
  enforce='KeyPath::from_pointer/pointer() in forge-core; JsonEdit holds a KeyPath parsed at load; CI pattern check for split(\'/\') on pointers outside forge-core keypath')
m('JSON schemas of the file kinds', owner_now=P+'schemas.rs:1', owner_should='forge_packs::schemas',
  enforce='single owner forge-packs schemas; forge-app pack::schemas deleted (dead) or wired to a CLI command')
m('JSON text with keys inserted', status='multi-differ', owner_now=C+'json_edit.rs:13', owner_should='forge_core::json_edit',
  kinds={C+'json_edit.rs:170':'owner','crates/forge-extensions/src/typescript/test_runners/edit.rs:140':'copy','crates/forge-extensions/src/typescript/test_runners/edit.rs:193':'copy','crates/forge-extensions/src/typescript/test_runners/edit.rs:235':'copy'},
  differences=[D('a vitest.config.json or package.json holding comments (JSONC)', C+'json_edit.rs:13 JsonDoc: parses and edits it keeping comments','crates/forge-extensions/src/typescript/test_runners/edit.rs:140 json_runner: strict serde_json parse refuses it, no edit')],
  enforce='JsonDoc exposed to pack code through forge-sdk; delete json_insert/insert_members; clippy disallowed-methods serde_json::from_str in forge-extensions for config edits, or CI pattern check for insert_members')
m('JSON(C) document edited in place', status='single', owner_now=C+'json_edit.rs:13', owner_should='forge_core::json_edit',
  kinds={A+'diff/mod.rs:29':'delegate'},
  enforce='JsonDoc the only JSON(C) editor: its span helpers private; see "JSON text with keys inserted" for the pack-code copy')
m('TOML text with keys added', status='multi-differ', owner_now='none', owner_should='forge_core::toml_doc',
  differences=[D('a file holding `timeout = 5`, a step setting timeout = 10', A+'setup/edit.rs:12: toml_add keeps 5 (adds absent keys only)','crates/forge-extensions/src/python/pytest_settings/file.rs:268: writes 10'),
               D('a step key {tool: {x: 1}} on a file with [tool] lacking x', A+'setup/edit.rs:12: toml_add merges nested tables deeply and adds x', A+'setup/edit.rs:153: lacking() sees top-level tool present and reports nothing missing, so the edit is never made')],
  enforce='One add_absent/merge on toml_edit::DocumentMut in forge-core toml_doc used by forge-apply and, through forge-sdk, pack code; CI pattern check for DocumentMut outside forge-core and forge-tools dialect')
m('Your files stage', status='single', owner_now=AP+'apply/tour.rs:170', owner_should='forge_app::apply::tour',
  kinds={AP+'port.rs:139':'glue',AP+'port.rs:152':'glue',AP+'port.rs:163':'glue'},
  enforce='single owner: the stage built in apply::tour, port.rs holds only the port types')
m('absent or null field', status='multi-differ', owner_now='none', owner_should='forge_packs::wire',
  differences=[D('`usage: null` in a tool file', P+'wire/tool.rs:74: Option<Option<Usage>> reads null as Some(None) (usage switched off)', P+'model/command.rs:33: other fields read null as absent (default)')],
  enforce='one wire helper deciding null for every field (null refused, or null = absent) applied by the schema too; DR4: an enum instead of Option<Option<_>>')
m('artifact path invalid', status='single', owner_now=A+'place.rs:27', owner_should='forge_apply::place',
  kinds={A+'desired/mod.rs:111':'delegate',A+'desired/tools.rs:26':'delegate'},
  enforce='ArtifactPath constructors private to place.rs; every caller gets the refusal from ArtifactPath::base')
m('ast-grep enforcement', status='multi-differ', owner_now=P+'model/items.rs:229', owner_should='forge_packs::model::items',
  kinds={P+'load/items/catalogue.rs:35':'copy',P+'load/items/enforce.rs:22':'owner',P+'model/data.rs:174':'copy'},
  differences=[D('a catalogue entry rule object with `utils:`', P+'load/items/catalogue.rs:35: refused (deny_unknown_fields, the catalogue object holds rule and constraints only)', P+'load/items/enforce.rs:22: an ast-grep enforcement accepts utils', P+'model/data.rs:174: test-blocks accept utils')],
  enforce='One wire type AstGrepRule {rule, constraints, utils} flattened into the three wire structs with one into_object(); the grammar-or-error push in one Ctx method')
m('ast-grep rules compile', status='multi-same', owner_now=P+'model/code.rs:261', owner_should='forge_packs::model::code',
  kinds={'crates/forge-sdk/src/registry.rs:289':'copy'},
  enforce='One Inventory port in forge-packs; forge-sdk registry implements it instead of declaring a second trait method')
m('blocks diffed', enforce='single owner forge-apply diff::blocks; CHECK_COMMAND derived from desired::commit::CHECK')
m('bundled pack files', status='single', owner_now=P+'source.rs:44', owner_should='forge_packs::source',
  kinds={'crates/forge-packs/build.rs:1':'owner','crates/forge-packs/build.rs:61':'local'},
  enforce='build.rs and source.rs share one walker module (#[path]) so the embedded table and the project tree read files the same way')
m('catalog of a level', status='multi-differ', owner_now=AP+'project.rs:108', owner_should='forge_app::project',
  kinds={AP+'project.rs:108':'owner',AP+'hook/runtime/planning.rs:71':'copy',AP+'pack/mod.rs:30':'copy','crates/forge-cli/src/internal.rs:44':'copy',AP+'capability.rs:30':'delegate'},
  differences=[D('a project whose packs have 5 load errors', AP+'project.rs:108: forge check prints all 5', AP+'hook/runtime/planning.rs:71: the hook prints the first 3 (take(3))'),
               D('git missing (AppError::NoGit)', AP+'pack/mod.rs:30: pack validate/test/dump fall back to bundled packs', AP+'project.rs:108: check/apply/use fail with NoGit','crates/forge-cli/src/internal.rs:44: forge internal call silently uses bundled packs'),
               D('repository() returns NoWorkingDirectory (cwd removed)', 'crates/forge-cli/src/internal.rs:44: loads bundled packs only, silently', AP+'project.rs:108: every other command errors'),
               D('a bundled-pack issue only full checks raise', AP+'pack/mod.rs:30: pack validate reports it (no trusting_bundled)', AP+'project.rs:108: check/apply never see it (trusting_bundled)'),
               D('load issues include warnings', AP+'project.rs:115: AppError::Packs(issues.into_vec()) prints warnings too', AP+'hook/runtime/planning.rs:71: errors().take(3) prints errors only')],
  enforce='One pub(crate) fn in forge-app project (Inputs::for_level(world, Where) + load_catalog) used by Loaded, Planning and pack commands; forge-cli calls a forge-app use case, never Catalog::load (CI pattern check: Catalog::load only in crates/forge-app/src/project.rs)')
m('catalogue', status='single', owner_now=P+'model/items.rs:1017', owner_should='forge_packs::model::items',
  kinds={P+'load/items/catalogue.rs:1':'owner',P+'load/items/catalogue.rs:21':'local'},
  enforce='loader is the only constructor (model fields pub(crate) or a private constructor); rule-object assembly shared with enforce.rs (see "ast-grep enforcement")')
m('catalogue entry reader', enforce='single owner forge-check catalogue; forge-app calls it')
m('catch-all arms', status='no-owner', owner_now='none', owner_should='forge_app::apply',
  definition='match arms `_ =>` over enums the code should match exhaustively (a rule breach, not one decision)',
  enforce='clippy wildcard_enum_match_arm and match_wildcard_for_single_variants denied in [workspace.lints]')
m('change set of a level', enforce='single owner forge-apply change; forge-app pipeline only calls it')
m('change set without unaccepted proposals', status='single', owner_now=AP+'apply/round.rs:103', owner_should='forge_app::apply::round',
  kinds={AP+'apply/round.rs:103':'owner',A+'change.rs:345':'delegate'},
  enforce='single owner: ChangeSet::retain is the only filter; consented is the one caller deciding keep')
m('code entry', status='single', owner_now=P+'model/code.rs:180', owner_should='forge_packs::load::code',
  kinds={P+'load/code.rs:48':'owner'},
  enforce='CodeEntry built only by load::code (private constructor); wire::pack CodeEntry stays in wire')
m('command guard', status='single', owner_now=P+'model/items.rs:775', owner_should='forge_packs::model::items',
  enforce='wire type private to forge-packs (INV1); model constructed only by the loader')
m('commit-time check block', status='single', owner_now=A+'edit/block.rs:1', owner_should='forge_apply::edit::block',
  kinds={A+'artifact.rs:129':'owner',A+'desired/commit.rs:39':'local'},
  findings=[{'code':'ERR','family':'apply-writing','at':A+'desired/commit.rs:51','others':[A+'desired/commit.rs:76'],'what':"block_of returns None when a manager's `unless` key is present in its file (lefthook with `jobs:`), and artifact() returns None from the whole function through `?`: no block, no git hook proposal and no notice that the commit check is not set up.",'evidence':"if yaml.unless.iter().any(|u| at.and_then(|m| m.get(u)).is_some()) { return None; } ... let (form, lines) = block_of(&m.block, text.as_deref())?;",'severity':'defect','input':'a lefthook.yml holding `jobs:` under pre-commit (the manager block declares unless: [jobs]): forge apply proposes no commit-time check and says nothing','verdict':'confirmed','gap':'G2','src':['ver/g08:missed6']}],
  enforce='block lines built only by desired::commit through edit::block; a typed CommitCheck::NotSetUp(reason) instead of None')
m('commit-time check command', status='multi-differ', owner_now=A+'desired/commit.rs:12', owner_should='forge_apply::desired::commit',
  kinds={A+'desired/commit.rs:12':'owner',A+'diff/blocks.rs:10':'copy',A+'record.rs:235':'copy',AP+'host/hooks.rs:122':'local',C+'lib.rs:38':'local'},
  differences=[D('a .pre-commit-config.yaml whose hook runs `forge check --changed` (the alias is_forge accepts)', A+'diff/blocks.rs:10: CHECK_COMMAND "claude-forge check" is not found, so a second block is proposed', AP+'host/hooks.rs:122: is_forge counts it as Forge\'s check'),
               D('a manager file mentioning `claude-forge check --all` anywhere (comment or another hook)', A+'diff/blocks.rs:10: substring match, no block proposed', A+'desired/commit.rs:12: the block is not there')],
  enforce='CHECK/GIT_HOOK built with format! from forge_core::PROGRAM; one const COMMIT_HOOK; blocks.rs asks edit::block::find (markers) instead of a substring; CI pattern check for "claude-forge check" literals')
m('committed applied project', status='multi-differ', owner_now=T+'fixtures.rs:368', owner_should='forge_tests::fixtures',
  differences=[D('a project needing a lock', T+'fixtures.rs:343 python_shop: runs uv lock before apply', T+'fixtures.rs:368 ready: does not'),
               D('selector tests', T+'selector.rs:209 Selector::project: adds bundled_off and consent before apply', T+'fixtures.rs:368 ready: neither')],
  enforce='ready takes options (lock, bundled_off, consent); CI pattern check in scripts/ci over crates/forge-tests/tests: commit("init") followed by apply outside fixtures.rs')
m('compiled regular expression of pack data', status='multi-differ', owner_now=P+'model/values.rs:18', owner_should='forge_packs::model::values',
  kinds={P+'model/values.rs:18':'owner',P+'model/command.rs:46':'copy',P+'model/guard.rs:49':'copy',P+'model/tool_reader.rs:23':'copy',P+'model/tool_reader.rs:28':'copy',P+'model/tool_reader.rs:33':'copy','crates/forge-ecosystems/src/python/environment.rs:88':'copy'},
  differences=[D('`(?=x)y` (lookahead)', P+'model/values.rs:18 Pattern (fancy_regex): accepted in a rule grep', P+'model/command.rs:46: refused at load in a command model declared.spec (regex crate)', P+'model/guard.rs:49: refused at load in a guard pattern (regex crate)'),
               D('`a.b` matched against "a\\nb"', P+'model/guard.rs:49: matches (implicit (?s))', P+'model/values.rs:18: does not match'),
               D('a catastrophic pattern on a long text', P+'model/values.rs:18: backtrack-limit error counted as no match', P+'model/guard.rs:49: regex crate never backtracks, matches in linear time')],
  enforce='One Pattern type with an explicit dialect enum (Search, Guard{dotall}); fields typed Pattern/Vec<Pattern>/Option<Pattern> (delete the three tool_reader helpers); clippy disallowed_methods regex::Regex::new and fancy_regex::Regex::new outside forge-packs model/values.rs')
m('consent a change needs', status='single', owner_now=A+'artifact.rs:42', owner_should='forge_apply::artifact',
  kinds={A+'diff/mod.rs:131':'delegate'},
  enforce='Consent set only by the artifact builders; Change.consent pub(crate)')
m('content lints of items', enforce='single owner forge-packs load::checks; unnamed_tools asks PackId::is_within')
m('current text of a file', status='multi-differ', owner_now=A+'actual.rs:39', owner_should='forge_apply::actual',
  kinds={A+'actual.rs:39':'owner',A+'write.rs:71':'copy',A+'setup/propose.rs:56':'copy'},
  differences=[D('a Latin-1 (non-UTF-8) owned file', A+'actual.rs:39 Actual::text: errors, the diff fails', A+'write.rs:71 current: reads it lossily as text'),
               D('a non-UTF-8 file a setup edits', A+'setup/propose.rs:56: .ok().flatten() reads it as absent, the diff shows the file created (before=None)', A+'write.rs:71: the writer sees lossy text, so the accepted change fails with Changed')],
  findings=[{'code':'ERR','family':'apply-writing','at':A+'setup/propose.rs:56','others':[A+'write.rs:71',A+'actual.rs:39'],'what':"Overlay::changes reads the current file with self.actual.text(&path).ok().flatten(): a non-UTF-8 file is taken as absent, so the proposal's diff shows it created (before=None), while the writer's check (write.rs:71 lossy) sees text: the accepted change then fails with Changed.",'evidence':'let before = self.actual.text(&path).ok().flatten();','severity':'defect','input':'a setup editing setup.cfg where setup.cfg holds a Latin-1 byte: the proposal says "create setup.cfg"; accepting it stops the write with Changed','verdict':'confirmed','gap':'G2','src':['ver/g08:missed5']}],
  enforce='Actual::bytes/text the only reader; writer compares bytes; clippy disallowed_methods std::fs::read / read_to_string in forge-apply except actual.rs')
m('cycle in a named graph', status='multi-same', owner_now=P+'load/mod.rs:345', owner_should='forge_packs::load',
  kinds={P+'load/eco.rs:160':'copy',P+'load/packs.rs:124':'copy',P+'load/support.rs:55':'copy'},
  add_impl={P+'load/mod.rs:345':'owner'},
  differences=[],
  enforce='One report_cycles(edges, file_of, message) in load/mod.rs next to find_cycle; the three callers pass edges and a message')
m('data files checked against their consumer\'s schema', status='multi-differ', owner_now=P+'wire/mod.rs:309', owner_should='forge_packs::wire',
  kinds={P+'wire/mod.rs:309':'owner',P+'load/data.rs:65':'copy',P+'load/data.rs:96':'copy',P+'model/project.rs:227':'copy',P+'wire/mod.rs:161':'local'},
  differences=[D('an extension inventory schema that does not compile', P+'load/data.rs:65: data file validation silently skipped', P+'model/project.rs:227: the same schema for a forge.yaml settings section reports an issue')],
  enforce='One validator constructor fn validate(schema, value) -> Result<(), Issues> in wire that reports an uncompilable schema; jsonschema::validator_for disallowed (clippy disallowed_methods) elsewhere')
m("decision entries from the tour's answers", status='single', owner_now=AP+'apply/tour.rs:121', owner_should='forge_app::apply::tour',
  kinds={AP+'apply/tour.rs:121':'owner',AP+'apply/mod.rs:169':'delegate'},
  enforce='single owner apply::tour; DR4 bools replaced by enums')
m("dependency a rule's tests install", status='single', owner_now=P+'model/items.rs:612', owner_should='forge_packs::model::items', enforce='wire type private (INV1); model built by the loader')
m('desired state of a level', status='single', owner_now=A+'desired/mod.rs:134', owner_should='forge_apply::desired',
  enforce='Desired built only by desired::build (private constructor); artifact kinds per level a table cell, not an inline if')
m('desktop litter file names', status='multi-differ', owner_now=P+'litter.rs:4', owner_should='forge_packs::litter',
  kinds={'crates/forge-packs/build.rs:71':'copy',P+'source.rs:203':'copy','crates/forge-guard/tests/guard.rs:150':'test','crates/forge-packs/tests/schemas.rs:8':'test'},
  differences=[D('a symlinked YAML file under packs/', P+'source.rs:203 read_dir: the project tree reads it', 'crates/forge-packs/build.rs:71 walk: the bundled build skips it')],
  enforce='One walker module shared by build.rs and source.rs (#[path = "src/walk.rs"]); tests read through FileTree')
m('domain names in engine crates', status='no-owner', owner_now='none', owner_should='packs (pack data)',
  definition='tool, operation and language names written as literals in engine crates (INV4 breach, owner is pack data)',
  enforce='CI pattern check (scripts/ci/architecture.py) of tool, op and language names from packs/ in crates/{forge-core,forge-packs,forge-model,forge-check,forge-app,forge-apply}')
m('enforcement', status='single', owner_now=P+'model/items.rs:390', owner_should='forge_packs::model::items',
  kinds={P+'load/items/enforce.rs:1':'owner'},
  enforce='Enforcement built only by load::items::enforce; wire types private')
m('engine built-in', enforce='single owner forge-packs model::code; a Builtin kind enum instead of the bool')
m('engine data', status='multi-differ', owner_now=P+'model/data.rs:207', owner_should='forge_packs::model::data',
  differences=[D('the list of engine data names', P+'schemas.rs:12 / spec 03.56: five (locks, comments, conf, hook-managers, test-blocks)', 'docs glossary: four (no test-blocks)')],
  enforce='EngineData the one list; the glossary and docs render from schemas/data; CI check that every engine data name appears in 03.56')
m('entry added once', status='multi-same', owner_now='none', owner_should='forge_core::collections',
  differences=[], enforce='IndexSet (or one helper) in forge-core; CI pattern check for `if !v.contains(&x) { v.push(x) }`')
m('exactly-one-of file forms', status='multi-differ', owner_now='none', owner_should='forge_packs::wire',
  kinds={P+'model/tool_reader.rs:174':'copy'},
  differences=[D('a value giving two forms at once in a trusted bundled file (no schema check)', P+'model/tool_reader.rs:174 Written/JsonRead/BaseCopy/Block::try_from: the first present field wins silently', P+'model/files.rs:71 FilesCheck: refuses two forms')],
  enforce='One wire helper exactly_one(fields) -> Result used by every from/try_from; schema oneOf generated from the same enum')
m('file kind of a pack file', status='multi-differ', owner_now='none', owner_should='forge_packs::load::layout',
  differences=[D('a kind pair passed by a caller', P+'wire/mod.rs:116 Kind: has pack/ecosystem/forge/personal', P+'load/layout.rs:19 ItemKind: has data', P+'load/items.rs:170 ItemClass: has neither roles nor tools; nothing checks (Kind::Rule, ItemClass::Rule) agree')],
  enforce='One Kind enum with schema(), dir(), gathering(); the others deleted')
m('file-editing setup step', status='multi-differ', owner_now=P+'model/setup.rs:13', owner_should='forge_packs::model::setup',
  kinds={P+'model/setup.rs:13':'owner',A+'setup/edit.rs:143':'copy','crates/forge-check/src/exec/keys.rs:153':'copy'},
  differences=[D('a keys enforcement naming a yaml setup action', 'crates/forge-check/src/exec/keys.rs:153: lists no values to assert', A+'setup/edit.rs:143: writes the key'),
               D('toml step keys {tool: {x: 1}} on a file with [tool] lacking x', A+'setup/edit.rs:143 lacking: top-level tool exists, nothing missing, write_action returns Ok(None)', A+'setup/edit.rs:12 toml_add: would add tool.x')],
  enforce='SetupStep::added_keys() in forge-packs (deep, every step kind) used by forge-apply lacking and forge-check setup_values; exhaustive match over SetupStep')
m('files atom as written', status='single', owner_now=P+'wire/condition.rs:90', owner_should='forge_packs::wire::condition', enforce='wire type private to forge-packs; load/cond.rs the only converter')
m('files enforcement', status='single', owner_now=P+'model/files.rs:17', owner_should='forge_packs::model::files',
  kinds={'crates/forge-check/src/exec/files.rs:1':'delegate'}, enforce='model built only by the loader; forge-check runs it')
m('forge apply', enforce='single owner forge-app apply')
m('forge block markers', status='multi-differ', owner_now=A+'edit/block.rs:9', owner_should='forge_apply::edit::block',
  differences=[D("a user line '# forge: keep' outside the block", 'crates/forge-tests/tests/forge/s10_apply.rs:47 unmarked: drops it', A+'edit/block.rs:9: keeps it (only BEGIN/END lines)')],
  enforce='The harness matches BEGIN/END lines only (one oracle in forge-tests); BEGIN/END pub(crate)')
m('forge pack validate', status='single', owner_now=AP+'pack/mod.rs:46', owner_should='forge_app::pack',
  kinds={AP+'pack/mod.rs:46':'owner',T+'state.rs:113':'test'}, enforce='single owner forge-app pack; tests run the binary')
m('git pre-commit hook', status='multi-same', owner_now=A+'desired/commit.rs:15', owner_should='forge_apply::desired::commit',
  kinds={A+'desired/commit.rs:15':'owner',A+'record.rs:235':'copy'},
  differences=[], enforce='One COMMIT_HOOK const in desired::commit used by the record reader; CI pattern check for "pre-commit" literal in crates/forge-apply')
m('glob list of written patterns', status='multi-differ', owner_now=C+'glob.rs:199', owner_should='forge_core::glob',
  kinds={C+'glob.rs:199':'owner',P+'load/globs.rs:17':'copy',P+'model/data.rs:53':'copy',P+'model/files.rs:98':'copy',P+'model/guard.rs:227':'copy'},
  differences=[D("`matching: ['!*.lock']` in a file set or `comments.<lang>.files: ['!x']`", P+'model/files.rs:98 / model/data.rs:53: compiled as a literal glob starting with ! (matches a file named !x)', P+'load/globs.rs:17: excludes in a scope or role'),
               D("guard call matcher files ['**/*.py', '!@generated']", P+'model/guard.rs:232: strips @ only at the start, so !@generated is an exclude glob of a file named @generated; files of role generated still match', P+'load/globs.rs:51: the same entry in a rule scope excludes the role')],
  findings=[{'code':'DUP','family':'packs-loading-model','at':P+'model/guard.rs:232','others':[P+'load/globs.rs:51'],'what':"Files::try_from strips '@' only at the start, so `!@generated` goes to Globs::new as an exclude glob of a file literally named '@generated'; in a rule scope (load/globs.rs:51 patterns) the same entry excludes the role.",'evidence':"match f.strip_prefix('@') { Some(r) => roles.push(..), None => globs.push(f.as_str()) }",'severity':'defect','input':"guard call matcher files ['**/*.py', '!@generated']: a .py file of role generated is still matched by the guard",'verdict':'confirmed','gap':'G2','src':['ver/g08:missed0']}],
  enforce='Every written pattern list goes through load::globs::patterns (polarity, role, anchor) into Globs::new; CI pattern check for Glob::new( / Globs::new( in forge-packs outside load/globs.rs')
m('grammars this Forge parses sources with', status='multi-same', owner_now=P+'model/code.rs:253', owner_should='forge_packs::model::code',
  kinds={'crates/forge-sdk/src/registry.rs:287':'copy'}, differences=[], enforce='One Inventory port (forge-packs) implemented by the registry; delete the forge-sdk trait method')
m('grep enforcement', status='multi-differ', owner_now=P+'load/items/enforce.rs:61', owner_should='forge_packs::load::items::enforce',
  kinds={P+'load/items/enforce.rs:61':'owner',P+'load/checks.rs:139':'copy',P+'load/checks.rs:173':'copy','crates/forge-check/src/exec/pattern.rs:1':'delegate'},
  differences=[D('a table grep pattern `^\\d{6}(`', P+'load/items/enforce.rs:91: placeholders() sees {6} as a placeholder and skips the compile', P+'load/checks.rs:173: says it has no placeholder; the broken regex passes the load and fails at run time')],
  enforce='Merge both checks into enforce.rs grep with one table_fields(pattern); the model keeps the compiled Pattern (no recompilation in forge-check)')
m('grep rule fixture with match and no_match cases', status='multi-differ', owner_now=T+'fixtures.rs:87', owner_should='forge_tests::fixtures',
  differences=[D('the no_match text', T+'gg.rs:133 grep_rule: "fine\\n"', T+'fixtures.rs:87 grep_rule_at: "nothing to see\\n"'),
               D('grep_rule("FIXME")', T+'gg.rs:133: description "No TODO is left in the text files." whatever the pattern', T+'fixtures.rs:87: description given by the caller'),
               D("globs '{a,b}' or '[ab]'", T+'fixtures.rs:76 grep_rule_in: fills paths naively, no glob matches them', T+'fixtures.rs:87: paths given')],
  enforce='grep_rule delegates to grep_rule_at with a description built from the pattern; test copies call the harness (CI pattern check for inline grep rule YAML in crates/forge-tests/tests)')
m('homonym type names inside forge-packs', status='no-owner', owner_now='none', owner_should='forge_packs::model',
  definition='types of one crate sharing a name with different meanings (Installed, Lock, Reader, Written...): a naming breach, not one decision',
  enforce='CI script listing pub type names per crate and failing on duplicates within a crate')
m('hook manager block form', status='single', owner_now=P+'model/data.rs:119', owner_should='forge_packs::model::data',
  kinds={A+'artifact.rs:112':'delegate'}, enforce='ManagerBlock built only by the engine data load; forge-apply renders it')
m('hook managers engine data', status='single', owner_now=P+'model/data.rs:83', owner_should='forge_packs::model::data',
  kinds={P+'model/data.rs:83':'owner',P+'model/data.rs:119':'local'},
  enforce='single owner: the engine data type; unread fields (installed, install, name) removed or consumed (spec 03.60)')
m("how a tool's failure reads", status='multi-same', owner_now=P+'model/support.rs:393', owner_should='forge_packs::model::support',
  kinds={P+'wire/tool.rs:159':'copy'}, differences=[], enforce='One Errors type (model) used by the wire tool file, or the wire one private and converted once')
m('item files found', status='single', owner_now=P+'load/found.rs:13', owner_should='forge_packs::load::found', enforce='single owner load::found; Gathering an enum')
m('item kinds listed', status='multi-differ', owner_now='none', owner_should='forge_packs::catalog',
  differences=[D('a pack holding tools, roles and command models', AP+'pack/mod.rs:79 dump: lists them', AP+'status.rs:116 provenance: omits them')],
  enforce='Catalog::items_by_kind() used by both; exhaustive match over the item kind enum')
m('items of a pack by kind', status='multi-differ', owner_now='none', owner_should='forge_packs::catalog',
  differences=[D('a pack holding tools, roles and command models', AP+'pack/mod.rs:95: listed', AP+'status.rs:116: not listed')],
  enforce='Catalog::items_of(pack) by kind, used by dump and status')
m('key path as written', status='multi-differ', owner_now=C+'keypath.rs:56', owner_should='forge_core::keypath',
  kinds={C+'keypath.rs:56':'owner',P+'model/values.rs:259':'copy',A+'place.rs:112':'copy','crates/forge-capabilities/src/triggers.rs:42':'copy',P+'model/tool_config.rs:18':'copy','crates/forge-extensions/src/typescript/test_runners/edit.rs:68':'copy'},
  differences=[D("table key path 'tool..x'", A+'place.rs:112 table_path: [tool, "", x] (a table "" created)', P+'model/tool_config.rs:18 split: [tool, x]'),
               D('a key path with a parse error in a message placeholder {entry.<path>}', 'crates/forge-check/src/exec/keys/ops.rs:159: renders empty text', C+'keypath.rs:56: parse error')],
  enforce='Parse dotted keys once at load into forge_core::KeyPath (values::KeyPath deleted, forge-apply KeyPath renamed to its literal-segment meaning); CI pattern check for split(\'.\') on key paths')
m('keys enforcement', status='single', owner_now=P+'model/keys.rs:15', owner_should='forge_packs::model::keys',
  kinds={'crates/forge-check/src/exec/keys.rs:1':'delegate','crates/forge-check/src/exec/keys/ops.rs:1':'delegate'},
  enforce='KeyAssert built only by try_from at load; parameter names from one table')
m('keys setup reference', enforce='single owner forge-packs wire rule + load items check; forge-app edits.rs reads the resolved reference')
m('kind of identifier', status='multi-differ', owner_now=C+'ids.rs:18', owner_should='forge_core::ids',
  kinds={P+'ids.rs:15':'copy'},
  differences=[D('the empty string as a FactName vs as a PackId', P+'ids.rs:15 NameKind: "it must match [a-z][a-z0-9-]*"', C+'ids.rs:18 IdKind: "it is empty or has an empty segment"')],
  enforce='One IdKind enum in forge-core covering every pack-declared name; NameKind deleted (CI pattern check for `enum NameKind`)')
m('language declaration as written', status='single', owner_now=P+'model/ecosystem.rs:195', owner_should='forge_packs::model::ecosystem', enforce='wire type private; load/eco.rs the only converter')
m('language of a path by its extension', status='multi-differ', owner_now='packs/python/ecosystem.yaml:121', owner_should='forge_packs::model::ecosystem',
  kinds={'packs/python/ecosystem.yaml:121':'owner','packs/typescript/ecosystem.yaml:86':'owner','packs/python/data/comments.yaml:5':'copy','packs/typescript/data/comments.yaml:6':'copy','crates/forge-extensions/src/docs/mentions.rs:49':'copy'},
  differences=[D('a .tsx file', 'packs/typescript/ecosystem.yaml:86: in both languages tsx and typescript', 'crates/forge-extensions/src/docs/mentions.rs:49: one language by its own table')],
  enforce='forge-sdk language_of(path) from the Catalog languages; comment syntax a field of the language entry; CI pattern check for extension match arms in crates/forge-extensions')
m('last segment of an id', status='multi-same', owner_now=C+'ids.rs:202', owner_should='forge_core::ids',
  kinds={C+'ids.rs:202':'owner',AP+'apply/tour.rs:158':'copy',AP+'hook/decide/norms.rs:10':'copy',AP+'report/text.rs:176':'copy'},
  differences=[], enforce='Typed ids (PackId, SetupId) kept in PackNorms and TourPack; CI pattern check for rsplit(\'/\') on ids in forge-app')
m('level loaded before its plan', status='multi-differ', owner_now=AP+'project.rs:126', owner_should='forge_app::project',
  kinds={AP+'project.rs:126':'owner',AP+'hook/runtime/planning.rs:42':'copy',P+'model/project.rs:1':'local'},
  differences=[D('a forge.yaml that does not parse', AP+'project.rs:97: AppError::Config with one line per error (issues.errors() only)', AP+'hook/runtime/planning.rs:42: HookError::Config(issues.to_string()) prints every issue including warnings')],
  enforce='Planning keeps OnceCell<Loaded> built by Loaded::load; Bases::project callable only from project.rs')
m('load issues a pack validate run reports', status='multi-differ', owner_now=AP+'pack/mod.rs:46', owner_should='forge_app::pack',
  kinds={'crates/forge-cli/tests/refusals.rs:57':'test','crates/forge-cli/tests/refusals.rs:78':'test',T+'run.rs:302':'test'},
  differences=[D('a refusal only BundledChecks::Full raises', AP+'pack/mod.rs:46: validate reports it', 'crates/forge-cli/tests/refusals.rs:57 Load::issues (Trusted): does not'),
               D('a warning-level issue', AP+'pack/mod.rs:46: printed with its severity', 'crates/forge-cli/tests/refusals.rs:57: severity dropped; failed = Err')],
  enforce='Delete Load::issues; tests run the binary (INV8)')
m('meaning carried by booleans and options in wire types', status='no-owner', owner_now='none', owner_should='forge_packs::wire',
  definition='wire and apply types where bools or nested options carry meaning an enum should name (a DR4 breach, not one decision)',
  enforce='review rule DR4; CI pattern check for Option<Option< and pub .*: bool in forge-packs wire/model')
m('merged ecosystem declarations', status='single', owner_now=P+'load/eco.rs:1', owner_should='forge_packs::load::eco', enforce='single owner load::eco; model types built only there')
m('merged pack data', status='single', owner_now=P+'load/data.rs:1', owner_should='forge_packs::load::data',
  differences=[], enforce='single owner load::data; Catalog::data takes a DataName')
m('model types that are their wire format', status='no-owner', owner_now='none', owner_should='forge_packs::wire',
  definition='model types that are the file shape itself, deserialised directly instead of built by the loader (an INV1 breach)',
  enforce='INV1: Deserialize derives only in forge-packs wire/; CI pattern check for derive(Deserialize) in crates/forge-packs/src/model')
for mod in ['forge-app::apply','forge-apply::(root)','forge-packs::(root)','forge-packs::load::items','forge-packs::model']:
    m('module dependency direction in '+mod, status='no-owner', owner_now='none', owner_should=mod.replace('-','_').replace('::(root)',''),
      enforce='CI module-cycle check (scripts/ci/architecture.py) over sibling modules')
m('norm of a pack', status='single', owner_now=P+'model/items.rs:37', owner_should='forge_packs::model::items', enforce='wire type private; loader the only constructor')
m('norms file name and placement', status='multi-differ', owner_now=A+'desired/norms.rs:21', owner_should='forge_apply::desired::norms',
  kinds={A+'desired/norms.rs:21':'owner',A+'desired/norms.rs:46':'copy',A+'desired/mod.rs:116':'copy','docs/src/pages/packs/[...id].astro:46':'copy'},
  differences=[D('root pack `a-b` and child pack `a/b`', A+'desired/norms.rs:21: both map to forge-a-b.md and overwrite each other', A+'desired/norms.rs:46 texts_of("a-b"): reads the other pack\'s file'),
               D('child pack `x/deadbeef` (last segment 8 hex digits, a valid segment)', A+'desired/norms.rs:21: writes forge-x-deadbeef.md', A+'desired/norms.rs:46 texts_of("x"): reads it as x\'s own unit-set file, so x\'s session is told "This no longer applies: <x/deadbeef\'s norm>"'),
               D('a pack active only in a narrower unit set', A+'desired/norms.rs:21: forge-<id>-<8 hex>.md (05.3)', 'docs/src/pages/packs/[...id].astro:46: always .claude/rules/forge-<id>.md')],
  findings=[{'code':'DUP','family':'apply-writing','at':A+'desired/norms.rs:46','others':[A+'desired/norms.rs:21'],'what':"texts_of(pack) treats any forge-<stem>-<8 hex>.md as the pack's unit-set file; a child pack whose last segment is 8 hex characters starting with a letter (valid per [a-z][a-z0-9-]*) writes forge-<parent>-<segment>.md, which texts_of(<parent>) reads as the parent's own: the file name render and its parse disagree.",'evidence':"rest.strip_prefix('-').is_some_and(|h| h.len() == SET_HASH && h.chars().all(|c| c.is_ascii_hexdigit()))",'severity':'defect','input':'packs x and x/deadbeef both active: x\'s session is told "This no longer applies: <x/deadbeef\'s norm>"','verdict':'confirmed','gap':'G2','src':['ver/g08:missed1']}],
  enforce='One NormsName type with an injective render and its parse (escape - or use directories); no format string for it outside forge-apply; docs read the name from pack dump data')
m('norms files as written in a repository', enforce='single owner forge-apply desired::norms::Written; render and read share one separator that cannot occur in a norm')
m('norms that hold per pack', status='multi-differ', owner_now=A+'desired/norms.rs:111', owner_should='forge_model::plan',
  kinds={A+'desired/norms.rs:111':'owner',AP+'hook/cache.rs:291':'copy',A+'desired/norms.rs:46':'local'},
  differences=[D("packs A and B both hold 'Use X.'", A+'desired/norms.rs:111 by_file: written under A only (seen dedupe)', AP+'hook/cache.rs:291: pack B lists it as holding, so the session tells B\'s norm as new each session'),
               D('a norm whose text holds a blank line', A+'desired/norms.rs:111: written as one paragraph pair', A+'desired/norms.rs:46: read back as two texts, never equal, re-told every session')],
  enforce='Plan::norms_by_pack() deduped once in forge-model, consumed by forge-apply and the hook')
m('one apply round', status='single', owner_now=AP+'apply/round.rs:1', owner_should='forge_app::apply::round', enforce='single owner apply::round; Round a state enum (DR10)')
m('one-or-many field', status='multi-differ', owner_now=P+'wire/mod.rs:54', owner_should='forge_core::serde',
  kinds={P+'wire/mod.rs:54':'owner',P+'model/data.rs:154':'copy',P+'model/role_config.rs:187':'copy','crates/forge-sdk/src/types.rs:29':'copy',C+'json_edit.rs:294':'local',A+'desired/mod.rs:352':'local'},
  differences=[D('`unless: null` in hook-managers data vs `files: null` in a role config field', P+'model/data.rs:154: null read as []', P+'model/role_config.rs:187: serde error "data did not match any variant"', P+'wire/mod.rs:54: null refused, though the declared schema Option<OneOrMany> admits null')],
  enforce='One OneOrMany type in forge-core (forge-sdk re-exports it) with one null policy; delete the model copies; CI pattern check for `fn one_or_many` / `enum OneOrMany` outside it')
m('only-true marker', status='multi-differ', owner_now=P+'wire/mod.rs:60', owner_should='forge_packs::wire',
  kinds={P+'wire/mod.rs:60':'owner',P+'model/tool_reader.rs:18':'copy',P+'model/command.rs:22':'copy',P+'model/command.rs:38':'copy',P+'model/role_config.rs:196':'copy'},
  differences=[D('`formats: null` in a tool operation vs `executable: null` in a command model', P+'wire/mod.rs:60 marker: serde error', P+'model/command.rs:38 marker (Option<True>): false'),
               D('a marker field added without #[schemars(transform = no_default)]', P+'model/command.rs:22 (struct transform): no default in the schema', P+'model/role_config.rs:196 (field transform): schema shows default: false')],
  enforce='One marker fn and one schemars transform in wire/mod.rs applied by the marker type; True private to wire; CI pattern check for Option::<True>::deserialize and fn flag')
m('operating system of a sandbox entry', status='multi-same', owner_now=C+'platform.rs:7', owner_should='forge_core::platform',
  kinds={C+'platform.rs:7':'owner',P+'model/items.rs:820':'copy',AP+'pipeline.rs:110':'copy',P+'model/items.rs:790':'local'},
  differences=[], enforce='Deserialize forge_core::platform::Os directly in the model; exhaustive match in pipeline (no catch-all)')
m('operations of a tool', status='single', owner_now=P+'load/support/versions.rs:1', owner_should='forge_packs::load::support::versions', enforce='wire private; versions.rs the only converter')
m('origin of a pack file', status='single', owner_now=P+'source.rs:1', owner_should='forge_packs::source',
  kinds={AP+'status.rs:116':'delegate',P+'issues.rs:11':'local',P+'model/mod.rs:83':'local'},
  enforce='Origin set only by FileTree constructors; dead FileTree::origin removed')
m('pack', status='single', owner_now=P+'model/items.rs:74', owner_should='forge_packs::model::items',
  kinds={P+'load/packs.rs:1':'owner'}, enforce='Pack built only by load::packs')
m('pack and every pack enclosing it', status='multi-differ', owner_now=C+'ids.rs:248', owner_should='forge_core::ids',
  kinds={C+'ids.rs:242':'owner',C+'ids.rs:248':'owner',AP+'apply/tour.rs:40':'copy',AP+'apply/tour.rs:83':'copy',P+'load/packs.rs:53':'copy',AP+'servers.rs:335':'copy','crates/forge-cli/src/tour.rs:110':'local'},
  differences=[D('with_parents("") (a project-layer item whose pack_of is "")', AP+'apply/tour.rs:40: [""], an empty pack joins the Rules stage', C+'ids.rs:248: PackId cannot represent it')],
  enforce='Tour keeps PackId and calls ancestors(); add PackId::root(); CI pattern check for rsplit_once(\'/\') / rsplit(\'/\') on id text in forge-app and forge-packs load')
m('pack dump', enforce='single owner forge-app pack::dump; item kinds from Catalog::items_by_kind')
m('pack item directory of a kind', status='multi-differ', owner_now=P+'load/layout.rs:14', owner_should='forge_packs::load::layout',
  kinds={P+'load/layout.rs:14':'owner',P+'load/layout.rs:13':'copy',P+'source.rs:21':'copy'},
  differences=[D('.forge/tools/x.yaml', P+'load/layout.rs:13 RESERVED and ItemKind::of_dir: tools is an item dir (layer_item has a "tool defined in a project pack\'s tools/" error)', P+'source.rs:21 PROJECT_DIRS: tools not read, so that error is unreachable'),
               D('"setups"', P+'load/layout.rs:13/source.rs:21: listed', P+'load/layout.rs:69 of_dir: not (handled before it)'),
               D('a child pack in a refusal case', 'crates/forge-cli/tests/refusals.rs:45: writes child packs\' files too (skip(1)/path[1..])', T+'pack.rs:99 Pack::write_items: writes only self.files')],
  enforce='ItemKind const ALL and fn dir(); RESERVED and PROJECT_DIRS derive from it; harness keeps one oracle table (pack.rs)')
m('pack layout', enforce='single owner load::layout')
m('pack norm and when setters of the pack builder', status='single', owner_now=T+'pack.rs:43', owner_should='forge_tests::pack',
  differences=[], enforce='single owner the pack builder')
m('pack of an item id', status='multi-same', owner_now=P+'model/mod.rs:38', owner_should='forge_packs::model',
  kinds={P+'model/mod.rs:38':'owner','crates/forge-check/src/run/unit_data.rs:122':'copy',AP+'apply/tour.rs:35':'copy',C+'ids.rs:214':'local'},
  differences=[], enforce='Delete unit_data::pack_of and tour pack_of; call rule.provenance.owner.pack()')
m('pack settings shape', status='single', owner_now=P+'model/items.rs:59', owner_should='forge_packs::model::items',
  differences=[], enforce='single owner; spec restatement 02.56/07.35 cites one item')
m('pack-code boundary', status='single', owner_now=P+'model/code.rs:1', owner_should='forge_packs::model::code', enforce='load::code the only constructor of code refs')
m('pack-declared identifier', status='multi-differ', owner_now=C+'ids.rs:131', owner_should='forge_core::ids',
  differences=[D('"" as a FactName vs as a PackId', P+'ids.rs:62 name_type!: NameError "it must match [a-z][a-z0-9-]*"', C+'ids.rs:131 id_type!: IdError "it is empty or has an empty segment"'),
               D('a name-typed wire field', P+'ids.rs:62: no Deserialize, the field is a String re-parsed in the loader (ctx.resolve)', C+'ids.rs:131: deserialised with try_from')],
  enforce='One id_type! macro (kind, check fn) exported from forge-core; delete name_type!, NameKind, NameError; CI pattern check for `macro_rules! name_type`')
m('pack.yaml fields', status='single', owner_now=P+'wire/pack.rs:13', owner_should='forge_packs::wire::pack',
  kinds={'packs/yaml/pack.yaml:0':'local',T+'pack.rs:43':'test'},
  enforce='docs field table generated from the schema (schemas/pack.schema.json)')
m('packages a setup action needs', enforce='single owner forge-apply setup')
m('packs each pack composes', status='multi-differ', owner_now='none', owner_should='forge_packs::load',
  differences=[D('a project pack naming a code entry of a pack it does not compose', P+'load/mod.rs:131 code_ref: accepted (project packs exempt)', P+'load/items.rs:205: replacing a bundled item of that pack is refused (02.21)')],
  enforce='Ctx::composes(owner, target) -> Result<(), Why> deciding the exemption once')
m("permission asks protecting Forge's files", status='single', owner_now=A+'desired/mod.rs:238', owner_should='forge_apply::desired',
  kinds={A+'desired/mod.rs:115':'local'}, enforce='PROJECT_ASKS built from the forge-core layout consts')
m('places Forge writes owned files', status='multi-differ', owner_now=A+'place.rs:1', owner_should='forge_apply::place',
  kinds={A+'place.rs:1':'owner',A+'record.rs:289':'copy',A+'desired/tools.rs:347':'local',A+'desired/commit.rs:81':'local',A+'actual.rs:34':'local'},
  differences=[D('a serve facet writing pyrightconfig.json (or serena.yml) at the base', A+'desired/tools.rs:347: apply writes and records it', A+'record.rs:289: the next record read refuses it ("Forge writes no owned file there")')],
  enforce='OwnedPlace type with a private constructor used by the builder; the record stores the origin kind and the reader checks it')
m('plan of a level', status='multi-same', owner_now=AP+'project.rs:227', owner_should='forge_app::project',
  kinds={AP+'project.rs:227':'owner',AP+'hook/runtime/planning.rs:142':'copy',P+'model/items.rs:28':'local'},
  differences=[], enforce='Planning holds a Loaded and calls Loaded::plan; the tool-answer recording is an effect passed in')
m('policy', status='single', owner_now=P+'model/items.rs:917', owner_should='forge_packs::model::items', kinds={P+'load/items/policy.rs:1':'owner'}, enforce='loader the only constructor')
m('policy cases', status='single', owner_now=P+'model/items.rs:855', owner_should='forge_packs::model::items', kinds={AP+'pack/policy.rs:1':'delegate'}, enforce='forge-app pack::policy runs the cases the model holds')
m('policy fixture denying rm', status='multi-differ', owner_now='none', owner_should='forge_tests::fixtures',
  differences=[D('`rm file.txt`', T+'fixtures.rs:112 deny_policy: allowed (only -r/-rf/--recursive denied), no reason', T+'fixtures.rs:319 no_rm_policy: denied, reason "rm is not used here"')],
  enforce='One builder with options in fixtures.rs')
m('project tree from in-memory files', status='single', owner_now=P+'source.rs:114', owner_should='forge_packs::source',
  kinds={P+'source.rs:114':'owner','crates/forge-cli/tests/refusals.rs:33':'test'}, enforce='pub(crate) (tests run the binary) or removed')
m('public surface of forge-apply', status='no-owner', owner_now='none', owner_should='forge_apply',
  definition='what forge-apply exports, the paths its items are reachable at, and pub items used only inside it (a VIS breach list)',
  enforce='unreachable_pub denied; one export path per item (no pub mod + pub use)')
m('record', status='multi-differ', owner_now=A+'record.rs:1', owner_should='forge_apply::record',
  kinds={A+'record.rs:1':'owner',A+'record.rs:406':'owner',T+'record.rs:11':'test',T+'record.rs:14':'test',T+'record.rs:34':'test','crates/forge-tests/tests/forge/s10_apply.rs:63':'test'},
  differences=[D('a record value "a\\\\b"', A+'record.rs:406 Reader: reads a\\b', T+'record.rs:14: keeps the backslash doubled')],
  enforce='Harness parses the record with the toml crate')
m('record ops of a change', enforce='single owner forge-apply change')
m('refusal of an identifier', status='multi-differ', owner_now=C+'ids.rs:84', owner_should='forge_core::ids',
  kinds={C+'ids.rs:84':'owner',C+'ids.rs:56':'owner',P+'ids.rs:45':'copy'},
  differences=[D('"" given as a FactName vs a PackId', P+'ids.rs:45 NameError: "it must match [a-z][a-z0-9-]*"', C+'ids.rs:84 IdError: "it is empty or has an empty segment"')],
  enforce='One IdError in forge-core; NameError deleted')
m('refused record', status='single', owner_now=A+'record.rs:140', owner_should='forge_apply::record', kinds={AP+'exit.rs:69':'delegate'}, enforce='RecordError typed problems; forge-app renders')
m('registry of the code compiled into Forge', status='multi-differ', owner_now='crates/forge-cli/src/code.rs:7', owner_should='forge_cli::code',
  kinds={'crates/forge-cli/tests/refusals.rs:17':'test'},
  differences=[D('a new code kind registered in code.rs', 'crates/forge-cli/src/code.rs:7: the binary accepts a pack referencing it', 'crates/forge-cli/tests/refusals.rs:17 REGISTRY: refuses it (registration missing)')],
  enforce='Tests go through the binary; else forge-cli exports registry() to its own test target only')
m('related-file rules of files_via data', status='multi-same', owner_now=P+'load/data.rs:86', owner_should='forge_packs::load::data',
  kinds={P+'load/data.rs:86':'owner',P+'load/items/enforce.rs:216':'copy'},
  differences=[], enforce='Type the related entries once at data load; files_via takes the typed list')
m('removal of an unwanted recorded artifact', status='single', owner_now=A+'diff/files.rs:72', owner_should='forge_apply::diff',
  definition='the removal of a recorded artifact the desired state no longer wants, one per artifact kind',
  enforce='one stale(Recorded) dispatch by an exhaustive match over the recorded kind; the per-kind fns take the kind\'s own type')
m('replacing the installed forge binary', status='multi-differ', owner_now=C+'fs.rs:34', owner_should='forge_core::fs',
  kinds={C+'fs.rs:34':'owner',AP+'self_update.rs:85':'copy','crates/forge-launcher/src/download.rs:87':'copy'},
  differences=[D('two forge self update runs at once', AP+'self_update.rs:85: both truncate-copy to the fixed <exe>.update outside the release lock and rename a half-written file', C+'fs.rs:34: atomic replace through a unique temp file')],
  enforce='forge-core replace_executable(path, bytes) the only replacer; clippy disallowed_methods std::fs::copy / rename outside forge-core')
m('rewrite of a file other processes read', status='multi-differ', owner_now=C+'fs.rs:29', owner_should='forge_core::fs',
  kinds={C+'fs.rs:29':'owner',AP+'forge_yaml.rs:138':'copy','crates/forge-check/src/exec/action.rs:238':'copy','crates/forge-tools/src/served.rs:130':'copy'},
  differences=[D('a hook reading forge.yaml while forge apply rewrites it', AP+'forge_yaml.rs:138: truncating fs::write, the hook can read an empty or partial file', C+'fs.rs:29 write_atomic: the hook reads the old or the new file')],
  enforce='clippy disallowed_methods std::fs::write outside forge-core fs (write_atomic the only door)')
m('rule', status='single', owner_now=P+'model/items.rs:636', owner_should='forge_packs::model::items', kinds={P+'load/items/rule.rs:71':'owner'}, enforce='loader the only constructor')
m('rule action', status='single', owner_now=P+'model/items.rs:299', owner_should='forge_packs::model::items', enforce='wire private; rule and setup calls share one wire spelling')
m('rule case declared packages', status='multi-same', owner_now=AP+'pack/install.rs:1', owner_should='forge_app::pack::install', kinds={AP+'pack/install.rs:21':'copy'}, differences=[], enforce='single function in pack::install')
m('rule case project', status='single', owner_now=AP+'pack/project.rs:1', owner_should='forge_app::pack::project', kinds={AP+'pack/install.rs:27':'local'}, enforce='ids parsed at load, not when a pack test builds its project')
m('rule cases of pack test', enforce='single owner forge-app pack::rules')
m('rule fix', status='single', owner_now=P+'model/items.rs:577', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m('rule fixture of the test suite', status='multi-same', owner_now=T+'fixtures.rs:173', owner_should='forge_tests::fixtures', differences=[], enforce='message consts derived from the fixtures they describe')
m('rule scope', status='single', owner_now=P+'model/items.rs:147', owner_should='forge_packs::model::items', enforce='loader the only constructor; unformatted an enum')
m('rule tests', status='single', owner_now=P+'model/items.rs:593', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m('rules and policies new since the last apply', status='multi-same', owner_now='none', owner_should='forge_app::apply',
  differences=[], enforce='One fn new_rules(plan, recorded) in forge-app apply; ask.rs and tour.rs call it')
m("rules stage of apply's tour", status='multi-differ', owner_now=AP+'apply/tour.rs:52', owner_should='forge_app::apply::tour',
  kinds={AP+'apply/tour.rs:52':'owner','crates/forge-cli/src/tour.rs:658':'copy'},
  differences=[D('which packs count as answered and which pack opens first (10.80), default answers (10.79), unanswered file steps', 'crates/forge-cli/src/tour.rs:658: decided in forge-cli', AP+'apply/tour.rs:52: forge-app builds the stage without those decisions')],
  enforce='forge-cli renders the tour only; every answer default decided in forge-app apply::tour (INV2)')
m('run enforcement', status='single', owner_now=P+'model/items.rs:353', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m('sandbox setting', status='single', owner_now=P+'model/items.rs:808', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m('schema pattern of one-line text and of an id segment', status='multi-same', owner_now='none', owner_should='forge_core::ids',
  differences=[], enforce='SEGMENT_PATTERN and ONE_LINE_PATTERN consts in forge-core used by is_segment and every schemars(regex); CI pattern check for the literal regexes')
m('settings entry', enforce='single owner forge-apply artifact; entry form a field of the item, not an if on JSON shape')
m('settings file of an audience at a level', status='multi-same', owner_now=A+'desired/mod.rs:189', owner_should='forge_apply::place',
  kinds={A+'desired/mod.rs:189':'owner',A+'desired/mod.rs:198':'copy',A+'record.rs:277':'copy',AP+'pipeline.rs:144':'copy',A+'place.rs:141':'owner',A+'place.rs:213':'local'},
  differences=[],
  findings=[{'code':'ERR','family':'apply-writing','at':AP+'pipeline.rs:144','others':[A+'place.rs:213'],'what':"user_plugins turns an unreadable or non-JSON ~/.claude/settings.json into 'no plugins' silently, so a conflicting plugin is not switched off (10.35) and nothing says why.",'evidence':'let Ok(text) = std::fs::read_to_string(claude.join("settings.json")) else { return BTreeSet::new(); }; let Ok(tree) = forge_core::jsonc::parse_tree(&text) else { return BTreeSet::new(); };','severity':'defect','input':'~/.claude/settings.json with a trailing syntax error enabling a conflicting plugin: forge apply switches nothing off and says nothing','verdict':'confirmed','gap':'G2','src':['ver/g08:missed7']}],
  enforce='One fn entry_file(level, audience, target) -> SettingsFile in place.rs used by builder, record reader and forge-app (Bases::settings)')
m('setup', enforce='single owner forge-packs model; loader the only constructor')
m('setup action', status='single', owner_now=P+'model/items.rs:1043', owner_should='forge_packs::model::items', enforce='loader the only constructor; exactly one step key checked in the loader too (trusted files skip the schema)')
m('setup action by id', status='multi-same', owner_now='none', owner_should='forge_packs::model::items', differences=[], enforce='Setup::action(&ActionId) -> Option<&SetupAction>; CI pattern check for actions.iter().find')
m('setup needs', status='single', owner_now=P+'model/items.rs:1163', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m('setup proposal', enforce='single owner forge-apply setup')
m('setup proposed again on current files', status='multi-same', owner_now=AP+'analysis.rs:55', owner_should='forge_app::analysis',
  kinds={AP+'analysis.rs:55':'owner',AP+'analysis.rs:99':'copy',A+'setup/propose.rs:294':'delegate'}, differences=[], enforce='one fn proposer(&self) in analysis')
m('setup runner port', status='single', owner_now=A+'setup/mod.rs:32', owner_should='forge_apply::setup', kinds={AP+'pipeline.rs:235':'delegate'}, enforce='the port trait in forge-apply; forge-app implements it')
m('stand-in enforcement', status='single', owner_now=P+'model/items.rs:514', owner_should='forge_packs::model::items', kinds={P+'load/items/rule.rs:152':'owner'}, enforce='loader the only constructor')
m('stuck change', status='multi-same', owner_now=A+'change.rs:340', owner_should='forge_apply::change',
  kinds={A+'change.rs:340':'owner',A+'change.rs:198':'dead'}, differences=[], enforce='Differ sets Change.stuck = drift.is_stuck(), or is_stuck deleted')
m('test runner config edit', status='single', owner_now='crates/forge-extensions/src/typescript/test_runners/edit.rs:29', owner_should='forge_core::json_edit',
  kinds={'crates/forge-extensions/src/typescript/test_runners/edit.rs:29':'owner','crates/forge-extensions/src/typescript/test_runners/edit.rs:111':'copy','crates/forge-extensions/src/typescript/test_runners/edit.rs:140':'copy'},
  enforce='runner configs edited through forge-sdk editors (JsonDoc, toml_doc, a JS syntax-tree editor), never by text regex')
m("text as the project's formatter leaves it", status='multi-differ', owner_now=A+'diff/mod.rs:98', owner_should='forge_apply::diff',
  kinds={A+'diff/mod.rs:98':'owner',A+'diff/mod.rs:106':'local',A+'setup/propose.rs:50':'copy'},
  differences=[D("a setup's pyproject.toml edit vs an owned TOML file", A+'setup/propose.rs:50: formatted', A+'diff/mod.rs:106: written() formats only *.json|*.jsonc, so the owned TOML file is not')],
  enforce='One free fn formatted(format, path, text) in diff/mod.rs used by both, the file filter passed explicitly')
m('the one writer', enforce='single owner forge-apply write (INV6); fs writes elsewhere disallowed by clippy')
m("this machine's other records", enforce='single owner forge-app remove; machine records iterated through Home::machine_records()')
m("this machine's record file", status='multi-same', owner_now=C+'world/home.rs:249', owner_should='forge_core::world::home',
  kinds={C+'world/home.rs:249':'owner',AP+'remove.rs:31':'copy'}, differences=[], enforce='Home::machine_records() iterator in forge-core; no "record.toml" literal outside it')
m("this machine's sandbox values", status='single', owner_now=A+'desired/mod.rs:71', owner_should='forge_apply::desired', kinds={AP+'wiring.rs:53':'delegate'}, enforce='port trait in forge-apply, implemented in forge-app wiring')
m('tool Forge prefers', status='single', owner_now=P+'load/migrations.rs:1', owner_should='forge_packs::load::migrations', enforce='conversion failures are load issues, not always()/any release')
m('tool by id', status='multi-same', owner_now=P+'catalog.rs:84', owner_should='forge_packs::catalog',
  kinds={P+'catalog.rs:84':'owner','crates/forge-tools/src/spec.rs:13':'copy','crates/forge-tools/src/spec.rs:24':'dead','crates/forge-tools/src/spec.rs:29':'copy'},
  differences=[],
  findings=[{'code':'DEAD','family':'tool-resolution-provision','at':'crates/forge-tools/src/spec.rs:24','others':['crates/forge-tools/src/spec.rs:13'],'what':'ToolSpecs::from_tools has no caller besides from_catalog, so the claimed subset use (tests) does not exist; it is dead as a public entry.','evidence':'pub fn from_tools(...) called only by from_catalog','severity':'smell','input':'','verdict':'confirmed','gap':'G2','src':['ver/g08:missed8']}],
  enforce='ToolSpecs wraps &Catalog (or is deleted and installer() moves to Catalog); no clone of Tool')
m('tool config apply cannot plan', status='single', owner_now=A+'desired/tools.rs:20', owner_should='forge_apply::desired::tools', enforce='typed error owned by desired::tools')
m('tool configs apply writes', status='single', owner_now=A+'desired/tools.rs:1', owner_should='forge_apply::desired::tools', enforce='pack test writes through forge_apply::write (see "tool configs written in a case project")')
m('tool configs written in a case project', status='multi-differ', owner_now=A+'write.rs:168', owner_should='forge_apply::write',
  kinds={A+'write.rs:168':'owner',AP+'pack/judge.rs:62':'copy'},
  differences=[D('an include whose edit needs consent or is manual (Notice)', AP+'pack/judge.rs:62: skipped in pack test; no formatter pass', A+'write.rs:168: written by apply, formatted')],
  enforce='pack test builds a ChangeSet via forge_apply::diff and calls write; clippy disallowed std::fs::write outside forge-core')
m('tool enforcement', status='single', owner_now=P+'model/items.rs:244', owner_should='forge_packs::model::items', enforce='loader the only constructor')
m("tool's pack is the item's pack or above it", status='multi-same', owner_now=C+'ids.rs:253', owner_should='forge_core::ids',
  kinds={C+'ids.rs:253':'owner',P+'load/checks.rs:364':'copy'}, differences=[], enforce='unnamed_tools asks PackId::is_within')
m('tool_off entry', status='single', owner_now=P+'model/items.rs:48', owner_should='forge_packs::model::items', enforce='wire private; loader the only constructor')
m('tools an action calls', status='multi-same', owner_now=P+'model/items.rs:334', owner_should='forge_packs::model::items',
  kinds={P+'model/items.rs:334':'owner',A+'desired/formatters.rs:30':'copy',AP+'report/sources/tools.rs:50':'copy'},
  differences=[], enforce='Enforcement::op_calls() -> impl Iterator<Item=(&ToolId,&OpName,&Args)>; delete the filter_maps')
m('tree of pack directories', status='single', owner_now=P+'load/layout/tree.rs:1', owner_should='forge_packs::load::layout',
  kinds={P+'source.rs:61':'local'}, enforce='single owner load::layout::tree; dead FileTree accessors removed')
m('trigger a check extension runs at', status='multi-same', owner_now='crates/forge-sdk/src/action.rs:70', owner_should='forge_core',
  kinds={'crates/forge-sdk/src/action.rs:70':'owner',P+'model/code.rs:165':'copy','crates/forge-check/src/exec/action/code.rs:70':'glue'},
  differences=[], enforce='One Trigger enum in forge-core re-exported by forge-sdk and forge-packs; the hand mapping deleted')
for tn in ['Audience','Block','Built','Change','Codes','Command','Copies','Entry','Format','Include','Inputs','KeyPath','Language','Pack','Package','Place','Provenance','Run','Runtime','SandboxValue','SandboxValues','Served','Signal','WriteError','Written']:
    m('type name `%s` across crates'%tn, status='no-owner', owner_now='none', owner_should='none (a naming rule, no code owner)',
      enforce='CI script (scripts/ci) listing pub type names exported by each crate and failing on a name exported by two crates with different meanings unless allow-listed')
m('what an item file replaces', status='single', owner_now=P+'load/items.rs:95', owner_should='forge_packs::load::items',
  kinds={P+'load/items.rs:95':'owner',AP+'report/sources/rules.rs:57':'delegate',AP+'report/sources/rules.rs:66':'delegate'},
  enforce='replaces parsed into typed ids at load; report reads the catalog')
m('what apply refuses or asks before it plans', status='single', owner_now=AP+'apply/ask.rs:1', owner_should='forge_app::apply::ask', kinds={A+'write.rs:37':'local'}, enforce='single owner apply::ask')
m('what items stand on', status='single', owner_now=P+'load/support.rs:1', owner_should='forge_packs::load::support', enforce='support.rs split by concept (roles, tools, command models, data)')
m('when condition', status='single', owner_now=P+'model/condition.rs:1', owner_should='forge_packs::model::condition', kinds={P+'load/cond.rs:1':'owner'}, enforce='Condition built only by load::cond; wire private')
m('whether a binding binds everyone', status='single', owner_now='crates/forge-model/src/decisions.rs:73', owner_should='forge_model::decisions', differences=[], enforce='callers ask Binding::binds_project')
m('whether a files action can receive files', status='single', owner_now=P+'model/items.rs:288', owner_should='forge_packs::model::items', kinds={P+'load/items/enforce.rs:216':'owner',P+'load/checks.rs:227':'local'}, enforce='single owner')
m('whether a pack file name is YAML', status='multi-differ', owner_now='none', owner_should='forge_packs::source',
  kinds={'crates/forge-packs/build.rs:62':'copy',P+'load/layout.rs:187':'copy',P+'source.rs:61':'copy'},
  differences=[D('.forge/rules/x.yml', P+'source.rs:61 / build.rs:62: .yml is YAML (parsed by Reader::prepare and, bundled, embedded with JSON)', P+'load/layout.rs:187 stem_of: only .yaml, the file is refused (one issue); the parse is wasted')],
  enforce='One fn yaml_stem(name) -> Option<&str> in source.rs; yaml_files filters with it; build.rs includes it via #[path]')
m('whether a plan item is active', status='multi-same', owner_now='crates/forge-model/src/plan.rs:265', owner_should='forge_model::plan',
  kinds={'crates/forge-model/src/plan.rs:265':'owner',A+'desired/meta.rs:21':'copy'}, differences=[], enforce='Placement::at pub(crate); callers ask is_active')
m('whether a rule calls a served operation', status='multi-differ', owner_now=P+'model/items.rs:484', owner_should='forge_packs::model::items',
  kinds={P+'model/items.rs:484':'owner',AP+'pack/judge.rs:227':'copy','crates/forge-model/src/plan.rs:242':'copy',P+'load/checks.rs:256':'copy'},
  differences=[D('a rule with a served `tool` enforcement not in effect', AP+'pack/judge.rs:227: waits for the server (every enforcement)', 'crates/forge-model/src/plan.rs:242: asks none (in-effect enforcements only)')],
  enforce='Operation::is_served() in forge-packs used by all; judge asks the plan\'s in-effect enforcements')
m('whether a setup is proposed', status='single', owner_now='crates/forge-model/src/decisions.rs:78', owner_should='forge_model::decisions',
  differences=[], enforce='forge-apply setup asks Binding::proposes; spec restatement (05.14/05.66/05.91) cites one item')
m('whether a text is one id segment', status='multi-same', owner_now=C+'ids.rs:93', owner_should='forge_core::ids',
  kinds={C+'ids.rs:93':'owner',P+'ids.rs:55':'copy',P+'load/layout.rs:183':'copy',C+'ids.rs:108':'local'},
  differences=[], enforce='Export forge_core::ids::is_segment (or a Segment type); delete the forge-packs copy and segment_ok; CI pattern check for fn is_segment outside forge-core')
m('whether an enforcement compares with its base', enforce='single owner forge-check policy; the model accessors feed it')
m('whether an id is within a pack', status='multi-differ', owner_now=C+'ids.rs:253', owner_should='forge_core::ids',
  kinds={C+'ids.rs:253':'owner',AP+'pack/test.rs:41':'copy',AP+'report/mod.rs:465':'copy',P+'load/checks.rs:357':'copy'},
  differences=[D('n with a trailing "/" ("a/")', AP+'pack/test.rs:41 named: "a/" names "a//x" only', C+'ids.rs:253 is_within: cannot be asked with unparsed text')],
  enforce='Parse CLI ids once (catalog.decidable) and ask PackId::is_within; delete the string helpers')
m('whether an issue stops a command', status='multi-same', owner_now=P+'issues.rs:90', owner_should='forge_packs::issues',
  kinds={P+'issues.rs:90':'owner',AP+'pack/mod.rs:52':'copy'}, differences=[], enforce='validate keeps Issues and calls has_errors; into_vec pub(crate)')
m('whether bundled files skip the load-issue checks', enforce='single owner forge-packs source BundledChecks; the bool removed')
m("whether the commit check is git's hook", status='multi-same', owner_now=A+'artifact.rs:67', owner_should='forge_apply::artifact',
  kinds={A+'artifact.rs:67':'owner',AP+'report/sources/machine.rs:221':'copy'}, differences=[], enforce='a typed CommitCheck field on the recorded artifact, read by forge-app')
m('whether the person accepts at the terminal', status='multi-differ', owner_now=AP+'writing.rs:31', owner_should='forge_app::writing',
  kinds={AP+'writing.rs:31':'owner',AP+'apply/round.rs:47':'copy',AP+'apply/round.rs:70':'copy',AP+'apply/round.rs:122':'local',AP+'apply/tour.rs:170':'local'},
  differences=[D('no terminal and no --yes', AP+'writing.rs:31 confirm: stops apply with "Re-run with --yes"', AP+'apply/round.rs:47 propose: returns None, apply goes on and ends "incomplete"')],
  enforce='One Consent asker enum (Confirm, Propose{yes_accepts}) with one match in writing.rs')
m('whether this Claude Code is new enough', status='single', owner_now=AP+'apply/ask.rs:35', owner_should='forge_app::host',
  kinds={A+'desired/mod.rs:31':'local'}, enforce='Claude Code version check in forge-app host (INV7); the minimum a parsed version const')
m('whole file Forge owns', enforce='single owner forge-apply artifact')
m('why a write stopped', status='multi-same', owner_now=A+'write.rs:43', owner_should='forge_apply::write',
  kinds={A+'write.rs:43':'owner',AP+'writing.rs:93':'copy'}, differences=[], enforce='forge-app renders e.to_string() through Out')
m('writing a change set', enforce='single owner forge-app writing')
# single-sheet fixes
m('match of a pack regular expression', status='multi-differ', owner_now=P+'model/values.rs:18', owner_should='forge_packs::model::values',
  add_impl={P+'model/values.rs:18':'owner',P+'model/values.rs:46':'glue',P+'model/files.rs:157':'copy',P+'model/files.rs:508':'copy',P+'model/role_config.rs:152':'copy',P+'model/tool_diagnostics.rs:96':'copy','crates/forge-check/src/exec/records.rs:25':'copy','crates/forge-check/src/exec/files/sets.rs:145':'copy','crates/forge-check/src/exec/keys/ops/entries.rs:76':'copy','crates/forge-tools/src/audit.rs:159':'copy','crates/forge-tools/src/config/mod.rs:375':'copy','crates/forge-tools/src/read/lines.rs:126':'copy','crates/forge-tools/src/read/diagnostics.rs:73':'copy'},
  kinds={'crates/forge-extensions/src/typescript/test_runners/edit.rs:225':'copy'},
  differences=[D('a runner edit `object` pattern that does not compile (pack data)', 'crates/forge-extensions/src/typescript/test_runners/edit.rs:225 single_end: never refused at load, the edit is silently skipped', P+'model/values.rs:18 Pattern: refused at load')],
  enforce='Pattern offers captures/find/replace itself and regex() goes private; runner edit object typed Pattern; clippy disallowed_methods fancy_regex::Regex::captures/find outside forge-packs model/values.rs')
m('type question of an ast-grep metavariable', status='multi-same', owner_now=P+'model/items.rs:184', owner_should='forge_packs::model::items',
  add_impl={'crates/forge-sdk/src/types.rs:39':'copy','crates/forge-sdk/src/types.rs:54':'copy','crates/forge-check/src/exec/astgrep.rs:99':'glue'},
  differences=[], enforce='Serialise the model types through forge-sdk; delete the Spec/Question mirror')
m('replaces targets exist and are composed', status='multi-differ', owner_now=P+'load/items.rs:130', owner_should='forge_packs::load',
  add_impl={P+'load/mod.rs:131':'copy'},
  differences=[D('a project pack naming a code entry of a pack it does not compose', P+'load/mod.rs:131 code_ref: accepted', P+'load/items.rs:205: replacing that pack\'s item refused (02.21)')],
  enforce='Ctx::composes(owner, target) deciding the exemption once')
m('commit-time check', enforce='single owner forge-apply desired::commit; "pre-commit" one const')
m('validity of a path component', enforce='single owner forge-core ids; length limit a named const')

json.dump(M,open('manual.json','w'),indent=1)
print(len(M))
M['JSON schemas of the file kinds']['drop_findings']=['ver/g10:missed3']
m('ignore file with patterns added', patch_findings={' crates/forge-apply/src/setup/propose.rs:117':{'code':'DUP','severity':'drift','others':['packs/docker/rules/dockerignore.yaml:8'],'evidence':'format!("{d}/") (propose.rs:117) vs "{dir}/.dockerignore" (dockerignore.yaml:8)'}})
m("this machine's other records", patch_findings={'ERR crates/forge-app/src/remove.rs:42':{'severity':'defect','evidence':'Bases::project(PathBuf::from("/"), ..)','others':['crates/forge-apply/src/place.rs:201'],'input':'a file /forge.lock at the file-system root: forge remove reads it as the shared record of every other machine record (or refuses that record)'}})
json.dump(M,open('manual.json','w'),indent=1)
m('engine data', add_impl={'spec/01-principles.md:288':'copy','spec/03-conditions-and-facts.md:163':'owner'},
  differences=[D('the list of engine data names', P+'schemas.rs:12 and spec/03-conditions-and-facts.md:163 (03.56): five, with test-blocks', 'spec/01-principles.md:288 glossary: four, no test-blocks')])
m('JSON(C) document edited in place', status='multi-differ', add_impl={'crates/forge-extensions/src/typescript/test_runners/edit.rs:140':'copy'},
  differences=[D('a runner config (vitest.config.json) holding comments', C+'json_edit.rs:13 JsonDoc: edits it keeping comments','crates/forge-extensions/src/typescript/test_runners/edit.rs:140: strict serde_json refuses it, no edit')])
m('test runner config edit', kinds={'crates/forge-extensions/src/typescript/test_runners/edit.rs:111':'local','crates/forge-extensions/src/typescript/test_runners/edit.rs:140':'local'})
m('load issues a pack validate run reports', kinds={'crates/forge-cli/tests/refusals.rs:57':'copy','crates/forge-cli/tests/refusals.rs:78':'copy'})
m('record', kinds={T+'record.rs:14':'copy'})
m('registry of the code compiled into Forge', kinds={'crates/forge-cli/tests/refusals.rs:17':'copy'})
m('rules and policies new since the last apply', kinds={AP+'apply/ask.rs:119':'copy',AP+'apply/tour.rs:52':'copy'})
json.dump(M,open('manual.json','w'),indent=1)
m('domain names in engine crates', owner_should='forge_packs::catalog')
import re as _re
for k in list(M):
    if k.startswith('type name `'):
        M[k]['owner_should']='__first__'
json.dump(M,open('manual.json','w'),indent=1)
def F(code,at,others,what,evidence,sev,inp,src,fam='packs-loading-model',gap='G1'):
    return {'code':code,'family':fam,'at':at,'others':others,'what':what,'evidence':evidence,'severity':sev,'input':inp,'verdict':'confirmed','gap':gap,'src':[src]}
m('hook manager block form', findings=[F('DR1',A+'desired/commit.rs:46',[P+'model/data.rs:135',A+'desired/commit.rs:77'],"The hook-managers block shape is validated at apply, not at load: a YamlBlock with `list` but no `item`, or with neither `list` nor `key`+`entry`, makes block_of return None and artifact() returns None through `?`: the commit-time check is silently not proposed (no load issue, no note).","commit.rs:46 `fill(yaml.item.as_deref()?)`, :48 `(yaml.key.as_deref()?, yaml.entry.as_deref()?)`; data.rs:135 YamlBlock{map, list: Option, key: Option, entry: Option, item: Option, unless}",'defect',"a hook-managers data entry with `list` but no `item`: forge apply proposes no block and no git hook and reports nothing; pack validate accepts it",'conv/fresh-r0:3','apply-writing')])
m('whether a referenced name is loaded', status='multi-same', add_impl={P+'load/globs.rs:53':'copy',P+'model/project.rs:194':'copy'}, differences=[],
  enforce='Every reference resolved through the Named trait (load/cond.rs): globs patterns and forge.yaml role changes call Named::is_loaded and its sentence',
  findings=[F('DUP',P+'load/globs.rs:53',[P+'model/project.rs:194',P+'load/cond.rs:45'],"'is this role loaded' and its sentence `no role {role} is loaded` are decided twice in forge-packs beside the Named trait: a rule scope fails the load, a forge.yaml role change gets a note; the text is typed in both places.","globs.rs:54 `if !roles.contains(&role) { return Err(format!(\"no role {role} is loaded\")); }`; model/project.rs:196 `if self.catalog.role(&role).is_none() { return self.note(pointer, format!(\"no role {role} is loaded\")); }`",'smell','','conv/fresh-r2:14')])
m('model types that are their wire format', findings=[F('INV1',P+'model/environment.rs:35',[P+'model/ecosystem.rs:40',P+'model/keys.rs:41',P+'model/data.rs:135',P+'model/tool_provision.rs:84','crates/forge-tools/src/unit.rs:16',P+'model/items.rs:779'],"Catalog types that derive Deserialize are the file shape itself, so downstream reads ids as Strings (ecosystem, runtime tool, version), code names as strings next to their resolved CodeRef (Environment.probe vs Ecosystem.probe), Options for meaning, and wire structs (KeysFile, YamlBlock) that consumers re-parse at run time.","model/environment.rs:45 Environment.probe: Option<String> beside model/ecosystem.rs:42 Ecosystem.probe: Option<CodeRef<Probe>>; model/keys.rs:41 KeysFile is wire/rule.rs:117's type and read by forge-check exec/keys/tree.rs:26",'smell','','conv/fresh-r0:7')])
m('JSON pointer of a wire field', findings=[F('LIT',P+'load/checks.rs:31',[P+'load/packs.rs:73',P+'load/items/rule.rs:81',P+'load/items/catalogue.rs:29',P+'load/items/policy.rs:18',P+'load/items/setup.rs:17',P+'model/project.rs:216',P+'load/eco.rs:98'],"Issue pointers ('/when', '/enforce', '/scope/language', '/settings', '/norms'...) are 108 hand-typed literals next to the serde field names they point to; renaming a wire field leaves them stale.","load/checks.rs:31 ptr(\"/enforce\",i); load/packs.rs:73 \"/when\"; load/eco.rs:98 \"/ecosystems\"",'smell','','conv/fresh-r0:17')])
m('pack item directory of a kind', family='packs-loading-model')
json.dump(M,open('manual.json','w'),indent=1)
