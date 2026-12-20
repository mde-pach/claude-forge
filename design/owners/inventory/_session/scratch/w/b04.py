from h import *
N=lambda i,w: none(i,w)
N("V76","Already filed: DRIFT smell crates/forge-app/src/exit.rs:30 on record 'exit code of an ended process' (src close/c06-adr.ver:missed1): ADR 0009 says 0, 1 or 2 while exit.rs:30 `Exit::StdoutClosed => 141`.")
N("V77","Already filed: VIS smell crates/forge-tools/src/provision.rs:39 on 'public surface of a crate' (src close/c06-consts.ver:missed2) names DEFAULT_THRESHOLD (forge-capabilities lib.rs:38 re-export, used only in select.rs:15), and VIS smells at select.rs:11/14 list it too.")
N("V78","Already filed: DUP drift packs/supply-chain/rules/new-npm-dep-exists.yaml:6 and DR13 drift crates/forge-check/src/exec/keys.rs:31 (src ver/g09:missed0) state COOLDOWN_SECONDS vs `cooldown_seconds: 259200`.")
N("V79","Already filed: DR13 smell crates/forge-app/src/hook/runtime/types.rs:30 on 'hook waits on a type service' (HOOK_WAITS split from Budgets).")
N("V80","Already filed: DRIFT drift and LIT smell crates/forge-app/src/hook/notes.rs:16 on 'notes file of a level' (state file names decided in consumers while forge-core owns state paths).")
N("V81","Already filed: INV7 smell crates/forge-app/src/pipeline.rs:49 on 'reviewer model and effort' (`const REVIEW_MODEL: &str = \"inherit\"` outside host).")
N("V82","Already filed: DOC smell crates/forge-guard/README.md:8 on 'world access through ports' (src close/c06-files.ver:missed0).")
N("V83","Already filed: DOC smell crates/forge-tools/README.md:9 on 'resolutions never stored across processes' (ToolTable has no save/load; spec 06.32).")
N("V84","Already filed as the verdict says: DRIFT drift design/adr/0018-tool-table-and-network-policy-once.md:10 on 'resolutions never stored across processes'.")
N("V85","Already filed: DUP drift SPECS.md:7 on 'index of the spec chapters' (src close/c06-files.ver:missed2).")
N("V86","Already filed: DUP smell docs/scripts/data.ts:11 on 'repository root of the docs scripts' (src close/c06-files.ver:missed3).")
N("V87","Already filed: GAP defect python/pyproject.toml:25 on 'PyPI wheels' with input `uv tool install claude-forge` then `forge apply`: command not found (src close/c06-files.ver:missed4).")
N("V88","No ledger claim to drop: the verdict judged the four skipped crate roots itself; forge-core's module-map gap is the DOC smell crates/forge-core/README.md:10 on 'module map of a crate'; the other three roots match their modules.")
N("V89","Already filed: DOC smell crates/forge-apply/src/lib.rs:9 on 'module map of a crate' (src close/c06-items.ver:missed0) names the omitted change and edit modules.")
N("V90","Already filed: ERR defect crates/forge-model/src/facts.rs:252 on 'packages an edit adds to a manifest' (unparsable before makes every dependency an add).")
drop_f('text of a repository file','ERR','crates/forge-apply/src/setup/propose.rs:57',
 "close/c07-err-1.ver refuted 'accepting the proposal overwrites an existing non-UTF-8 setup.cfg': crates/forge-apply/src/write.rs:145 `Ok(now) if now == c.before => {}` else `WriteError::Changed`, and write.rs:73 `current` reads lossy text (Some), while the proposal's before is None, so the write is refused and nothing is overwritten. The corrected defect is already the ERR defect crates/forge-apply/src/setup/propose.rs:56 on 'current text of a file' (src ver/g08:missed5: 'accepting it stops the write with Changed').",["V91"])
