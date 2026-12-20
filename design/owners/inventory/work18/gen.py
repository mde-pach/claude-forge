import csv, json, re, sys
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
R='crates/forge-cli/tests/refusals.rs'
C='crates/forge-core/tests/core.rs'
G='crates/forge-guard/tests/guard.rs'
M='crates/forge-model/tests/conditions.rs'
P='crates/forge-packs/tests/schemas.rs'
F='crates/forge-tests/tests/forge/'
H='crates/forge-tests/src/'
rows=list(csv.reader(open(S+'/lists/t18.tsv'),delimiter='\t'))[1:]
O={}
def o(i,concept,family,kind,same=(),rules=(),note=''):
    O[i]=dict(concept=concept,family=family,kind=kind,same_as=list(same),rules=list(rules),note=note)
TH='test-harness'
# refusals.rs Load
o(1485,'in-memory project files of a load','test-harness','local',note='constructor of the in-memory .forge/ the refusal tests load')
o(1486,'project pack files below .forge/packs',TH,'copy',[H+'project.rs:242',H+'pack.rs:138'],note='re-derives Project::pack / Pack::write_into in memory: prefixes packs/ to Pack::files()')
o(1487,'project item files of a pack layout below .forge',TH,'copy',[H+'project.rs:254',H+'pack.rs:148'],note="re-derives Pack::write_items by skip(1) and path[1..]; differs: includes child packs' files, write_items writes only self.files")
o(1488,'project rule file .forge/rules/<rel>.yaml',TH,'copy',[H+'project.rs:260'],note='same body as Project::rule')
o(1489,'load issues of the packs as forge pack validate --json prints them',TH,'copy',['crates/forge-app/src/pack/mod.rs:46','crates/forge-app/src/pack/mod.rs:41',R+':17'],['DUP','DOC'],note='re-does validate: Catalog::load + Error filter + issue json; differs: BundledChecks::Trusted (validate: Full), drops severity, failed = Err not any(Error)')
o(1490,'load errors of a refused load',TH,'copy',[H+'state.rs:119'],['DUP'],note='harness load_errors asserts exit 1 of pack validate; this asserts Err && non-empty')
o(1491,'assertion that the packs load',TH,'copy',[H+'state.rs:165'],['DUP'],note='same contract as Project::assert_loads, in memory')
o(1492,'assertion of a load issue in a file saying a message',TH,'copy',[H+'state.rs:127'],['DUP'],note='body verbatim the harness Project::assert_refused')
o(1493,'assertion of a load issue at a file and JSON pointer',TH,'copy',[H+'state.rs:140'],['DUP'],note='body verbatim the harness Project::assert_refused_at')
o(1494,'assertion of a load issue whose message contains a text',TH,'copy',[H+'state.rs:154'],['DUP'],note='body verbatim the harness Project::assert_refused_saying')
o(1502,'rule calling the bundled docker-nonroot check',TH,'copy',[F+'s02_packs/items.rs:223'],['DUP'],note='verbatim copy')
o(1503,'marker rule replacing ids',TH,'copy',[F+'s02_packs/items.rs:8'],['DUP'],note='verbatim copy')
o(1525,'role document over a default description',TH,'copy',[F+'s03_conditions/roles.rs:25'],['DUP'],note='verbatim copy; doc says "A role `name`" but takes no name')
o(1530,'policy with one decider guard',TH,'copy',[F+'s04_rules/policies.rs:35',G+':184'],['DUP'],note='verbatim copy of policies.rs; guard.rs decider is the same without tests')
for i,ln in ((1532,712),(1546,914),(1549,968)):
    others=[R+':'+str(x) for x in (712,914,968) if x!=ln]
    o(i,'rule document without a field',TH,'copy',others,['DUP'],note='three identical copies in one file (one per module)')
o(1537,'rule with one files enforcement and a head/files match case',TH,'copy',[F+'s04_rules/rules/files_run.rs:9'],['DUP'],note='verbatim copy; same name as s08_runs.rs:63 files_rule (other concept)')
for i,ln in ((1538,804),(1552,996),(1559,1105)):
    others=[R+':'+str(x) for x in (804,996,1105) if x!=ln]
    o(i,'enforcement entry appended to a rule',TH,'copy',others,['DUP'],note='three identical copies in one file')
