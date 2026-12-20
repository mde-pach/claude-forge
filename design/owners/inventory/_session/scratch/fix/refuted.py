import json,glob,os,re,collections,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
LED=sys.argv[1] if len(sys.argv)>1 else B+'final/ledger.jsonl'
recs=[json.loads(l) for l in open(LED)]
V=[]
for f in sorted(glob.glob(B+'ver/g*.json'))+sorted(glob.glob(B+'close/*.ver.json')):
    d=json.load(open(f))
    for i,v in enumerate(d['verdicts']):
        if v['verdict']=='refuted': V.append((os.path.basename(f),i,v))
assert len(V)==131
CODES=r'\b(DUP|ERR|DOC|VIS|NAME|LIT|GAP|DEAD|DR\d+|SIZE|DRIFT|INV\d|RACE|PERF|TODO)\b'
SEV=r'\b(defect|drift|smell)\b'
PL=re.compile(r'((?:crates|packs|spec|docs|scripts|schemas|design)/[\w./-]+|[\w-]+(?:/[\w.-]+)*\.(?:rs|md|yaml|py|toml|json|ts|sh)):(\d+)')
def toks(s): return set(re.findall(r'[a-z0-9_~.]{3,}',str(s).lower()))
def places(s):
    return [(p,int(l)) for p,l in PL.findall(s)]
def same_place(at,pl):
    m=re.match(r'^(.*?):(\d+)',str(at or ''))
    if not m: return False
    p,l=m.group(1),int(m.group(2))
    return any((p==q or p.endswith('/'+q)) and l==n for q,n in pl)
FINE=re.compile(r'^\s*(ok|agree|legit|fine|tested-elsewhere|completeness|item[s]? .*fine|item \d+ fine|Item ADR)',re.I)
out=[]
for fn,i,v in V:
    cl=v['claim']; kind='finding'
    if FINE.search(cl) or re.search(r'\bfine\b|: follows|Completeness',cl): kind='positive'
    elif re.search(r'\bD\d+\b|DIFF|difference|diff ',cl): kind='difference'
    elif re.search(r'implementation|listed as|copies|copy of',cl) and not re.search(CODES,cl): kind='implementation'
    pl=places(cl)
    code=re.search(CODES,cl); sev=re.search(SEV,cl)
    hits=[]
    if kind=='finding' and pl:
        for r in recs:
            for x in r['findings']:
                if same_place(x.get('at'),pl) and (not code or x.get('code')==code.group(1)) and (not sev or x.get('severity')==sev.group(1)):
                    hits.append(('finding',r['concept'],x.get('code'),x.get('severity'),x.get('at'),x.get('what','')[:120]))
    if kind=='difference':
        # input part: after 'Dn' up to ':' 
        m=re.search(r'\bD\d+\b\s*(.*)',cl) or re.search(r"difference\s*(.*)",cl)
        inp=(m.group(1) if m else cl)
        T=toks(inp)
        for r in recs:
            for d in r['differences']:
                T2=toks(d.get('input',''))
                if T and T2:
                    s=len(T&T2)/max(1,min(len(T),len(T2)))
                    if s>=0.75 and len(T&T2)>=3: hits.append(('difference',r['concept'],round(s,2),d.get('input','')[:140]))
    if kind=='implementation' and pl:
        for r in recs:
            for im in r['implementations']:
                if same_place(im['at'],pl) and im['kind']=='copy':
                    hits.append(('impl',r['concept'],im['kind'],im['at']))
    out.append(dict(file=fn,idx=i,kind=kind,claim=cl[:200],why=v.get('why','')[:200],hits=hits))
if __name__=='__main__':
    c=collections.Counter(o['kind'] for o in out); print(c)
    h=[o for o in out if o['hits']]
    print('verdicts with hits',len(h), collections.Counter(o['kind'] for o in h))
    json.dump(out,open(os.path.dirname(__file__)+'/refuted_hits.json','w'),indent=1)
