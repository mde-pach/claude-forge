# Manual decisions for the g01-paths-state final ledger.
# Keys: status, owner_now, owner_should, impl_add [(at,kind)], impl_drop [at prefix], diffs [(input,[answers])],
# diffs_drop_all (bool), findings_add [dict], enforce, src_add [..], family
OV = {}
def o(c, **k):
    OV.setdefault(c, {}).update(k)
F = lambda code, at, what, sev='drift', others=(), inp='', ev='', gap=None, src=None: dict(
    code=code, at=at, others=list(others), what=what, severity=sev, input=inp, evidence=ev, gap=gap, _src=src)

# ---------- spec-only concepts: their code owners (found by the spec item cited in code) ----------
T = 'crates/forge-app/src/hook/turn.rs'
for c, it in [('Stop run outcome', '09.74'), ('Stop run that cannot run', '09.75'), ('block count reset', '09.69'),
              ('blocked stop keeps the turn', '09.76'), ('stop on an already failed tree', '09.72'),
              ('stop on an already passed tree', '09.71'), ('stop with unchanged tree', '09.70')]:
    o(c, status='single', owner_now=T + ':363', owner_should='forge_app::hook::turn',
      impl_add=[(T + ':363', 'owner'), ('crates/forge-app/src/hook/decide/stop.rs:10', 'delegate')],
      enforce='Turn::on_stop is the one Stop transition (09.69-09.77); keep it pub(crate) in hook::turn and the stop record fields private to turn.rs so decide/stop.rs cannot settle a stop itself.')
o('Stop without snapshot', status='single', owner_now=T + ':363', owner_should='forge_app::hook::turn',
  impl_add=[(T + ':363', 'owner'), ('crates/forge-check/src/change.rs:77', 'delegate')],
  enforce='on_stop passes no base; forge-check reads None as every uncommitted change. Make that a Base variant (DR4) owned by forge_check::change so None carries no meaning.')
for c, it in [('turn continued by a prompt', '09.34'), ('turn reset on open', '09.37'), ('turn snapshot failure', '09.36'),
              ('turn request size', '09.38')]:
    o(c, status='single', owner_now=T + ':269', owner_should='forge_app::hook::turn',
      impl_add=[(T + ':269', 'owner')] + ([(T + ':264', 'local')] if it == '09.38' else []),
      enforce='Turn::on_person_prompt is the one prompt transition; PromptStep is made only there (private constructor fields).')
o('Stop judges only the repository', status='single', owner_now='crates/forge-check/src/change.rs:326',
  owner_should='forge_check::change', impl_add=[('crates/forge-check/src/change.rs:326', 'owner')],
  enforce='The turn-end change is built only from git status of the repository (Ground::turn_change); keep it pub(crate).')
o('commit during the turn', status='single', owner_now='crates/forge-check/src/change.rs:326',
  owner_should='forge_check::change', impl_add=[('crates/forge-check/src/change.rs:326', 'owner')],
  enforce='Ground::turn_change compares with the turn snapshot tree, so commits made in the turn are in it; one function, pub(crate).')
o('turn-end change', status='single', owner_now='crates/forge-check/src/change.rs:326', owner_should='forge_check::change',
  impl_add=[('crates/forge-check/src/change.rs:326', 'owner'), ('crates/forge-check/src/change.rs:228', 'delegate')],
  enforce='Ground::coverage is the only door to a run\'s change; turn_change stays private to change.rs.')
o('commit change', status='single', owner_now='crates/forge-check/src/change.rs:228', owner_should='forge_check::change',
  impl_add=[('crates/forge-check/src/change.rs:228', 'owner'), ('crates/forge-core/src/world/git.rs:144', 'delegate')],
  enforce='Ground::coverage (Request::Commit arm) over the Git port\'s Diff::Staged; no other crate runs diff --cached.')
o('pull-request change', status='single', owner_now='crates/forge-check/src/change.rs:282', owner_should='forge_check::change',
  impl_add=[('crates/forge-check/src/change.rs:282', 'owner'), ('crates/forge-check/src/error.rs:21', 'local')],
  enforce='Ground::since is the one merge-base change; private to change.rs behind coverage().')
o('Forge, git and Claude directories never sources', status='single', owner_now='crates/forge-model/src/files.rs:19',
  owner_should='forge_model::files', impl_add=[('crates/forge-model/src/files.rs:15', 'owner'), ('crates/forge-model/src/files.rs:19', 'owner')],
  enforce='is_forges_own is the one predicate (see "paths that are Forge\'s, git\'s or Claude Code\'s own"); NEVER_SOURCES stays private.')
o('files never part of a change', status='single', owner_now='crates/forge-check/src/change.rs:214', owner_should='forge_check::change',
  impl_add=[('crates/forge-check/src/change.rs:214', 'owner'), ('crates/forge-model/src/files.rs:19', 'delegate')],
  enforce='Ground::judged is the one filter on a change; it asks forge_model::files::is_forges_own. Keep both the only callers of NEVER_SOURCES.')
o('files never collected', status='single', owner_now='crates/forge-app/src/hook/decide/post.rs:66', owner_should='forge_check::change',
  impl_add=[('crates/forge-app/src/hook/decide/post.rs:66', 'copy'), ('crates/forge-app/src/hook/decide/mod.rs:88', 'delegate'),
            ('crates/forge-model/src/files.rs:19', 'delegate')],
  enforce='The session should ask Ground::judged (forge-check) instead of its own judged(); see "whether a rule judges a path".')
o('attribution of files findings', status='single', owner_now='crates/forge-check/src/exec/mod.rs:147', owner_should='forge_check::exec',
  impl_add=[('crates/forge-check/src/exec/mod.rs:147', 'owner'), ('crates/forge-check/src/exec/files/forbidden.rs:12', 'delegate')],
  enforce='Origins are made only by Exec::self_origin / origin_by_file; Origin constructors pub(crate) in forge-check.')
o('self-attributed candidates', status='single', owner_now='crates/forge-check/src/exec/mod.rs:147', owner_should='forge_check::exec',
  impl_add=[('crates/forge-check/src/exec/mod.rs:147', 'owner')],
  enforce='Exec::self_origin is the only maker of a self-attributed origin.')
o('diagnostic attribution by file', status='single', owner_now='crates/forge-check/src/exec/mod.rs:136', owner_should='forge_check::exec',
  impl_add=[('crates/forge-check/src/exec/mod.rs:136', 'owner')], enforce='Exec::origin_by_file is the only by-file origin.')
o('pattern match attribution', status='single', owner_now='crates/forge-check/src/exec/mod.rs:136', owner_should='forge_check::exec',
  impl_add=[('crates/forge-check/src/exec/mod.rs:136', 'owner'), ('crates/forge-check/src/exec/pattern.rs:167', 'delegate')],
  enforce='Exec::origin_by_file is the only by-file origin.')
o('whole-project origin', status='single', owner_now='crates/forge-check/src/exec/mod.rs:136', owner_should='forge_check::outcome',
  impl_add=[('crates/forge-check/src/exec/mod.rs:136', 'owner'), ('crates/forge-check/src/outcome.rs:28', 'local')],
  enforce='Origin::WholeProject is made only by origin_by_file when the coverage is Whole.')
o('unlocated failure', status='single', owner_now='crates/forge-check/src/outcome.rs:28', owner_should='forge_check::outcome',
  impl_add=[('crates/forge-check/src/outcome.rs:28', 'owner')], enforce='Origin::Unlocated is decided in forge_check::outcome; consumers match the variant, never text.')
o('base run attribution', status='single', owner_now='crates/forge-check/src/policy.rs:128', owner_should='forge_check::policy',
  impl_add=[('crates/forge-check/src/policy.rs:128', 'owner'), ('crates/forge-check/src/run/base.rs:42', 'delegate')],
  enforce='Elsewhere is a RunPolicy cell; run/base.rs reads the cell, never the trigger.')