o(1539,'rule with one enforcement and a src/a.txt match case',TH,'copy',[F+'s04_rules/rules.rs:18'],['DUP'],note='verbatim copy')
o(1550,'grep rule over .txt files with a grep entry',TH,'copy',[F+'s04_rules/rules/patterns.rs:20'],['DUP'],note='verbatim copy')
o(1551,'ast-grep print rule with extra entry fields',TH,'copy',[F+'s04_rules/rules/patterns.rs:9'],['DUP'],note='verbatim copy')
o(1560,'ruff S307 rule with a tool entry',TH,'copy',[F+'s04_rules/rules/tool_keys.rs:9'],['DUP','NAME'],note='verbatim copy; same name as refusals.rs:1183 ruff_rule which builds another rule')
o(1565,'ruff rule switching codes on python files',TH,'copy',[F+'s06_tools/support.rs:17'],['DUP','NAME'],note='verbatim copy of support.rs ruff_rule; same name as refusals.rs:1112')
o(1573,'gg tool with version ranges',TH,'copy',[F+'s06_tools/versions.rs:16'],['DUP'],note='verbatim copy (with its TODO const, versions.rs:22)')
# core.rs
o(1971,'key segments of a dotted key path',TH,'local',['crates/forge-packs/src/model/support.rs:545','crates/forge-capabilities/src/triggers.rs:48'],note='split on every dot, no quoting; test input only')
o(1978,'key-path test document',TH,'local')
o(1996,'whether a version range holds a version (prerelease excluded)',TH,'delegate',['crates/forge-core/src/version.rs:109'])
o(2014,'proptest strategy of JSON values',TH,'local')
# guard.rs
for i,f in ((2754,'code'),(2755,'builtins'),(2756,'grammars'),(2757,'data_schema'),(2758,'check_ast_grep')):
    o(i,'inventory of compiled pack code for an in-memory load ('+f+')',TH,'copy',[M+':'+str({'code':21,'builtins':25,'grammars':29,'data_schema':33,'check_ast_grep':37}[f]),'crates/forge-sdk/src/registry.rs:301'],['DUP'],note='test stub of Inventory; conditions.rs has the same NoCode'+(' (builtins differ: guard returns forge_guard::builtins, conditions none)' if f=='builtins' else ''))
