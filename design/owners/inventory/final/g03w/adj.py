# Manual adjudication for g03-model final ledger. Keys are canonical concepts.
# fields: status, now, should, diffs [(input,[answers])], enforce, notes, kinds {at:kind}, add [(at,kind)], drop [at], drop_diff [substr]
A={}
def a(c,**k): A[c]=k
MS='multi-same'; MD='multi-differ'; S='single'; NO='no-owner'
# ---- multi from records (overrides only where needed) ----
a("normalised package name", status=MS, drop_diff=["'pypi ' or an unknown id"],
  notes="Refuted ver/g03 M2 diff dropped: both normalisers give the name unchanged for an unknown ecosystem. Registry::normalise silently returning the name for an unregistered names code is an ERR of the delegate, not a difference between copies.",
  diffs_keep_only=["names code not registered"], diffs_as_finding=True)
a("whether a run-time condition holds in a unit", status=MS, drop_diff=["not precomputed"],
  notes="Refuted ver/g03 M20 diff dropped (every condition asked is precomputed today); the Debug-keyed false-on-miss map stays a smell.")
a("units where a condition places something", status=MS,
  notes="Activator::by_condition (holding) and Placer::place (not_false) differ only for an Unknown verdict, which a plan-time pack when cannot give; not_false returning Units holding ROOT is a finding of the owner (ver/g03 missed0), not a difference between the two.")
a("whether an item is active somewhere", status=MS)
a("whether --rules takes a rule", status=MS)
a("whether a changed file's change counts", status=MS)
a("whether a deferred condition holds on this machine", status=MS, should="forge_model::plan",
  now="crates/forge-check/src/run/plan.rs:151")
a("values a fact can take", status=MS)
a("units where a tool is outside its span", status=MS)
a("regex pattern compiled with its load issue", status=MS)
a("no part_of cycle among roles", status=MS)
a("packs a condition names outside a not", status=MS)
a("atoms a condition affirms", status=MS)
a("plan-time condition compiled at its site", status=MS,
  notes="Both sites share the same silent fallback to `always`; the fallback is a defect of each, not a difference between them.")
a("machine fact marking", status=MS, should="forge_packs::model::condition")
a("nothing active at user level", status=MS, now="crates/forge-model/src/decisions.rs:104", should="forge_model::decisions",
  add=[("crates/forge-model/src/decisions.rs:104","owner")])
a("tool enforcement in effect", status=MS, now="crates/forge-model/src/plan.rs:201", should="forge_model::plan",
  add=[("crates/forge-model/src/plan.rs:201","owner")])
a("verdict of a condition in a unit", status=S, now="crates/forge-model/src/eval.rs:289", should="forge_model::eval",
  notes="The g10 multi record is a test duplicate (s02_9 and s03_3 assert the same per-unit judgement); the product answer has one owner (Judge::eval_units). The test DUP stays as a finding.")
a("decisions of a level", status=MS, now="crates/forge-app/src/project.rs:199", should="forge_model::decisions")
a("scope as repository globs", status=MS, should="forge_model::roles")
a("whether a unit publishes a library", status=MD)
a("whether a YAML file is a Kubernetes manifest", status=MD, now="packs/kubernetes/pack.yaml:2", should="forge_extensions::kubernetes (reading a pack-declared role)")
a("whether the project configures a tool", status=MD, now="crates/forge-model/src/ports.rs:122", should="forge_tools::config",
  diffs=[("tool id the catalog does not know, asked through forge-check ToolBench trait method tools.rs:31 vs the plan's ToolConfigs",["crates/forge-check/src/tools.rs:31: false (trait method; no caller)","crates/forge-model/src/plan.rs:775 / forge-tools config: true (treated as configured)"])],
  notes="wiring::ToolsConfigured and hook planning ToolsConfigured agree (hook also records answers for 09.20); jscpd pack when restates the reader's when (pack data, agree today).")
a("project facts, decisions and plan of a level", status=MD, should="forge_app::project (one Loaded the hook reuses)")
a("whether a job is due", status=MD)
a("what a job of a unit is handed", status=MD)
a("whether a path matches a file-pattern list", status=MD)
a("whether a unit depends on a package", status=MD)
a("whether a path is a file of a marked role", status=MD)
a("whether a name is one of a source's manifests", status=MD, now="crates/forge-model/src/deps.rs:191")
a("whether an enforcement is in effect in a unit", status=MD)
a("unit holding a path", status=MD,
  kinds={"crates/forge-model/src/units.rs:138":"delegate"},
  notes="Refuted ver/g03 M0/F9 dropped: Units::parent is not dead (callers crates/forge-app/src/environments.rs:79, :166); it delegates to of_path(dir) and depends on of_path refusing an exact dir match (ver/g03 missed2). Placed::covers has a fourth consumer crates/forge-app/src/pipeline.rs:207 (ver/g03 missed1).",
  add=[("crates/forge-app/src/environments.rs:79","delegate"),("crates/forge-app/src/pipeline.rs:207","delegate")])
a("units of a where", status=MD)
a("unit directory", status=MD, now="crates/forge-check/src/exec/mod.rs:126", should="forge_core::relpath",
  kinds={"crates/forge-model/src/units.rs:60":"local","crates/forge-tools/src/unit.rs:53":"local","crates/forge-app/src/wiring.rs:95":"local"},
  notes="Unit::dir, UnitView::dir and FactsUnit::dir give the repository-relative dir (one owner: forge-model Unit::dir); the two absolute joins are the copies that differ.")
a("first line a pattern matches in a file", status=MD)
a("formatter scopes left out of unformatted rules", status=MD)
a("language of a file", status=MD, now="none")
a("locked version of a dependency", status=MD)
a("lowest version a range admits", status=MD)
a("version coerced from a text", status=MD)
a("version range from bounds", status=MD, now="none", should="forge_core::version")
a("place of an environment for notes", status=MD)
a("rule skipped at run time and its skip note", status=MD, now="crates/forge-check/src/outcome.rs:64", should="forge_check::outcome")
a("sites an atom is allowed at", status=MD, now="crates/forge-packs/src/model/condition.rs:455", should="forge_packs::model::condition")
a("codes of a tool enforcement switched on in a unit", status=MD)
a("dependencies a manifest text declares", status=MD, now="none", should="forge_model::deps")
a("ecosystems with publishing evidence", status=S, should="forge_model::facts",
  notes="One implementation; its multi record compares it with Globs::is_match (concept 'whether a path matches a file-pattern list', where the difference is recorded). The polarity defect stays a finding here.")
