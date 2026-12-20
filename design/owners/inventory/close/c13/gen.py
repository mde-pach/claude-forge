import json,re,os
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c13/'
O='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
items=[]
def src(p,l):
    try: return open(R+p).read().split('\n')[l-1].strip()[:160]
    except Exception: return ''
def add(cat,p,l,verdict,why):
    items.append({"item":f"{cat} {p}:{l}","verdict":verdict,"why":why,"evidence":f"{p}:{l} {src(p,l)!r}"})
def rows(fn):
    out=[]
    for x in open(D+fn):
        p,l,_=x.split(':',2); out.append((p,int(l)))
    return out
ONCE='once (compiled at load or once per process)'
LOAD='at load'
USE='per call (parse at use)'
# ---------- regex! macro
for p,l in rows('macro.txt'):
    add('regex-literal',p,l,'once: LazyLock via regex! macro','a regex literal compiled once per process by the extensions crate macro; cannot depend on pack data (static initializer cannot capture)')
# ---------- regex non-macro
RX={
'crates/forge-tests/src/state.rs:88':('test-harness, per call, literal; panics on failure','harness code, not product; literal regex compiled per call is acceptable in tests'),
'crates/forge-tests/src/terminal.rs:261':('test-harness copy of strip_ansi regex; finding DUP','harness copy of forge-tools/src/output.rs:12 differing in the CSI parameter class (no ":")'),
'crates/forge-tests/src/gg.rs:44':('test-harness, per call, literal','harness copy of forge-tools version_in regex; tests only'),
'crates/forge-core/src/keypath.rs:158':('per KeyPath::parse; key paths of pack data are parsed at use; finding DR1','a /regex/ segment of a pack key path is compiled every time the key path string is parsed, which happens at use (no load-time owner)'),
'crates/forge-packs/src/model/guard.rs:50':(LOAD,'policy matcher patterns compiled when the model is read; error names the field'),
'crates/forge-core/src/glob.rs:95':('inside Glob::new: once per glob compile','the glob owner compiles its regex; cost follows the Glob::new call site'),
'crates/forge-core/src/glob.rs:98':('inside Glob::new: once per glob compile','as glob.rs:95'),
'crates/forge-tests/src/session.rs:448':('test-harness, per call','settings matcher check in harness; panics on bad regex by design'),
'crates/forge-ecosystems/src/typescript/mod.rs:73':('once: LazyLock literal','literal, expect on failure'),
'crates/forge-ecosystems/src/python/environment.rs:88':('once: LazyLock literal','literal'),
'crates/forge-packs/src/model/command.rs:48':(LOAD,'command model patterns compiled in deserialize'),
'crates/forge-ecosystems/src/python/requirements.rs:14':('once: LazyLock literal','literal'),
'crates/forge-ecosystems/src/python/requirements.rs:93':('once: LazyLock literal','literal'),
'crates/forge-ecosystems/src/python/mod.rs:49':('once: LazyLock literal','literal'),
'crates/forge-ecosystems/src/python/mod.rs:103':('once: LazyLock literal','literal'),
'crates/forge-ecosystems/src/python/mod.rs:105':('once: LazyLock literal','literal'),
'crates/forge-packs/src/model/values.rs:23':(LOAD,'Pattern: the one compiled-at-load regex type'),
'crates/forge-ecosystems/src/python/types.rs:38':('per server start, recompiled from a stringified load-time Pattern with another engine, failure silent; findings ERR+DR1 (defect)','Unresolved.pattern compiled as fancy_regex at load, sent as String (forge-services config.rs:174), recompiled with regex::Regex .ok()'),
'crates/forge-tools/src/read/diagnostics.rs:16':('once: OnceLock<Option> literal, failure silently disables the location form; finding DUP/ERR (idiom)','literal compiled once; .ok() swallows'),
'crates/forge-tools/src/output.rs:12':('once: OnceLock<Option> literal, failure makes strip_ansi a no-op; finding DUP/ERR (idiom)','literal compiled once; .ok() swallows'),
'crates/forge-extensions/src/docker/nonroot.rs:38':('per check call: pack data regex compiled at use; finding DR1','data docker.nonroot_images validated only as a string by the data schema'),
'crates/forge-extensions/src/terraform/tflint.rs:138':('per check call per ruleset: pack data template filled then compiled; finding DR1','data tflint.used is a template, so compile after fill is needed per provider, but nothing checks at load that it compiles'),
'crates/forge-extensions/src/typescript/test_runners/edit.rs:99':('per call, escaped literal word; cannot fail','regex::escape of a pack word; infallible in practice; acceptable'),
'crates/forge-extensions/src/typescript/test_runners/edit.rs:226':('per call: pack data regex compiled at use, failure silent (.ok()?); findings DR1+ERR','Edits.object from extension data; a bad pattern makes the edit silently absent'),
'crates/forge-extensions/src/docker/compose/advice.rs:78':('per check call per language: pack data regex compiled at use; finding DR1','data compose-services imports validated only as a string'),
'crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:176':('per added name, escaped literal; error surfaced','built from regex::escape(name); acceptable'),
'crates/forge-check/src/exec/keys/doc.rs:67':('per hit location: regex built from an escaped key name compiled per call, failure silent; finding ERR (smell)','line lookup of a key for a finding'),
'crates/forge-check/src/exec/pattern.rs:64':('per rule run: grep patterns kept as String in the model, validated at load then recompiled at use; finding DR1','load/items/enforce.rs:95 compiles with Pattern::new and drops it'),
'crates/forge-check/src/exec/keys/ops/requirements.rs:32':('per call: literal compiled each duration parse, .ok()?; finding PERF/ERR','three literals per duration_seconds call'),
'crates/forge-check/src/exec/keys/ops/requirements.rs:45':('per call: literal, .ok()?; finding PERF/ERR','as :32'),
'crates/forge-check/src/exec/keys/ops/requirements.rs:53':('per call: literal, .ok()?; finding PERF/ERR','as :32'),
'crates/forge-check/src/exec/shell.rs:110':('once: OnceLock<Option> literal; finding DUP (location-line regex differs from diagnostics.rs:16)','literal compiled once'),
'crates/forge-check/src/exec/shell.rs:118':('once: OnceLock<Option> literal','literal compiled once; .ok() swallows'),
'crates/forge-tools/src/versions.rs:152':('once: OnceLock<Option> literal','literal compiled once; .ok() swallows'),
'crates/forge-check/src/exec/keys/ops/versions.rs:66':('per call: literal compiled per full_version, .ok()?; finding PERF/ERR','literal per call'),
}
for p,l in rows('regex.txt'):
    v,w=RX[f'{p}:{l}']; add('regex-compile',p,l,v,w)