o(2759,'in-memory surroundings holding files below the root',TH,'local')
o(2760,'fact value of the surroundings',TH,'test',['crates/forge-app/src/hook/runtime/mod.rs:187'],note='test double of Surroundings::fact')
o(2761,'whether a path exists in the surroundings',TH,'test',['crates/forge-app/src/hook/runtime/mod.rs:187'],note='test double')
o(2762,'whether a path is executable in the surroundings',TH,'test',['crates/forge-app/src/hook/runtime/mod.rs:187'],note='test double: any existing file is executable')
o(2763,'turn changes of the surroundings',TH,'test',['crates/forge-app/src/hook/runtime/mod.rs:187'],note='test double; None maps to TurnChanges::Unknown')
o(2764,'whether a path has a role',TH,'test',note='test double: always false')
o(2765,'whether a role matches no file',TH,'test',note='test double: always true')
o(2766,'policy of the in-memory acme pack',TH,'local')
o(2767,'command model of the in-memory acme pack',TH,'local')
o(2768,'ecosystem of the in-memory acme pack',TH,'local')
o(2769,'guard of an in-memory project pack over the bundled command models',TH,'copy',['crates/forge-app/src/hook/runtime/planning.rs:237',M+':66',R+':57'],['DUP'],note='third in-memory catalog load in tests (refusals, conditions); FileTree::empty bundled + bundled_commands walk instead of FileTree::bundled; Permissions::All vs product Hooked')
o(2770,'bundled command models',TH,'copy',['crates/forge-packs/src/source.rs:67','crates/forge-app/src/hook/runtime/planning.rs:237'],['DUP','DR9'],note='second reader of packs/**/commands/*.yaml: parse_strict + serde, skipping the loader (fact refs, id rules) that FileTree::bundled+Catalog::load apply')
o(2771,'command model files below a packs directory',TH,'copy',['crates/forge-packs/build.rs:71',H+'files.rs:51'],['DUP'],note='own recursive walk of packs/; bundled tree is built by forge-packs build.rs')
o(2772,'policy with one command guard',TH,'copy',[F+'s04_rules/policies.rs:17'],['DUP'],note='policies.rs guard adds tests; this one relies on Acme::guard to add them')
o(2773,'deny deploy prod guard',TH,'copy',[F+'s04_rules/policies.rs:26'],['DUP'],note='same guard as deploy_guard, wrapped in Acme')
o(2774,'policy with one decider guard (no tests)',TH,'copy',[F+'s04_rules/policies.rs:35',R+':673'],['DUP'])
o(2775,'ask-on-ephemeral-exec pack',TH,'local',[F+'s04_rules/policies/guards.rs:193'])
o(2776,'guard answer on a tool call judged from the root',TH,'delegate',['crates/forge-guard/src/guard.rs','crates/forge-app/src/host/mod.rs:59'],['NAME'],note='host tool name of a file tool made with Debug ({tool:?}); product names it with strum Display (host/mod.rs:59)')
o(2777,'reason of the guard answer on a Bash line',TH,'delegate',['crates/forge-guard/src/guard.rs:155'],note='uses Guard::parse, which only tests call')
o(2778,'assertion that a line is denied, with its reason',TH,'local',[H+'session.rs:584'])
o(2779,'assertion that a line has no opinion',TH,'local')
o(2800,'bundled command models, read once',TH,'delegate',['crates/forge-guard/src/guard.rs:150'],note='only caller of Guard::models')
o(2801,'start directory and home of a parse',TH,'local',['crates/forge-guard/src/guard.rs:156','crates/forge-app/src/hook/runtime/mod.rs:255'])
# conditions.rs
for i,f,ln in ((3120,'code',21),(3121,'builtins',25),(3122,'grammars',29),(3123,'data_schema',33),(3124,'check_ast_grep',37)):
    o(i,'inventory of compiled pack code for an in-memory load ('+f+')',TH,'copy',[G+':'+str({21:33,25:37,29:41,33:45,37:49}[ln]),'crates/forge-sdk/src/registry.rs:301'],['DUP'],note='same stub as guard.rs NoCode')