N("V92","Already filed: ERR defect crates/forge-apply/src/setup/edit.rs:100 on 'file-editing setup step' (src close/c07-err-1.ver:missed1: an unparsable INI is never refused, every key appended) and ERR smell edit.rs:100 on 'INI text with keys added'.")
N("V93","Refuted ERR defect (sdk.rs:202 keep filters every finding) is not in the ledger; the remaining DR1 drift crates/forge-tools/src/sdk.rs:200 (src close/c07-err-3:missed0) says the run's fallbacks are dead for loaded packs (forge-packs load/mod.rs:169-179).")
N("V94","Process gap, not a ledger claim: the ~1,170 unlisted pub methods are critic2's G8 item; the two VIS causes the verdict names are filed (crates/forge-capabilities/src/triggers.rs:206 and crates/forge-packs/src/model/support.rs:532 on 'public surface of forge-capabilities'/'forge-packs').")
N("V95","Refuted VIS (model::files::Block and Names should be pub(crate)) is not in the ledger: no VIS finding names files::Block or files::Names (crates/forge-packs/src/model/files.rs:431 `pub names: Names` is used by forge-check exec/files/related.rs:68).")
W96="close/c08-api.ver refuted: these aliases are the SDK's per-kind contract (INV5) that pack code writes against: crates/forge-sdk/src/registry.rs:71 `contracts!( Check => CheckFn, Form => FormFn, LockReader => LockReaderFn, ... SetupAction => SetupActionFn` makes each the `Contract::Code` of a public kind and registry.rs:179 `pub fn add<K: Contract>(&mut self, name: &str, code: K::Code)`; narrowing them hides the contract and breaks the lib.rs doc table links."
for at in ['crates/forge-sdk/src/ecosystem.rs:37','crates/forge-sdk/src/sandbox.rs:27','crates/forge-sdk/src/setup.rs:85']:
    drop_f('SDK contract types','VIS',at,W96,["V96"])
for n,item,line in [('Area','V97','crates/forge-sdk/src/action.rs:58'),('Downloads','V98','crates/forge-sdk/src/action.rs:280')]:
    set_(f'name `{n}` across crates',{"definition":f"The exported name `{n}`: one item (forge_sdk::action::{n}), re-exported by forge-check (policy.rs:9) and forge-app; not two items (c08-api.ver refuted the homonym).",
      "implementations":[{"at":line,"kind":"owner"},{"at":"crates/forge-check/src/lib.rs:32","kind":"delegate"}],"owner_now":line,"status":"single"},
     f"close/c08-api.ver refuted NAME `{n}`: crates/forge-check/src/policy.rs:9 `pub use forge_sdk::action::{{Area, Downloads, Trigger}};` re-exports the very item compared with; {line} `pub enum {n}` is the one definition.",[item])
set_('name `Step` across crates',{"definition":"The exported name `Step`: forge-check re-exports forge_packs::model::items::Step (policy.rs:8); the other Step (role_config::Step) is inside forge-packs only, not across crates (c08-api.ver refuted the cross-crate homonym).",
  "implementations":[{"at":"crates/forge-packs/src/model/items.rs:552","kind":"owner"},{"at":"crates/forge-check/src/lib.rs:32","kind":"delegate"}],"owner_now":"crates/forge-packs/src/model/items.rs:552","status":"single"},
 "close/c08-api.ver refuted NAME `Step`: crates/forge-check/src/policy.rs:8 `pub use forge_packs::model::items::Step;` is a re-export; crates/forge-packs/src/model/role_config.rs:130 `pub enum Step` is the only other one and lives in the same crate.",["V100"])
drop_f('name `Level` across crates','NAME','crates/forge-app/src/hook/mod.rs:37',
 "close/c08-api.ver refuted NAME `Level`: crates/forge-app/src/hook/mod.rs:37 `pub use crate::hook::scope::Level;` and scope.rs:11 `pub use forge_packs::model::items::Level;` re-export the one item crates/forge-packs/src/model/items.rs:28; forge-cli's `Level as HookLevel` (main.rs:20) avoids its own bin-local crate::cli::Level, not a second export.",["V99"])
set_('name `Level` across crates',{"implementations":[{"at":"crates/forge-packs/src/model/items.rs:28","kind":"owner"},{"at":"crates/forge-app/src/hook/mod.rs:37","kind":"delegate"}],
  "owner_now":"crates/forge-packs/src/model/items.rs:28","status":"single",
  "definition":"The exported name `Level`: one item (forge_packs::model::items::Level), re-exported by forge-app hook (mod.rs:37 via scope.rs:11); not two items (c08-api.ver refuted the homonym)."},
 "close/c08-api.ver refuted: crates/forge-app/src/hook/scope.rs:11 `pub use forge_packs::model::items::Level;` makes forge_app::hook::Level the same item as forge_packs::model::items::Level (items.rs:28 `pub enum Level`).",["V99"])
for i,w in [("V101","selector errors: ERR defect selector.rs:127 and NAME defect selector.rs:115 (Unreachable flattening, Unparsable for serialisation)"),
            ("V102","ERR smell crates/forge-check/src/error.rs:10 on 'git failure' ('git: ' prefix stutters)"),
            ("V103","DUP smell crates/forge-tools/src/provision.rs:511 on 'release fetch failure' (FetchError worded twice)"),
            ("V104","DR7 smell crates/forge-core/src/world/http.rs:173 on 'release mirror configuration' (Mirror(String) and repeated Insecure text)"),
            ("V105","DUP smell crates/forge-model/src/error.rs:21 on 'load issue as text' (PersonalSetup hand-renders an Issue line)"),
            ("V106","DR7 smell crates/forge-services/src/socket.rs:63 on 'why a server could not start or be reached' (Bind stores a stringified io::Error)"),
            ("V107","DR7 smell crates/forge-tools/src/provision.rs:560 and ERR smell provision.rs:524 on 'tool install failure'")]:
    N(i,"Already filed: "+w+".")