o('binary file skipped by grep', status='single', owner_now='crates/forge-check/src/exec/mod.rs:380', owner_should='forge_check::exec',
  impl_add=[('crates/forge-check/src/exec/mod.rs:380', 'owner')], enforce='is_binary is the one test (see "whether bytes read as binary").')
o('prose files skipped by grep', status='single', owner_now='crates/forge-check/src/run/jobs.rs:225', owner_should='forge_check::run::jobs',
  impl_add=[('crates/forge-check/src/run/jobs.rs:225', 'owner')], enforce='without_prose private to jobs.rs.')
o('branch base enforcement in turn-end and commit', status='single', owner_now='crates/forge-check/src/policy.rs:141',
  owner_should='forge_check::policy', impl_add=[('crates/forge-check/src/policy.rs:141', 'owner'), ('crates/forge-check/src/change.rs:295', 'delegate')],
  enforce='BranchBase is a RunPolicy cell read once by Check::branch_coverage.')
o('branch base fallback', status='single', owner_now='crates/forge-check/src/change.rs:295', owner_should='forge_check::change',
  impl_add=[('crates/forge-check/src/change.rs:295', 'owner'), ('crates/forge-check/src/run/base.rs:18', 'delegate')],
  enforce='Ground::branch_change returns the reason as a typed variant (DR7), pub(crate).')
o("branch base finding outside the run's change", status='single', owner_now='crates/forge-check/src/run/base.rs:228',
  owner_should='forge_check::run::base', impl_add=[('crates/forge-check/src/run/base.rs:228', 'owner')], enforce='only_the_runs private to run/base.rs.')
o('branch base forbids fix', status='single', owner_now='crates/forge-packs/src/load/checks.rs:290', owner_should='forge_packs::load::checks',
  impl_add=[('crates/forge-packs/src/load/checks.rs:290', 'owner')], enforce='Refused at load (DR1); the Catalog cannot hold a branch-base rule with a fix.')
o('build dist env reachable by wildcards', status='single', owner_now='packs/code/roles/non-sources.yaml:2',
  owner_should='forge_core::glob', impl_add=[('packs/code/roles/non-sources.yaml:2', 'owner'), ('crates/forge-core/src/glob.rs:22', 'delegate')],
  enforce='The engine names no directory (INV4): build/dist are pack role data; Dialect only knows hidden segments.')
o('glob rules at every site', status='single', owner_now='crates/forge-core/src/glob.rs:76', owner_should='forge_core::glob',
  impl_add=[('crates/forge-core/src/glob.rs:76', 'owner'), ('crates/forge-core/src/glob.rs:31', 'owner')],
  enforce='Glob::new(pattern, Dialect) is the only compiler; clippy disallowed-methods on globset/regex outside forge-core::glob.')
o('literal segment reaching hidden path', status='single', owner_now='crates/forge-core/src/glob.rs:22', owner_should='forge_core::glob',
  impl_add=[('crates/forge-core/src/glob.rs:22', 'owner'), ('crates/forge-model/src/files.rs:199', 'delegate')],
  enforce='Hidden::Skipped in Dialect is the one rule; RepoFiles::reaches adds only the vendored rule.')
o('config ratchet', status='single', owner_now='crates/forge-check/src/exec/keys/compare.rs:14', owner_should='forge_check::exec::keys',
  impl_add=[('crates/forge-check/src/exec/keys/compare.rs:14', 'owner')], enforce='Comparisons private to exec::keys.')
o('keys comparison operations', status='single', owner_now='crates/forge-check/src/exec/keys/compare.rs:14', owner_should='forge_check::exec::keys',
  impl_add=[('crates/forge-check/src/exec/keys/compare.rs:14', 'owner')], enforce='Comparisons private to exec::keys.')
o('keys requirement operations', status='single', owner_now='crates/forge-check/src/exec/keys/require.rs:14', owner_should='forge_check::exec::keys',
  impl_add=[('crates/forge-check/src/exec/keys/require.rs:14', 'owner')], enforce='Requirements private to exec::keys.')
o('file set and compare', status='single', owner_now='crates/forge-check/src/exec/files/sets.rs:176', owner_should='forge_check::exec::files',
  impl_add=[('crates/forge-check/src/exec/files/sets.rs:176', 'owner'), ('crates/forge-packs/src/model/files.rs:296', 'local')],
  enforce='Sel::new is the one evaluator of a Selection; pub(super).')
o('forms of a files enforcement', status='single', owner_now='crates/forge-packs/src/model/files.rs:17', owner_should='forge_packs::model::files',
  impl_add=[('crates/forge-packs/src/model/files.rs:17', 'owner')], enforce='One enum of forms, parsed at load.')
o('pair needs', status='single', owner_now='crates/forge-check/src/exec/files/pair.rs:15', owner_should='forge_check::exec::files',
  impl_add=[('crates/forge-check/src/exec/files/pair.rs:15', 'owner')], enforce='pair() pub(super).')
o('immutable files of a change', status='single', owner_now='crates/forge-check/src/exec/files/immutable.rs:9', owner_should='forge_check::exec::files',
  impl_add=[('crates/forge-check/src/exec/files/immutable.rs:9', 'owner')], enforce='immutable() pub(super).')
o('forbidden files of a change', status='single', owner_now='crates/forge-check/src/exec/files/forbidden.rs:12', owner_should='forge_check::exec::files',
  impl_add=[('crates/forge-check/src/exec/files/forbidden.rs:12', 'owner')], enforce='forbidden() pub(super).')
o('ratchet over a change', status='single', owner_now='crates/forge-check/src/exec/pattern.rs:167', owner_should='forge_check::exec::pattern',
  impl_add=[('crates/forge-check/src/exec/pattern.rs:167', 'owner')], enforce='pattern::run pub(crate).')
o('failed Bash call collected', status='single', owner_now='crates/forge-app/src/hook/decide/post.rs:28', owner_should='forge_app::hook::decide::post',
  impl_add=[('crates/forge-app/src/hook/decide/post.rs:28', 'owner')], enforce='changed_files is the only collector.')
o('concurrent hook updates', status='single', owner_now='crates/forge-app/src/hook/store.rs:208', owner_should='forge_app::hook::store',
  impl_add=[('crates/forge-app/src/hook/store.rs:208', 'owner'), ('crates/forge-app/src/hook/event.rs:66', 'local')],
  enforce='SessionStore::update is the only read-modify-write of an item (private write_json).')
o('session store items', status='single', owner_now='crates/forge-app/src/hook/store.rs:71', owner_should='forge_app::hook::store',
  impl_add=[('crates/forge-app/src/hook/store.rs:71', 'owner'), ('crates/forge-app/src/hook/store.rs:97', 'owner')],
  enforce='Item is the closed list of the Formats table; files are named only by Item.')
o('session store permissions and atomic writes', status='single', owner_now='crates/forge-app/src/hook/store.rs:139', owner_should='forge_core::fs',
  impl_add=[('crates/forge-app/src/hook/store.rs:133', 'owner'), ('crates/forge-app/src/hook/store.rs:139', 'owner')],
  enforce='Move private_dir/write_json onto forge_core::fs (Mode::Private, write_atomic); see "private file and directory modes".')
o('snapshot before a shell call', status='single', owner_now='crates/forge-app/src/hook/snapshot.rs:164', owner_should='forge_app::hook::snapshot',
  impl_add=[('crates/forge-app/src/hook/snapshot.rs:164', 'owner'), ('crates/forge-app/src/hook/decide/mod.rs:424', 'local')],
  enforce='BashTrees is the only writer of Bash snapshots; pub(crate).')
o('sweep of snapshots and stores', status='single', owner_now='crates/forge-app/src/hook/runtime/effects.rs:118', owner_should='forge_app::hook::runtime::effects',
  impl_add=[('crates/forge-app/src/hook/runtime/effects.rs:118', 'owner')], enforce='sweep private to effects.rs, performed only as an Effect.')
