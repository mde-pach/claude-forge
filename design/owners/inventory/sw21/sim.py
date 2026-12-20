import json,re,collections,itertools
it=json.load(open('items.json'))
fns=[o for o in it if o['kind']=='fn' and o.get('body') and 'forge-tests/' not in o['file']]
def toks(b):
    b=re.sub(r'//.*','',b)
    b=b.split('{',1)[1] if '{' in b else ''
    return re.findall(r'[A-Za-z_][A-Za-z0-9_]*|"[^"]*"|[^\sA-Za-z_0-9]',b)
def calls(b):
    b=re.sub(r'//.*','',b); b=b.split('{',1)[1] if '{' in b else ''
    return re.findall(r'([A-Za-z_][A-Za-z0-9_]*)\s*(?:::<[^>]*>)?\(',b)
res=[]
data=[]
for o in fns:
    t=toks(o['body'])
    if len(t)<25: continue
    sh=set(tuple(t[i:i+5]) for i in range(len(t)-4))
    data.append((o,t,sh))
idx=collections.defaultdict(set)
for k,(o,t,sh) in enumerate(data):
    for s in sh: idx[s].add(k)
pairs=collections.Counter()
for s,ks in idx.items():
    if len(ks)>30: continue
    for a,b in itertools.combinations(sorted(ks),2): pairs[(a,b)]+=1
for (a,b),c in pairs.items():
    oa,ta,sa=data[a]; ob,tb,sb=data[b]
    if oa['file']==ob['file'] and abs(oa['line']-ob['line'])<3: continue
    j=c/min(len(sa),len(sb))
    jj=c/len(sa|sb)
    if j>=0.6 and min(len(ta),len(tb))>=30:
        res.append((round(jj,2),round(j,2),f"{oa['file']}:{oa['line']} {oa['name']}",f"{ob['file']}:{ob['line']} {ob['name']}",len(ta),len(tb)))
res.sort(reverse=True)
for r in res: print(*r,sep='\t')
print(len(res))