N("V108","Refuted DR5 defect (consent-store read error tells the person 'nobody consented') is not in the ledger: no finding at crates/forge-app/src/hook/runtime/mod.rs:158; the real silent drop is filed as ERR defects crates/forge-app/src/hook/runtime/mod.rs:149 and crates/forge-capabilities/src/store.rs:86 and DUP drift report/sources/machine.rs:62, as the verdict says.")
N("V109","Refuted 'DR6 drift clippy.toml:10: Instant::now not disallowed' is not in the ledger; the kept doc conflict is filed (DOC drift ARCHITECTURE.md:85 on 'monotonic clock read', DRIFT drift ARCHITECTURE.md:44 on 'world access through ports'); crates/forge-core/src/world/clock.rs:1-2 `Monotonic time (budgets, timings) is not the world's state: code reads Instant::now directly.`")
drop_f('files a call changed','DR6','crates/forge-app/src/hook/runtime/mod.rs:361',
 "close/c10-dr.ver refuted the DR6 smells for Instant::now (start.rs:164, hook/runtime/types.rs:96, run.rs:226 and their class): crates/forge-core/src/world/clock.rs:1-2 `Monotonic time (budgets, timings) is not the world's state: code reads `Instant::now` directly.` (decision 7.14). crates/forge-app/src/hook/runtime/mod.rs:361 `let until = std::time::Instant::now() + self.budgets.post_tool_wait;` is that same case; the doc conflict stays filed at ARCHITECTURE.md:85.",["V110"])
