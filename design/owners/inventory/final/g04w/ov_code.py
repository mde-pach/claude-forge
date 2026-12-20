OV={}
def ov(c,**k): OV.setdefault(c,{}).update(k)
F=lambda **k:k
ov("an operation's resolved command line", impl_set={'crates/forge-core/src/world/proc.rs:152':'owner'},
   differences=[{'input':'a reader with `copies` (the run goes from the copies directory)','answers':["shell {op:} line (shell.rs:210 op_line, shell::join of argv+words): names the original command line, no copies or overlay","run message (once.rs:69 invocation().display()): the invocation actually run, from the copies directory"]}],
   status='multi-differ', sources=['fam/g04:M35 difference re-read (it was filed under "same quoting today")'])
ov("audit status of a rule in a unit", impl_set={'crates/forge-tools/src/audit.rs:63':'local','crates/forge-tools/src/audit.rs:113':'owner'}, owner_now='crates/forge-tools/src/audit.rs:113', status='single',
   impl_drop=['crates/forge-core/src/failure.rs:11'])
ov("call directory of an operation", impl_set={'crates/forge-check/src/exec/action/tool.rs:95':'owner'}, owner_now='crates/forge-check/src/exec/action/tool.rs:95',
   owner_should='forge_check::exec::action::tool (call_dir), the name built from typed ids with an injective encoding')
ov("column of a finding relayed by pack code",
   impl_set={'crates/forge-core/src/output.rs:26':'owner','crates/forge-tools/src/read/mod.rs:140':'delegate','crates/forge-sdk/src/tools.rs:91':'local','crates/forge-sdk/src/action.rs:429':'copy','crates/forge-extensions/src/support/mod.rs:226':'copy'},
   same_as={'crates/forge-sdk/src/action.rs:429':['crates/forge-core/src/output.rs:26'],'crates/forge-extensions/src/support/mod.rs:226':['crates/forge-core/src/output.rs:26']},
   owner_now='crates/forge-core/src/output.rs:26', status='multi-differ', owner_should='forge_core::output (Position) carried unchanged through forge_sdk::action::Location',
   differences=[{'input':'a kubeconform/openapi finding read by a tool reader with a column, relayed by an extension','answers':['tools reader (read/mod.rs:140 Hit::finding): Position{line, column}','SDK Candidate Location::Line{file,line} (action.rs:429) via Call::at_line (support/mod.rs:226): the column is dropped']}],
   enforce='forge_sdk::action::Location::Line holds forge_core::output::Position (one type); Call::at_line takes a Position')
ov("config files of a tool",
   impl_set={'crates/forge-extensions/src/openapi/specs.rs:28':'copy','packs/openapi/tools/spectral.yaml:33':'owner','packs/openapi/tools/redocly.yaml:34':'owner','packs/openapi/rules/config-ratchet.yaml:6':'copy'},
   same_as={'crates/forge-extensions/src/openapi/specs.rs:28':['packs/openapi/tools/spectral.yaml:33','packs/openapi/tools/redocly.yaml:34'],'packs/openapi/rules/config-ratchet.yaml:6':['packs/openapi/tools/redocly.yaml:34']},
   owner_now='none', status='multi-differ', owner_should='forge_packs::model (the tool file config places, 06.56), read by pack code through forge_sdk',
   differences=[{'input':'a project whose only Spectral ruleset is .spectral.js','answers':['spectral.yaml expose.when: Spectral exposed as the linter','openapi specs.rs:28 list: no ruleset found, runs `redocly lint` with recommended rules']},
                {'input':'a project with .redocly.yaml','answers':['config-ratchet.yaml: counts it','specs.rs: knows redocly.yaml only']}],
   enforce='the extension asks the tool file\'s config places through the SDK (no list in Rust); a pack-data check (scripts/ci) refusing config-file lists in rules that a tool file declares')
ov("earlier on-disk layouts and older state files",
   impl_set={'crates/forge-tools/src/provision/path.rs:34':'dead','crates/forge-app/src/hook/turn.rs:125':'dead','crates/forge-app/src/hook/turn.rs:141':'dead','crates/forge-app/src/hook/turn.rs:144':'dead','crates/forge-services/src/lifecycle.rs:100':'dead','crates/forge-services/src/lifecycle.rs:105':'dead'},
   keep_no_owner=True, owner_now='none', status='no-owner', owner_should='nothing: INV8 and ADR 0003 forbid this code',
   enforce='delete; CI pattern check for "earlier layout" and #[serde(default)] on fields of state Forge always writes')
