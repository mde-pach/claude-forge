import json,sys,re,collections,glob
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv/work_c14'
C='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close'
sys.path.insert(0,S)
from verdicts import V
def line(at):
    f,l=at.rsplit(':',1); return open(f).read().split('\n')[int(l)-1].strip()
items=[];findings=[];rows=[]
# ---- (1) type names
dn=json.load(open(S+'/dupnames.json'))
for n,d in dn.items():
    v,why=V[n]
    ev='; '.join(f"{a} `{line(a)[:70]}`" for a in d['ats'])
    if d['prior']: why+=' [prior findings: '+', '.join(d['prior'][:3])+']'
    items.append({'item':f'type name {n}','verdict':v,'why':why,'evidence':ev})
# ---- (2) modules
def fam(f):
    c=f.split('/')[1]; p=f
    if '/tests/' in f: return 'tests'
    if c=='forge-tests': return 'test-harness'
    m={'forge-packs':'packs-loading-model','forge-guard':'guard-commands','forge-sdk':'sdk','forge-ecosystems':'ecosystems','forge-extensions':'extensions','forge-services':'servers','forge-capabilities':'capabilities','forge-apply':'apply-writing','forge-cli':'cli-composition','forge-launcher':'other'}
    if c in m: return m[c]
    if c=='forge-core':
        for k,v in [('world/git','git-change-turn'),('world/home','state-cache'),('world/proc','tool-run'),('world/interrupt','tool-run'),('world/http','tool-resolution-provision'),('world/','other'),('glob','paths-files'),('relpath','paths-files'),('fs.rs','paths-files'),('file_uri','servers'),('hash','state-cache'),('lines','git-change-turn'),('output','notes-text-output'),('shell','notes-text-output'),('template','notes-text-output'),('failure','tool-run'),('archive','tool-resolution-provision'),('release','tool-resolution-provision'),('platform','tool-resolution-provision'),('version','tool-resolution-provision'),('ini','documents-config'),('json','documents-config'),('yaml','documents-config'),('toml','documents-config'),('keypath','documents-config')]:
            if k in p: return v
        return 'other'
    if c=='forge-model':
        for k,v in [('memory','state-cache'),('eval','conditions-plan'),('activation','conditions-plan'),('plan','conditions-plan'),('decisions','conditions-plan'),('inputs','conditions-plan'),('ports','project-facts')]:
            if k in p: return v
        return 'project-facts'
    if c=='forge-tools':
        for k,v in [('resolve','tool-resolution-provision'),('provision','tool-resolution-provision'),('versions','tool-resolution-provision'),('spec.rs','tool-resolution-provision'),('unit.rs','tool-resolution-provision'),('config','documents-config'),('sdk.rs','sdk')]:
            if k in p: return v
        return 'tool-run'
    if c=='forge-check':
        for k,v in [('change','git-change-turn'),('base','git-change-turn'),('writes','git-change-turn'),('added','git-change-turn'),('settle','report-status'),('outcome','report-status'),('catalogue','capabilities'),('types.rs','servers'),('policy','conditions-plan')]:
            if k in p: return v
        return 'tool-run'
    if c=='forge-app':
        for k,v in [('/hook/','hooks-session'),('/host/','hooks-session'),('/report/','report-status'),('status.rs','report-status'),('audit','report-status'),('/apply/','apply-writing'),('writing','apply-writing'),('remove','apply-writing'),('forge_yaml','apply-writing'),('/pack/','packs-loading-model'),('servers','servers'),('types.rs','servers'),('capability','capabilities'),('catalogue','capabilities'),('environments','project-facts'),('activate','project-facts'),('exec.rs','tool-run'),('check.rs','tool-run'),('self_update','other')]:
            if k in p: return v
        return 'cli-composition'
    return 'other'
