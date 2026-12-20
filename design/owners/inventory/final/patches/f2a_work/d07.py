from lib import *
S='crates/forge-extensions/src/python/condor.rs:278'
setkinds(S,'condor finding',{S:None},
 "condor.rs:278 `fn args(&self, root: &Path, skip: &[String]) -> Vec<String>` builds condor's command-line exclusions (`let anchored = |d: &str| [format!(\"{r}/{d}/*\"), format!(\"{r}/*/{d}/*\")]; anchored(\".git\")...`); it reads no finding. Not an implementation of 'condor finding'.")
setkinds(S,'condor check',{S:'local'},
 "condor.rs:278 args() is the argument builder condor's check (condor.rs:144 `scan(call, config.args(&unit, &skip))`) runs with: a local part of 'condor check'.")
none(S+'#dirs',"condor.rs:278 stays copy in \"paths that are Forge's, git's or Claude Code's own\" (merged at item crates/forge-model/src/files.rs:15): its own `.git` / `.claude/worktrees` anchors differ from NEVER_SOURCES.")
none('crates/forge-packs/src/load/checks.rs:209',"Legit: keys_formats (checks.rs:209) owns the 03.59 load check over 'config-formats engine data' and re-implements the name-then-extension lookup `formats.contains_key(name) || name.rsplit_once('.').is_some_and(|(_, ext)| formats.contains_key(&format!(\"*.{ext}\")))` of crates/forge-check/src/exec/keys/tree.rs:102: real copy in 'format of a file by its name'. Owner of one.")
S='crates/forge-app/src/pipeline.rs:144'
setkinds(S,'conflicting plugins disabled',{S:'local','crates/forge-apply/src/desired/mod.rs:342':'owner'},
 "pipeline.rs:144 `fn user_plugins(claude: &Path) -> BTreeSet<String>` only reads `enabledPlugins`; the conflicting ones are disabled at crates/forge-apply/src/desired/mod.rs:342 `for plugin in self.inputs.user_plugins.iter().filter(conflicts) {` (fed by pipeline.rs:72 `plugins: user_plugins(&claude_dir(world)?)`).",
 extra={"owner_now":"crates/forge-apply/src/desired/mod.rs:342","owner_should":"crates/forge-apply/src/desired/mod.rs:342"})
none(S+'#settings',"pipeline.rs:144 owns \"plugins the person's user settings enable\" and stays a copy in 'settings file of an audience at a level': it re-spells the user settings path `claude.join(\"settings.json\")` beside crates/forge-apply/src/desired/mod.rs:189.")
S='crates/forge-app/src/apply/ask.rs:80'
merge(S,'consent at apply --user',['consent to the capability selector'],
 "Both own only ask.rs:80 `pub(super) fn selector_consent(ctx, flags)` ('05.37–05.39: consent to the capability selector's disclosure, then its key'). One concept.",kinds={S:'owner'})
setkinds(S,'selector state of this machine',{S:'delegate'},
 "ask.rs:80 asks the owner for the state: `store.consented_to(&disclosure)` (ask.rs:87) and `matches!(store.state(&disclosure), Ok(forge_capabilities::SelectorState::On(_)))` (ask.rs:101), crates/forge-capabilities/src/store.rs:86/:99; a delegate.")
none('crates/forge-packs/src/load/checks.rs:357',"Legit: unnamed_tools (checks.rs:357) owns 'content lints of items' and re-implements the pack-subtree test `pack.starts_with(&format!(\"{tp}/\"))` instead of crates/forge-core/src/ids.rs:253: real copy in 'whether an id is within a pack'. Owner of one.")
none('crates/forge-tests/tests/forge/main.rs:53',"Legit: `const ONLY: &[(&str, &[&str])] = &[(\"forge-ecosystems\", &[\"forge-core\", \"forge-sdk\"]), ...]` owns the test's restriction and restates ARCHITECTURE.md:56's layering: copy in 'crate layering'. Owner of one.")
for S in ['crates/forge-packs/src/load/eco.rs:160','crates/forge-packs/src/load/packs.rs:124']:
    setkinds(S,'no part_of cycle among roles',{S:None},
     f"{S} checks facts' signals (eco.rs:160 `the facts' signals form a cycle (03.31)`) or packs' whens (packs.rs:124 `the packs' whens form a cycle (02.14)`), never roles' part_of; both call crates/forge-packs/src/load/mod.rs:345 find_cycle and are already in 'cycle in a named graph'. Not implementations of the roles check (crates/forge-packs/src/load/support.rs:17).")