# ---------- globs
GX={
'crates/forge-model/src/inputs.rs:68':('per hook process (cache check): condition globs recompiled from the cached strings; compiled at load so cannot fail','strings come from SessionPlan.condition_globs, a cache serialisation of load-compiled atoms'),
'crates/forge-tools/src/launch.rs:141':('per identity computation; computed paths, not pack text; a non-glob name keeps only the directory identity','acceptable local'),
'crates/forge-model/src/deps.rs:193':('per manifests() call: DepSource.files (pack data, model Vec<String>) compiled at use, failure silent; finding DR1/ERR','unwrap_or_default'),
'crates/forge-model/src/deps.rs:287':('per reads_file call: pack globs compiled at use, failure silent; finding DR1/ERR','is_ok_and'),
'crates/forge-sdk/src/action.rs:405':('per listed() call by extension: the glob is an extension literal; error surfaced','acceptable'),
'crates/forge-model/src/roles/parts.rs:80':('per role facts: project config globs; error noted (03.47)','project data, read at fact time'),
'crates/forge-guard/src/permission.rs:101':('per Permissions build (once per guard); error surfaced','project/Claude settings data'),
'crates/forge-model/src/roles.rs:199':('per facts: tool-config globs; error noted under the role (03.47)','project data'),
'crates/forge-model/src/units.rs:283':('per facts: workspace globs of a manifest; error surfaced','project data'),
'crates/forge-tools/src/serve.rs:71':('per server lookup: tool serve native pattern (pack data, platform-filled) compiled at use, .ok()? silent; finding ERR','a bad segment reads as "missing server"'),
'crates/forge-packs/src/model/guard.rs:236':(LOAD,'policy files globs'),
'crates/forge-packs/src/model/data.rs:56':(LOAD,'engine data comments globs'),
'crates/forge-app/src/environments.rs:221':('per environment lookup: Way::Dir path (pack data) compiled at use, failure silent; finding DR1/ERR','let Ok(..) else return Vec::new()'),
'crates/forge-app/src/environments.rs:375':('per holds check: pack data compiled at use, failure silent; finding DR1/ERR','else return false'),
'crates/forge-packs/src/model/files.rs:101':(LOAD,'matching globs of a files check'),
'crates/forge-core/src/glob.rs:83':('inside Glob::new','the owner'),
'crates/forge-core/src/glob.rs:205':('inside Globs::new','the owner'),
'crates/forge-core/src/glob.rs:206':('inside Globs::new','the owner'),
'crates/forge-packs/src/model/tool_audit.rs:187':('per applies() call: model keeps sources.files as Vec<String>, compiled per call, failure silent; finding DR1/ERR','forge-packs model holding uncompiled globs'),
'crates/forge-app/src/servers.rs:244':('per servers lookup: lang.files (pack data Vec<String>) compiled at use, failure silent; finding DR1/ERR','is_ok_and'),
'crates/forge-app/src/servers.rs:325':('per call: role patterns (load-compiled) re-joined as text and recompiled, failure silently empty','unwrap_or_default; patterns came compiled from facts'),
'crates/forge-packs/src/load/globs.rs:21':(LOAD,'the loader glob-list owner'),
'crates/forge-packs/src/load/globs.rs:64':(LOAD,'the loader file-pattern-list owner (@role, /anchor, !)'),
'crates/forge-check/src/exec/keys/tree.rs:39':('per matches() call (per place per file): KeysFile.file glob compiled at use, failure silent; finding DR1/ERR+PERF','is_ok_and'),
'crates/forge-check/src/exec/action/tool.rs:190':('per tool action: reader names/cannot globs (pack data) compiled at use, failure silently empty; finding DR1/ERR','unwrap_or_default'),
'crates/forge-check/src/exec/files/pair.rs:179':('per rule run: companion first templates turned into globs and compiled; finding DR1+DUP (files-check globs)','Globs::new(tree, ..) re-parses the file-pattern list'),
'crates/forge-check/src/exec/files/related.rs:58':('per rule run: related files compiled at use; finding DR1+DUP','model Vec<String>'),
'crates/forge-check/src/exec/files/related.rs:59':('per rule run: related named compiled at use; finding DR1+DUP','model Vec<String>'),
'crates/forge-check/src/exec/files/related.rs:60':('per rule run: related.files compiled at use; finding DR1+DUP','model Vec<String>'),
'crates/forge-check/src/exec/files/related.rs:200':('per file: filled related template compiled, failure silent (if let Ok); finding ERR','template filled per file, so compile per file is needed; silence is not'),
'crates/forge-check/src/exec/files/sets.rs:50':('per rule run: the second parser of file-pattern lists (/anchored); finding DUP+DR1','copy of forge-packs load/globs.rs::patterns'),
'crates/forge-check/src/exec/files/sets.rs:52':('per rule run: the second parser of file-pattern lists; finding DUP+DR1','copy of load/globs.rs::patterns'),
'crates/forge-check/src/exec/files/sets.rs:195':('per rule run: Selection.files filled for {dir} then compiled; finding DR1+DUP','model Vec<String>'),
'crates/forge-check/src/exec/files/forbidden.rs:71':('per rule run: depends_on compiled at use; finding DR1+DUP','model Vec<String>'),
}
for p,l in rows('glob.txt'):
    v,w=GX[f'{p}:{l}']; add('glob-compile',p,l,v,w)