def concept(doc):
    d=re.sub(r'\[`([^`]*)`\]',r'\1',doc)
    d=d.split('. ')[0]
    d=re.sub(r'\s*\((?:spec|resolution|hidden|chapter|ADR)[^)]*\)','',d)
    d=re.sub(r'\s*\(\d\d\.[^)]*\)','',d)
    return d.strip().rstrip('.')[:140]
FLAG={
 'crates/forge-extensions/src/support/mod.rs':('NAME: mixes concepts','"What the extensions share": request views (Call, Setup), the crate error ExtError and its rendering, tool running and text helpers in one `support` module'),
 'crates/forge-extensions/src/support/text.rs':('NAME: util-style module','"Small text helpers": re-exported relpath functions, whole-word matching, 1-based line numbers and an "a, b and c" joiner; no one concept'),
 'crates/forge-packs/src/model/support.rs':('NAME: mixes concepts','"What items stand on": roles, tools (Tool, Codes, Versions, Errors, Served ...), command models and pack data in one 585-line `support` module, while other tool sections live in tool_*.rs'),
 'crates/forge-packs/src/load/support.rs':('NAME: mixes concepts','loader of roles, tools and command models under the name `support`, with load/support/tool.rs and versions.rs under it'),
 'crates/forge-packs/src/model/values.rs':('NAME: grab-bag module','"Small validated values shared by every item kind": regexes, glob lists, file patterns, places, templates, key paths, anchors; also re-exports wire::True'),
 'crates/forge-packs/src/model/items.rs':('SIZE: mixes concepts','1189 lines, 55 pub types: packs, norms, tool_off, rules and every enforcement wrapper, actions, fixes, tests, policies, guards, sandbox, capabilities, catalogues, setups'),
 'crates/forge-app/src/types.rs':('NAME: `types` names the type service','the module is `forge types <op>`; seven modules across five crates are named types for the type service'),
 'crates/forge-app/src/hook/runtime/types.rs':('NAME: `types` names the type service','the session\'s use of the type service'),
 'crates/forge-check/src/types.rs':('NAME: `types` names the type service','a run\'s type-service questions'),
 'crates/forge-sdk/src/types.rs':('NAME: `types` names the type service','the type-service contract'),
 'crates/forge-ecosystems/src/python/types.rs':('NAME: `types` names the type service','the python type-service code'),
 'crates/forge-ecosystems/src/typescript/types.rs':('NAME: `types` names the type service','the typescript type-service code'),
 'crates/forge-services/src/types/mod.rs':('NAME: `types` names the type service','the type service module tree'),
 'crates/forge-tests/src/files.rs':('NAME: mixes concepts','disk snapshots/hashes and a generic wait_until poll in one `files` module'),
}
def modrows(tsv):
    for l in open(tsv):
        f,n,doc=l.rstrip('\n').split('\t')
        c=concept(doc)
        if f in FLAG:
            v,why=FLAG[f]
        else:
            v='fine: one concept'; why=c
            if '/tests/' in f and any(x in f for x in ['forge-core/tests','forge-guard/tests','forge-model/tests','forge-packs/tests','forge-cli/tests']):
                v='fine as a module; INV8 already found (tests in a library crate)'
            if f.endswith('/support.rs') and '/tests/' in f: v='fine: a chapter\'s own fixtures (test code)'
        items.append({'item':f'module {f}','verdict':v,'why':f'concept: {c}' + ('' if v.startswith('fine') else ' — '+why),'evidence':f'{f}:1 `//! {doc[:110]}`'})
        rows.append({'file':f,'line':1,'concept':c[:120] or 'module','family':fam(f),'kind':'glue' if f.endswith(('lib.rs','main.rs','/mod.rs')) and int(n)<80 else ('test' if '/tests/' in f or 'forge-tests' in f else 'owner'),'same_as':[],'note':f'module, {n} lines (c14 module map)'})