o('staged content of a commit run', status='single', owner_now='crates/forge-check/src/writes.rs:15', owner_should='forge_check::writes',
  impl_add=[('crates/forge-check/src/writes.rs:15', 'owner'), ('crates/forge-check/src/writes.rs:34', 'owner'), ('crates/forge-check/src/writes.rs:49', 'owner')],
  enforce='Unstaged is the only maker of the patch; patch path through the Git port (see "path inside the git directory").')
o('unresolved imports as machine state', status='single', owner_now='crates/forge-check/src/exec/action/tool.rs:122', owner_should='forge_check::exec::action',
  impl_add=[('crates/forge-check/src/exec/action/tool.rs:122', 'owner')], enforce='drop_uninstalled private to tool.rs.')
o('record complete for remove', status='single', owner_now='crates/forge-apply/src/record.rs:406', owner_should='forge_apply::record',
  impl_add=[('crates/forge-apply/src/record.rs:406', 'owner'), ('crates/forge-app/src/project.rs:67', 'delegate')],
  enforce='Record::read is the only reader remove uses; remove has no code of its own (DR11).')
o('record content', status='single', owner_now='crates/forge-apply/src/record.rs:445', owner_should='forge_apply::record',
  impl_add=[('crates/forge-apply/src/record.rs:445', 'owner')], enforce='Record::render is the only writer of a record\'s text.')
o('unparseable record', status='single', owner_now='crates/forge-apply/src/record.rs:137', owner_should='forge_apply::record',
  impl_add=[('crates/forge-apply/src/record.rs:137', 'owner'), ('crates/forge-app/src/exit.rs:67', 'delegate')],
  enforce='RecordError rendered at the edge only (DR7).')
o('shared record machine independent', status='single', owner_now='crates/forge-apply/src/desired/meta.rs:18', owner_should='forge_apply::desired',
  impl_add=[('crates/forge-apply/src/desired/meta.rs:18', 'owner')], enforce='meta() is the only maker of Meta.')
o('user record paths', status='single', owner_now='crates/forge-apply/src/place.rs:84', owner_should='forge_apply::place',
  impl_add=[('crates/forge-apply/src/place.rs:84', 'owner')], enforce='ArtifactPath::recorded is the only recorded form.')
o('repo id', status='single', owner_now='crates/forge-core/src/world/home.rs:33', owner_should='forge_core::world::home',
  impl_add=[('crates/forge-core/src/world/home.rs:33', 'owner')], enforce='RepoId only from of_physical_path/of_root (private field).')
o('storage of consent and key', status='single', owner_now='crates/forge-capabilities/src/store.rs:75', owner_should='forge_capabilities::store',
  impl_add=[('crates/forge-capabilities/src/store.rs:75', 'owner'), ('crates/forge-core/src/world/home.rs:289', 'delegate')],
  enforce='SelectorStore is the only reader and writer of <state>/user/selector/.')
o('server logs', status='single', owner_now='crates/forge-services/src/server.rs:134', owner_should='forge_services::server',
  impl_add=[('crates/forge-services/src/server.rs:134', 'owner'), ('crates/forge-services/src/server.rs:74', 'owner')],
  enforce='Place::log is the one log path; Log the one writer.')
o('kept answer of an ask way', status='single', owner_now='crates/forge-app/src/environments.rs:279', owner_should='forge_tools::versions',
  impl_add=[('crates/forge-app/src/environments.rs:279', 'owner')],
  enforce='Asks keep their answer in the VersionCache through one keyed API (see "key of a kept answer of a command").')
o('kept index of file roles', status='single', owner_now='crates/forge-model/src/roles/index.rs:121', owner_should='forge_model::roles::index',
  impl_add=[('crates/forge-model/src/roles/index.rs:121', 'owner')], enforce='RoleIndex is the only keeper; memory stores its bytes only.')
o('kept observations of a repository file', status='single', owner_now='crates/forge-model/src/memory.rs:20', owner_should='forge_model::memory',
  impl_add=[('crates/forge-model/src/memory.rs:20', 'owner'), ('crates/forge-model/src/ports.rs:78', 'delegate')],
  enforce='Memory/Identity private to forge-model; see "whether two paths are the same file" for the identity owner.')
o('kept version of an executable', status='single', owner_now='crates/forge-tools/src/versions.rs:61', owner_should='forge_tools::versions',
  impl_add=[('crates/forge-tools/src/versions.rs:61', 'owner')], enforce='VersionCache the only keeper.')
o('repository files of the whole project', status='single', owner_now='crates/forge-model/src/files.rs:28', owner_should='forge_model::files',
  impl_add=[('crates/forge-model/src/files.rs:28', 'owner'), ('crates/forge-core/src/world/git.rs:179', 'delegate')],
  enforce='RepoFiles built once per command; ls_files only through it.')
o('repository path of a finding', status='single', owner_now='crates/forge-tools/src/read/mod.rs:240', owner_should='forge_core::relpath',
  impl_add=[('crates/forge-tools/src/read/mod.rs:240', 'owner')],
  enforce='ReadContext::repo_path should call relpath::relative_to (see "repository path of an absolute path").')
o('run policy table', status='single', owner_now='crates/forge-check/src/policy.rs:186', owner_should='forge_check::policy',
  impl_add=[('crates/forge-check/src/policy.rs:186', 'owner')], enforce='RunPolicy built only by policy::of(trigger); docs generated from it (CI) instead of hand copies.')
o('same findings across triggers', status='single', owner_now='crates/forge-check/src/run.rs:165', owner_should='forge_check::run',
  impl_add=[('crates/forge-check/src/run.rs:165', 'owner')], enforce='One Check::run for every trigger; only RunPolicy differs.')
o('session snapshots and the outside mirror', status='single', owner_now='crates/forge-app/src/hook/snapshot.rs:164',
  owner_should='forge_app::hook::snapshot', impl_add=[('crates/forge-app/src/hook/snapshot.rs:164', 'owner'), ('crates/forge-app/src/hook/store.rs:172', 'owner')],
  enforce='Name them in the ARCHITECTURE Owns row of forge-app; snapshot.rs and store.rs the only writers.')
o('formatted base copies kept with the snapshot', status='no-owner', owner_now='none', owner_should='forge_check::run::added',
  impl_add=[('crates/forge-check/src/run/added.rs:23', 'local')],
  findings_add=[F('GAP', 'spec/08-runs.md:SPEC08.14', "08.14 says formatted base copies are kept with the turn snapshot and dropped when a formatter config is newer; no code keeps them: Check::formatted_lines formats the base copy again on every run (exec::filter::format_copy) and nothing is stored with the turn snapshot or invalidated by config.",
                  others=['crates/forge-check/src/run/added.rs:23', 'crates/forge-check/src/exec/filter.rs:12'],
                  ev="run/added.rs:30 `text = exec::filter::format_copy(exec, job, action, path, &text)?;` (no store); grep 'formatted' in hook/store.rs, snapshot.rs: none")],
  enforce='Either keep formatted copies beside the turn base (SessionStore bases/<id>/formatted) keyed by the formatter config identity, or strike 08.14.')
o('install marker written by packages', status='no-owner', owner_now='none', owner_should='forge_core::world::home',
  impl_add=[('crates/forge-core/src/world/home.rs:304', 'delegate'), ('crates/forge-app/src/self_update.rs:28', 'delegate')],
  findings_add=[F('GAP', 'spec/12-distribution.md:SPEC12.19', "12.19: the npm and PyPI installs should write the install marker the first time their binary runs; nothing writes it (only install.sh writes `method = \"script\"`), so self-update cannot tell an npm/PyPI install from an unknown one.",
                  others=['crates/forge-core/src/world/home.rs:304', 'crates/forge-app/src/self_update.rs:54'],
                  ev="c11-spec item 12.19 verdict code-missing: self_update.rs:54 `match method(&world.home.install_marker())`; install.sh:110 printf 'method = \"script\"'")],
  enforce='The first run of an npm/PyPI-installed binary writes Home::install_marker through one forge-core function.')