none('crates/forge-packs/src/load/eco.rs:160#cycle',"eco.rs:160 owns 'cycle between facts' (03.31) and stays a copy in 'cycle in a named graph': it finds the cycle through `find_cycle` but renders it itself `path.join(\" → \")`, as packs.rs:124 and support.rs:55 do.")
S='crates/forge-packs/src/load/packs.rs:124'
merge(S,'order and cycles of pack conditions naming packs',["packs' whens name no own subtree and form no cycle"],
 "02.14 is one rule: packs.rs:124 `fn check_whens` refuses a when naming its own subtree (`a pack's when cannot name itself or a pack of its own subtree ... (02.14)`) and a cycle (`the packs' whens form a cycle: ... (02.14)`), and crates/forge-model/src/activation.rs:174 `fn order` evaluates packs after those their when names, relying on it ('the loader refused cycles'). The refusal decides; the order consumes it.",
 kinds={S:'owner','crates/forge-model/src/activation.rs:174':'local'},extra={"owner_now":S,"owner_should":S})
S='crates/forge-packs/src/load/data.rs:96'
merge(S,"data files checked against their consumer's schema",['data file values checked against their schema','unused or ill-shaped data name'],
 "02.38 is decided by data.rs:65 `pub(super) fn check_data` ('02.38: every data name has a consumer, and each file matches the consumer's schema'): the consumer test `if !ctx.data_consumed.contains(name) { ... (02.38)` and the schema test via data.rs:96 `fn check_schema` (`jsonschema::validator_for(&s)` + `wire::schema_errors`). The three records are this one check. crates/forge-packs/src/wire/mod.rs:309 `pub(crate) fn value` validates a pack file against its kind's wire schema (`self.validators.entry(kind)`), not a data file against its consumer: it re-implements the validation pattern (copy), it does not own 02.38.",
 kinds={'crates/forge-packs/src/load/data.rs:65':'owner',S:'local','crates/forge-packs/src/wire/mod.rs:309':'copy'},
 extra={"owner_now":"crates/forge-packs/src/load/data.rs:65","owner_should":"crates/forge-packs/src/load/data.rs:65","status":"multi-differ"})
none('crates/forge-packs/src/load/data.rs:65',"Resolved by the merge at item crates/forge-packs/src/load/data.rs:96: check_data is the single owner of \"data files checked against their consumer's schema\" (with 'unused or ill-shaped data name' folded in).")
none('docs/src/content/docs/contributing/policies.mdx:1',"Legit: the page owns its how-to and restates the decider registry held in code (crates/forge-check/src/functions/mod.rs:1, crates/forge-sdk/src/registry.rs:1): a docs copy. Owner of one.")
none('docs/src/content/docs/contributing/setups-and-extensions.mdx:1',"Legit: the page owns its how-to ('Setups and their actions, the include setup, pack extensions bound through code:, engine functions, and data/') and restates the engine-function/code-kind registries: a docs copy. Owner of one.")
none('crates/forge-app/src/project.rs:199',"Legit: Loaded::decisions (project.rs:199) owns 'decisions of a level' (`Target::User => Ok(Decisions::none())`, 07.5) and is a second place a level's decisions are built beside crates/forge-model/src/ports.rs:130: copy kind kept. Owner of one.")
none('crates/forge-model/src/deps.rs:146',"Legit: DepReader::read (deps.rs:146) owns 'dependencies of a unit' and walks the sources and their manifests itself `for (index, source) in self.eco.dependencies.iter().enumerate() { for (file, value) in self.manifests(source, unit)? {` (first source wins unless replaces), beside crates/forge-check/src/manifest.rs:41: copy kind in 'dependencies a manifest text declares' kept (recorded differences). Owner of one.")
S='crates/forge-model/src/facts.rs:247'
merge(S,'dependencies a manifest text declares',['manifest reader of a run'],
 "'manifest reader of a run' lists facts.rs:247 `pub fn declared_in(&self, path, text)` and crates/forge-check/src/manifest.rs:17 `pub(crate) struct Manifests` — the same two readers 'dependencies a manifest text declares' lists, with the same recorded difference (packageManager 'pnpm@9'). Both filter sources by `reads_file`, `source.format.parse(text)` and read entries through crates/forge-model/src/deps.rs:297 `pub fn declarations(`, which is the owner; the readers are differing copies.",
 kinds={'crates/forge-model/src/deps.rs:297':'owner',S:'copy','crates/forge-check/src/manifest.rs:1':'local'},
 extra={"owner_now":"crates/forge-model/src/deps.rs:297","owner_should":"crates/forge-model/src/deps.rs:297","status":"multi-differ"})