a("files of a role in a unit", status=MD)
# ---- multi without records: judged here by reading the code ----
a("dependencies of a unit", status=MS, now="crates/forge-model/src/deps.rs:146", should="forge_model::deps",
  add=[("crates/forge-app/src/pipeline.rs:299","copy")],
  notes="Check::dependencies (forge-check unit_data.rs:49) and the setup extension request (forge-app pipeline.rs:299) build the same name->version map from ProjectFacts::deps; agree today.")
a("project facts of a level", status=MS, now="crates/forge-model/src/facts.rs:110", should="forge_model::facts (one level loader in forge_app::project)",
  diffs=[], notes="Loaded::facts and Planning::facts both gather over git ls-files with memory; the only difference is the error: AppError::Facts(String) vs HookError::Facts(FactsError) (DR7).")
a("repository files", status=MS, now="crates/forge-model/src/files.rs:56", should="forge_model::files",
  add=[("crates/forge-app/src/project.rs:209","copy")],
  notes="Planning::repo_files and Loaded::facts build RepoFiles the same way (ls-files tracked+untracked, WorkTree reader, memory file); agree today.")
a("project facts not gathered", status=MS, now="crates/forge-model/src/error.rs:7", should="forge_model::error",
  add=[("crates/forge-model/src/error.rs:7","owner")],
  notes="Same failure, two app error variants: AppError::Facts keeps only the text (DR7), HookError::Facts keeps the typed FactsError.")
a("whether a unit depends on a tool's package", status=MD, now="crates/forge-tools/src/unit.rs:59", should="forge_model::facts",
  diffs=[("workspace member pkg/a whose project root (repository root) declares ruff",["crates/forge-app/src/wiring.rs:263 declared: ruff declared in pkg/a (unit + project root, 06.20)","crates/forge-model/src/plan.rs:914 tool_dep: no dependency in pkg/a (unit only), so outside_span never sets a rule aside there"])])
a("dependencies of a unit under names", status=MD, now="crates/forge-model/src/facts.rs:267", should="forge_model::facts",
  add=[("crates/forge-model/src/facts.rs:267","owner"),("crates/forge-model/src/plan.rs:923","copy")],
  diffs=[("ecosystem given as text 'PyPI' (not an EcosystemId)",["crates/forge-model/src/facts.rs:267 depends_on: false, silently","crates/forge-model/src/eval/atoms.rs:135 Judge::named: takes &EcosystemId, cannot be asked"])],
  notes="Copy of 'whether a unit depends on a package' per DepOf (same_as facts.rs:267, plan.rs:923, wiring.rs:263, servers.rs:377, environments.rs:198).")
a("listing and known facts of a unit", status=MS, now="crates/forge-model/src/facts.rs:319", should="forge_model::facts",
  add=[("crates/forge-model/src/facts.rs:319","owner"),("crates/forge-app/src/hook/cache.rs:218","copy"),("crates/forge-app/src/pipeline.rs:316","copy")])
a("every fact of a unit at plan time", status=MS, should="forge_model::facts",
  add=[("crates/forge-check/src/run/unit_data.rs:68","copy"),("crates/forge-app/src/hook/cache.rs:218","copy"),("crates/forge-app/src/pipeline.rs:316","copy")])
a("manifest reader of a run", status=MD, now="crates/forge-model/src/facts.rs:247", should="forge_model::deps",
  add=[("crates/forge-model/src/facts.rs:247","owner")],
  diffs=[("package.json gains packageManager: 'pnpm@9' (pin-shaped entry)",["crates/forge-model/src/facts.rs:247 declared_in: pnpm declared","crates/forge-check/src/manifest.rs:41 Manifests::declared: pnpm absent"])],
  notes="Same reader type as 'dependencies a manifest text declares' (fam/g03 M3).")
a("order of two version texts", status=MD, now="crates/forge-core/src/version.rs:33", should="forge_core::version",
  add=[("crates/forge-core/src/version.rs:33","owner"),("crates/forge-check/src/exec/keys/ops/versions.rs:43","copy")],
  diffs=[("'v1.2' against '1.0'",["crates/forge-core/src/version.rs:160 compare_dotted: Less (v1 reads 0)","crates/forge-core/src/version.rs:33 Version::coerce + Ord: Greater"])])
a("enforcement running the test-edits function", status=MS, now="crates/forge-check/src/functions/mod.rs:56", should="forge_packs::model::items (one predicate on Enforcement)",
  add=[("crates/forge-check/src/functions/mod.rs:56","owner"),("crates/forge-packs/src/load/checks.rs:318","copy")])
a("units and languages whose type service judges files", status=MD, now="crates/forge-model/src/plan.rs:239", should="forge_model::plan",
  add=[("crates/forge-model/src/plan.rs:239","owner"),("crates/forge-model/src/plan.rs:521","delegate")],
  diffs=[("unit whose only rule in effect calls a served operation of a type-service tool (06.155), no typecheck run",["crates/forge-model/src/plan.rs:239 RuleInUnit::type_tools: needs the service (unit listed by Plan::type_units)","crates/forge-app/src/hook/runtime/types.rs:166 asked: no file asks the service (only a typecheck-phase run of the language's tool counts)"])],
  notes="The hook narrows to 09.66's 'project's own type checker' on purpose; nothing in forge-model answers that narrower question, so the hook re-derives it with its own audience re-filter.")
a("written word of a unit kind", status=MS, now="crates/forge-packs/src/model/values.rs:152", should="forge_packs::model::values",
  add=[("crates/forge-packs/src/model/values.rs:152","owner")])
a("whether a planned item binds someone here", status=MS, now="crates/forge-model/src/plan.rs:408", should="forge_model::plan")
a("codes an active pack switches off", status=MS, now="crates/forge-model/src/plan.rs:741", should="forge_model::plan",
  notes="Plan::build collects PlannedToolOff (plan.rs:342, read by the dead Plan::tool_off) while Placer::effect rescans the catalog's tool_off of active packs: two computations of one list, agreeing today.")