ov("environment root shown from the repository",
   impl_set={'crates/forge-app/src/activate.rs:56':'copy','crates/forge-tools/src/unit.rs:40':'owner'}, same_as={'crates/forge-app/src/activate.rs:56':['crates/forge-tools/src/unit.rs:40']},
   owner_now='crates/forge-tools/src/unit.rs:40', status='multi-differ', owner_should='forge_tools::unit (EnvironmentRecord::place, with a form without the launch suffix)',
   differences=[{'input':'an environment entered through a manager launch (record with launch)','answers':['EnvironmentRecord::place: root plus the launch suffix','activate.rs:56: root relative to the repository, no suffix (activation rightly omits it)']}])
ov("failure of a library function", keep_no_owner=True, owner_now='none', status='no-owner',
   impl_set={'crates/forge-app/src/catalogue.rs:67':'local','crates/forge-apply/src/desired/mod.rs:74':'local','crates/forge-capabilities/src/triggers.rs:47':'local','crates/forge-check/src/base_tree.rs:149':'local','crates/forge-core/src/keypath.rs:73':'local','crates/forge-packs/src/catalog.rs:133':'local','crates/forge-sdk/src/registry.rs:289':'local','crates/forge-services/src/rpc.rs:164':'local','crates/forge-tools/src/ops.rs:160':'local'},
   owner_should='one thiserror enum per library crate (<crate>::error), DR16; prose only at the edge (forge-app render / forge-cli)',
   enforce='clippy: a CI pattern check refusing `-> Result<.*, String>` in library crates (scripts/ci/architecture.py)')
ov("fields made the repository's",
   impl_set={'crates/forge-check/src/exec/mod.rs:188':'owner','crates/forge-check/src/functions/tests.rs:243':'copy','crates/forge-tools/src/read/lines.rs:94':'delegate'},
   same_as={'crates/forge-check/src/functions/tests.rs:243':['crates/forge-check/src/exec/mod.rs:188']},
   owner_now='crates/forge-check/src/exec/mod.rs:188', status='multi-differ', owner_should='forge_check::exec (UnitData::repo_path); test_edits calls it',
   differences=[{'input':'an absolute path with unit `pkg`','answers':['UnitData::repo_path (exec/mod.rs:188): the path unchanged','test_edits closure (functions/tests.rs:243): `pkg//abs/...` (never given an absolute path today)']}])
ov("first executable on PATH", impl_set={'crates/forge-tools/src/resolve.rs:436':'delegate','crates/forge-app/src/wiring.rs:300':'copy','crates/forge-tests/tests/forge/s10_apply/entries.rs:292':'copy'},
   same_as={'crates/forge-app/src/wiring.rs:300':['crates/forge-app/src/exec.rs:112'],'crates/forge-tests/tests/forge/s10_apply/entries.rs:292':['crates/forge-core/src/world/env.rs:128']},
   sources=['ver/g04:missed1 (ask.rs copy, now at ask.rs:40)'])
ov("installed version of a package", drop_diffs=['manifest version `v1.2.3`'],
   add_diffs=[{'input':'manifest version `1.2.3-rc.1`','answers':['wiring.rs:122 (Version::parse): 1.2.3-rc.1','servers.rs:372 (Version::coerce): 1.2.3 (pre-release dropped)']}],
   sources=['ver/g04:V147 refuted the `v1.2.3` difference','ver/g04:missed3'])
ov("launcher script running a tool's argv",
   differences=[{'input':'argv word `ruff`','answers':["forge-app exec.rs:92: writes `'ruff'` (always quoted)","forge-check shell.rs:243 and provision.rs:591: write `ruff` (quoted as needed)"]},
     {'input':'write interrupted (kill during the write)','answers':['forge-app: atomic write leaves the old script','forge-check scratch launcher: fs::write leaves a truncated script that a later exec runs','provision: truncated script never used (install incomplete without the marker)']},
     {'input':'two parallel jobs of one step (different rules, same unit and tool) in one run','answers':['forge-check tool_path rewrites <scratch>/bin/<unit>/<tool> while another job execs it (ETXTBSY or truncated script)','forge-app: one writer, compare-then-atomic-write']}],
   patch_findings={'DUP@crates/forge-check/src/exec/shell.rs:243':{'input':'two parallel jobs of one step (two rules running ruff in one unit) both write <scratch>/bin/<unit>/ruff with fs::write while the other execs it: ETXTBSY or a truncated script runs (runs never share a scratch directory, 08.63, so the race is within one run)'}},
   sources=['ver/g04:V151','ver/g04:V152','ver/g04:V156','ver/g04:missed8'])
