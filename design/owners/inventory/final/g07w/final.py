import json,re,collections
FAM=set('paths-files state-cache git-change-turn documents-config units-placement project-facts conditions-plan tool-run tool-resolution-provision servers notes-text-output report-status guard-commands hooks-session capabilities packs-loading-model apply-writing ecosystems extensions sdk cli-composition other test-harness tests pack-data spec docs-ci'.split())
VOC=set('DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())
P='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger-g07-session.jsonl'
L=[json.loads(l) for l in open(P)]
RANK={'defect':3,'drift':2,'smell':1}
FIXFAM={'test':'tests','spec-docs':'spec'}
c=collections.Counter()
for r in L:
    if r['family'] not in FAM: c['recfam:'+r['family']]+=1; r['family']=FIXFAM.get(r['family'],'hooks-session')
    out={}
    for f in r['findings']:
        assert f['code'] in VOC,(r['concept'],f['code'])
        if f.get('family') not in FAM: c['ffam:'+str(f.get('family'))]+=1; f['family']=FIXFAM.get(f.get('family'),r['family'])
        f['concept']=r['concept']
        key=(f['code'],f['at'])
        if key in out:
            o=out[key]; c['merged']+=1
            for x in f['others']:
                if x not in o['others'] and x!=o['at']: o['others'].append(x)
            if RANK.get(f['severity'],0)>RANK.get(o['severity'],0): o['severity']=f['severity']; o['what']=f['what']
            if not o.get('input') and f.get('input'): o['input']=f['input']
            if not o.get('evidence') and f.get('evidence'): o['evidence']=f['evidence']
            if f.get('gap') and f['gap']!=o.get('gap') and f['gap']!='G2': o['gap']=f['gap']
            o.setdefault('src',[]); o['src']+= [s for s in f.get('src',[]) if s not in o['src']]
        else: out[key]=f
    fl=[]
    for f in out.values():
        srcs=f.pop('src',[])
        for s in srcs:
            if s not in r['sources']: r['sources'].append(s)
        fl.append({k:f.get(k,'') for k in ['code','family','concept','at','others','what','evidence','severity','input','verdict','gap']})
        if fl[-1]['others']=='' : fl[-1]['others']=[]
    r['findings']=fl
with open(P,'w') as fh:
    for r in L: fh.write(json.dumps(r,ensure_ascii=False)+'\n')
print(c, len(L), sum(len(r['findings']) for r in L))
