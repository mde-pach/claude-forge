import json,glob,re
FAM={'paths-files','state-cache','git-change-turn'}
def load():
    rows=[];finds=[]
    for f in sorted(glob.glob('/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/*.jsonl')):
        tgt = finds if f.endswith('.findings.jsonl') else rows
        for i,l in enumerate(open(f)):
            l=l.strip()
            if not l: continue
            try: d=json.loads(l)
            except: continue
            d['_src']=f.split('/')[-1]; d['_i']=i
            tgt.append(d)
    return rows,finds
def loc(r):
    return f"{r.get('file') or r.get('item')}:{r.get('line','')}"