o('what deleting a root loses', status='no-owner', owner_now='none', owner_should='forge_core::world::home',
  enforce='A property of the Home layout (12.48): every cache file is re-derivable. Hold it by Home being the only path maker for the cache root.')
o('what the repository holds of Forge', status='no-owner', owner_now='none', owner_should='forge_apply::place',
  enforce='A property (01.24) held by forge-apply being the only writer of files Forge owns (INV6); no per-site code.')
o('excluding paths from git\'s listing', status='single', owner_now='crates/forge-app/src/pack/install.rs:41', owner_should='forge_core::world::git',
  impl_add=[('crates/forge-app/src/pack/install.rs:41', 'owner')],
  enforce='GitRepo::exclude(paths) in forge-core (it knows git_path); forge-app never joins .git/info/exclude.')
o("fields of Forge's own stored files", status='no-owner', owner_now='none', owner_should='forge_core::fs',
  impl_add=[('crates/forge-app/src/hook/cache.rs:153', 'local')],
  enforce='One stored-file reader in forge-core (read_json with deny_unknown/no default on always-written fields); CI pattern forbids #[serde(default)] on state types.')
o('file system reads in a pure layer', status='multi-same', owner_now='none', owner_should='forge_core::fs',
  impl_add=[('crates/forge-model/src/ports.rs:51', 'copy'), ('crates/forge-guard/src/context.rs:25', 'copy')],
  enforce='forge-model and forge-guard take ports implemented in forge-core/forge-app; clippy disallowed-methods std::fs::* in their [lints] (per-crate clippy.toml).')
o('module dependency direction in forge-model', status='no-owner', owner_now='none', owner_should='forge_model',
  impl_add=[('crates/forge-model/src/memory.rs:15', 'local'), ('crates/forge-model/src/eval.rs:20', 'local')],
  enforce='scripts/ci/architecture.py: sibling-module cycle check for forge-model (memory<->ports, eval<->facts).')
o('records of this machine', status='single', owner_now='crates/forge-app/src/remove.rs:40', owner_should='forge_core::world::home',
  impl_add=[('crates/forge-app/src/remove.rs:40', 'owner')],
  findings_add=[F('ERR', 'crates/forge-app/src/remove.rs:42', "remove builds Bases::project(PathBuf::from(\"/\"), ..) for every other machine record, so Record::read also reads /forge.lock at the file-system root as that record's shared record (place.rs:201 self.base.join(SHARED_RECORD)): a stray /forge.lock is read, or refuses the record.",
                  others=['crates/forge-apply/src/place.rs:201'], ev="remove.rs:42 `Bases::project(PathBuf::from(\"/\"), ..)`", src='ver/g01:missed6')],
  enforce='Home::machine_records() lists them; remove reads each through Record::read_machine (no fake base).')
o('related file text without comment lines', status='single', owner_now='crates/forge-check/src/exec/files/related.rs:107',
  owner_should='forge_check::exec::files', impl_add=[('crates/forge-check/src/exec/files/related.rs:107', 'owner'), ('crates/forge-check/src/exec/files/sets.rs:94', 'delegate')],
  enforce='Comments::strip is the one comment stripper.')
o('artifact path shown', status='single', owner_now='crates/forge-apply/src/place.rs:84', owner_should='forge_apply::place',
  impl_add=[('crates/forge-apply/src/place.rs:84', 'owner')], enforce='Display delegates to recorded(); one form.')
o('capability log text', status='single', owner_now='crates/forge-capabilities/src/log.rs:82', owner_should='forge_capabilities::log',
  impl_add=[('crates/forge-capabilities/src/log.rs:82', 'owner')], enforce='The harness reads the file the product writes (test oracle).')
o('change of a call', status='single', owner_now='crates/forge-extensions/src/support/mod.rs:130', owner_should='forge_sdk::action',
  impl_add=[('crates/forge-extensions/src/support/mod.rs:130', 'delegate')], enforce='Coverage lives in forge-sdk; extensions only match it.')
o('text of a file now', status='single', owner_now='crates/forge-check/src/change.rs:147', owner_should='forge_core::fs',
  impl_add=[('crates/forge-check/src/change.rs:147', 'owner')], enforce='See "file text read lossily": one read_text in forge-core.')
o("unit's Python files", status='single', owner_now='crates/forge-extensions/src/python/public_api.rs:270', owner_should='forge_extensions::python',
  impl_add=[('crates/forge-extensions/src/python/public_api.rs:270', 'owner')], enforce='Use the language/role data (pack data) instead of a .py literal.')
o('untracked files', status='single', owner_now='crates/forge-core/src/world/git.rs:179', owner_should='forge_core::world::git',
  impl_add=[('crates/forge-core/src/world/git.rs:179', 'owner'), ('crates/forge-check/src/change.rs:223', 'delegate')],
  enforce='GitRepo::ls_files(Listed::Untracked) the only door.')
o('whether a record lists no artifact', status='single', owner_now='crates/forge-apply/src/record.rs:439', owner_should='forge_apply::record',
  enforce='Dead: delete Record::is_empty (DR16).')
o('file modification time set to the past', status='single', owner_now='crates/forge-tests/src/files.rs:88', owner_should='forge_tests::files',
  enforce='Harness helper; one place.')
o('modification times of every file below a directory', status='single', owner_now='crates/forge-tests/src/files.rs:76', owner_should='forge_tests::files',
  impl_add=[('crates/forge-tests/src/files.rs:76', 'owner')], enforce='Harness helper; one walk (see "every file below a directory").')
o('old test leftovers pruned by age', status='single', owner_now='crates/forge-tests/src/paths.rs:177', owner_should='forge_tests::paths',
  impl_add=[('crates/forge-tests/src/paths.rs:177', 'owner')], enforce='Harness helper.')
o('why a comparison could not be made', status='multi-differ', owner_now='none', owner_should='forge_check::run::base',
  impl_add=[('crates/forge-check/src/run/base.rs:134', 'copy'), ('crates/forge-check/src/run/base.rs:42', 'copy'), ('crates/forge-check/src/base_tree.rs:149', 'local')],
  diffs=[('a base tree that cannot be built', ["crates/forge-check/src/run/base.rs:146 compare_keyed: notes 'all of it counts'", "crates/forge-check/src/run/base.rs:42 compare_with_base (Diagnostics phase): notes 'only those in the changed files count'"])],
  enforce='One BaseFailure enum (DR7) made by Ground::build/branch_change and rendered once.')

# ---------- multi concepts without a family-ledger record ----------
o('JSON state file read and written', status='multi-differ', owner_now='crates/forge-app/src/hook/store.rs:139', owner_should='forge_core::fs',
  impl_add=[('crates/forge-app/src/hook/store.rs:145', 'owner'), ('crates/forge-tools/src/versions.rs:137', 'copy'), ('crates/forge-tools/src/provision.rs:430', 'copy'), ('crates/forge-services/src/start.rs:67', 'copy')],
  diffs=[('a state file truncated by a crash', ['crates/forge-app/src/hook/store.rs:145: HookError::Stored', 'crates/forge-tools/src/versions.rs:77: empty cache', 'crates/forge-tools/src/provision.rs:413: no failures remembered', 'crates/forge-services/src/start.rs:59: never started']),
         ('any state file written', ['crates/forge-app/src/hook/store.rs:139: mode 0600', 'crates/forge-tools/src/versions.rs:137, provision.rs:430, start.rs:67: umask default'])],
  enforce='forge_core::fs::{read_json, write_json}(path, Mode) with a typed error; the four stores call it; CI pattern forbids serde_json::from_slice(&std::fs::read(..)) outside forge-core.')
o("a server's supervision record", status='single', owner_now='crates/forge-services/src/lifecycle.rs:96', owner_should='forge_services::lifecycle',
  impl_drop=['crates/forge-core/src/fs.rs'], enforce='Supervisor fields private; load_record/save_record the only file access, in forge-services::start.')