N("V111","Already filed: the one branch on message text is DR7 drift/smell crates/forge-apply/src/record.rs:380 (`if message.starts_with(\"unknown field\")`) on 'record store read' and 'refused record'.")
N("V112","Refuted INV2 drift (session fills the advice ledger from severity instead of Disposition) is not in the ledger: no finding at crates/forge-app/src/hook/runtime/checks.rs:106 (forge-check settle.rs:194-205 writes Severity::Advice exactly for Disposition::Advice).")
N("V113","Already filed: INV4 smell crates/forge-check/src/exec/astgrep.rs:19 on 'linked grammars' (src close/c10-inv.ver:missed0).")
N("V114","Already filed: DOC smell crates/forge-core/README.md:14 on 'world access through ports' (src close/c10-inv.ver:missed1: forge-packs build.rs #[expect] and forge-services Unix sockets).")
N("V115","Already filed: GAP smell crates/forge-capabilities/src/gates.rs:76 on 'candidate capabilities' and GAP drift spec/01-principles.md:62 (inactive capability left out of the selector call is unpinned).")
N("V116","Already filed: DRIFT defect crates/forge-app/src/environments.rs:350 on 'probe of a found environment' (src close/c11-spec:missed0) and GAP smell environments.rs:131.")
N("V117","Already filed: GAP smell crates/forge-app/src/apply/mod.rs:133 on 'what an apply wrote and was told' (src close/c11-spec.ver:missed2).")
N("V118","Already filed: RACE smell crates/forge-app/src/self_update.rs:85 on 'replacing the installed forge binary' (src close/c12-conc.ver:missed0).")
N("V119","Already filed: DUP drift crates/forge-app/src/hook/store.rs:182 on 'lock file opened for a lock' and ver/g01 missed1's fourth opener; record 'server start lock' holds the openers beside release::lock_file.")
N("V120","Already filed: DUP drift crates/forge-app/src/project.rs:108 on 'catalog of a level' (src close/c13-perf.ver:missed0) and DUP drift crates/forge-app/src/hook/runtime/planning.rs:71.")
N("V121","Already filed: DUP defect crates/forge-cli/src/internal.rs:46 and ERR smell internal.rs:44 on 'catalog of a level'.")
N("V122","Already filed: DRIFT drift crates/forge-app/src/hook/runtime/mod.rs:147 on 'session plan cache' (full Plan on every trigger before consent, 09.20).")
N("V123","Already filed: DR1 smell crates/forge-app/src/servers.rs:325 on 'files that restart a unit's servers' (src close/c13-perf.ver:missed2).")
N("V124","Already filed: DR1 smell crates/forge-check/src/exec/keys/ops.rs:159 on 'key path as written' (src close/c13-perf.ver:missed3).")
N("V125","Already filed: ERR smell crates/forge-app/src/exec.rs:77 on 'level a command works on' (src close/c13-perf.ver:missed4) and ERR drift crates/forge-app/src/activate.rs:132 on 'environments found now'.")
N("V126","Refuted NAME smell (two tuple aliases named Item in forge-ecosystems) is not in the ledger: no NAME finding cites crates/forge-ecosystems/src/type_server.rs:17; tsscan/mod.rs:72 `type Item = (usize, u8);` is the Iterator associated type, recorded as a local of 'code bytes of TypeScript source'.")
N("V127","Already filed: NAME smell crates/forge-tests/src/paths.rs:177 on 'where the test harness's things are' (src close/c14-modules.ver:missed0).")
N("V128","Process gap, not a ledger claim: the 16 forge-packs rows the closer's join skipped are in the ledger as implementations (crates/forge-packs/src/litter.rs:4, ids.rs:107-149, load/code.rs:122, load/layout.rs:13, load/items.rs:257, load/items/enforce.rs:249, load/support/versions.rs:114, model/items.rs:563 Step::ORDER, source.rs:21).")
N("V129","No ledger change: the verdict files no new finding because the cross-runner DUP is already recorded (records 'built-in matcher redefined' multi-same over jest/vitest/bun no-matcher-override.yaml, and the test-integrity rules of a test runner).")
N("V130","No ledger change: packs/typescript/bun/setups/environment/setup.yaml:1 is already an implementation of 'project environment made from the lock by the manager's sync' (no-owner, DUP drift packs/typescript/npm/setups/environment/setup.yaml:1).")
N("V131","Already filed: DOC defect packs/typescript/react/rules/passive-listeners.yaml:12 on 'rule typescript/react/passive-listeners' (src close/c15-ts.ver:missed1).")
# critic2 new defect: untyped-packages
emit({"op":"add_record","record":{
 "concept":"python untyped-packages setting",
 "definition":"how the type service takes installed packages without typing (as Any, or inferred from their source), set by forge.yaml `settings: {python: {untyped-packages: any|source}}`",
 "family":"pack-data",
 "implementations":[{"at":"packs/python/pack.yaml:88","kind":"dead"}],
 "owner_now":"none",
 "owner_should":"the python pack's type-service configuration (the ty tool file or pack code that starts it) reads `{setting.untyped-packages}`; else the setting is removed from pack.yaml, spec 07 and the docs",
 "status":"no-owner",
 "differences":[{"input":"forge.yaml `settings: {python: {untyped-packages: source}}`","answers":["packs/python/pack.yaml:86-91, spec/07-decisions.md:145, docs/src/content/docs/guide/configuration.mdx:112: packages without typing are inferred from their source","code: accepted at load (validated against the shape), read by nothing; packages without typing stay Any"]}],
 "findings":[{"code":"GAP","family":"pack-data","concept":"python untyped-packages setting","at":"packs/python/pack.yaml:88",
   "others":["spec/07-decisions.md:145","docs/src/content/docs/guide/configuration.mdx:112","crates/forge-ecosystems/README.md:21"],
   "what":"The python pack declares the setting untyped-packages (any|source) and spec 07 and the docs show it as how the type service treats untyped packages; forge.yaml's value is validated against the shape, but no engine code, pack code or pack data reads it (git grep finds only the pack.yaml declaration, spec, docs and the forge-ecosystems README line 'Not ported from the old engine'). The final sweep r0 (s0-01) found it and its matcher wrongly judged it in-ledger.",
   "evidence":"packs/python/pack.yaml:86-91 `settings: properties: untyped-packages: {type: string, enum: [any, source]}`; crates/forge-ecosystems/README.md:21 `Not ported from the old engine: ty's \"packages without typing as Any\" (settings: python: {untyped-packages}, 07)`",
   "severity":"defect",
   "input":"forge.yaml `settings: {python: {untyped-packages: source}}`: accepted at load, no effect on the type service (packages without typing are still taken as Any)",
   "verdict":"confirmed","gap":"G1","src":["critic2/findings.jsonl:s0-01","final/sweep-r0:s0-01"]}],
 "enforce":"forge-packs load refuses a pack `settings` property that no template (`{setting.<name>}`), condition or registered pack code of that pack reads; a pack test case sets untyped-packages: source and asserts the type service's untyped-package mode",
 "sources":["critic2/findings.jsonl:s0-01","critic2.md:N4"]},
 "why":"critic2 N4 new defect, re-checked: `git grep -n untyped` in the worktree finds the setting only at packs/python/pack.yaml:88 (`untyped-packages:` ... `enum: [any, source]`), spec/07-decisions.md:145 (`python: {untyped-packages: source}`), docs/src/content/docs/guide/configuration.mdx:25,112 and crates/forge-ecosystems/README.md:21 (`Not ported from the old engine: ty's \"packages without typing as Any\" (settings: python: {untyped-packages}, 07)`); no crate, pack code or pack data reads it. No ledger record names it (ledger grep 'untyped-packages': none)."},["critic2:untyped-packages"])