a("activation condition of a cross-language service pack", status=MD, now="none", should="pack data (the language packs' when, composed)")
a("environment setup of a package manager vs the manager fact", status=MD, now="none", should="pack data: setups gated on the python.pm fact")
a("where a tool is configured (pack activation condition)", status=MS, now="none", should="pack data: the tool file's config locations, read by the pack's when")
# ---- singles needing a note ----
a("directories that are never units", status=S, now="crates/forge-model/src/files.rs:15", should="forge_model::files",
  kinds={"crates/forge-model/src/files.rs:15":"owner"}, drop_same_as=True,
  notes="The row's same_as sites (hook/cache.rs:372, planning.rs:74, pack/mod.rs:35, project.rs:110, write.rs:114, source.rs:86, tools config/mod.rs:19) join or name the project's .forge directory, a different concept; NEVER_SOURCES has one reader (is_forges_own).")
a("first bracketed list of a text", status=S, now="crates/forge-extensions/src/python/alembic/fk_index.rs:156", should="forge_extensions::python::alembic::fk_index",
  kinds={"crates/forge-app/src/report/sources/mod.rs:70":"local"},
  notes="Canonical merge is wrong: forge-app report/sources/mod.rs:70 `list` renders items as '[a, b]' (output), fk_index first_list parses the first bracketed list out of Python text. Two different questions, no copy.")
a("atoms that decided a verdict", status=S, now="crates/forge-model/src/eval.rs:89",
  kinds={"crates/forge-app/src/report/sources/mod.rs:47":"delegate"})
a("an active rule in one unit", status=S, now="crates/forge-model/src/plan.rs:218",
  kinds={"crates/forge-check/src/run/jobs.rs:302":"local"},
  notes="UnitJobs wraps a &RuleInUnit with forge-check's prepared files, data, codes and gate; it does not re-answer the plan's question.")
a("parent unit", status=S, now="crates/forge-model/src/units.rs:138", kinds={"crates/forge-model/src/units.rs:138":"owner"},
  add=[("crates/forge-app/src/environments.rs:79","delegate"),("crates/forge-app/src/environments.rs:166","delegate")],
  notes="Refuted DEAD (ver/g03 M0/F9): two product callers in forge-app environments.rs.")
a("unit whose directory is a directory", status=S, now="crates/forge-model/src/units.rs:128",
  add=[("crates/forge-model/src/units.rs:133","delegate")])
a("whether a setup is decided off", status=MD, now="crates/forge-model/src/decisions.rs:129", should="forge_model::decisions",
  add=[("crates/forge-model/src/decisions.rs:129","owner"),("crates/forge-app/src/project.rs:240","copy")],
  diffs=[("forge.yaml decides off the pack that owns setup S, not S itself",["crates/forge-model/src/decisions.rs:129 Decisions::binding/entries: S is off (owning pack and ancestors walked)","crates/forge-app/src/project.rs:240 setup_off: S is not off (reads only S's own forge.yaml entry)"])])
# ---- spec-only concepts: code owner located by the spec number the code cites, then read ----
def sp(c,at,note='',status=S,more=()):
    a(c,status=status,now=at,add=[(at,'owner')]+list(more),notes=('Spec statement; implemented at %s. '%at)+note)