o('cache key header', status='multi-same', owner_now='none', owner_should='forge_core',
  enforce='One forge_core::cache_key(parts) that prefixes FORGE_VERSION; the four caches build keys through it; CI pattern forbids "forge {}\\n" + FORGE_VERSION elsewhere.')
o('capability log', status='multi-same', owner_now='crates/forge-capabilities/src/log.rs:71', owner_should='forge_capabilities::log',
  enforce='CapabilityLog the only writer; path only from Home::capability_log; the harness copy (state.rs:55) is the test oracle.')
o("change since the branch's start", status='single', owner_now='crates/forge-check/src/change.rs:295', owner_should='forge_check::change',
  enforce='Ground::branch_change pub(crate); reason typed (DR7).')
o('cleanup of run and rule state directories', status='single', owner_now='crates/forge-check/src/scratch.rs:28', owner_should='forge_check::scratch',
  impl_drop=['crates/forge-check/src/run.rs', 'crates/forge-app/src/hook/runtime/effects.rs'],
  impl_add=[('crates/forge-check/src/scratch.rs:28', 'owner')],
  enforce='A sweep of <repo-id>/runs/ (older than a budget) and of rules/<id>/ of inactive rules, owned by forge_check::scratch and run at SessionStart.')
o('concurrent update of a shared state file', status='multi-differ', owner_now='crates/forge-app/src/hook/store.rs:208', owner_should='forge_core::fs',
  diffs=[('two hooks of one session recording a note at once', ['crates/forge-app/src/hook/store.rs:208: session items updated under the session lock, no loss', 'crates/forge-app/src/hook/notes.rs:81: unlocked read-modify-write of hooks.json, one note lost'])],
  enforce='forge_core::fs::update_locked(path, f) (flock + re-read + atomic write); every shared state file goes through it.')
o('config root', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:142', owner_should='forge_core::world::home',
  enforce='Home::config_root only; the harness asks the binary or keeps one oracle.')
o('cross-run answer cache', status='single', owner_now='crates/forge-tools/src/versions.rs:61', owner_should='forge_tools::versions',
  findings_add=[F('ERR', 'crates/forge-tools/src/versions.rs:77', 'load() turns an unreadable or unparsable tool-versions.json into an empty cache with no note, and a poisoned mutex skips the load.', sev='smell', src='ver/g01:missed13')],
  enforce='VersionCache private fields; renamed for what it keeps (NAME).')
o('directory of a test project', status='single', owner_now='crates/forge-core/src/world/home.rs:222', owner_should='forge_core::world::home',
  enforce='Home::test_project_dir takes the manifests key and derives the hash itself (TEST_PROJECT_HASH_LEN moves into Home).')
o('directory removed when its holder ends', status='multi-same', owner_now='crates/forge-check/src/scratch.rs:28', owner_should='forge_core::fs',
  enforce='One forge_core::fs::OwnedDir guard (or tempfile::TempDir); the two Drop impls go.')
o('errors of state reads turned into defaults', status='multi-same', owner_now='none', owner_should='forge_core::fs',
  enforce='read_json returns Result; callers that keep going emit a machine note (DR7); CI pattern forbids read_json(..).unwrap_or_default().')
o('facts directory', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:279', owner_should='forge_core::world::home',
  enforce='Home::facts_dir only; harness copy is the test oracle.')
o('file I/O error at a path', status='multi-differ', owner_now='crates/forge-core/src/fs.rs:11', owner_should='forge_core::fs',
  diffs=[('a failed write of /x/y', ["crates/forge-core/src/fs.rs:11 WriteError: 'cannot write /x/y: <e>'", "crates/forge-app/src/exit.rs:78 AppError::Io: '/x/y: <e>' (no verb)"])],
  enforce='forge_core::fs::{ReadError, WriteError} the only {path, io::Error} types; other crates wrap them with #[from]; CI pattern forbids new `path: PathBuf, source: io::Error` variants.')
o('file content at a revision', status='single', owner_now='crates/forge-core/src/world/git.rs:240', owner_should='forge_core::world::git',
  enforce='GitRepo::show/show_many the only `git show`/cat-file readers.')
o('file unreadable at a path', status='multi-differ', owner_now='none', owner_should='forge_core::fs',
  diffs=[('an unreadable file /x', ["crates/forge-apply/src/actual.rs:12: 'cannot read /x: <e>'", "crates/forge-sdk/src/error.rs:44: 'could not read /x: <e>'"])],
  enforce='forge_core::fs::ReadError, wrapped by the four crates.')
o('files a call changed', status='single', owner_now='crates/forge-app/src/hook/decide/post.rs:28', owner_should='forge_app::hook::decide::post',
  enforce='changed_files asks the Ports (no root.join(f).is_file() in decide, INV7).')
o('git failure', status='single', owner_now='crates/forge-core/src/world/git.rs:16', owner_should='forge_core::world::git',
  findings_add=[F('ERR', 'crates/forge-check/src/error.rs:10', "CheckError::Git prefixes 'git: ' to GitError texts that already name git, so the message stutters.", sev='smell',
                  others=['crates/forge-core/src/world/git.rs:18', 'crates/forge-core/src/world/git.rs:24'],
                  ev='#[error("git: {0}")] Git(#[from] GitError) / #[error("git is not installed")]', gap='G9', src='close/c09-errtypes.ver:missed9')],
  enforce='GitError wrapped with #[error(transparent)] everywhere.')
o('git not installed', status='multi-same', owner_now='crates/forge-core/src/world/git.rs:16', owner_should='forge_core::world::git',
  enforce='AppError wraps GitError (#[from], transparent); NoGit goes.')
o('hook decisions performing state writes', status='multi-same', owner_now='none', owner_should='forge_app::hook::runtime::effects',
  enforce='launch_dirs and snapshot become Effects returned by decide (DR12); Ports trait methods take &self and return values only.')
o('io failure at a path', status='multi-same', owner_now='none', owner_should='forge_core::fs',
  enforce='See "file I/O error at a path".')
o("job's files in scope", status='single', owner_now='crates/forge-check/src/change.rs:162', owner_should='forge_check::change',
  enforce='Coverage::files the one list; Tree::scope delegates.')
o('kept launch and activation state', status='multi-same', owner_now='crates/forge-tools/src/launch.rs:156', owner_should='forge_tools::launch',
  enforce='One kept-per-plan store type in forge-tools (Launches) used by exec and activate; file names from Home.')
o('launcher directory of a tool', status='single', owner_now='crates/forge-core/src/world/home.rs:206', owner_should='forge_core::world::home',
  enforce='Home::launch_dir only.')
o('name glob list', status='multi-same', owner_now='crates/forge-packs/src/model/files.rs:87', owner_should='forge_packs::model::files',
  findings_add=[F('GAP', 'crates/forge-packs/src/model/files.rs:98', "`matching` (spec 04.57: plain globs) accepts an entry starting with '!' and compiles it as a literal-'!' glob that never matches; it should be refused at load. The same holds for when_changed (04.76) whose patterns() (load/globs.rs:48) accepts '!'.",
                  others=['crates/forge-packs/src/model/data.rs:53', 'crates/forge-packs/src/load/globs.rs:48', 'spec/04-rules-and-policies.md:230'],
                  ev='files.rs:98-105 Matching::deserialize compiles every entry with Glob::new', src='ver/g01:missed10')],
  enforce='Matching::deserialize and data::globs share one fn (or data uses Matching); refuse a leading "!" at load.')
o('nearest project directory', status='multi-differ', owner_now='crates/forge-app/src/hook/scope.rs:95', owner_should='forge_core::relpath',
  diffs=[('a work tree of a bare repository used through GIT_DIR/GIT_WORK_TREE (no .git entry), forge.lock at its root', ['crates/forge-app/src/hook/scope.rs:95 nearest (top = Git::toplevel): the work tree root', 'crates/forge-launcher/src/pin.rs:74 find_lock: None (returns only when a .git entry is met), so the pin is ignored'])],
  enforce='The launcher asks the same nearest(dir, {forge.lock}) in forge-core over Git::toplevel.')
