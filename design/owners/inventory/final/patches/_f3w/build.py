import json,glob,importlib.util,os
W='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/_f3w/'
L=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
d={r['concept']:r for r in L}
items=[l.rstrip('\n') for l in open(W+'f3_items_a.txt')]
D={}
for f in sorted(glob.glob(W+'d*.py')):
    ns={}; exec(open(f).read(),ns); 
    for k,v in ns['D'].items():
        assert k not in D,(k,f); D[k]=v
ops=[]
problems=[]
for i,(owner,over,why,extra) in sorted(D.items()):
    c=items[i]; r=d[c]
    extra=dict(extra); dflt=extra.pop('_default','local')
    ats=[im['at'] for im in r['implementations']]
    if owner not in ats and owner not in over:
        # owner is a new site (e.g. promoted local) -> must exist? add
        pass
    for a in over:
        if a not in ats: problems.append((i,'override not in impls',a))
    impls=[]; seen=set()
    for im in r['implementations']:
        a=im['at']; k=im['kind']
        if a==owner: nk='owner'
        elif a in over: nk=over[a]
        elif k=='owner': nk=dflt
        elif k=='copy': problems.append((i,'copy left',a)); nk=k
        else: nk=k
        impls.append({'at':a,'kind':nk})
    if owner not in ats:
        impls.insert(0,{'at':owner,'kind':'owner'})
    if sum(1 for x in impls if x['kind']=='owner')!=1: problems.append((i,'owners',impls))
    fields={'implementations':impls,'status':'single'}
    if 'owner_now' in extra: fields['owner_now']=extra['owner_now']
    elif owner!=r['owner_now']: fields['owner_now']=owner
    if 'owner_should' in extra: fields['owner_should']=extra['owner_should']
    ops.append({'op':'set','concept':c,'fields':fields,'why':why})
json.dump(problems,open(W+'problems.json','w'),indent=1)
print(len(ops),'set ops; problems:',len(problems))
for p in problems: print(p)
json.dump(ops,open(W+'ops_layering.json','w'))