# ---------- templates
LOADT={'crates/forge-packs/src/model/values.rs:240':('the second placeholder scanner; finding DUP (defect: {{name}})','differs from forge_core::template::parts on {{name}}'),
'crates/forge-packs/src/load/items/enforce.rs:92':(LOAD+' (uses the forge-packs placeholder copy; finding DUP)','load-time'),
'crates/forge-packs/src/load/checks.rs:117':(LOAD+' (uses the forge-packs placeholder copy; finding DUP)','load-time'),
'crates/forge-packs/src/load/checks.rs:174':(LOAD+' (uses the forge-packs placeholder copy; finding DUP)','load-time'),
'crates/forge-packs/src/load/checks.rs:235':(LOAD+' (uses the forge-packs placeholder copy; finding DUP defect)','{files} detection disagrees with runtime on {{files}}'),
'crates/forge-packs/src/load/checks.rs:275':(LOAD+' (uses the forge-packs placeholder copy; finding DUP)','load-time'),
'crates/forge-packs/src/load/support/versions.rs:188':(LOAD,'uses forge_core::template::placeholders'),
'crates/forge-packs/src/model/command.rs:278':('model helper binding fill; per call of the command model','alias of forge_core fill'),
}
for p,l in rows('tmpl.txt'):
    k=f'{p}:{l}'
    if k in LOADT: v,w=LOADT[k]
    else: v,w=('per call: one linear scan of a {name} template while filling it; nothing to hoist','forge_core::template is the one reader; a template is filled with per-call values, so rendering at use is the design (no compile step)')
    add('template',p,l,v,w)