ov("lifecycle of an install", impl_set={'crates/forge-launcher/src/download.rs:103':'copy'})
ov("named groups of a regex match", impl_set={'crates/forge-check/src/exec/action/once.rs:173':'copy'}, same_as={'crates/forge-check/src/exec/action/once.rs:173':['crates/forge-tools/src/read/lines.rs:23']},
   sources=['ver/g04:missed6','ver/g04:V155 unsure: two questions (named groups; field with empty default)'])
ov("personal layers directory", impl_set={'crates/forge-tools/src/config/mod.rs:21':'owner','crates/forge-app/src/hook/runtime/mod.rs:214':'delegate','crates/forge-app/src/hook/decide/mod.rs:102':'glue','crates/forge-app/src/hook/decide/mod.rs:300':'local'},
   owner_now='crates/forge-tools/src/config/mod.rs:21', status='single')
ov("placeholders an operation template may name", impl_drop=['crates/forge-check/src/exec/shell.rs:179'],
   add_findings=[dict(code='DUP',at='crates/forge-check/src/exec/action/tool.rs:72',others=['crates/forge-check/src/exec/action/tool.rs:36','crates/forge-check/src/exec/action/once.rs:49'],
      what="`{dir}` has two meanings in one tool run: tool.rs:36 sets it to the absolute unit directory, and for `each: dir` readers tool.rs:72 replaces it with the unit-relative subdirectory while once.rs:49 runs from that subdirectory.",
      evidence="placeholders.extend(extra...) (tool.rs:72) over dir = unit directory (tool.rs:36)", severity='defect',
      input="an `each: dir` reader whose template names `{dir}` (e.g. [\"--root\", \"{dir}\"]) on files under pkg/sub: the tool runs from <unit>/pkg/sub with `--root pkg/sub`, which resolves to <unit>/pkg/sub/pkg/sub", src='ver/g04:missed4', gap='G2')],
   sources=['ver/g04:V149 (shell.rs:179 is another vocabulary, dropped)','ver/g04:missed4'])
ov("process run failure", impl_set={'crates/forge-app/src/hook/error.rs:30':'delegate','crates/forge-core/src/world/git.rs:35':'delegate','crates/forge-services/src/error.rs:57':'delegate'}, owner_now='crates/forge-core/src/world/proc.rs:22')
ov("pins installed for tools", impl_set={'crates/forge-app/src/apply/mod.rs:202':'delegate'}, owner_now='crates/forge-tools/src/provision.rs:635')
ov("regex compiled once", impl_set={'crates/forge-extensions/src/support/mod.rs:24':'owner','crates/forge-ecosystems/src/python/mod.rs:49':'copy','crates/forge-ecosystems/src/python/requirements.rs:13':'copy','crates/forge-ecosystems/src/typescript/mod.rs:73':'copy','crates/forge-check/src/exec/shell.rs:117':'copy','crates/forge-check/src/exec/shell.rs:108':'copy','crates/forge-tools/src/output.rs:9':'copy','crates/forge-tools/src/versions.rs:151':'copy','crates/forge-tools/src/read/diagnostics.rs:14':'copy'},
   impl_drop=['LazyLock<Regex>'], owner_now='crates/forge-extensions/src/support/mod.rs:24', status='multi-same', differences=[],
   owner_should='forge_core: one `regex!` macro (LazyLock + expect) every crate uses',
   enforce='move the macro to forge-core; CI pattern check refusing `LazyLock<Regex>`/`OnceLock<Option<Regex>>` outside it')