o(3125,'form entries read by ecosystem code',TH,'test',['crates/forge-sdk/src/ecosystem.rs:217'],note='stub: none')
o(3126,'locked packages read by a lock reader',TH,'test',['crates/forge-sdk/src/ecosystem.rs:217'],note='stub: none')
o(3127,'normalised package name',TH,'test',['crates/forge-sdk/src/ecosystem.rs:217'],note='stub: identity')
o(3128,'bytes of a repository file in memory',TH,'test',['crates/forge-model/src/ports.rs:51','crates/forge-model/src/facts.rs:78'])
o(3129,'truth of a pack condition at plan time in the root unit',TH,'delegate',[G+':120',R+':57'],['DUP'],note='in-memory catalog load re-written a third time (Inputs+FileTree::project_from_files+NoCode)')
# schemas.rs
o(3654,'committed files below a directory by relative path',TH,'copy',[H+'files.rs:45'],['DUP','ERR'],note='same walk as forge_tests::files::tree (text vs bytes); unreadable entries silently skipped')
o(3655,'files below a directory by relative path (walk)',TH,'copy',[H+'files.rs:51','crates/forge-packs/build.rs:71'],['ERR'],note='read_dir errors and non-UTF-8 files dropped silently')
# forge-tests support
o(4449,'marker rule replacing ids',TH,'copy',[R+':234'],['DUP'],note='verbatim copy')
o(4450,'grep rule over a data table of words',TH,'local')
o(4463,'rule calling the bundled docker-nonroot check',TH,'copy',[R+':224'],['DUP'],note='verbatim copy')
o(4466,'shell rule flagging MARK lines',TH,'local')
o(4492,'forge check --json run with one more variable',TH,'local',[F+'s03_conditions/facts.rs:156'],note='facts.rs s03_32 re-writes the same call inline without the ran check')
o(4494,'frozen .acfg rule',TH,'local')
o(4501,'acmeeco project whose gg comes from its environment',TH,'local')
o(4502,'environment bin holding gg',TH,'local',[H+'gg.rs:26'])
o(4508,'whether a probe pack is active at the root',TH,'local',[F+'s03_conditions/conditions.rs:21',F+'s03_conditions/facts.rs:104'],['DUP'],note='conditions.rs s03_1 re-writes it as closure `active`')
o(4523,'probe pack active where unit.flag is',TH,'local')
o(4524,'probe files of a directory',TH,'local')
o(4525,'workspace ecosystem pack with members and skip',TH,'local',[H+'fixtures.rs:143',F+'s03_conditions/conditions.rs:66'],note='conditions.rs s03_3_b writes a subset inline')
o(4539,'marker rule with a rule-level when',TH,'local',[H+'fixtures.rs:24'],note='fixtures has the pack-level marked_when; this rule-level one lives in s03 only')
o(4540,'deps.toml text declaring requirements',TH,'local',note='quotes with Rust Debug ({r:?}), not TOML escaping')
o(4541,'lock text of [[package]] tables',TH,'local')
o(4542,'marker pack active on an acmedeps dependency range',TH,'delegate',[H+'fixtures.rs:24'])
o(4543,'whether a run has the dependencies-not-installed note',TH,'local',[H+'report.rs'])
o(4545,'project declaring six with the ty rule',TH,'local')
o(4546,'PATH with a manager bin first',TH,'copy',[H+'project.rs:171'],['DUP'],note="re-derives base_env's PATH; differs: drops the sandbox bin (claude-forge, forge) that base_env puts first")
o(4550,'forge status run of a JavaScript project',TH,'local')
o(4555,'grep rule over the files of a role',TH,'delegate',[H+'fixtures.rs:87'])
o(4556,'grep rule over the files of a language',TH,'local')
o(4557,'role document over a default description',TH,'copy',[R+':599'],['DUP'],note='verbatim copy; doc says "A role `name`" but takes no name')
o(4562,'role reading its patterns from acme.toml',TH,'local')
o(4566,'which marker rules are in effect, as a text',TH,'local',[F+'s03_conditions/conditions.rs:106'],['NAME'],note='named pack_states, doc and body give rule entries of the rules section')
o(4707,'norms files a project holds',TH,'copy',['crates/forge-apply/src/desired/norms.rs:37',F+'s10_apply.rs:39'],['DUP','ERR'],note='re-derives the forge-*.md naming; unreadable dir/file -> empty')
o(5113,'pack t with a child pack',TH,'local')
o(5114,'project with pack t and a TODO/FIXME file',TH,'local')
o(5181,'project with t/no-todo and extra rules',TH,'local',[F+'s08_runs.rs:46'])
o(5182,'grep rule with a severity',TH,'local')
o(5183,'project with one rule t/no-todo',TH,'local',[F+'s08_runs.rs:28'],note='grep_project(&[]) with another rule body; two builders of the same project')
o(5184,'session with its turn opened after apply',TH,'local')
o(5185,'rule with a files action and a clean whole action',TH,'local',[F+'s04_rules/rules/files_run.rs:9',R+':795'],['NAME'],note='same name as files_run.rs/refusals.rs files_rule, another concept')
o(5411,'acme pack with a norm and the TODO rule',TH,'local')
o(5412,'committed project holding normed, not applied',TH,'local')
o(5413,'owned norms file apply wrote',TH,'copy',['crates/forge-apply/src/desired/norms.rs:37',F+'s05_norms_capabilities_setups.rs:21'],['DUP'],note='third test-side copy of the forge-*.md norms naming')
o(5414,'text without forge block marker lines',TH,'copy',['crates/forge-apply/src/edit/block.rs:9',F+'s10_apply/tools.rs:196'],['DUP'],note='matches any line containing "# forge:", not only the BEGIN/END markers')
o(5415,'project shared settings JSON',TH,'delegate',[H+'fixtures.rs:384'])
o(5416,'record key path joined by dots',TH,'copy',['crates/forge-apply/src/record.rs:318','crates/forge-apply/src/place.rs:135',H+'record.rs:14'],['DUP'],note='re-parses the TOML array text by splitting on ","; a segment holding "," gives a wrong path')
o(5417,'committed project with python and normed',TH,'local',[F+'s10_apply.rs:29'],note='re-writes fresh() plus two files instead of calling it')
o(5517,'acme pack with TODO, NOTE, skip rules and shipit policy',TH,'local')
o(5518,'agent texts of a check run',TH,'local',[F+'s04_rules/rules/tool_keys.rs:264'],['DUP'],note='same mapping inline in tool_keys.rs; no harness helper')
o(5558,'pack of rules running unavailable tools',TH,'copy',[F+'s09_session/start.rs:165'],['DUP'],note='verbatim copy of the pub(crate) start.rs unchecked')
o(5562,'status line of a session',TH,'local')
o(5568,'applied project pinning a forge version with its launcher stub',TH,'local')