sp("activation of a child pack","crates/forge-model/src/activation.rs:156","Activator::by_condition judges the when in the parent's units plus the root (02.10).")
sp("activation of a pack without when","crates/forge-model/src/activation.rs:156","when.is_always() -> Active at the parent's units, Cause::Unconditional (02.11).")
sp("activation of a project rule","crates/forge-model/src/plan.rs:632","Placer::owner_at: a project item is placed everywhere its condition allows (02.27).")
sp("anchored scope glob and outside files","crates/forge-model/src/plan/scope.rs:132","UnitScope::contains, ScopePath::Outside (04.8).")
sp("atom a site does not allow rejected","crates/forge-packs/src/model/condition.rs:455","Site::allows, called by the loader's push (load/cond.rs:175).",more=[("crates/forge-packs/src/load/cond.rs:175","delegate")])
sp("base a role glob is matched against","crates/forge-model/src/roles.rs:96","EffectiveRole::matches anchors unit-relative patterns (03.62).")
sp("closed list of role markers","crates/forge-packs/src/model/support.rs:29","RoleMarker enum (9 variants; ADR 0011 lists 8, see role markers).")
sp("cycle between facts","crates/forge-packs/src/load/eco.rs:160","check_fact_cycles; one of three cycle checks (see 'no part_of cycle among roles').")
sp("deciding entry of an item","crates/forge-model/src/decisions.rs:124","Decisions::entries; same question as concept 'deciding entries of an item'.")
sp("ecosystem files read regardless of activation","crates/forge-packs/src/load/eco.rs:24","Every ecosystem.yaml is loaded into EcoFile whatever the activation (02.39).")
sp("effect of a replacement","crates/forge-model/src/plan.rs:660","Placer::placements with Placer::replace (02.20).",more=[("crates/forge-model/src/plan.rs:688","delegate")])
sp("fact atom value outside the fact's values","crates/forge-packs/src/load/cond.rs:289","fact_atom refuses a value outside Fact::values (03.8).")
sp("fact value from a dependency source","crates/forge-model/src/eval.rs:358","Judge's fact-from-signals evaluation; the Signal model is forge-packs ecosystem.rs:90.")
sp("files a rule without scope judges","crates/forge-model/src/plan/scope.rs:97","UnitScope::compile with no files: every file of the unit (04.5).")
sp("grammar a file parses with","crates/forge-check/src/exec/astgrep.rs:111","The ast-grep rule is compiled for its scope language's grammar (03.40); tested by s03_40.")
sp("machine fact at plan time","crates/forge-model/src/eval.rs:339","Judge::fact answers Unknown for a machine fact at plan time (03.32).")
sp("no pack active at user level","crates/forge-model/src/activation.rs:68","Activation::compute over ProjectFacts::user_level (facts.rs:153): nothing active (02.17).",more=[("crates/forge-model/src/facts.rs:153","delegate")])
sp("non-repository config value of a role","crates/forge-model/src/roles/source.rs:118","repo_path drops a value outside the repository, per the part's `invalid` (03.47).")
sp("off rule binding","crates/forge-model/src/decisions.rs:129","Decisions::binding (07.16).")
sp("one index of file roles per command","crates/forge-model/src/roles/index.rs:62","RoleIndex::build, kept in memory between commands (03.48).")
sp("one whole run shared by nested units","crates/forge-check/src/exec/mod.rs:274","SharedRun (08.67).")
sp("order and cycles of pack conditions naming packs","crates/forge-model/src/activation.rs:174","order(); the cycle is refused at load by forge-packs load/packs.rs:124.",more=[("crates/forge-packs/src/load/packs.rs:124","owner")])
sp("pack entry decides nested items","crates/forge-model/src/decisions.rs:124","Decisions::entries walks the owning pack and its ancestors (07.11).")
sp("per-unit judgement of facts and versions","crates/forge-model/src/deps.rs:101","UnitDeps per unit; versions from the project root's locks (03.22).")
sp("personal entry takes an item","crates/forge-model/src/decisions.rs:64","Binding::audience (07.21).")
sp("personal file never weakens the project","crates/forge-model/src/decisions.rs:129","Decisions::binding reads PersonSays only where forge.yaml leaves the item undecided (07.22).")
sp("personal rule binding","crates/forge-model/src/decisions.rs:64","Binding::audience Person (07.15).")
sp("personal rule in a setup when","crates/forge-model/src/decisions.rs:73","Binding::binds_project (05.68).")
sp("policy activation and decision","crates/forge-model/src/plan.rs:641","Placer::place for policies with Decisions::binding (04.88).")
sp("policy decisions","crates/forge-model/src/decisions.rs:129","Decisions::binding for a policy (07.17).")
sp("project rule binding","crates/forge-model/src/decisions.rs:64","Binding::audience Project (07.14).")
sp("published atom","crates/forge-model/src/facts.rs:356","published(); its polarity defect is a finding of 'ecosystems with publishing evidence'.")
sp("rank ordering and uniqueness of ecosystem entries","crates/forge-packs/src/load/eco.rs:205","ranked() (03.35).")
sp("repo fact stable across times","crates/forge-model/src/facts.rs:302","ProjectFacts::repo_fact computed once per unit (03.33).")
sp("role defined regardless of activation","crates/forge-model/src/roles.rs:150","Roles::compute over every loaded role (03.49).")
sp("roles compose only by part_of","crates/forge-packs/src/load/globs.rs:39","role_files refuses an @role pattern (03.44).")
sp("rule activation by pack and when","crates/forge-model/src/plan.rs:641","Placer::place (04.11).")
sp("rule activation from a plan-time judgement","crates/forge-model/src/plan.rs:641","Placer::place with not_false (03.9).")
sp("rule run per unit","crates/forge-check/src/run/jobs.rs:322","Planned job per rule in unit (08.25).")
sp("rule selection of a check","crates/forge-check/src/run/plan.rs:71","Check::selected (08.4).")
sp("rule skipped by its run atoms","crates/forge-check/src/run/plan.rs:151","The run gate (Gate::Deferred judged at run, plan.rs:597 judge_at_run); 03.10's skip note with the reason tree differs from 04.12 (see 'rule skipped at run time and its skip note').",more=[("crates/forge-model/src/plan.rs:597","delegate")])
sp("run atom at plan time","crates/forge-model/src/eval/atoms.rs:50","Judge::atom answers Unknown (DEFERRED) for run atoms at plan time (03.5).")
sp("scope by file globs and roles","crates/forge-model/src/plan/scope.rs:132","UnitScope::contains over ScopeEntry (04.7).")
sp("scope of scratch files","crates/forge-check/src/run/plan.rs:133","forge-check reads rule.scope.scratch directly (run/plan.rs:81, :133); forge-model UnitScope::scratch (scope.rs:127) is dead.",more=[("crates/forge-check/src/run/plan.rs:81","copy"),("crates/forge-model/src/plan/scope.rs:127","dead")])
sp("scope of unformatted files","crates/forge-model/src/plan.rs:802","leave_formatted (04.132); the spec Formats row omits `unformatted`.")
sp("shape of a condition","crates/forge-packs/src/load/cond.rs:198","node(): a multi-key mapping is an all (03.1).")
sp("strict manifest parse failure","crates/forge-model/src/deps.rs:208","DepReader fails only for a strict source at the root unit, else a FactNote (03.28).")
sp("undecided item","crates/forge-model/src/decisions.rs:129","Decisions::binding default when no entry decides (07.12).")
sp("undeclared directory under a workspace","crates/forge-model/src/units.rs:156","Units::discover keeps only declared members (03.20).")
sp("unknown part_of or cycle rejected","crates/forge-packs/src/load/support.rs:17","compile_roles refuses (03.45); forge-model roles.rs:214 gather walks the compiled graph.",more=[("crates/forge-model/src/roles.rs:214","delegate")])
sp("unreadable version satisfies every range","crates/forge-model/src/deps.rs:50","Dependency::within: Unreadable is in every range (03.26).")
a("inputs that decide a rule", status=NO, now="none", should="no code owner: a principle enforced by INV1/INV2 (rules decided only from deterministic facts)",
  enforce="Structural: rule applicability is decided only by forge-model's Judge over ProjectFacts and Decisions (INV2); a test pinning machine-independence (GAP 'findings of a rule independent of the machine').")
a("inputs that may not decide a rule", status=NO, now="none", should="no code owner: a principle enforced by INV2 (no model, network or session history in forge-model)",
  enforce="Structural: forge-model has no network or session port (ports.rs); keep it so (cargo deny on forge-model's dependencies).")
a("languages of a file", status=NO, now="none", should="forge_packs::model::ecosystem (EcosystemIndex::language_of)",
  notes="Tested by s03_39; no model method answers it (see concept 'language of a file', fam/g03 M36).",
  enforce="One catalog method; CI pattern `.languages.iter()` outside forge-packs.")
a("order of enforcement places", status=NO, now="none", should="pack data (authoring principle 01.30; no code decides it)",
  enforce="An authoring rule for packs, checked in pack review; no engine owner by design (INV1).")
# ---- findings-only concepts ----
a("activation of a nested pack", status=S, now="crates/forge-model/src/activation.rs:120")
a("concurrent rule runs of a phase", status=S, now="crates/forge-check/src/run/steps.rs:103")
a("directory an environment way names", status=MS, now="crates/forge-app/src/environments.rs:221", should="forge_packs::model::ecosystem (way path/holds compiled at load)",
  add=[("crates/forge-app/src/environments.rs:375","copy")])