ov("release cooldown", impl_set={'crates/forge-check/src/exec/keys.rs:31':'owner','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:132':'local',
   'packs/supply-chain/rules/new-npm-dep-exists.yaml:6':'copy','packs/supply-chain/rules/new-pypi-dep-exists.yaml:6':'copy','packs/typescript/npm/rules/release-age.yaml:1':'copy','packs/typescript/bun/rules/release-age.yaml:1':'copy','packs/typescript/pnpm/rules/release-age.yaml:1':'copy','packs/typescript/yarn/rules/release-age.yaml:1':'copy','packs/typescript/npm/setups/setup/setup.yaml:1':'copy','packs/typescript/bun/setups/setup/setup.yaml:12':'copy','packs/typescript/pnpm/setups/setup/setup.yaml:9':'copy','packs/typescript/yarn/setups/setup/setup.yaml:10':'copy','packs/python/uv/rules/exclude-newer.yaml:1':'copy','packs/python/uv/setups/setup/setup.yaml:18':'copy','packs/python/uv/pack.yaml:8':'copy','packs/typescript/npm/policies/release-age-command.yaml':'copy'},
   owner_now='crates/forge-check/src/exec/keys.rs:31', status='multi-differ', owner_should='pack data: one `cooldown` value in a supply-chain data file that the engine reads by name (DR13/DR14), not an engine const')
ov("release pin", impl_set={'crates/forge-tests/src/npm.rs:42':'copy','crates/forge-tests/src/npm.rs:21':'copy','crates/forge-tests/src/uv.rs:31':'copy','crates/forge-packs/src/model/tool_provision.rs:30':'owner'},
   same_as={'crates/forge-tests/src/npm.rs:42':['crates/forge-packs/src/model/tool_provision.rs:30'],'crates/forge-tests/src/npm.rs:21':['crates/forge-packs/src/model/tool_provision.rs:30'],'crates/forge-tests/src/uv.rs:31':['crates/forge-packs/src/model/tool_provision.rs:30']},
   owner_now='crates/forge-packs/src/model/tool_provision.rs:30', status='multi-same', differences=[])
ov("pinned release unpacked into a directory once", status='multi-same', differences=[])
ov("test keys of an item holding cases", status='multi-differ',
   differences=[{'input':'a rule with `tests.fails` (packs/python/pytest/rules/run.yaml)','answers':['items.rs:1017 (product): fails is a case kind, pack test runs it','pack_test.rs:30 CASE_KEYS: no `fails`, names() lists no trial for it']}])
ov("timeout of a run action", impl_set={'crates/forge-packs/src/load/items/enforce.rs:191':'delegate'}, owner_now='crates/forge-check/src/policy.rs:249', status='multi-same', differences=[])
ov("verified download into a file", impl_set={'crates/forge-core/src/world/http.rs:275':'owner'}, owner_now='crates/forge-core/src/world/http.rs:275', status='single')
ov("whether a job rewrites files and runs alone", owner_should='forge_check::policy (PhaseTraits / a Job method `restores_rewrites`) read by run_step and the check action')
ov("version in a tool's --version text", drop_diffs=['`v01.02`'], sources=['ver/g04:V146 refuted the `v01.02` difference'])
ov("unresolved-import line", impl_set={'crates/forge-check/src/exec/action/tool.rs:125':'copy'}, same_as={'crates/forge-check/src/exec/action/tool.rs:125':['crates/forge-packs/src/model/tool_diagnostics.rs:111']},
   add_diffs=[{'input':'a diagnostic with no code','answers':['tool.rs:125: matches the bare message only','types.rs:97: matches `[] message`']},
              {'input':'an import the pattern marks `relative`','answers':['Diagnostics::unresolved (tool_diagnostics.rs:115): excluded','types.rs:97: not excluded']}],
   sources=['ver/g04:missed5'])
ov("version read from a written text",
   add_findings=[dict(code='DOC',at='crates/forge-core/src/version.rs:26',others=['crates/forge-packs/src/load/support/versions.rs:17','crates/forge-core/src/ids.rs:339'],
     what="Version::parse is documented 'Parses an exact semver version' but nodejs-semver 7 accepts a leading v/V and leading zeros; the loader therefore accepts tool-file versions `v1.2.3` and `01.2.3`; only ReleaseVersion::parse re-checks the canonical text.",
     evidence="version.rs:26 doc; ids.rs:339 `version.to_string() == s`", severity='drift', src='ver/g04:missed7', gap='G2')])