# test notes
TN={
1517:'02.48',1518:'02.49',
1501:'MISNUMBERED: pins 02.14 (a pack naming itself or its subtree), named 02.16; activation.rs:178 also claims 02.16',
4436:'pins --version names claude-forge; again in s11_15 and s11_34',
4437:'60 code lines; MAP has forge-hooks (no such crate) and forge-launcher at layer 1 (ARCHITECTURE: none); runs cargo metadata',
4439:'second half (id field refused) also pinned by refusals s02_49 / s06_1',
4442:'same setup and assertions as conditions.rs s03_3 (pack when vs rule when)',
4447:'02.14 cycle half; the self/subtree half is in refusals.rs under the wrong id s02_16',
4448:'02.16; refusals.rs:203 also uses the id s02_16 for another behaviour',
4467:'re-writes the name=x refused rule setup (also s02_52, s02_53, s02_58, s02_61)',
4468:'re-writes the name=x refused rule setup',
4469:'re-writes the name=x refused rule setup',
4471:'exit 1 on a load issue also pinned by s02_51 and s02_61; re-writes the name=x setup',
4474:'exit 1 on a load issue also pinned by s02_51, s02_58',
4483:'same as s02_9 (activation.rs:68) with a rule-level when',
4485:'uses entry(&report["rules"],id).is_some() inline, as s03_32/s03_33/pack_states',
4488:'overlaps s03_32 (machine fact unknown at plan time, met with ACME_MODE)',
4516:'overlaps s03_10; re-writes checked_with inline',
4514:'closure kinds re-writes active_at_root for three packs',
4537:'overlaps s03_3_c (exclude-newer findings at root, apply)',
4538:'overlaps s03_23_b',
4567:'53 lines; knows the store file name "memory" (forge-core/src/world/home.rs:235) though 09.106 says store files are not observable',
5526:'launcher note "This project pins Forge 0.0.1" also pinned by s11_35',
5532:'explain acme/nope exit 2 also in s11_22 and s11_31',
5533:'same as s11_34 and smoke_version',
5534:'re-builds the Forge command by hand (Command::new + env_clear + base_env) since the harness cannot close stdout',
5540:'explain acme/nope exit 2 also in s11_14 and s11_31',
5542:'diff exit 1 after settings drift also in s11_31',
5549:'repeats s11_14/s11_22 (explain exit 2), s11_24 (diff exit 1), s11_36 (no git exit 2)',
5551:'hand list of hook events: a new event is not covered',
5552:'same as s11_15',
5553:'same note as s11_8',
5554:'no-git exit 2 also in s11_31',
5560:'uses unchecked(), a copy of s09_session/start.rs:165',
5524:'hand list of note kinds',
5537:'SECTIONS order and the text headings list repeat s11_18',
2799:'policy JSON verbatim the one in s04_rules/policies/permissions.rs:79; tool name via Debug',
2780:'also pinned through the hook in s04_rules/policies/guards.rs:35 (by design, README)',
1495:'',
}
def test_concept(label,line):
    m=re.match(r's(\d\d)_(\d+)_(.*)',label)
    if m:
        return f"{m.group(1)}.{m.group(2)} "+m.group(3).replace('_',' ')
    return label.replace('_',' ')