a("environment that can be activated", status=S, now="crates/forge-app/src/activate.rs:51")
a("file a key atom reads", status=MD, now="crates/forge-model/src/eval/atoms.rs:41", should="forge_model::files",
  add=[("crates/forge-model/src/eval/atoms.rs:187","copy"),("crates/forge-model/src/files.rs:107","delegate")],
  diffs=[("git-ignored local.json present on this machine; pack when {key: {file: local.json, at: debug, equals: true}} vs {files: [local.json]}",["crates/forge-model/src/eval/atoms.rs:187 Judge::key: reads the file from disk through RepoFiles::text (no listing check): holds on this machine only","crates/forge-model/src/eval/atoms.rs:41 first_file (files/content atoms): not a repository file: not found"])])
a("file-pattern list of a files check", status=MD, now="crates/forge-packs/src/load/globs.rs:48", should="forge_packs::load::globs",
  add=[("crates/forge-check/src/exec/files/sets.rs:40","copy")],
  diffs=[("files enforcement pattern 'src/[a' (does not compile)",["crates/forge-packs/src/load/globs.rs:48 (scopes, compiled at load): load issue, forge pack validate reports it","crates/forge-check/src/exec/files/sets.rs:40 (files enforcements, parsed per run): no load issue; every run skips the rule with DoesNotCompile"])])
a("files enforcement in the full report", status=S, now="crates/forge-check/src/exec/files.rs:191")
a("files that are no project API (migrations)", status=MS, now="crates/forge-extensions/src/python/drf_permissions.rs:30", should="pack data (a migrations role handed to the extensions)",
  add=[("crates/forge-extensions/src/python/public_api.rs:36","copy")])
a("findings of a rule independent of the machine", status=S, now="crates/forge-model/src/eval.rs:221")
a("key path of a key atom", status=S, now="crates/forge-core/src/keypath.rs:73", should="forge_core::keypath (parsed once by forge-packs load/cond.rs at load)",
  add=[("crates/forge-packs/src/load/cond.rs:339","local")])
a("loading a level (catalog, configs, decisions, facts, plan)", status=MD, now="none", should="forge_app::project",
  add=[("crates/forge-app/src/project.rs:108","copy"),("crates/forge-app/src/hook/runtime/planning.rs:71","copy")],
  diffs=[("a project with 5 pack load issues",["crates/forge-app/src/project.rs:108 Loaded (forge check): shows 5","crates/forge-app/src/hook/runtime/planning.rs:71 Planning (hook): shows 3"])])
a("module dependency direction in forge-app::(root)", status=NO, now="none", should="forge_app (one module per shared concept, acyclic)")
for _n in ["Binding","Declared","DepVersion","Effect","FormInput","Held","Identity","Locked","Placement","Plan"]:
    a("name `%s` across crates"%_n, status=S, notes="Homonyms: different items sharing a name, not copies of one answer; the NAME smell asks for a rename.")
a("names a related file lacks", status=S, now="crates/forge-check/src/exec/files/related.rs:154")
a("pack-data globs kept as text", status=NO, now="none", should="forge_packs::model (globs compiled at load into a type only the loader makes)")
a("placement less units where a tool misses", status=MS, now="crates/forge-model/src/plan.rs:819",
  add=[("crates/forge-model/src/plan.rs:904","copy")])
a("run's tool download policy", status=MS, now="crates/forge-check/src/policy.rs:300", should="forge_check::policy",
  add=[("crates/forge-app/src/hook/runtime/checks.rs:52","copy"),("crates/forge-app/src/check.rs:93","copy"),("crates/forge-app/src/exec.rs:78","copy"),("crates/forge-app/src/servers.rs:65","copy")],
  notes="Agree today: after-edit runs cache-only/forbidden, turn-end and commands allowed; the NetPolicy is picked inline at each call site instead of read from RunPolicy.downloads.")
A["activation condition of a cross-language service pack"]["status"]=MS
A["activation condition of a cross-language service pack"]["notes"]="Agree today (the top-level when is the union of the language packs' lists, copied verbatim); a driver added to one language pack (e.g. pymongo-arrow) leaves the top-level pack inactive for it."
A["environment setup of a package manager vs the manager fact"]["diffs"]=[("project with both uv.lock and poetry.lock and no pypi environment",["packs/python/uv/ecosystem.yaml python.pm fact: uv (rank 10 beats poetry rank 20)","packs/python/poetry/setups/environment/setup.yaml:7 when: holds, so apply proposes a poetry sync beside the uv sync"])]
A["environment setup of a package manager vs the manager fact"]["finding_input"]="a project with both uv.lock and poetry.lock and no pypi environment: python.pm is uv, yet the uv and the poetry environment setups both hold and apply proposes two syncs"
A["scope of scratch files"]["status"]=MS
A["version range from bounds"]["diffs"]=[("migration or span bounds whose `>=from <to` text VersionRange::parse refuses",["crates/forge-model/src/plan.rs:933 from_on: None, read as 'no span miss' (rule kept)","crates/forge-packs/src/load/migrations.rs:47 range: None, read as 'any version' (migration's when widened to every version)"])]
_role_diff=("setup action asking a role's files in member unit pkg",["crates/forge-app/src/pipeline.rs:308 setup extension request: repository-relative ('pkg/src/x.py')","crates/forge-check/src/run/unit_data.rs:86 check UnitRequest: unit-relative ('src/x.py'), as UnitRequest documents"])
A["files of a role in a unit"]["diffs"]=[("role name 'Tests' (does not parse as a RoleName)",["crates/forge-apply/src/setup/propose.rs:193 role_files: no file, silently","crates/forge-model/src/facts.rs:209 role_files_in: cannot be asked (takes a RoleName)"]),_role_diff]
A["what a job of a unit is handed"]["diffs"]=[("rule placed in a unit with a deferred when that does not hold on this machine",["crates/forge-check/src/run/plan.rs:22 check extension's active_rules: omits it","crates/forge-app/src/pipeline.rs:299 setup extension's active rules: includes it"]),("forge check --rules a, active rule b keeps a lock",["crates/forge-check/src/run/plan.rs:22 active_rules: [a] only, so locks.rs sees the lock as not kept","crates/forge-app/src/pipeline.rs:299 setup request: every active rule"]),_role_diff]
A["unit holding a path"]["diffs"]=[
 ("path 'packages/a' equal to a unit dir",["crates/forge-model/src/units.rs:119 Units::of_path: root","crates/forge-tools/src/launch.rs:172 Launches::unit_of: 'packages/a'","crates/forge-check/src/exec/mod.rs:292 SharedRun::owner: 'packages/a'","crates/forge-model/src/units.rs:133 Units::owning: 'packages/a'"]),
 ("cwd 'pkg/src' below unit 'pkg'",["crates/forge-model/src/units.rs:133 Units::owning, crates/forge-app/src/wiring.rs:232 FactsUnits::at, crates/forge-app/src/exec.rs:81 make: root ''","crates/forge-tools/src/launch.rs:172 Launches::unit_of, crates/forge-app/src/catalogue.rs:46 Here::unit_of_dir: 'pkg' (exec keys the launch at root, lookup uses 'pkg': kept launch never hit)"]),
 ("root-only placement Placed::Units(['']), path 'pkg/x.py' of member unit pkg",["crates/forge-app/src/hook/cache.rs:47 Placed::covers: true (root-only policy applied to pkg calls; root-only test-edits rule gates pkg files)","crates/forge-model/src/units.rs:119 Units::of_path: pkg, not in the placement"]),
 ("Placed::Units(['a']) with nested unit 'a/b', path 'a/b/test_x.py'",["crates/forge-app/src/hook/cache.rs:47 Placed::covers: true","crates/forge-model/src/units.rs:119 Units::of_path: 'a/b'"]),
 ("keys job of the root unit, change deletes 'packages/a/package.json' of member unit packages/a",["crates/forge-check/src/exec/keys/tree.rs:97 Tree::in_unit: counted in the root job","crates/forge-model/src/units.rs:119 Units::of_path: packages/a"])]