ov("version cache", add_findings=[dict(code='ERR',at='crates/forge-tools/src/versions.rs:77',others=[],what="load() turns an unreadable or unparsable tool-versions.json into an empty cache with no note, and a poisoned mutex skips the load.",evidence="versions.rs:77-80",severity='smell',src='ver/g01:missed14',gap='G2')])
ov("audit output reading", add_findings=[dict(code='DRIFT',at='crates/forge-tools/src/audit.rs:63',others=['spec/06-tools.md:632'],what="AuditStatus::unreadable writes the first 3 non-empty lines joined ' / ' ('no output' when empty) while 06.110 says `could not read <tool>'s output: <first line>`.",evidence="audit.rs:63",severity='drift',src='ver/g06:missed4',gap='G2')])
ov("terminal escape sequences removed", add_findings=[dict(code='ERR',at='crates/forge-tools/src/output.rs:12',others=[],what="strip_ansi compiles its regex with .ok() into OnceLock<Option<Regex>>; a failed compile silently skips stripping.",evidence="output.rs:12",severity='smell',src='ver/g06:missed9',gap='G2')])
ov("run of a bound tool operation with its reader", drop_diffs=['reader `keep` naming a data entry'],
   drop_findings_at=['ERR@crates/forge-check/src/exec/action/once.rs:114'],
   sources=['ver/g02:V57 and close/c07-err-3.ver refuted the missing-data `keep` difference (the catalog cannot hold it)'])
ov("monotonic clock read", drop_findings_at=['DR6@clippy.toml:10','DR6@crates/forge-app/src/hook/runtime/types.rs:96','DR6@crates/forge-check/src/run.rs:226','DR6@crates/forge-services/src/start.rs:164','DR6@crates/forge-check/src/exec/mod.rs:117'],
   impl_set={'crates/forge-check/src/exec/mod.rs:117':'local','crates/forge-app/src/hook/runtime/types.rs:96':'local','crates/forge-check/src/run.rs:226':'local','crates/forge-services/src/start.rs:164':'local'},
   keep_no_owner=True, owner_now='none', status='no-owner', owner_should='by recorded decision 7.14 monotonic time is read directly (std::time::Instant); ARCHITECTURE DR6 and the forge-core Owns row must say so',
   add_findings=[dict(code='DOC',at='ARCHITECTURE.md:85',others=['ARCHITECTURE.md:44','clippy.toml:10'],what="DR6 and the forge-core Owns row say no clock in library crates, but the recorded decision 7.14 reads monotonic time directly (Instant::now, 33 call sites outside forge-core and forge-tests); the doc states no carve-out.",evidence="ARCHITECTURE.md:85 `No std::env::var, Command::new, HTTP client, Home::from_env, clock in library crates`",severity='drift',src='close/c10-dr.ver (refuted DR6 claims; the doc conflict is the finding to keep)',gap='G10')],
   enforce='state the 7.14 carve-out in ARCHITECTURE DR6; keep SystemTime::now in clippy disallowed_methods')
for n in ['Area','Downloads','Step']:
    ov(f"name `{n}` across crates", drop_findings_at=[f'NAME@crates/forge-check/src/lib.rs:32'], impl_set={'crates/forge-check/src/lib.rs:32':'glue'}, status='single', owner_now='crates/forge-check/src/lib.rs:32',
       owner_should='the item\'s defining crate; forge-check/forge-app re-export the same item', enforce='no action: one item re-exported (close/c08-api.ver refuted the NAME claim)', sources=['close/c08-api.ver: NAME claim refuted (re-export of the very item)'])
ov("download transport", impl_set={'crates/forge-core/src/world/http.rs:200':'local'}, impl_drop=['crates/forge-core/src/lib.rs:35','crates/forge-core/src/lib.rs:38'], status='single', differences=[], owner_now='crates/forge-core/src/world/http.rs:70',
   add_findings=[dict(code='DUP',at='crates/forge-core/src/world/http.rs:215',others=['crates/forge-core/src/lib.rs:35','crates/forge-core/src/lib.rs:38'],what="The user agent is spelled concat!(\"claude-forge/\", env!(\"CARGO_PKG_VERSION\")) beside PROGRAM and FORGE_VERSION that hold the same two values; agree today, nothing ties them.",evidence='http.rs:215 `.user_agent(concat!("claude-forge/", env!("CARGO_PKG_VERSION")))`',severity='smell',src='p1 row rule DUP at http.rs:200, confirmed by reading',gap='G2')])
