import json,re,collections
L='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/design/owners/inventory/final/ledger.jsonl'
rs=[json.loads(l) for l in open(L)]
def crate(at):
    m=re.match(r'crates/([^/]+)/',at); 
    return m.group(1) if m else at.split('/')[0]
def step(at):
    a=at
    if a.startswith('packs/'): return 'pack data'
    if a.startswith(('spec/','ARCHITECTURE','README','CONTRIBUTING','design/','docs/')): return 'spec/docs'
    if 'forge-tests' in a: return 'tests'
    R=[('T',r'hook/(turn|snapshot)|forge-check/src/(change|base_tree|run/base)|decide/ask'),
       ('S',r'forge-app/src/hook/(cache|store|notes|runtime)'),
       ('E',r'forge-guard/src/(answer|guard)|decide/pre|runtime/checks|forge-check/src/settle'),
       ('P',r'forge-app/src/(project|pack/|catalogue|analysis|pipeline|forge_yaml)|forge-cli/src/internal|forge-model/src/(memory|files)'),
       ('R',r'forge-app/src/(wiring|check|servers|types|exec|activate)|forge-tools/|forge-services/|forge-check/src/(tools|types)'),
       ('H',r'forge-sdk/|forge-extensions/|forge-ecosystems/|exec/action/code|forge-cli/src/code'),
       ('C',r'forge-packs/|forge-check/src/exec/')]
    for s,rx in R:
        if re.search(rx,a): return s
    return 'L'
rows=[]
for r in rs:
    for f in r['findings']:
        cls=None
        c=f['code']
        if c=='DEAD' or c=='INV8' and 'compat' in f['what'].lower(): cls='dead' if c=='DEAD' else 'compat'
        elif c in('COMPAT','KNOB'): cls='compat/knob'
        elif c in('DRIFT','GAP') or (c=='DOC' and f['severity']!='smell'): cls='spec drift'
        elif c in('INV2','DR2'): cls='re-derived'
        elif c=='DUP' and r['status']=='multi-differ': cls='diverging copy'
        if cls: rows.append(dict(cls=cls,step=step(f['at']),at=f['at'],concept=r['concept'],family=r['family'],sev=f['severity'],what=f['what'],input=f.get('input',''),owner_should=r['owner_should']))
# dedupe by (cls,at,concept)
seen=set();u=[]
for x in rows:
    k=(x['cls'],x['at'],x['concept'])
    if k in seen: continue
    seen.add(k);u.append(x)
json.dump(u,open('/private/tmp/claude-503/s/086674814698/scratchpad/relics/relics.json','w'))
t=collections.Counter((x['cls'],x['step']) for x in u)
steps=['P','R','S','T','H','C','E','L','tests','pack data','spec/docs']
cl=['diverging copy','spec drift','dead','compat/knob','re-derived']
print('cls'.ljust(16),*[s[:6].rjust(7) for s in steps],'  total')
for c in cl: print(c.ljust(16),*[str(t[(c,s)]).rjust(7) for s in steps],'  ',sum(t[(c,s)] for s in steps))
print('total'.ljust(16),*[str(sum(t[(c,s)] for c in cl)).rjust(7) for s in steps],'  ',len(u))
# cross-crate multi-differ
xc=[r for r in rs if r['status']=='multi-differ' and len({crate(i['at']) for i in r['implementations'] if i.get('kind') in('owner','copy','local')})>1]
print('cross-crate diverging concepts',len(xc))
