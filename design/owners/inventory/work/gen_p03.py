import json,csv,sys
sys.path.insert(0,'.')
from p03_funcs import F
from p03_types import T
from p03_findings import X
rows=list(csv.DictReader(open('../lists/p03.tsv'),delimiter='\t'))
out=open('../p1/p03.jsonl','w')
missing=[]
for r in rows:
    i=int(r['id'])
    if i not in F: missing.append(i); continue
    e=F[i]
    d={"id":i,"label":r['label'],"file":r['file'],"line":int(r['line']),**e}
    assert len(d['note'])<=200,(i,len(d['note']))
    out.write(json.dumps(d,ensure_ascii=False)+"\n")
for t in T:
    assert len(t['note'])<=200,(t['type'])
    out.write(json.dumps(t,ensure_ascii=False)+"\n")
out.close()
extra=set(F)-{int(r['id']) for r in rows}
print("rows",len(rows),"funcs",len(F),"missing",missing,"extra",sorted(extra),"types",len(T))
with open('../p1/p03.findings.jsonl','w') as o:
    for x in X: o.write(json.dumps(x,ensure_ascii=False)+"\n")
print("findings",len(X))
