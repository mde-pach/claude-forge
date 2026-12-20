import json,re
c=json.load(open('_g11_ctx.json'))
KINDS={'rules':'rule','policies':'policy','capabilities':'capability','catalogues':'catalogue','roles':'role','tools':'tool','commands':'command model','data':'data'}
def item_of(f):
    if not f.startswith('packs/'): return None
    p=f[len('packs/'):].split('/')
    if p[-1]=='pack.yaml': return ('pack','/'.join(p[:-1]))
    if p[-1]=='ecosystem.yaml': return ('ecosystem','/'.join(p[:-1]))
    for i,x in enumerate(p):
        if x in KINDS and i+1<len(p):
            return (KINDS[x],'/'.join(p[:i]+[re.sub(r'\.(yaml|yml)$','',p[i+1])]))
        if x=='setups' and i+1<len(p):
            return ('setup','/'.join(p[:i]+[p[i+1]]))
    return ('file','/'.join(p))
def looks_item(n):
    if re.match(r'^[\w./@-]+ (pack|rule|policy|capability|catalogue|role|tool|command model|data|setup)\b',n): return True
    if re.match(r'^(pack|rule|policy|capability|catalogue|role|tool|command|setup|data|ecosystem) ',n): return True
    if re.match(r'^python/[\w./-]+(:| rule:| policy:| capability:| catalogue:)',n): return True
    if len(n)>60: return True
    if n.endswith('.'): return True
    return False
res={}
for n,v in c.items():
    fs=[f for f in v['files'] if f]
    its=set(item_of(f) for f in fs)
    res[n]=(sorted(x for x in its if x), looks_item(n))
json.dump({n:[[list(i) for i in a],b] for n,(a,b) in res.items()},open('_g11_items.json','w'))
import collections
k=collections.Counter()
for n,(its,li) in res.items():
    k[(len(its)==1 and its[0][0]!='file', li)]+=1
print(k)
for n,(its,li) in sorted(res.items()):
    if not li: print('S|',n,'|',' '.join('%s:%s'%tuple(i) for i in its)[:140])
