import json
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/'
R={}
for l in open(B+'ledger.jsonl'):
    r=json.loads(l); R[r['concept']]=r
ops=[]
merged={}  # into -> list of impls after union (simulated)
def impls_of(c):
    if c in merged: return [dict(x) for x in merged[c]]
    assert c in R, c
    return [dict(x) for x in R[c]['implementations']]
def merge(item, into, frm, why):
    for c in [into]+frm: assert c in R, c
    u=impls_of(into)
    seen={(x['at'],x['kind']) for x in u}
    for f in frm:
        for x in impls_of(f):
            if (x['at'],x['kind']) not in seen: u.append(dict(x)); seen.add((x['at'],x['kind']))
    merged[into]=u
    ops.append({"op":"merge","into":into,"from":frm,"why":why,"item":item})
def setimpl(item, c, changes, why, add=(), fields=None):
    """changes: at -> kind or None (remove). Applies to every entry at that site; dedups by at."""
    cur=impls_of(c)
    ats=[x['at'] for x in cur]
    for at in changes: assert at in ats, (c,at)
    out=[];done=set()
    for x in cur:
        at=x['at']
        if at in changes:
            if changes[at] is None or at in done: continue
            y={k:v for k,v in x.items() if k!='same_as'} if changes[at]!=x['kind'] else dict(x)
            y['kind']=changes[at]; out.append(y); done.add(at)
        else: out.append(x)
    for a in add: out.append(a)
    if c in merged: merged[c]=out
    else: R[c]['implementations']=out
    f={"implementations":out}
    if fields: f.update(fields)
    ops.append({"op":"set","concept":c,"fields":f,"why":why,"item":item})
def setf(item,c,fields,why):
    assert c in R, c
    ops.append({"op":"set","concept":c,"fields":fields,"why":why,"item":item})
def none(item, why):
    ops.append({"op":"none","item":item,"why":why})
def find(c, code, at):
    for f in R[c]['findings']:
        if f['code']==code and f['at']==at: return f
    raise KeyError((c,code,at))