A["units of a where"]["diffs"]=[("placement Where::Units({a}) with nested unit 'a/b', path 'a/b/x.py'",["crates/forge-model/src/units.rs:315 Where::contains (unit of_path 'a/b'): not in the where","crates/forge-app/src/hook/cache.rs:47 Placed::covers (flattened dirs): covered"])]
A["whether a unit depends on a package"]["diffs"]=[
 ("workspace member pkg/a whose project root declares ruff",["crates/forge-app/src/wiring.rs:263 declared: ruff declared in pkg/a","crates/forge-app/src/pipeline.rs:268 AppSetupRunner::missing_packages: ruff missing in pkg/a","crates/forge-model/src/plan.rs:914 tool_dep: no dependency, so outside_span never sets the rule aside for pkg/a"]),
 ("ecosystem given as text 'PyPI' (not an EcosystemId)",["crates/forge-model/src/facts.rs:267 depends_on: false, silently","crates/forge-model/src/plan.rs:923 dep_of / crates/forge-model/src/eval/atoms.rs:135 Judge::named: take &EcosystemId, cannot be asked"]),
 ("pypi package 'six' asked in a unit whose npm dependencies hold 'six' and pypi ones do not",["crates/forge-app/src/pipeline.rs:268 missing_packages (any ecosystem of the unit): present","crates/forge-model/src/facts.rs:267 depends_on(pypi, six): false"])]
A["whether a YAML file is a Kubernetes manifest"]["diffs"]=[("Backstage catalog-info.yaml (apiVersion backstage.io/v1alpha1, kind Component) beside a changed deployment.yaml",["crates/forge-extensions/src/kubernetes/manifests.rs:83 is_manifest: a manifest, passed to kube-linter","packs/kubernetes/pack.yaml:2 when: excluded (Backstage kinds)"])]
A["whether a unit publishes a library"]["diffs"]=[
 ("pyproject with name and build-system, no classifiers, CI uploading to PyPI",["crates/forge-model/src/facts.rs:279 ProjectFacts::library (packs/python/ecosystem.yaml:100): library","crates/forge-extensions/src/python/condor.rs:334 library: application (unused public function blocks)"]),
 ("Django site with src/site/manage.py",["crates/forge-model/src/facts.rs:279 (not files **/manage.py): not a library","crates/forge-extensions/src/python/condor.rs:334 (top-level manage.py only): library"])]
A["version coerced from a text"]={**A["version coerced from a text"],"diffs":[
 ("'v2.16'",["crates/forge-packs/src/load/support/versions.rs:15 packs loader: refused","crates/forge-sdk/src/version.rs:22 DepVersion::coerce: 2.16.0"]),
 ("'1.2.3-rc.1'",["crates/forge-sdk/src/version.rs:22 DepVersion::coerce: 1.2.3-rc.1","crates/forge-core/src/version.rs:33 Version::coerce (forge-model locks): 1.2.3"]),
 ("version-at-least want 'v18' against '20.1'",["crates/forge-core/src/version.rs:160 compare_dotted: want reads [0,0,0], rule never fails","crates/forge-core/src/version.rs:33 Version::coerce + Ord: 18.0.0"]),
 ("'22' in satisfies",["crates/forge-check/src/exec/keys/ops/versions.rs:65 full_version: 22.9999.9999","crates/forge-core/src/version.rs:33 Version::coerce: 22.0.0"]),
 ("'2.1 (Claude Code)'",["crates/forge-app/src/apply/ask.rs:23 first_version: None","crates/forge-core/src/version.rs:33 Version::coerce: 2.1.0"])]}
A["lowest version a range admits"]["diffs"]=[
 ("range '*' or '<5'",["crates/forge-check/src/exec/keys/ops/versions.rs:16 lowest: None (no lower bound)","crates/forge-sdk/src/version.rs:30 npm_lowest: Known(0.0.0)","crates/forge-model/src/deps.rs:340 lowest: Known(0.0.0) (a dep '*' reads as version 0.0.0 in facts)"]),
 ("range '>=0.0.0'",["crates/forge-check/src/exec/keys/ops/versions.rs:16 lowest: None although the range names 0.0.0","crates/forge-core/src/version.rs:117 VersionRange::lowest: 0.0.0"])]