o('no cache or state root found', status='multi-differ', owner_now='crates/forge-core/src/world/home.rs:20', owner_should='forge_core::world::home',
  diffs=[('HOME unset, FORGE_HOME=/abs, CLAUDE_CONFIG_DIR unset, claude-forge apply --user', ['crates/forge-core/src/world/home.rs:20 HomeError: the World builds (FORGE_HOME set)', "crates/forge-app/src/project.rs:64 claude_dir: AppError::NoHome 'set HOME or FORGE_HOME' (FORGE_HOME already set)"])],
  enforce='AppError wraps HomeError (#[from]); the Claude dir failure gets its own variant naming CLAUDE_CONFIG_DIR/HOME.')
o('notes file of a level', status='single', owner_now='crates/forge-app/src/hook/notes.rs:45', owner_should='forge_core::world::home',
  findings_add=[F('DRIFT', 'crates/forge-app/src/hook/notes.rs:16', 'ARCHITECTURE gives forge-core the state paths and Home names some state files itself, but the notes file and the tool-versions file are named by consts in their consumers and joined onto a Home directory.',
                  others=['crates/forge-tools/src/versions.rs:18', 'crates/forge-core/src/world/home.rs:235', 'crates/forge-core/src/world/home.rs:260'],
                  ev='notes.rs:16 `const FILE: &str = "hooks.json";` versions.rs:18 `const FILE: &str = "tool-versions.json";`', gap='G6b', src='close/c06-consts.ver:missed4')],
  enforce='Home::notes_file(level) and Home::tool_versions_file(); the consts go.')
o("pack code's view of a directory's files", status='multi-differ', owner_now='crates/forge-sdk/src/files.rs:30', owner_should='forge_sdk::files',
  diffs=[("a relative path with '..' asked of an environment's package directory", ['crates/forge-sdk/src/files.rs:46 FileView: refused (escape check)', 'crates/forge-ecosystems/src/python/reach.rs:16 std::fs: read'])],
  enforce='clippy disallowed-methods std::fs::* in forge-ecosystems and forge-extensions; FileView the only door (INV5).')
o('pair of a file and its companion', status='single', owner_now='crates/forge-check/src/exec/files/pair.rs:177', owner_should='forge_check::exec::files',
  enforce='companion() private to pair.rs; Companion is the parsed declaration.')
o('path of a forge release binary', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:88', owner_should='forge_core::world::home',
  enforce='ToolCacheLayer::forge_binary only; harness copy is the test oracle.')
o('path of a machine input', status='multi-differ', owner_now='crates/forge-app/src/environments.rs:332', owner_should='forge_core::relpath',
  diffs=[("environment input '~' (bare)", ['crates/forge-app/src/environments.rs:332: literal path ~', 'crates/forge-core/src/relpath.rs:33 resolve: the home directory']),
         ('HOME=relative/dir', ['crates/forge-ecosystems/src/docker/socket.rs:44: relative/dir/.docker', 'crates/forge-core/src/world/env.rs:164 home_dir: None'])],
  enforce='machine_path calls relpath::resolve and Home::config_root; per-OS config dir only in forge-core.')
o('pin directory of a tool release', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:78', owner_should='forge_core::world::home',
  enforce='ToolCacheLayer::tool_dir only; tests share one harness helper.')
o('range of added lines', status='single', owner_now='crates/forge-sdk/src/action.rs:132', owner_should='forge_sdk::action',
  enforce='Drop the forge-check alias Lines; use LineRange.')
o('repository root of a directory', status='multi-differ', owner_now='crates/forge-core/src/world/git.rs:115', owner_should='forge_core::world::git',
  impl_add=[('crates/forge-launcher/src/pin.rs:81', 'copy')],
  diffs=[('a directory inside a real repository that holds an empty .git directory (not a repository)', ['crates/forge-core/src/world/git.rs:115 Git::toplevel: the outer repository', 'crates/forge-launcher/src/pin.rs:81: stops at the empty .git'])],
  enforce='The launcher asks Git::toplevel (forge-core); clippy disallowed-methods on Path::exists for ".git".')
o('roles kept in memory', status='single', owner_now='crates/forge-model/src/memory.rs:71', owner_should='forge_model::memory',
  enforce='KeptRoles private to memory.rs.')
o('rule state directory', status='multi-differ', owner_now='crates/forge-check/src/exec/shell.rs:203', owner_should='forge_core::world::home',
  diffs=[("rules 'a' and 'a/b' both with shell actions using {state_dir}", ["crates/forge-check/src/exec/shell.rs:204: <repo-id>/rules/a holds rule a/b's directory <repo-id>/rules/a/b", 'crates/forge-check/src/exec/action/tool.rs:96 call dirs: flatten / to -'])],
  findings_add=[F('DUP', 'crates/forge-check/src/exec/shell.rs:204', "Rule state directories keep the rule id's '/' (exec.rules_state.join(job.rule.id.as_str())), so rule 'a''s {state_dir} <repo-id>/rules/a holds rule 'a/b''s directory <repo-id>/rules/a/b: one rule's state directory contains another rule's state; call directories flatten '/' instead.",
                  sev='defect', others=['crates/forge-check/src/exec/action/tool.rs:96', 'crates/forge-core/src/ids.rs:377'],
                  inp="rules a and a/b both with shell actions using {state_dir}", ev='shell.rs:204 `exec.rules_state.join(job.rule.id.as_str())`', src='ver/g01:missed4')],
  enforce='Home::rule_state_dir(repo, &RuleId) with the injective PathComponent encoding.')
o('selector configuration file', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:294', owner_should='forge_core::world::home',
  enforce='Messages name Home::selector_configuration().file_name(); SHIPPED_NAME goes.')
o('selector directory', status='multi-same', owner_now='crates/forge-core/src/world/home.rs:289', owner_should='forge_core::world::home',
  enforce='Home::selector_dir only; harness copy is the test oracle.')
o('session plan cache', status='multi-same', owner_now='crates/forge-app/src/hook/cache.rs:400', owner_should='forge_app::hook::cache',
  impl_add=[('crates/forge-app/src/exec.rs:67', 'copy')],
  findings_add=[F('DRIFT', 'crates/forge-app/src/hook/runtime/mod.rs:147', "The capability path builds the full Plan with planning.plan() (catalog load, git ls-files, Plan::build) on every hook event a trigger reads, before reading the selector consent, even when the session plan cache is fresh; 09.20 says a hook reads an unchanged plan without planning.",
                  others=['crates/forge-app/src/hook/runtime/mod.rs:491', 'crates/forge-capabilities/data/triggers.yaml:7', 'crates/forge-app/src/hook/runtime/planning.rs:146'],
                  inp='a project with a fresh plan cache and capabilities not consented: each UserPromptSubmit plans', ev='fn capabilities_at(..) { let plan = self.planning.plan()?; ...', gap='G13', src='close/c13-perf.ver:missed1')],
  enforce='PlanCache::read(level) the only reader; exec.rs asks it; capabilities read the cached session plan.')
o('session store location', status='multi-same', owner_now='crates/forge-app/src/hook/store.rs:125', owner_should='forge_app::hook::store',
  enforce='SessionStore methods the only path builders (index_of(id), base_files(id)); CI pattern forbids "{}.index" outside store.rs.')
o('state directory of a level', status='multi-differ', owner_now='crates/forge-core/src/world/home.rs:239', owner_should='forge_core::world::home',
  diffs=[('hooks outside a project record a note; then forge status --user', ['crates/forge-core/src/world/home.rs:239 level_state_dir(None) (hooks): <state>/user/notes/hooks.json', 'crates/forge-app/src/project.rs:70,136 (status/apply --user): <state>/<sha256(~/.claude)>/notes/hooks.json'])],
  enforce='Loaded::load(User) asks Home::level_state_dir(None); RepoId never computed for ~/.claude.')
