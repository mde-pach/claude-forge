import json,pickle,re,collections,os
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv'; os.chdir(INV)
recs=pickle.load(open('final/g06w/recs.pkl','rb'))
exec(open('final/g06w/dec.py').read())
FAMS=set('paths-files state-cache git-change-turn documents-config units-placement project-facts conditions-plan tool-run tool-resolution-provision servers notes-text-output report-status guard-commands hooks-session capabilities packs-loading-model apply-writing ecosystems extensions sdk cli-composition other test-harness tests pack-data spec docs-ci'.split())
KINDS={'owner','delegate','copy','local','glue','dead','test'}
DROPF={('INV2','crates/forge-app/src/hook/runtime/checks.rs:106')}
INPUTS=json.load(open('final/g06w/inputs.json')) if os.path.exists('final/g06w/inputs.json') else {}
def modpath(at):
    m=re.match(r'crates/([\w\-]+)/src/(.*)\.rs',at or '')
    if not m: 
        m2=re.match(r'crates/([\w\-]+)/tests/',at or '')
        return (m2.group(1).replace('-','_')+'::tests') if m2 else 'none'
    cr=m.group(1).replace('-','_'); p=m.group(2).split('/')
    if p[-1] in('mod','lib','main'): p=p[:-1]
    return '::'.join([cr]+p)
out=[];stats=collections.Counter();missingM=[]
for c in sorted(recs):
    r=recs[c]; dd=D.get(c,{})
    impl=collections.OrderedDict()
    spec=list(r['spec'])
    for a,v in r['impl'].items():
        if a.startswith('spec/'): spec.append(a); continue
        impl[a]=v['kind'] if v['kind'] in KINDS else 'local'
    for a in dd.get('drop',[]): impl.pop(a,None)
    for a,k in dd.get('kinds',{}).items():
        if a in impl: impl[a]=k
    for a,k in dd.get('add',[]): impl[a]=k
    fams=collections.Counter({k:v for k,v in r['fams'].items() if k in FAMS and k!='spec'})
    family=fams.most_common(1)[0][0] if fams else ('test-harness' if any('forge-tests' in a for a in impl) else 'notes-text-output')
    # owner_now
    owners=[a for a,k in impl.items() if k=='owner']
    if 'owner_now' in dd: own=dd['owner_now']
    elif owners:
        byf=collections.Counter(a.split(':')[0] for a in owners); f0=byf.most_common(1)[0][0]
        own=min((a for a in owners if a.startswith(f0+':')),key=lambda a:(a.endswith(':1'),int(a.split(':')[1])))
    elif impl:
        cand=[a for a,k in impl.items() if k in('local','test','delegate','copy','glue')]
        own=cand[0] if cand else 'none'
        if own!='none': impl[own]='owner' if impl[own] in ('local','copy') else impl[own]
    else: own='none'
    answering={a.split(':')[0] for a,k in impl.items() if k in('owner','copy','local','dead')}
    status=dd.get('status') or ('no-owner' if own=='none' or not impl else 'single')
    if 'status' not in dd and len(answering)>1: stats['UNREVIEWED_MULTI']+=1; print('UNREVIEWED',c)
    osh=dd.get('owner_should') or (modpath(own) if own!='none' else 'none')
    diffs=[{"input":i,"answers":a} for i,a in dd.get('diffs',[])]
    # findings
    finds=[]
    for k,f in r['finds'].items():
        if k in DROPF: continue
        if any(f['code']==dc and (f['at'] or '').startswith(da) for dc,da in dd.get('dropfind',[])): continue
        finds.append(f)
    for af in dd.get('addfind',[]):
        finds.append({"code":af['code'],"family":family,"concept":c,"at":af['at'],"others":af['others'],"what":af['what'],"evidence":af['evidence'],"severity":af['severity'],"input":"","verdict":"confirmed","gap":"G2","_src":[af['src']]})
    fl=[];seen=set()
    for f in finds:
        key=(f['code'],f['at'])
        if key in seen: continue
        seen.add(key)
        g=dict(f); src=g.pop('_src',[])
        g['concept']=c
        if g.get('family') not in FAMS or g.get('family')=='spec': g['family']=family if g.get('family') not in FAMS else g['family']
        if g['code']=='DUP' and not g.get('others'):
            g['others']=[a for a in impl if a!=g['at'] and impl[a] in('owner','copy','local','dead')][:6]
            if not g['others']: stats['DUP_NO_OTHERS']+=1; print('DUPNOOTHERS',c,g['at'])
        if g['severity']=='defect' and not g.get('input'):
            if f"{g['code']}|{g['at']}" in INPUTS:
                v=INPUTS[f"{g['code']}|{g['at']}"]
                if v.startswith('DOWNGRADE:'): g['severity']=v.split(':',1)[1]
                else: g['input']=v
            else: stats['DEFECT_NO_INPUT']+=1; print('DEFNOINPUT',c,g['code'],g['at'],g['what'][:150])
        for k2 in ('what','evidence','input'):
            if g.get(k2) is None: g[k2]=''
        g['verdict']='confirmed'; g.setdefault('gap','G2')
        g['sources']=src
        fl.append(g)
    sources=[]
    for s in r['sources']+[f"spec {x}" if not str(x).startswith('spec') else x for x in spec if x]+[s for f in fl for s in f.get('sources',[])]:
        if s not in sources: sources.append(s)
    if dd.get('note'): pass
    rec={"concept":c,"definition":r['definition']+((' Note: '+dd['note']) if dd.get('note') else ''),"family":family,
         "implementations":[{"at":a,"kind":k} for a,k in impl.items()],"owner_now":own,"owner_should":osh,"status":status,
         "differences":diffs,"findings":fl,
         "enforce":dd.get('enforce') or ("single owner: keep its helpers private (pub(crate) at most) and route every caller through it" if status=='single' else "no implementation in code: "+("definitional" if status=='no-owner' else '')),
         "sources":sources}
    if status in('multi-differ',) and not diffs: print('NODIFF',c)
    stats[status]+=1
    out.append(rec)
with open('final/ledger-g06-output.jsonl','w') as fh:
    for rec in out: fh.write(json.dumps(rec,ensure_ascii=False)+'\n')
print(stats, len(out), sum(len(r['findings']) for r in out))