# ---------- versions
VX={}
for k in ['crates/forge-launcher/src/pin.rs:101','crates/forge-launcher/src/download.rs:85']: VX[k]=('per launcher run: parses the record pin (state, not pack data)','one parse per process')
VX['crates/forge-launcher/src/lib.rs:177']=('per launcher run: running version text','one per process')
VX['crates/forge-tools/src/versions.rs:98']=('per cache get: version kept as text in the version cache, reparsed; cache format','state file format, not pack data; acceptable')
VX['crates/forge-tools/src/versions.rs:155']=('per call: tool output parse','third-party output')
VX['crates/forge-packs/src/model/tool_provision.rs:131']=(LOAD,'pin parsed in deserialize')
VX['crates/forge-model/src/plan.rs:941']=('per plan build: range made by formatting two load-parsed Versions and reparsing, .ok() silent; finding DUP (range from bounds built by format+parse in 3 places)','cannot fail today')
VX['crates/forge-packs/src/model/keys.rs:434']=('at load, then discarded: VersionAtLeast.version stays a String compared with compare_dotted at use; finding DR1 (defect)','validated as a range, used as a dotted version')
VX['crates/forge-model/src/deps.rs:251']=('per facts: project manifest version','project data')
VX['crates/forge-packs/src/load/cond.rs:168']=(LOAD,'condition ranges')
VX['crates/forge-packs/src/load/migrations.rs:48']=('at load: .ok() silently widens the move to every release when the range fails; finding ERR (smell) + DUP','range text built from Versions')
VX['crates/forge-packs/src/load/support/versions.rs:17']=(LOAD,'tool versions')
VX['crates/forge-packs/src/load/support/versions.rs:19']=(LOAD,'tool versions')
VX['crates/forge-core/src/ids.rs:339']=('ReleaseVersion::parse owner','the owner')
for k in ['crates/forge-extensions/src/supply_chain/new_deps/npm.rs:119','crates/forge-extensions/src/supply_chain/new_deps/npm.rs:123']: VX[k]=('per call: project manifest range / registry versions','project/registry data')
VX['crates/forge-extensions/src/typescript/test_runners/mod.rs:209']=('per call: installed package.json version','project data')
VX['crates/forge-extensions/src/typescript/test_runners/mod.rs:221']=('per call: range from the setup value; error surfaced','value data, surfaced as Unusable')
for k in ['crates/forge-sdk/src/version.rs:23','crates/forge-sdk/src/version.rs:25','crates/forge-sdk/src/version.rs:31','crates/forge-sdk/src/version.rs:66']: VX[k]=('DepVersion owner: per project value read','the SDK owner of a dependency version')
for k in ['crates/forge-ecosystems/src/typescript/mod.rs:51','crates/forge-ecosystems/src/typescript/mod.rs:63','crates/forge-ecosystems/src/typescript/mod.rs:87','crates/forge-ecosystems/src/python/requirements.rs:15','crates/forge-ecosystems/src/python/requirements.rs:33','crates/forge-ecosystems/src/python/requirements.rs:50','crates/forge-ecosystems/src/python/requirements.rs:58','crates/forge-ecosystems/src/python/requirements.rs:74','crates/forge-ecosystems/src/python/mod.rs:119','crates/forge-ecosystems/src/python/mod.rs:131','crates/forge-ecosystems/src/python/mod.rs:181','crates/forge-ecosystems/src/python/mod.rs:194','crates/forge-ecosystems/src/python/mod.rs:240']: VX[k]=('per read of a manifest/lock: project data','ecosystem reader, not pack data')
VX['crates/forge-ecosystems/src/python/mod.rs:130']=('per read: range from bounds by format+parse, .ok(); finding DUP (with plan.rs:941)','cannot fail today')
VX['crates/forge-app/src/wiring.rs:122']=('per tool resolve: installed manifest version','project data')
VX['crates/forge-check/src/exec/keys/ops/versions.rs:17']=('per call: project value range','project data')
VX['crates/forge-check/src/exec/keys/ops/versions.rs:43']=('per call: want (pack version or setup value) compared as dotted text; finding DR1 (defect, with keys.rs:434)','want never parsed')
VX['crates/forge-check/src/exec/keys/ops/versions.rs:69']=('per call: project value','project data')
VX['crates/forge-check/src/exec/keys/ops/versions.rs:91']=('per call: project range','project data')
VX['crates/forge-app/src/servers.rs:372']=('per lookup: installed version','project data')
VX['crates/forge-app/src/apply/ask.rs:28']=('per apply: Claude Code version output','third-party output')
VX['crates/forge-app/src/apply/ask.rs:37']=('per apply: constant CLAUDE_CODE_MIN parsed at use, failure silently skips the 12.6 refusal; finding ERR (smell)','let Ok(..) else return Ok(())')
VX['crates/forge-app/src/apply/ask.rs:66']=('per apply: constant FORGE_VERSION','one per process')
for p,l in rows('ver.txt'):
    v,w=VX[f'{p}:{l}']; add('version-parse',p,l,v,w)