out=[]
for r in rows:
    i,f,line,end,label,role=int(r[0]),r[1],int(r[2]),r[3],r[4],r[5]
    if i in O:
        d=O[i]
    else:
        assert role=='test',(i,label,role)
        fam='tests'
        note=TN.get(i,'')
        rules=[]
        if i==1501: rules=['NAME']
        if i in (4437,4567): rules=['SIZE']
        if i in (5532,5540,5549,5533,5552,4436,5526,5553,5554,5542,4471,4474,4483,4442,4488,4516,4537,4538): rules=rules+['DUP']
        if i in (2799,): rules=['DUP']
        same=[]
        if f==G and i not in (2802,2803,2804,2789):
            pass
        d=dict(concept=test_concept(label,line),family=fam,kind='test',same_as=same,rules=rules,note=note)
    if role=='test' and i not in O:
        pass
    out.append(dict(id=i,label=label,file=f,line=line,**d))
# same_as by spec number across unit files and the suite
suite={}
for ln in open(S+'/work18/suite_ids.txt'):
    k,v=ln.strip().split(' ',1)
    k=re.match(r's\d\d_\d+',k).group(0)
    suite.setdefault(k,[]).append(v)
UNIT=(G,R,C,M)
MAN={4436:[F+'s11_outputs_cli.rs:271',F+'s11_outputs_cli.rs:630'],4442:[F+'s03_conditions/conditions.rs:42'],4483:[F+'s02_packs/activation.rs:68'],
4447:[R+':203'],4448:[R+':203'],1501:[F+'s02_packs/activation.rs:159',F+'s02_packs/activation.rs:178'],
4471:[F+'s02_packs/validation.rs:23',F+'s02_packs/validation.rs:132'],4474:[F+'s02_packs/validation.rs:23',F+'s02_packs/validation.rs:83'],4467:[F+'s02_packs/validation.rs:83',F+'s02_packs/validation.rs:132'],
4468:[F+'s02_packs/validation.rs:23'],4469:[F+'s02_packs/validation.rs:23'],
4488:[F+'s03_conditions/facts.rs:147'],4516:[F+'s03_conditions/conditions.rs:140'],4537:[F+'s03_conditions/files_units.rs:232'],4538:[F+'s03_conditions/files_units.rs:194'],
5526:[F+'s11_outputs_cli.rs:638'],5553:[F+'s11_outputs_cli.rs:166'],5532:[F+'s11_outputs_cli.rs:413',F+'s11_outputs_cli.rs:570'],5540:[F+'s11_outputs_cli.rs:260',F+'s11_outputs_cli.rs:570'],
5549:[F+'s11_outputs_cli.rs:260',F+'s11_outputs_cli.rs:413',F+'s11_outputs_cli.rs:433',F+'s11_outputs_cli.rs:646'],5542:[F+'s11_outputs_cli.rs:570'],5554:[F+'s11_outputs_cli.rs:570'],
5533:[F+'s11_outputs_cli.rs:630',F+'main.rs:23'],5552:[F+'s11_outputs_cli.rs:271',F+'main.rs:23'],5537:[F+'s11_outputs_cli.rs:339'],5536:[F+'s11_outputs_cli.rs:368'],
2799:[F+'s04_rules/policies/permissions.rs:77'],4514:[F+'s03_conditions/facts.rs:11'],5560:[F+'s09_session/start.rs:165'],
4486:[F+'s03_conditions/facts.rs:147'],5531:[F+'s11_outputs_cli.rs:570']}
for d in out:
    if d['kind']!='test': continue
    m=re.match(r's\d\d_\d+',d['label'])
    others=[]
    if m:
        if d['file'] in UNIT:
            others=[x for x in suite.get(m.group(0),[]) if not x.startswith(d['file']+':')]
            if others:
                d['note']=(d['note']+'; ' if d['note'] else '')+'same spec item also pinned in another test binary'
        else:
            others=[x for x in suite.get(m.group(0),[]) if x.split(':')[0] in UNIT]
            if others:
                d['note']=(d['note']+'; ' if d['note'] else '')+'same spec item also pinned in a unit test file'
    d['same_as']=list(dict.fromkeys(MAN.get(d['id'],[])+others))[:5]
