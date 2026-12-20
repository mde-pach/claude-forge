import json,csv
exec(open('fn1.py').read()); 
for x in ['fn2.py','fn3.py','fn4.py','fn5.py','fn6.py','types.py']: exec(open(x).read())
rows=list(csv.DictReader(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/lists/p12.tsv'),delimiter='\t'))
out=open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p12.jsonl','w')
miss=[]
for r in rows:
    i=int(r['id'])
    if i not in F: miss.append(i); continue
    e=F[i]
    d=dict(id=i,label=r['label'],file=r['file'],line=int(r['line']),**e)
    out.write(json.dumps(d,ensure_ascii=False)+"\n")
for x in T: out.write(json.dumps(x,ensure_ascii=False)+"\n")
print("missing",miss,"extra",set(F)-{int(r['id']) for r in rows},"rows",len(rows),"types",len(T))