# ---------- keypaths
KX={
'crates/forge-model/src/doc.rs:11':('per navigate: pack key paths (condition key.at, role sources, workspace keys) parsed at use, failure silent (.ok()?); finding DR1 (defect)','model KeyPath is a String (values.rs:259)'),
'crates/forge-model/src/deps.rs:332':('per manifest read: DepRead.key parsed at use, failure silently empty; finding DR1','model DepRead.key String'),
'crates/forge-tools/src/read/json.rs:22':('per output value: reader json paths parsed at use per item, failure silently empty; finding DR1+PERF','tool reader paths'),
'crates/forge-check/src/exec/keys/ops.rs:98':('per assertion call: paths silently dropped; finding DR1/ERR','filter_map(..ok())'),
'crates/forge-check/src/exec/keys/ops.rs:133':('per doc: KeyIf.key parsed at use, failure reads as false; finding DR1/ERR','let Ok else false'),
'crates/forge-check/src/exec/keys/ops.rs:159':('per message placeholder: {entry.<path>} parsed at use, failure empty','message rendering'),
'crates/forge-check/src/exec/keys/ops/requirements.rs:144':('per call: set keys parsed at use, silently dropped; finding DR1/ERR','filter_map'),
'crates/forge-check/src/exec/files/sets.rs:260':('per file read: key parsed at use, failure silent; finding DR1','.ok()?'),
'crates/forge-check/src/exec/keys.rs:64':('per rule run: assertion keys parsed at use, failure is a run-time skip; finding DR1','not checked at load'),
}
for p,l in rows('kp.txt'):
    v,w=KX[f'{p}:{l}']; add('keypath-parse',p,l,v,w)