S='crates/forge-model/src/deps.rs:101'
setkinds(S,'dependencies of a unit',{S:'local'},
 "deps.rs:101 `pub struct UnitDeps { by_ecosystem, by_source }` is the owner module's own result type (filled by deps.rs:146 read), not a second implementation: local.")
S='crates/forge-extensions/src/docker/compose/advice.rs:71'
setkinds(S,'dependency a manifest declares',{S:'delegate'},
 "advice.rs:71 reads the unit's dependencies as the request gives them `call.req.dependencies.get(&lang.ecosystem).is_some_and(|n| n.keys().any(|n| lang.is_testcontainers(n)))` ('as its ecosystems' manifests declare them (03.24)'); it parses no manifest: a delegate.")
S='crates/forge-packs/src/source.rs:203'
merge(S,'every file below a directory',['files below a directory'],
 "Same concept, same sites: source.rs:203 `fn read_dir(dir, prefix, sink)` (recursive, sorted, desktop litter skipped), crates/forge-packs/build.rs:71, crates/forge-packs/tests/schemas.rs:8, crates/forge-tests/src/files.rs:23/:51, crates/forge-tests/src/fixtures.rs:202, s09_session/support.rs:133 are in both records. The product walk owns it.",
 kinds={S:'owner'},extra={"owner_now":S,"owner_should":S,"status":"multi-differ"})
setkinds(S,'desktop litter file names',{S:'delegate'},
 "source.rs:203 skips litter through the owner's list `if DESKTOP_LITTER.contains(&name.as_str())` (crates/forge-packs/src/litter.rs:4): a delegate, not a copy.")
none('crates/forge-ecosystems/src/lsp.rs:130',"Legit: diagnostics (ecosystems lsp.rs:130) owns 'diagnostics of a file from its server' and filters severities itself `.filter(|d| d[\"severity\"].as_u64().is_none_or(|s| s <= 2))` beside crates/forge-services/src/types/diag.rs:8: real copy in 'whether a diagnostic counts'. Owner of one.")
S='crates/forge-capabilities/src/digest.rs:27'
setkinds(S,'digest of a trigger',{S:'local','crates/forge-capabilities/src/digest.rs:61':'owner'},
 "digest.rs:27 `pub const STANDARD: DigestLimits = DigestLimits { request_chars: 8000, answer_chars: 2000, actions: 30, commands: 5 };` are the digest's limits; the digest is built by digest.rs:61 `pub fn of(request, last, places, limits: &DigestLimits) -> Digest` (and :56 first_prompt).",
 extra={"owner_now":"crates/forge-capabilities/src/digest.rs:61","owner_should":"crates/forge-capabilities/src/digest.rs:61"})
merge(S,'limits of the digest',['numbers of the capability path (digest limits vs session budgets)'],
 "Both define the limits of 05.29/05.30 ('The limits of 05.29 and 05.30, the ones the disclosure names' is digest.rs:26's doc of STANDARD). digest.rs:27 STANDARD is their value, digest.rs:14 `pub struct DigestLimits` their shape. crates/forge-app/src/hook/budgets.rs:106 `pub const SPEC: Budgets` holds the delivery budget `capability_chars: 8000` (05.55, crates/forge-capabilities/src/deliver.rs:21 DeliveryBudget), a different number: it is not an implementation of the digest's limits.",
 kinds={S:'owner','crates/forge-capabilities/src/digest.rs:14':'local','crates/forge-app/src/hook/budgets.rs:106':None},
 extra={"owner_now":S,"owner_should":S,"status":"single"})
op(S,op='add_finding',concept='limits of the digest',finding={"code":"DR13","at":S,"others":["crates/forge-app/src/hook/budgets.rs:106"],"what":"The capability path's numbers live in two policy homes: the digest's in DigestLimits::STANDARD (digest.rs:27), the delivery budget in Budgets::SPEC (budgets.rs:106 capability_chars), passed side by side at crates/forge-app/src/hook/runtime/mod.rs:171-172 (`limits: DigestLimits::STANDARD, budget: DeliveryBudget { chars: self.budgets.capability_chars }`).","evidence":"digest.rs:27 `pub const STANDARD: DigestLimits = DigestLimits { request_chars: 8000, ...`; budgets.rs:106 `capability_chars: 8000,`","severity":"low","input":"a change of the capability path's limits"},
 why="Keeps what the folded record 'numbers of the capability path (digest limits vs session budgets)' recorded: DR13 (ARCHITECTURE.md:92 'Numbers are policy (RunPolicy, PhaseTraits, Budgets)') with the digest limits outside Budgets.")