A["project facts, decisions and plan of a level"]["diffs"]=[("a project with 5 pack load issues",["crates/forge-app/src/project.rs:108 Loaded (forge check): shows 5","crates/forge-app/src/hook/runtime/planning.rs:71 Planning (hook): shows 3"]),
 ("the same tree planned by a command and by a hook",["crates/forge-app/src/wiring.rs:364 ToolsConfigured: records nothing","crates/forge-app/src/hook/runtime/planning.rs:244 ToolsConfigured: records each asked tool into the session cache fingerprint (09.20)"])]
A["formatter scopes left out of unformatted rules"]["diffs"]=[
 ("phase: format enforcement running a shell action",["crates/forge-model/src/plan.rs:802 leave_formatted: a formatter, its scope left out of `unformatted` rules","crates/forge-apply/src/desired/formatters.rs:40 formatters: not an active formatter for apply's diff"]),
 ("a tool formatting op (formats: true) called from a non-format phase run",["crates/forge-apply/src/desired/formatters.rs:40: an active formatter","crates/forge-model/src/plan.rs:802: not a formatter for 04.132"])]
A["codes of a tool enforcement switched on in a unit"]["diffs"]=[
 ("rule running ruff with tool enforcement codes [E501,F401], an active pack's tool_off {ruff: E501}",["crates/forge-model/src/plan.rs:206 codes_on: [F401]","crates/forge-check/src/exec/action/tool.rs:210 rule_codes: writes E501 and F401 into the reader's codes file"]),
 ("scratch run, scratch rule's tool codes [E1,F2], an active pack's tool_off F2",["crates/forge-model/src/plan.rs:206 codes_on: [E1]","crates/forge-check/src/run/plan.rs:76 scratch_codes: E1 and F2 as candidate codes"]),
 ("ruff not configured in a unit, codes [E501,F401], tool_off E501",["crates/forge-model/src/plan.rs:741 Placer::effect: NotConfigured, returned before the switched-off codes are computed","crates/forge-apply/src/desired/tools.rs:43 layer_entry: writes E501 and F401 into Forge's layer"])]
A["language of a file"]["diffs"]=[("file name two languages' globs match",["crates/forge-check/src/functions/tests.rs:136 TestBlocks::language: the first language by id that has test blocks","crates/forge-model/src/plan/scope.rs:140 UnitScope::contains: the scope's own language only (no 'language of a name' answer)"])]
A["locked version of a dependency"]["diffs"]=[
 ("lock resolving foo at 2.0.0-rc.1, rule dep foo >=2.0.0",["crates/forge-sdk/src/version.rs:22 DepVersion::coerce: 2.0.0-rc.1 (outside >=2.0.0)","crates/forge-model/src/deps.rs:249 resolved (re-coerces the text): 2.0.0, atom holds"]),
 ("package-lock entry 'github:org/foo#abc' (Unknown)",["crates/forge-sdk/src/ecosystem.rs:239 read_lock: entry dropped, the unit falls back to the declaration's lowest (1.0.0 for ^1.0.0)","spec 03.26 / crates/forge-model/src/deps.rs:50: an unreadable version satisfies every range"])]
A["whether a job is due"]["diffs"]=[("full report where a rule's scope holds no file in a unit",["crates/forge-check/src/run/jobs.rs:365 KindJob::due_with (grep): NotDue","crates/forge-check/src/run/jobs.rs:296 keys_job: runs (not due only when a change is judged)"])]
A["whether a name is one of a source's manifests"]["diffs"]=[
 ("source files ['package.json'], name 'sub/package.json' in a unit",["crates/forge-model/src/deps.rs:283 reads_file: true (hook and lock functions read it as a manifest)","crates/forge-model/src/deps.rs:191 DepReader::manifests: never read (no facts from it)"])]
A["whether a path is a file of a marked role"]["diffs"]=[("forge.yaml sets role tests to [spec/**]; the turn edits tests/helpers_test.py, which matches the default glob",["crates/forge-check/src/functions/tests.rs:226 in_tests_role (request roles OR the role's default globs): a test file, unapproved test edit reported","crates/forge-model/src/facts.rs:324 ProjectFacts::is_marked (hook): not a test file, no ask"])]
A["whether an enforcement is in effect in a unit"]["diffs"]=[
 ("format rule whose run is NotInEffect (tool not configured) in unit pkg",["crates/forge-model/src/plan.rs:201 in_effect: false","crates/forge-check/src/run/added.rs:39 format_filters (reads rule.enforce): still reshapes pkg base copies, narrowing added lines"]),
 ("ast-grep rule with needs [django-stubs] in a unit without it",["spec 04.86: not in effect (type service lacks its needs)","crates/forge-model/src/plan.rs:201 in_effect: true (Enforcement::needs never read)"])]
A["whether a path matches a file-pattern list"]["diffs_extra"]=True

A["whether a path matches a file-pattern list"]["diffs"]=[
 ("when_changed ['!gen/**','gen/**'], change gen/x.cfg",["crates/forge-check/src/run/jobs.rs:274 matches_patterns (last match wins): true, job due","crates/forge-model/src/plan/scope.rs:132 UnitScope::contains / crates/forge-core/src/glob.rs:224 Globs::is_match (include and no exclude): false"]),
 ("['src/**','!src/gen/**','src/gen/keep.cfg'], path src/gen/keep.cfg",["crates/forge-check/src/run/jobs.rs:274 matches_patterns: kept","crates/forge-core/src/glob.rs:224 Globs::is_match / UnitScope::contains: dropped"]),
 ("publish.ci ['.github/workflows/*.yml','!.github/workflows/test.yml'], upload line only in test.yml",["crates/forge-model/src/facts.rs:356 published (polarity ignored): ecosystem published","crates/forge-core/src/glob.rs:224 Globs::is_match: test.yml excluded, not published"]),
 ("run in unit pkg with when_changed ['README.md']; the change edits the root README.md",["crates/forge-check/src/run/jobs.rs:274 matches_patterns: strips nothing and matches it as unit-relative, pkg's run due","crates/forge-model/src/eval/atoms.rs:25 first_file / scope matching (unit-anchored): pkg/README.md only, not due"]),
 ("vendored path vendor/x/a.cfg not named literally by the glob '**/*.cfg'",["crates/forge-check/src/run/jobs.rs:274 matches_patterns (no files().reaches): matches","crates/forge-model/src/eval/atoms.rs:25 first_file (with reach): does not match"])]