modrows(S+'/modules.tsv'); modrows(S+'/testmods.tsv')
# extra type rows
rows.append({'type':'BehaviourCounts','file':'crates/forge-app/src/hook/store.rs','line':67,'concept':'behaviour counts as the session store keeps them','family':'hooks-session','kind':'local','same_as':[],'note':'alias; read through forge_guard::BehaviourCounts by decide/pre.rs Counts'})
rows.append({'type':'Item','file':'crates/forge-ecosystems/src/typescript/tsscan/mod.rs','line':72,'concept':'code byte with its offset','family':'ecosystems','kind':'local','same_as':[],'note':'private alias; homonym of type_server.rs:17 Item'})
# ---- (3) dependency direction
md=json.load(open(S+'/moddeps.json')); cy=json.load(open(S+'/cycles.json'))
bycrate=collections.defaultdict(list)
for c in cy: bycrate[c['crate']].append(c)
def ev1(crate,a,b):
    e=md[crate]['ev'].get(f'{a}->{b}')
    if not e:
        # any edge from under a to under b
        for k,v in md[crate]['ev'].items():
            x,y=k.split('->')
            if (x==a or x.startswith(a+'::')) and (y==b or y.startswith(b+'::')): e=v;break
    at=e[0]; return at, line(at)[:100]
for crate in sorted(md):
    cs=bycrate.get(crate,[])
    if not cs:
        items.append({'item':f'module dependency direction in {crate}','verdict':'no cycle between sibling modules','why':f'{len(md[crate]["mods"])} modules; sibling dependency graph has no strongly connected component','evidence':f'computed from use/crate::/super:: references with re-exports resolved (work_c14/deps2.py)'})
        continue
    desc=[]
    for c in cs:
        par=c['parent']
        pre='' if par=='(root)' else par+'::'
        ks=set(c['pairs'])
        two=sorted({tuple(sorted(k.split('->'))) for k in ks if '->'.join(reversed(k.split('->'))) in ks})
        edges=[tuple(k.split('->')) for k in sorted(ks)]
        show=[]
        for a,b in (two[:4] if two else []):
            for x,y in ((a,b),(b,a)):
                at,l=ev1(crate,pre+x,pre+y); show.append((x,y,at,l))
        if not two:
            for a,b in edges[:4]:
                at,l=ev1(crate,pre+a,pre+b); show.append((a,b,at,l))
        evidence=' ; '.join(f"{x}->{y} {at.replace('crates/','crates/')} `{l}`" for x,y,at,l in show)
        desc.append(f"{par}: {{{', '.join(c['scc'])}}}")
        sev='drift' if crate=='forge-packs' and par=='(root)' else 'smell'
        what=f"Sibling modules of {crate}::{par} depend on each other in a cycle: {{{', '.join(c['scc'])}}}"+ (f"; two-way pairs: {', '.join(a+'<->'+b for a,b in two)}" if two else '')+ '. Neither module owns the shared concept alone, so the direction of dependency inside the crate is not set (no DR names module direction; filed under DR2 as a concept split across modules).'
        if crate=='forge-packs' and par=='(root)':
            what+=' Here the direction contradicts the documented pipeline (wire -> loader -> model/Catalog): model uses the loader (model/project.rs:168 crate::load::globs::files) and wire types (model/keys.rs:11 TryFrom<wire::rule::Assert>, model/command.rs:18 wire::OneOrMany), and model/values.rs:13 re-exports wire::True.'
        f0=show[0][2]
        findings.append({'code':'DR2','family':fam(f0),'concept':f'module dependency direction in {crate}::{par}','at':f0,'others':[s[2] for s in show[1:6]],'what':what,'evidence':evidence[:900],'severity':sev,'input':'','verdict':'confirmed','gap':'G14'})
    items.append({'item':f'module dependency direction in {crate}','verdict':f'{len(cs)} sibling cycle(s): DR2 finding each','why':'; '.join(desc),'evidence':'computed from use/crate::/super:: references with re-exports resolved (work_c14/deps2.py); see findings'})
json.dump({'items':items,'findings':findings,'rows':rows},open(S+'/gen_out.json','w'))
print(len(items),len(findings),len(rows))