ov("tool resolution", impl_set={'crates/forge-app/src/wiring.rs:296':'glue','crates/forge-app/src/wiring.rs:312':'glue','crates/forge-app/src/wiring.rs:279':'glue'}, owner_now='crates/forge-tools/src/resolve.rs:332')
ov("table of resolutions", impl_set={'crates/forge-app/src/pipeline.rs:215':'delegate'}, owner_now='crates/forge-tools/src/resolve.rs:655')
ov("environments of a unit", impl_set={'crates/forge-app/src/wiring.rs:144':'glue','crates/forge-app/src/wiring.rs:242':'glue','crates/forge-check/src/tools.rs:44':'glue','crates/forge-tools/src/unit.rs:56':'owner','crates/forge-tools/src/unit.rs:16':'owner','crates/forge-app/src/environments.rs:59':'owner'}, owner_now='crates/forge-app/src/environments.rs:59')
ov("unit view for tool resolution", impl_set={'crates/forge-app/src/wiring.rs:164':'glue','crates/forge-app/src/wiring.rs:77':'glue','crates/forge-check/src/tools.rs:39':'glue','crates/forge-check/src/tools.rs:41':'glue'}, owner_now='crates/forge-tools/src/unit.rs:48')
ov("who reports a finding", impl_set={'crates/forge-check/src/exec/action.rs:91':'local'}, owner_now='crates/forge-tools/src/read/mod.rs:30')
ov("tool exposed on the agent's PATH", impl_set={'crates/forge-app/src/hook/cache.rs:92':'local'}, owner_now='crates/forge-tools/src/resolve.rs:642')
ov("launch of a tool for the agent's calls", impl_set={'crates/forge-app/src/exec.rs:40':'delegate','crates/forge-app/src/exec.rs:75':'delegate'}, owner_now='crates/forge-tools/src/launch.rs:44')
ov("inputs of an operation run", impl_set={'crates/forge-check/src/exec/action.rs:194':'delegate'}, owner_now='crates/forge-tools/src/ops.rs:117')
ov("whether a tool is pinned", sources=['ver/g04:V154 unsure: the pinned-source-without-provision difference may be unreachable after load'])
ov("whether an invocation may download", patch_findings={'DUP@crates/forge-check/src/policy.rs:204':{'input':"FORGE_NO_DOWNLOAD=1 and `forge check --all` on a repository with a helm chart: NetPolicy is CacheOnly(Disabled) but request.downloads is Allowed, so helm/lint runs `kubeconform validate`, which downloads its schemas"}},
   add_diffs=[{'input':'FORGE_NO_DOWNLOAD=1 `forge check --all` with a helm chart','answers':['NetPolicy::decide (provision.rs:76): CacheOnly(Disabled), no pin downloaded','RunPolicy.downloads (policy.rs:204/323) handed to pack code: Allowed, kubeconform downloads its schemas']}])
ov("ast-grep-ignore suppression", impl_set={'crates/forge-check/src/exec/astgrep.rs:68':'owner'}, owner_now='crates/forge-check/src/exec/astgrep.rs:68', keep_no_owner=False,
   owner_should='forge_check::exec::astgrep (hits: ast-grep\'s CombinedScan applies the suppression comments)', enforce='single owner: the linked ast-grep scan; no suppression parsing of Forge\'s own')
ov("hook cost independent of repository size", keep_no_owner=True, owner_now='none', status='no-owner', owner_should='no single code owner: a property of every hook (budgets in forge-check RunPolicy and forge-app hook budgets)',
   enforce='the behaviour test of 09.112 is the only guard; no code decision to own')
ov("run budget of a trigger", impl_set={'crates/forge-check/src/policy.rs:246':'owner','crates/forge-check/src/policy.rs:247':'local','crates/forge-check/src/policy.rs:248':'local','crates/forge-check/src/policy.rs:268':'delegate'},
   owner_now='crates/forge-check/src/policy.rs:246', status='single', owner_should='forge_check::policy (RunPolicy.budget per trigger)', sources=['p1 rows "priv const" with no file resolved to policy.rs:246-248 (G16)'])