# ---------- serde parse
SX={
'crates/forge-sdk/src/setup.rs:33':('per setup call: the setup value deserialised at the SDK boundary','typed JSON boundary (INV5); acceptable'),
'crates/forge-sdk/src/data.rs:26':('per call: extension data deserialised at the SDK boundary; schema-validated at load','INV5 boundary; regex/glob fields inside it are not compiled at load (finding DR1 on the extension sites)'),
'crates/forge-sdk/src/version.rs:64':('serde helper for DepVersion','owner'),
'crates/forge-sdk/src/action.rs:337':('per call: pack settings deserialised at the SDK boundary','INV5 boundary'),
'crates/forge-sdk/src/action.rs:411':('per call: action with deserialised at the SDK boundary (clones the map)','INV5 boundary'),
'crates/forge-services/src/types/client.rs:245':('per request: wire request of the type service','process protocol'),
'crates/forge-tools/src/config/dialect.rs:432':('per config read: project config file','project data'),
'crates/forge-extensions/src/kubernetes/manifests.rs:42':('per call: with at the SDK boundary','INV5'),
'crates/forge-extensions/src/support/mod.rs:217':('per call: with at the SDK boundary','INV5'),
'crates/forge-apply/src/setup/edit.rs:65':('per apply: project YAML, failure reads as unparseable','project data'),
'crates/forge-core/src/world/http.rs:163':('per downloads file read: machine config','not pack data'),
'crates/forge-core/src/world/http.rs:164':('per downloads file read','not pack data'),
'crates/forge-extensions/src/supply_chain/new_deps/mod.rs:138':('per call: with at the SDK boundary','INV5'),
'crates/forge-extensions/src/supply_chain/new_deps/mod.rs:139':('per call: data at the SDK boundary','INV5'),
'crates/forge-apply/src/desired/commit.rs:51':('per apply: project YAML','project data'),
'crates/forge-extensions/src/openapi/specs.rs:53':('per call: with at the SDK boundary','INV5'),
'crates/forge-extensions/src/docs/mentions.rs:90':('per call: data at the SDK boundary','INV5'),
'crates/forge-capabilities/src/config.rs:79':('per hook capability path: selector.yaml read and parsed each call; hook drops the error (finding ERR at runtime/mod.rs:149)','machine config'),
'crates/forge-capabilities/src/config.rs:82':('as config.rs:79','machine config'),
'crates/forge-capabilities/src/triggers.rs:173':('once per hook process (OnceCell); embedded engine data parsed at use, hook drops failure (finding ERR)','not pack data; built in'),
'crates/forge-capabilities/src/triggers.rs:175':('as triggers.rs:173','built in'),
'crates/forge-core/src/version.rs:74':('serde helper','owner'),
'crates/forge-core/src/version.rs:147':('serde helper','owner'),
'crates/forge-extensions/src/python/alembic/squawk.rs:55':('per call: with at the SDK boundary','INV5'),
'crates/forge-ecosystems/src/typescript/mod.rs:135':('per read: pnpm lock YAML','project data'),
'crates/forge-ecosystems/src/docker/mod.rs:63':('per call: data at the SDK boundary','INV5'),
'crates/forge-extensions/src/docker/nonroot.rs:37':('per call: data at the SDK boundary','INV5'),
'crates/forge-extensions/src/docker/compose/setup.rs:49':('per call: data at the SDK boundary','INV5'),
'crates/forge-extensions/src/docker/compose/setup.rs:50':('per call: settings at the SDK boundary','INV5'),
'crates/forge-extensions/src/docker/compose/services.rs:153':('per file: project compose YAML','project data'),
'crates/forge-extensions/src/docker/compose/advice.rs:30':('per call: data at the SDK boundary','INV5'),
'crates/forge-extensions/src/docker/compose/advice.rs:31':('per call: settings at the SDK boundary','INV5'),
'crates/forge-extensions/src/python/condor.rs:145':('per call: data at the SDK boundary','INV5'),
'crates/forge-extensions/src/terraform/tflint.rs:77':('per call: data at the SDK boundary','INV5'),
'crates/forge-app/src/pack/project.rs:23':('per pack command: forge.yaml','project data'),
'crates/forge-app/src/pack/mod.rs:73':('per pack dump: pack file reparsed from disk after load, failure silently null','pack dump shows the file as written; silent null is a smell (outside G13 scope: dump only)'),
'crates/forge-app/src/host/wire.rs:210':('per hook event: Claude Code input, unwrap_or_default','host edge'),
'crates/forge-check/src/exec/astgrep.rs:36':('per rule run: ast-grep rule object (pack data) deserialised and compiled at use after a load-time compile that is discarded; finding DR1','compile() called by check_ast_grep at load and by compiled() at run'),
}
for p,l in rows('serde.txt'):
    v,w=SX[f'{p}:{l}']; add('serde-parse',p,l,v,w)
# ---------- catalog loads
CX={
'crates/forge-cli/src/internal.rs:51':('once per internal command','one load per process'),
'crates/forge-app/src/capability.rs:28':('once per forge use','one load per process'),
'crates/forge-app/src/servers.rs:64':('once per servers command','one load'),
'crates/forge-app/src/apply/mod.rs:70':('once per apply','one load'),
'crates/forge-app/src/project.rs:114':('the catalog-of-a-level owner','owner; copied by hook planning.rs:71-81 (finding DUP)'),
'crates/forge-app/src/activate.rs:132':('once per activate; load failure silently prints nothing','.ok(); outside the hook path; ERR smell noted, not a G13 finding'),
'crates/forge-app/src/status.rs:91':('once per status command','one load'),
'crates/forge-app/src/status.rs:101':('once per explain command','one load'),
'crates/forge-app/src/status.rs:131':('once per diff/status variant','one load'),
'crates/forge-app/src/check.rs:73':('once per forge check','one load'),
'crates/forge-app/src/pack/test.rs:50':('once per pack test','one load'),
'crates/forge-app/src/pack/mod.rs:48':('once per pack validate','one load'),
'crates/forge-app/src/pack/mod.rs:81':('once per pack dump','one load'),
'crates/forge-app/src/hook/runtime/planning.rs:78':('once per hook process (OnceCell); but also loaded on every plan-cache hit by tools_same (finding DRIFT/PERF); copy of project::catalog (finding DUP)','see planning.rs:185'),
'crates/forge-app/src/exec.rs:77':('per forge exec launch (launch cache miss); failure silently None','.ok()?; launcher path; ERR smell'),
}
for p,l in rows('cat.txt'):
    v,w=CX[f'{p}:{l}']; add('catalog-load',p,l,v,w)
