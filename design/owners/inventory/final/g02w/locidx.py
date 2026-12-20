import json,glob,collections,re,os,bisect
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
G={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    if len(p)==4: G[p[0]]=(p[1],p[2])
def CG(n):
    if not isinstance(n,str): return None
    return G.get(re.sub(r'\s+',' ',n).strip())
idx=collections.defaultdict(list)
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')):
    if f.endswith('.findings.jsonl'): continue
    for l in open(f):
        try: r=json.loads(l)
        except: continue
        if not isinstance(r,dict) or not r.get('file'): continue
        cg=CG(r.get('concept'))
        if not cg: continue
        fi=r['file']; ln=r.get('line')
        if ':' in fi and ln is None:
            fi,_,x=fi.partition(':')
            try: ln=int(x)
            except: ln=None
        idx[os.path.normpath(fi)].append((ln or 0,cg,r.get('kind')))
for k in idx: idx[k].sort(key=lambda t:t[0])
def locate(at):
    if not at: return None
    m=re.match(r'^([^:\s]+)(?::(\d+))?',at.strip())
    if not m: return None
    fi=os.path.normpath(m.group(1)); ln=int(m.group(2) or 0)
    L=idx.get(fi)
    if not L: return None
    best=None
    for t in L:
        if t[0]<=ln: best=t
    return (best or L[0])[1], fi, ln, (best or L[0])[0]