ov("forge failure in a rule run", impl_set={'crates/forge-check/src/run/steps.rs:133':'copy','crates/forge-check/src/exec/action/code.rs:61':'copy'},
   same_as={'crates/forge-check/src/run/steps.rs:133':['crates/forge-check/src/exec/action/code.rs:61'],'crates/forge-check/src/exec/action/code.rs:61':['crates/forge-check/src/run/steps.rs:133']},
   owner_now='none', status='multi-differ', owner_should='forge_check::exec (one panic-to-Ended::Failed mapping wrapped around every job, concurrent or alone)',
   differences=[{'input':'a panicking job','answers':['concurrent job (steps.rs:133): Ran::Clean with a note (counts as checked, 08.32)','extension call (code.rs:61): Ended::Failed','a job run alone (fix, formatter): not wrapped, the panic propagates']}],
   enforce='one catch_unwind wrapper in exec that every job goes through; steps.rs and code.rs call it')
for n,others in [('Base',None),('Candidate',None),('Coverage',None),('Fixes',None),('Part',None),('Skip',None),('Tools',None),('dir_of',None),('register',None)]:
    ov(f"name `{n}` across crates", from_finding_impls='local', keep_no_owner=True, owner_now='none', status='no-owner',
       owner_should=f'one meaning for the exported name `{n}`: rename all but one item (crate-qualified names in prose are not enough)',
       enforce='a CI check over crate roots refusing two different pub items with the same name (scripts/ci/architecture.py)')
ov("process id", from_finding_impls='local', keep_no_owner=True, owner_now='none', status='no-owner', owner_should='forge_core::world (a process-identity accessor on the Proc or Env port, INV3)',
   enforce='clippy disallowed_methods: std::process::id outside forge-core')
ov("pack data regex of an extension", from_finding_impls='local', keep_no_owner=True, owner_now='none', status='no-owner', owner_should='forge_packs load (extension data regexes compiled once at load into a typed Regex, DR1)',
   enforce='extension data types hold a compiled Regex built by the loader; CI pattern refusing Regex::new in forge-extensions outside the regex! macro')
ov("uncovered version note", impl_set={'crates/forge-tools/src/resolve.rs:208':'owner','crates/forge-app/src/report/sources/tools.rs:96':'copy','crates/forge-packs/src/model/tool_version.rs:23':'local','crates/forge-tools/src/resolve.rs:80':'delegate'},
   same_as={'crates/forge-app/src/report/sources/tools.rs:96':['crates/forge-tools/src/resolve.rs:208']}, owner_now='crates/forge-tools/src/resolve.rs:208',
   owner_should='forge_tools::resolve (one Display of Unavailable::NotCovered; the report uses it)', status='multi-differ',
   differences=[{'input':'one uncovered tool (ruff 0.1, Forge drives 0.4 and later)','answers':["hook/check note (resolve.rs:208): `not enforced: no Forge tool file covers ruff 0.1 ...`","status/apply line (report/sources/tools.rs:96): `ruff 0.1: no Forge tool file covers it (Forge drives ruff ... and later)`"]}])
ov("test cases pack test runs", impl_set={'crates/forge-tools/src/audit.rs:74':'local'}, owner_should='forge_app::pack (rules.rs/catalogue.rs: the cases `pack test` runs); the harness reads the trial list from pack test output')
ov("pins installed by apply", differences=[])
ov("named groups of a regex match", status='multi-differ', add_diffs=[{'input':'an audit skip `on` template naming {tool}','answers':["audit.rs: renders '' (no such field)","reader message (read/mod.rs): renders the tool id"]}])
ov("order of the steps of a run", drop_findings_at=['DR6@crates/forge-check/src/run/steps.rs:49'], sources=['close/c10-dr.ver: DR6 Instant claims refuted (decision 7.14)'])
ov("run of a request", patch_findings={'DR6@crates/forge-check/src/run.rs:169':{'others':['crates/forge-app/src/check.rs:97'],'what':"The run reads process identity outside the World ports: std::process::id() for the run id (run.rs:169) and the lock holder (forge-app check.rs:97). (The Instant::now part of the claim is dropped: decision 7.14 reads monotonic time directly.)"}})
