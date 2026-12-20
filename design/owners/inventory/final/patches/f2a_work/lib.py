import json,copy
R={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); R[r['concept']]=r
ALIAS={}
def A(c):
    while c in ALIAS: c=ALIAS[c]
    return c
OPS=[]
ORDER=['owner','copy','delegate','local','glue','test','dead']
def _status(seen,diffs,cur=None):
    nc=sum(1 for k in seen.values() if k=='copy')
    no=sum(1 for k in seen.values() if k=='owner')
    if no==0: return cur or 'no-owner'
    return 'single' if nc==0 else ('multi-differ' if diffs else 'multi-same')
def merge(item,into,frm,why,kinds=None,extra=None):
    into=A(into); frm=[A(f) for f in frm if A(f)!=into]
    frm=list(dict.fromkeys(frm))
    if not frm: return setkinds(item,into,kinds or {},why,extra)
    OPS.append({"op":"merge","into":into,"from":frm,"why":why,"item":item})
    seen={}
    for c in [into]+frm:
        for x in R[c]['implementations']:
            at=x['at']
            if at not in seen or ORDER.index(x['kind'])<ORDER.index(seen[at]): seen[at]=x['kind']
    diffs=[]
    for c in [into]+frm:
        for d in R[c].get('differences',[]):
            if d not in diffs: diffs.append(d)
    for c in frm:
        R[into]['findings']=R[into].get('findings',[])+R[c].get('findings',[])
        ALIAS[c]=into
    R[into]['implementations']=[{"at":a,"kind":k} for a,k in seen.items()]
    R[into]['differences']=diffs
    setkinds(item,into,kinds or {},"after merge: "+why,extra,force=True)
def setkinds(item,c,kinds,why,extra=None,force=False):
    c=A(c)
    seen={x['at']:x['kind'] for x in R[c]['implementations']}
    for k,v in kinds.items():
        if v is None: seen.pop(k,None)
        else: seen[k]=v
    R[c]['implementations']=[{"at":a,"kind":k} for a,k in seen.items()]
    fields={"implementations":R[c]['implementations'],"differences":R[c].get('differences',[])}
    if extra:
        fields.update(extra)
        for k,v in extra.items(): R[c][k]=v
    if 'status' not in (extra or {}):
        fields['status']=_status(seen,fields['differences'],R[c].get('status')); R[c]['status']=fields['status']
    if 'owner_now' not in (extra or {}):
        ow=[a for a,k in seen.items() if k=='owner']
        if ow and R[c].get('owner_now') not in ow:
            fields['owner_now']=ow[0]; R[c]['owner_now']=ow[0]
    OPS.append({"op":"set","concept":c,"fields":fields,"why":why,"item":item})
def none(item,why): OPS.append({"op":"none","item":item,"why":why})
def op(item,**kw):
    d=dict(kw); d['item']=item
    if 'concept' in d: d['concept']=A(d['concept'])
    OPS.append(d)
def write():
    with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/f2-split-a.jsonl','w') as f:
        for o in OPS: f.write(json.dumps(o,ensure_ascii=False)+'\n')
    print(len(OPS),'ops')