o('temporary files written into the working tree', status='multi-same', owner_now='crates/forge-check/src/scratch.rs:15', owner_should='forge_check::scratch',
  impl_drop=['crates/forge-check/src/scratch.rs'], impl_add=[('crates/forge-check/src/scratch.rs:15', 'owner')],
  enforce='The audit writes into a run Scratch; nothing writes forge_audit_* into the repository.')
o('text of a file on a side of a change', status='multi-same', owner_now='crates/forge-check/src/exec/keys/tree.rs:54', owner_should='forge_sdk::action',
  enforce='One Side enum and reader on forge-sdk Change (before/now); engine and extensions use it.')
o('turn snapshot', status='single', owner_now='crates/forge-app/src/hook/snapshot.rs:97', owner_should='forge_app::hook::snapshot',
  enforce='write_base the only writer; ARCHITECTURE Owns row updated (DOC).')
o('turn snapshot as a run reads it', status='multi-differ', owner_now='crates/forge-check/src/change.rs:28', owner_should='forge_check::change',
  diffs=[('a file uncommitted at the turn start and too large to copy (09.35)', ['crates/forge-app/src/hook/turn.rs:50 TurnBase: BaseEntry TooLarge (base unknown)', 'crates/forge-check/src/change.rs:28 TurnStart: entry dropped, base read from HEAD'])],
  enforce='One type: forge-check TurnStart with a TooLarge (base unknown) variant; the session stores it as is.')
o('turn transitions', status='single', owner_now='crates/forge-app/src/hook/turn.rs:269', owner_should='forge_app::hook::turn',
  enforce='One Turn::step(event) transition (DR10); with_* mutators become events of it.')
o('uncommitted paths at turn start', status='single', owner_now='crates/forge-app/src/hook/turn.rs:82', owner_should='forge_app::hook::turn',
  impl_drop=['crates/forge-guard/src/context.rs:36'], impl_add=[('crates/forge-guard/src/context.rs:36', 'delegate')],
  enforce='TurnBase::changes the only reader; forge-guard sees it through Surroundings::turn_changes.')
o('unique scratch name in this process', status='multi-differ', owner_now='none', owner_should='forge_core::fs',
  diffs=[('two concurrent checks in one hook process (two threads)', ['crates/forge-app/src/hook/runtime/types.rs:205: both copies/<pid> (same name)', 'crates/forge-check/src/run.rs:169: <pid>-<nanos> (distinct)'])],
  enforce='forge_core::fs::unique_dir/unique_name (tempfile); clippy disallowed-methods std::process::id outside forge-core.')
o('where a file outside the repository is', status='multi-same', owner_now='crates/forge-app/src/hook/runtime/mod.rs:404', owner_should='forge_check',
  enforce='forge-app uses forge_check::Area directly; OutsideArea goes.')
o('where git runs hooks', status='single', owner_now='crates/forge-app/src/pipeline.rs:131', owner_should='forge_core::world::git',
  enforce='GitRepo::git_path("hooks") in forge-core.')
o('whether a file exists', status='multi-same', owner_now='none', owner_should='forge_sdk::files',
  enforce='Each view answers through its port; forge-guard\'s default method goes (INV3).')
o('whether a path matches a glob', status='single', owner_now='crates/forge-core/src/glob.rs:126', owner_should='forge_core::glob',
  enforce='Glob::is_match only.')
o('working directory of a hook call', status='multi-differ', owner_now='crates/forge-app/src/host/wire.rs:223', owner_should='forge_app::host::wire',
  diffs=[('a status line input whose workspace.current_dir and cwd differ', ['crates/forge-app/src/host/wire.rs:223: cwd', 'crates/forge-app/src/hook/statusline.rs:17: workspace.current_dir'])],
  enforce='The status line parses its input in host::wire (INV7).')
o('working tree read through git', status='single', owner_now='crates/forge-app/src/hook/snapshot.rs:203', owner_should='forge_app::hook::snapshot',
  enforce='BashTrees::tree takes Fresh (DR4).')
o('writing the memory', status='single', owner_now='crates/forge-model/src/memory.rs:192', owner_should='forge_model::memory',
  enforce='Memory write returned as an effect (no Drop write).')

# ---------- family-ledger concepts: corrections ----------
o('whether a directory holds an entry', status='single', owner_now='crates/forge-app/src/environments.rs:371', owner_should='forge_app::environments',
  impl_drop=['crates/forge-app/src/activate.rs:51', 'crates/forge-sdk/src/files.rs'], impl_add=[('crates/forge-sdk/src/files.rs:10', 'local')], diffs_drop_all=True,
  enforce='holds_entry private to environments.rs; activate.holds is a file by spec (03.71), a different question (refuted merge M64).')
o('sha256 checksum', impl_drop=['crates/forge-packs/src/model/tool_provision.rs:20', 'crates/forge-sdk/src/lsp.rs:288'],
  impl_add=[('crates/forge-packs/src/model/tool_provision.rs:20', 'delegate')], status='multi-differ',
  owner_now='crates/forge-core/src/hash.rs:29', owner_should='forge_core::hash',
  enforce='Sha256Hex the only hex/sha256 type (private field, parse/of_bytes); record.rs is_hash goes; clippy disallowed-types sha2::Sha256 outside forge-core::hash.')
o('lines changed between two texts', status='multi-differ', impl_add=[('crates/forge-app/src/report/unified.rs:10', 'copy')],
  diffs=[('two texts with repeated lines where the Histogram and Myers diffs place hunks differently', ['crates/forge-core/src/lines.rs:10: Myers (the 08.12 diff)', 'crates/forge-app/src/report/unified.rs:10: Histogram (the report diff)'])],
  findings_add=[F('DUP', 'crates/forge-app/src/report/unified.rs:10', "forge-app computes its own line diff with Diff::compute(Algorithm::Histogram) while forge-core lines.rs:10 (08.12, 'the one diff that says which lines a change added or removed') uses Algorithm::Myers; forge-app depends on imara-diff itself.",
                  others=['crates/forge-core/src/lines.rs:10'], ev='unified.rs:10 `Diff::compute(Algorithm::Histogram, &input)`; lines.rs:12 `Diff::compute(Algorithm::Myers, &input)`', src='ver/g12:missed0')],
  owner_should='forge_core::lines', enforce='forge_core::lines the only imara-diff user (Cargo: only forge-core depends on imara-diff; CI checks manifests).')
o('lock file opened for a lock', status='multi-differ',
  impl_add=[('crates/forge-tools/src/provision.rs:423', 'copy')],
  diffs=[('two concurrent forge pack test processes needing the same manifests', ['crates/forge-core/src/release.rs:41 lock_file: cross-process flock', 'crates/forge-app/src/pack/install.rs:131: in-process Mutex only; one process removes test-projects/<hash> while the other installs into it'])],
  findings_add=[F('DUP', 'crates/forge-tools/src/provision.rs:423', "A fourth lock-file opener: File::create(dir.join(\".failures.lock\")) truncates, unlike release::lock_file / services lock.rs / hook store.rs (truncate(false)); the lock path <repo-id>/tools/.failures.lock is not in Home nor in spec 12 Formats.",
                  others=['crates/forge-core/src/release.rs:41', 'crates/forge-services/src/lock.rs:23', 'crates/forge-app/src/hook/store.rs:185'], ev='provision.rs:423 `File::create(dir.join(".failures.lock"))`', src='ver/g01:missed1;close/c12-conc.ver:missed1')],
  owner_should='forge_core::fs', enforce='forge_core::fs::lock_file(path) (moved from release) the only opener; clippy disallowed-methods fs2/rustix flock outside forge-core.')
o('name used as a path component',
  impl_add=[('crates/forge-extensions/src/kubernetes/helm/lint.rs:79', 'copy'), ('crates/forge-tests/src/pack_test.rs:132', 'test')],
  findings_add=[F('DUP', 'crates/forge-extensions/src/kubernetes/helm/lint.rs:79', "Another encoder of a path into one name: chart.replace('/', \"_\") with '_' where the other encoders use '-'; forge-tests pack_test.rs:132 percent-encodes item ids ('%2F'), a third scheme.",
                  others=['crates/forge-tests/src/pack_test.rs:132', 'crates/forge-check/src/exec/action/tool.rs:96', 'crates/forge-core/src/ids.rs:377'], ev="lint.rs:79 `chart.replace('/', \"_\")`", src='ver/g01:missed2')])