FX={
'crates/forge-check/src/functions/tests.rs:232':('per test-edits run: every test-block ast-grep rule compiled; also compiled by the hook in the same PostToolUse process; findings DR1+PERF','runtime/mod.rs:334'),
'crates/forge-app/src/pack/judge.rs:65':('once per pack judge','one per process'),
'crates/forge-app/src/hook/runtime/planning.rs:149':('per hook plan(): deep clone of every Tool; repeated in the same process; finding PERF','with :186, check.rs:165, runtime/mod.rs:497'),
'crates/forge-app/src/hook/runtime/planning.rs:186':('per plan-cache check: deep clone of every Tool after a full catalog load; finding PERF/DRIFT','tools_same'),
'crates/forge-app/src/hook/runtime/planning.rs:222':('once per hook process (OnceCell)','cached'),
'crates/forge-app/src/check.rs:165':('per ready(): ToolBase::new clones ToolSpecs again; in the hook process after planning.rs:149; finding PERF','same process'),
'crates/forge-app/src/pack/test.rs:77':('once per pack test','one'),
'crates/forge-app/src/pack/test.rs:81':('once per pack test','one'),
'crates/forge-app/src/hook/runtime/mod.rs:334':('per test_edits port call: compiles every test-block rule; finding DR1+PERF','see functions/tests.rs:232'),
'crates/forge-app/src/hook/runtime/mod.rs:497':('per activations(): ToolBase + FactsUnits built; once per SessionStart','one per event'),
'crates/forge-app/src/project.rs:233':('per Loaded::plan: ToolSpecs clone; again in ready() check.rs:165 for forge check; finding PERF (same as hook)','check.rs:195 then :165'),
'crates/forge-check/src/exec/pattern.rs:143':('per grep-records rule run: CommandModels rebuilt from the catalog (clones every command model, re-validates aliases); hook already holds one (planning.rs:222); finding DR1+PERF','alias check is a load validation done downstream'),
'crates/forge-app/src/wiring.rs:292':('per ToolBase::new: ToolSpecs clone','the call made by check.rs:165 and runtime/mod.rs:497'),
}
for p,l in rows('fromcat.txt'):
    v,w=FX[f'{p}:{l}']; add('catalog-derived',p,l,v,w)