A["manifest that does not parse"]=dict(status=MD, now="crates/forge-model/src/deps.rs:206", should="forge_model::files (one parse-with-note door over RepoFiles)",
  add=[("crates/forge-model/src/deps.rs:206","owner"),("crates/forge-model/src/eval/atoms.rs:192","copy"),("crates/forge-model/src/roles/source.rs:25","copy"),("crates/forge-model/src/roles/parts.rs:102","copy"),("crates/forge-model/src/units.rs:270","copy")],
  diffs=[("a unit's pyproject.toml with a TOML syntax error",["crates/forge-model/src/deps.rs:206 DepReader: a FactNote (an error for a strict root manifest)","crates/forge-model/src/eval/atoms.rs:192 key atom: KeyFound::Unparsable, shown","crates/forge-model/src/roles/source.rs:25 role config source: silently skipped (next source or default patterns)","crates/forge-model/src/roles/parts.rs:102 nearest-manifest part: silently selects nothing","crates/forge-model/src/units.rs:270 workspace declaration: silently no members"])],
  enforce="One private `parsed(path, format) -> Result<Value, FactNote>` on RepoFiles used by every forge-model reader; the error goes to the facts' notes; CI pattern `.parse(&files.text(` outside crates/forge-model/src/files.rs.")
A["time a condition is judged at"]=dict(status=MS, now="crates/forge-packs/src/model/condition.rs:303", should="forge_packs::model::condition",
  add=[("crates/forge-packs/src/load/eco.rs:54","copy")],
  notes="FactSeen::see (load/eco.rs:54-59) re-decides 'reads the machine' on the wire (env, local_file) beside Atom::time (env, local_file, environment); they agree today only because Site::allows refuses `environment` at Signal sites (condition.rs:462).",
  fix={("DUP","crates/forge-packs/src/load/eco.rs:59"):{"severity":"drift","input":"","what_add":" [Final ledger: downgraded from defect. The stated input (`when: {environment: python}` at a signal) is refused at load by Site::allows (condition.rs:462: Environment not allowed at Site::Signal), so the copies agree today.]"}})
A["whether a pattern enforcement counts deleted files"]=dict(status=MS, now="crates/forge-packs/src/model/items.rs:409", should="forge_packs::model::items",
  add=[("crates/forge-packs/src/model/items.rs:409","owner"),("crates/forge-check/src/run/jobs.rs:141","copy"),("crates/forge-check/src/run/jobs.rs:154","copy")])
A.setdefault("units where a condition holds",{})["new_findings"]=[{"code":"DOC","family":"conditions-plan","at":"crates/forge-model/src/eval.rs:418","others":["crates/forge-model/src/units.rs:297","crates/forge-app/src/hook/cache.rs:47"],
 "what":"PerUnit::holding with spreads=false (a condition with a unit or facts atom) returns Where::Units containing ROOT, which the Where::Units doc (units.rs:297) says happens only when something narrowed an everywhere. The hook's Placed then serialises the root as dir '' and Placed::covers('') is true for every path.",
 "evidence":"eval.rs:418 `if self.spreads { Where::of_units(units) } else { (!units.is_empty()).then_some(Where::Units(units)) }`; cache.rs:47 `dirs.iter().any(|d| d.is_empty() || ...)`",
 "severity":"defect","input":"a policy with `when: {unit: root}` in a repository with member unit pkg: placed Where::Units([ROOT]); the hook's Placed::covers('pkg/x.py') is true, so the root-only policy is applied to calls in pkg",
 "_src":"ver/g03-model:missed0"}]
A["locked version of a dependency"]["new_findings"]=[{"code":"DRIFT","family":"project-facts","at":"crates/forge-sdk/src/version.rs:22","others":["crates/forge-core/src/version.rs:33","crates/forge-ecosystems/src/typescript/mod.rs:87","spec/03-conditions-and-facts.md (03.26)"],
 "what":"DepVersion::coerce falls back to Version::coerce on any text, so a lock or declaration version that is a URL or git reference holding a digit becomes Known(N.0.0) instead of Unknown, against its own doc ('a URL ... unknown') and 03.26 (an unreadable version satisfies every range).",
 "evidence":"version.rs:22-26 `Version::parse(text.trim()).ok().or_else(|| Version::coerce(text)).map_or(DepVersion::Unknown, DepVersion::Known)`; core version.rs:36 coerce starts at the first ASCII digit anywhere in the text",
 "severity":"defect","input":"package-lock entry version \"git+https://github.com/org/foo.git#1a2b3c\" (typescript/mod.rs:87 Locked): coerce reads 1.0.0, so a rule `dep: {name: foo, range: '>=2'}` is false where 03.26 says the unreadable version satisfies it",
 "_src":"ver/g03-model:missed3"}]
A["language of a file"]["should"]="forge_packs::model::ecosystem (EcosystemIndex::language_of over catalog data)"
A["what a job of a unit is handed"]["should"]="forge_model::plan (one UnitRequest builder from plan, unit and rule selection)"
A["whether a run-time condition holds in a unit"]["should"]="forge_model::plan (RuleInUnit::gate_at_run)"
A.setdefault("public surface of forge-model",{})["should"]="forge_model::lib"
A["unit directory"].update(now="crates/forge-model/src/units.rs:60", should="forge_model::units (Unit::dir; one absolute join of root and dir in forge_core::relpath)",
  kinds={"crates/forge-model/src/units.rs:60":"owner","crates/forge-tools/src/unit.rs:53":"local","crates/forge-app/src/wiring.rs:95":"local","crates/forge-check/src/exec/mod.rs:126":"copy","crates/forge-sdk/src/action.rs:323":"copy"},
  enforce="Unit::dir stays the one relative answer; the absolute directory comes from one forge-core relpath join (root, '' -> root without separator) that Exec::unit_dir and UnitRequest::unit_dir both call; CI pattern `root.join(&self.unit)` / `.join(unit)` on a unit dir outside forge-core.",
  diffs=[("root unit ''",["crates/forge-sdk/src/action.rs:323 UnitRequest::unit_dir: '<root>/' (PathBuf::join(\"\") adds a separator)","crates/forge-check/src/exec/mod.rs:126 Exec::unit_dir: '<root>'"])])