types=[
 dict(type='REGISTRY',file=R,line=17,concept='registry of the code compiled into this Forge',family=TH,kind='copy',same_as=['crates/forge-cli/src/code.rs:7'],note='re-composes registry() line for line; a registration added to code.rs is not followed here'),
 dict(type='Load',file=R,line=28,concept='in-memory .forge/ of a load',family=TH,kind='copy',same_as=[H+'project.rs',H+'state.rs:119'],note='second Project-like type with the same refusal assertion API, in memory'),
 dict(type='SED_FIX',file=R,line=911,concept='shell fix replacing MARK by done',family=TH,kind='copy',same_as=[F+'s04_rules/rules/fix_tests.rs:20'],note='verbatim copy'),
 dict(type='TODO',file=R,line=1301,concept='gg lint template grepping TODO',family=TH,kind='copy',same_as=[F+'s06_tools/versions.rs:22'],note='verbatim copy'),
 dict(type='SETTINGS',file=C,line=281,concept='JSONC settings test document',family=TH,kind='local',same_as=[],note=''),
 dict(type='SETUP_CFG',file=C,line=442,concept='INI test document',family=TH,kind='local',same_as=[],note=''),
 dict(type='ROOT',file=G,line=23,concept='repository root of the guard tests',family=TH,kind='local',same_as=[],note=''),
 dict(type='HOME',file=G,line=24,concept='home of the guard tests',family=TH,kind='local',same_as=[],note=''),
 dict(type='DEPLOY',file=G,line=26,concept='deny deploy reason',family=TH,kind='copy',same_as=[F+'s04_rules/policies.rs:28'],note='same text as deploy_guard'),
 dict(type='FETCH',file=G,line=27,concept='ephemeral-exec ask reason',family=TH,kind='local',same_as=[],note=''),
 dict(type='NoCode',file=G,line=30,concept='inventory with no compiled pack code',family=TH,kind='copy',same_as=[M+':18','crates/forge-sdk/src/registry.rs:301'],note='two NoCode stubs; builtins differ'),
 dict(type='World',file=G,line=56,concept='in-memory surroundings of a guard decision',family=TH,kind='test',same_as=['crates/forge-app/src/hook/runtime/mod.rs:187','crates/forge-check/src/exec/records.rs:122','crates/forge-app/src/pack/policy.rs:29'],note='NAME: World is the ports bundle in ARCHITECTURE; this is a Surroundings double'),
 dict(type='Acme',file=G,line=96,concept='in-memory test pack of policies and command models',family=TH,kind='local',same_as=[],note=''),
 dict(type='COMMANDS',file=G,line=167,concept='bundled command models read from the repository',family=TH,kind='copy',same_as=['crates/forge-packs/src/source.rs:67'],note='second reader of command files'),
 dict(type='MODELS',file=G,line=607,concept='bundled command models, once',family=TH,kind='delegate',same_as=['crates/forge-guard/src/guard.rs:150'],note=''),
 dict(type='NoCode',file=M,line=18,concept='inventory and ecosystem code with no compiled pack code',family=TH,kind='copy',same_as=[G+':30'],note=''),
 dict(type='Files',file=M,line=57,concept='repository held in memory',family=TH,kind='test',same_as=['crates/forge-model/src/ports.rs:51','crates/forge-model/src/facts.rs:78'],note=''),
 dict(type='REPO',file=M,line=83,concept='condition test repository',family=TH,kind='local',same_as=[],note=''),
 dict(type='MAP',file=F+'main.rs',line=34,concept='crate layer map',family='tests',kind='copy',same_as=['ARCHITECTURE.md:56'],note='differs from ARCHITECTURE: forge-hooks (no such crate) at 5, forge-launcher at 1 (ARCHITECTURE: none), forge-tests at 7'),
 dict(type='ONLY',file=F+'main.rs',line=53,concept='crates restricted to named dependencies',family='tests',kind='copy',same_as=['ARCHITECTURE.md:52'],note='pack code and launcher rows agree with ARCHITECTURE'),
 dict(type='DEFAULTS_LINE',file=F+'s05_norms_capabilities_setups.rs',line=41,concept='norms defaults line',family=TH,kind='copy',same_as=['crates/forge-apply/src/desired/norms.rs:14','spec/05-norms-capabilities-setups.md:23'],note='pins the spec text'),
 dict(type='CHILD',file=F+'s07_decisions.rs',line=28,concept='child rule id of the decisions pack',family=TH,kind='local',same_as=[],note=''),
 dict(type='SAYS',file=F+'s08_runs.rs',line=25,concept='message of the gg grep rules',family=TH,kind='copy',same_as=[H+'gg.rs:125',H+'gg.rs:135'],note='literal copy of gg.rs descriptions'),
 dict(type='FORMATTER',file=F+'s08_runs.rs',line=73,concept='shell formatter rewriting files',family=TH,kind='local',same_as=[],note=''),
 dict(type='PRE_COMMIT_CONFIG',file=F+'s10_apply.rs',line=52,concept='pre-commit configuration text',family=TH,kind='local',same_as=[],note=''),
 dict(type='SANDBOX_ON',file=F+'s10_apply.rs',line=70,concept='sandbox policy text',family=TH,kind='local',same_as=[],note=''),
 dict(type='SANDBOX_KEY',file=F+'s10_apply.rs',line=73,concept='settings key the sandbox policy sets',family=TH,kind='local',same_as=[],note=''),
 dict(type='SKIP_RULE',file=F+'s11_outputs_cli.rs',line=15,concept='rule skipping itself with exit 77',family=TH,kind='local',same_as=[F+'s04_rules/rules/files_run.rs:342'],note=''),
 dict(type='NO_ORIG',file=F+'s11_outputs_cli.rs',line=25,concept='forbidden .orig rule',family=TH,kind='local',same_as=[],note=''),
 dict(type='BROKEN_BUILD',file=F+'s11_outputs_cli.rs',line=36,concept='whole run rule failing on a broken file',family=TH,kind='local',same_as=[],note=''),
 dict(type='OFF_HERE',file=F+'s11_outputs_cli.rs',line=47,concept='run rule off where release.cfg is absent',family=TH,kind='local',same_as=[],note=''),
 dict(type='SECTIONS',file=F+'s11_outputs_cli.rs',line=314,concept='report section keys in order',family=TH,kind='copy',same_as=['crates/forge-app/src/status'],note='hand copy of the section table'),
 dict(type='INJECTED',file=F+'s11_outputs_cli.rs',line=214,concept='injected capability text',family=TH,kind='local',same_as=[],note=''),
 dict(type='RULE',file=F+'s03_conditions/environments.rs',line=14,concept='rule id of the gg rules',family=TH,kind='copy',same_as=[H+'fixtures.rs:173'],note='same value as fixtures::RULE'),
 dict(type='RULE',file=F+'s03_conditions/managers.rs',line=11,concept='rule id of the ty rule',family=TH,kind='local',same_as=[],note=''),
 dict(type='RULE_PACK',file=F+'s03_conditions/managers.rs',line=12,concept='pack id of the ty rule',family=TH,kind='local',same_as=[],note=''),
 dict(type='NOT_INSTALLED',file=F+'s03_conditions/managers.rs',line=13,concept='dependencies-not-installed note text',family=TH,kind='local',same_as=[],note=''),
 dict(type='PACKAGE',file=F+'s03_conditions/managers.rs',line=162,concept='package.json with one dev dependency',family=TH,kind='local',same_as=[],note=''),
 dict(type='INSTALLED',file=F+'s03_conditions/managers.rs',line=166,concept='installed node_modules package',family=TH,kind='local',same_as=[],note=''),
]
for d in out:
    if d['id']==1501:
        d['concept']='02.14 a pack naming itself or a pack of its own subtree in its packs atom is refused (named 02.16)'
with open(S+'/p1/t18.jsonl','w') as fh:
    for d in out:
        d['note']=d['note'][:200]
        fh.write(json.dumps({k:d[k] for k in ('id','label','file','line','concept','family','kind','same_as','rules','note')})+'\n')
    for t in types:
        t['note']=t['note'][:200]
        fh.write(json.dumps(t)+'\n')
print(len(out),len(types))