o('cache and state roots', findings_add=[F('DOC', 'spec/12-distribution.md:207', "spec 12 State root table (lines 207-227) has no row for <repo-id>/launch.json (written by forge-app exec.rs:44) nor for <repo-id>/memory's aside .memory.<pid> (forge-model ports.rs:111).",
                  others=['crates/forge-app/src/exec.rs:44', 'crates/forge-model/src/ports.rs:111'], src='ver/g01:missed5')])
o('repository files a glob reaches', diffs=[("a glob ending in '/' (spec 03 Formats: matches a directory holding the file)", ['crates/forge-model/src/files.rs:213 RepoFiles::hits: matches (matches_dir_of)', 'crates/forge-model/src/roles/parts.rs:81 glob_files: no match (is_match && reaches)'])],
  findings_add=[F('DUP', 'crates/forge-model/src/roles/parts.rs:81', "parts.rs matches glob.is_match(f) && files.reaches(entry, f), while RepoFiles::hits uses glob.matches_dir_of(rel): a glob ending in '/' matches in hits and not in parts' glob_files.",
                  others=['crates/forge-model/src/files.rs:213'], sev='defect', inp="a role source-file glob 'pkg/' (directory form) over pkg/a.py: hits -> pkg/a.py, parts::glob_files -> nothing",
                  ev='parts.rs:81 `glob.is_match(f) && files.reaches(entry, f)`; files.rs:213-216 `glob.matches_dir_of(rel)`', src='ver/g01:missed7')])
o('path of a file URI', findings_add=[F('DUP', 'crates/forge-core/src/file_uri.rs:13', "uri() encodes real.to_string_lossy(), so a non-UTF-8 path becomes U+FFFD in its URI, while path_of decodes bytes: the owner's encoder and decoder do not round-trip, beside the modules.rs copy.",
                  others=['crates/forge-core/src/file_uri.rs:19', 'crates/forge-ecosystems/src/python/modules.rs:61'], sev='defect', inp="path /r/a\\xff.py: uri -> file:///r/a%EF%BF%BD.py; path_of(that) -> /r/a\\u{fffd}.py, not the file",
                  ev='file_uri.rs:13-15 `real.to_string_lossy()`', src='ver/g01:missed8')],
  diffs=[("non-UTF-8 path /r/a\\xff.py round-tripped", ['crates/forge-core/src/file_uri.rs:13 uri: U+FFFD encoded', 'crates/forge-core/src/file_uri.rs:19 path_of: decodes bytes'])])
o('base tree copy', status='multi-differ',
  diffs=[('import-linter whose package imports a module generated into a git-ignored file, or one under an excluded role', ['crates/forge-check/src/base_tree.rs:149 Ground::build: has it (places ignored files and environments and every unit\'s files)', 'crates/forge-extensions/src/python/whole.rs:105 and openapi/specs.rs:142: does not (writes only the unit\'s listed files plus deleted ones)'])],
  findings_add=[F('DUP', 'crates/forge-extensions/src/python/whole.rs:105', "The extension base tree writes only the unit's listed files (excluded files left out) plus deleted ones; the engine's Ground::build also places ignored files and environments and every unit's files.",
                  others=['crates/forge-check/src/base_tree.rs:149', 'crates/forge-extensions/src/openapi/specs.rs:142'], sev='defect',
                  inp='import-linter whose package imports a module generated into a git-ignored file: the engine base tree has it, the extension\'s does not',
                  ev='whole.rs:105-121 writes `files` via call.before; base_tree.rs:149-200 place_ignored', src='ver/g01:missed9')])
o('repository path of an absolute path',
  findings_add=[F('DUP', 'crates/forge-app/src/exec.rs:51', "exec.rs turns a cwd outside the repository (possible because project.rs:43 picks CLAUDE_PROJECT_DIR before the cwd) into rel '' and so the root unit's launch, where relative_to answers None.",
                  others=['crates/forge-core/src/relpath.rs:7', 'crates/forge-app/src/project.rs:43'], ev='exec.rs:51 `cwd.strip_prefix(&root).unwrap_or_default()`', src='ver/g01:missed11')])
o('directory of a relative path')  # F73 downgraded by the builder

# M9 split
AT_OR_UNDER = ['crates/forge-app/src/hook/cache.rs:47', 'crates/forge-app/src/hook/cache.rs:50', 'crates/forge-apply/src/place.rs:74', 'crates/forge-apply/src/place.rs:75',
               'crates/forge-guard/src/decider/discard.rs:56', 'crates/forge-tools/src/launch.rs:175', 'crates/forge-check/src/exec/mod.rs:293', 'crates/forge-tools/src/served.rs:153',
               'crates/forge-extensions/src/python/condor.rs:212', 'crates/forge-extensions/src/support/mod.rs:190']
BELOW = ['crates/forge-check/src/run/steps.rs:153', 'crates/forge-apply/src/setup/propose.rs:324', 'crates/forge-model/src/units.rs:122', 'crates/forge-model/src/units.rs:192',
         'crates/forge-model/src/facts.rs:344', 'crates/forge-model/src/roles/parts.rs:109', 'crates/forge-check/src/exec/keys/tree.rs:97']
o('whether a path is at or under a directory', status='multi-differ', owner_now='none', owner_should='forge_core::relpath',
  impl_drop=BELOW, diffs_drop_all=True,
  diffs=[('dir "" and path "a"', ['crates/forge-app/src/hook/cache.rs:50, crates/forge-guard/src/decider/discard.rs:56, crates/forge-tools/src/served.rs:153, crates/forge-tools/src/launch.rs:175, crates/forge-check/src/exec/mod.rs:293: true', 'crates/forge-apply/src/place.rs:74 is_under: false', 'crates/forge-extensions/src/python/condor.rs:212, support/mod.rs:190: false (skipped)']),
         ('path equal to dir ("pkg", "pkg")', ['place.rs:74, cache.rs:50, discard.rs:56, launch.rs:175, exec/mod.rs:293: true', 'crates/forge-tools/src/served.rs:153: false (folder itself excluded; not reachable today: folders vs files)'])],
  src_add=['ver/g01:missed12 (M9 split)'],
  enforce='forge_core::relpath::within(dir, path) -> Same | Below | Outside with "" the repository; copies call it; CI pattern forbids starts_with(&format!("{}/", ..)) outside relpath.')
NEW_BELOW = 'whether a path is strictly below a directory'
o(NEW_BELOW, status='multi-same', owner_now='none', owner_should='forge_core::relpath', family='paths-files',
  definition='whether a path lies strictly below a directory (not the directory itself): units under a unit, a member below a selected one',
  impl_add=[(a, 'copy') for a in BELOW], src_add=['ver/g01:missed12 (M9 split)', 'fam/g01:M9'],
  enforce='forge_core::relpath::within(dir, path) == Below; the seven copies call it.')

o('pinned release unpack and lock', status='single', owner_now='crates/forge-core/src/release.rs:51', owner_should='forge_core::release',
  impl_add=[('crates/forge-core/src/release.rs:51', 'owner'), ('crates/forge-core/src/release.rs:41', 'owner')],
  enforce='release::fetch the only unpacker of a pinned release, under release::lock_file; ToolCacheLayer names the lock (see "lock of a release").')
o('git commands outside the Git port', status='no-owner', owner_now='none', owner_should='forge_core::world::git',
  impl_add=[('crates/forge-check/src/exec/files.rs:155', 'local'), ('crates/forge-check/src/exec/files.rs:160', 'local')],
  enforce='GitRepo gains check_ignore and check_attr operations; GitRepo::run becomes pub(crate) to forge-core; CI pattern forbids .run(&["...", in other crates.')