# ---------- hook functions
HX={
'scan':('per summary: one git spawn','once per SessionStart summary'),
'status':('per call: git status + hash-objects spawns; called once per Stop/ask/snapshot','by design'),
'write_base':('per UserPromptSubmit snapshot: copies files within budget','by design'),
'summary':('per SessionStart: git log','by design'),
'git_paths':('per bash tree: rev-parse spawn','by design, once per tree call'),
'tree':('per bash snapshot: git add/write-tree spawns','by design'),
'changed':('per PostToolUse(Bash): git diff-tree spawn','by design'),
'policies':('reads the session plan (cached in Cells)','no repeat'),
'test_edit_ask':('reads the session plan; then test_edits port (compiles test blocks)','see runtime test_edits'),
'keep_before':('per PreToolUse: bash snapshot','by design'),
'nearest':('per scope resolve: is_file walk up','once per process'),
'resolve_at':('per process: git toplevel spawn + record is_file','once per process'),
'read_json':('per state read','once per process'),
'read':('per state load','once per process'),
'bash':('per call: reads the bash snapshot meta','small state read'),
'mirror':('per outside edit: reads mirror metadata','by design'),
'server_tool':('reads session plan','cached'),
'server_paths':('reads session plan','cached'),
'untold':('reads session plan; norms_files reads norms files','one per event'),
'session_start':('reads session plan; summary spawns git','one per event'),
'machine':('note helper','no IO (name match only)'),
'add_file':('per fingerprint: reads and hashes a file','by design (09.20)'),
'add_tree':('per fingerprint: walks .forge/','by design (09.20)'),
'fingerprint':('per cache check and again per store in the same process on a miss; finding PERF (smell)','cache.rs:420 and :433'),
'fresh':('per hook process: reads cache, fingerprints, git ls-files, then tools_same loads the catalog; finding DRIFT/PERF','planning.rs:183-193'),
'store':('per miss: fingerprint again','see fingerprint'),
'stored':('per notes read','small'),
'kept_for_types':('reads session plan','cached'),
'changed_files':('is_file per changed file','by design'),
'approvals':('per PostToolUse edit on a test file: session plan, then test_edits port (TestBlocks + base_text)','PERF with the run\'s test-edits function (finding)'),
'post_tool_types':('reads session plan; collected polls store','by design'),
'named_actions':('per setup_edits: walks plan/facts/catalog','one per run'),
'setup_edits':('per run: full plan/facts/catalog; base_text per wanted action (git rev-parse + cat-file each); finding PERF (base_text)','runtime/edits.rs:76'),
'modified':('per sweep entry: metadata','by design'),
'last_touched':('per sweep: read_dir','by design'),
'sweep':('per SessionEnd/cleanup: read_dir, removes','by design'),
'catalogues_after':('per PostToolUse edit: full plan + facts; reads each file and base_text per catalogue x file (git spawns each); finding PERF (base_text)','runtime/catalogues.rs:33'),
'read_optional':('per config read','once per process'),
'catalog':('once per process (OnceCell); copy of project::catalog; finding DUP','project.rs:108-115'),
'configs':('once per process','OnceCell'),
'facts':('once per process','OnceCell'),
'repo_files':('ls-files once per process (OnceCell listing)','cached'),
'plan':('once per process (OnceCell); ToolSpecs clone; finding PERF','planning.rs:149'),
'session':('once per process; cache hit still loads the catalog (tools_same); finding DRIFT/PERF','planning.rs:185'),
'models':('once per process','OnceCell'),
'guard':('once per process; loads catalog for policies','OnceCell'),
'tell':('per types effect: session plan + service lookup','by design'),
'start':('per SessionStart: register/ping/spawn detached server under lock','by design (one lifecycle)'),
'asked':('per type check: full plan/facts/catalog','once per process'),
'errors':('per type check: base_text per file (git spawns each), service ping; finding PERF (base_text)','runtime/types.rs:217'),
'run':('per after_edit/turn_end: ready() builds ToolBase (ToolSpecs clone) + FactsUnits; finding PERF (ToolSpecs)','check.rs:165'),
'triggers':('once per process (OnceCell); embedded triggers parse failure silently disables capabilities; finding ERR','Triggers::embedded().ok()'),
'base_text':('per call: git rev-parse HEAD and git cat-file per file, no reuse across consumers in the same process; finding PERF','show_many exists'),
'capabilities_at':('per trigger: full plan, selector.yaml read+parse (error dropped), transcript read, Capabilities::gather; findings ERR + PERF (gather twice with loads)','runtime/mod.rs:149,165,445'),
'has_role':('facts once per process','OnceCell'),
'role_is_empty':('facts once per process','OnceCell'),
'personal_layers':('per SessionStart: is_file per tool','by design'),
'norms_files':('per event that tells norms: reads norms files','one per event'),
'only_reads':('models once per process','OnceCell'),
'line':('per shell call: Line::parse once, passed down','no repeat in PreToolUse'),
'manifest_adds':('per PreToolUse edit of a manifest: reads file, facts','one per event'),
'test_edits':('per call: full plan/facts, compiles TestBlocks, base_text + read; finding DR1+PERF','runtime/mod.rs:334'),
'collected':('per call: polls the store until budget','by design'),
'streaming_input':('per PostToolUse type decision: up to ANCESTORS ps spawns','one per event'),
'loads':('per shell call naming forge: Capabilities::gather again after capabilities_at in the same PostToolUse; finding PERF (smell)','runtime/mod.rs:445'),
'excluded':('facts once per process','OnceCell'),
'activations':('per SessionStart: ToolBase + machine + FactsUnits + activate::of','one per event'),
}
HX[('crates/forge-app/src/hook/runtime/mod.rs','bash',102)]=('per call: BashTrees with the cached git executable (OnceCell in the Git port)','no repeat')
HX[('crates/forge-app/src/hook/runtime/mod.rs','bash',355)]=('per call: store read of the bash snapshot meta','small state read')
HX[('crates/forge-app/src/hook/runtime/mod.rs','plan',206)]=('Ports::plan = planning.session(): once per process','OnceCell')
HX[('crates/forge-app/src/hook/runtime/mod.rs','guard',258)]=('per PreToolUse: guard once per process; session plan again (cached)','OnceCell')
seen=set()
for x in open(D+'hookgrep.txt'):
    p,l,_=x.split(':',2); l=int(l)
    lines=open(R+p).read().split('\n')
    name=None;fl=0
    for i in range(l-1,-1,-1):
        m=re.search(r'\bfn\s+([a-z_0-9]+)',lines[i])
        if m: name=m.group(1); fl=i+1; break
    if name is None or lines[l-1].lstrip().startswith('use '): continue
    key=(p,name,fl)
    if key in seen: continue
    seen.add(key)
    v,w=HX.get((p,name,fl),HX[name])
    items.append({"item":f"hook-fn {p}:{fl} {name}","verdict":v,"why":w,"evidence":f"{p}:{fl} {src(p,fl)!r}"})
with open(O+'c13-perf.items.jsonl','w') as f:
    for it in items: f.write(json.dumps(it)+'\n')
print(len(items), len({i['item'] for i in items}))
