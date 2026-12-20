import json,sys,csv
sys.path.insert(0,'.')
from fns import F
from types_ import T
from findings import FD
base='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
rows=[r for r in csv.DictReader(open(base+'lists/p11.tsv'),delimiter='\t')]
out=open(base+'p1/p11.jsonl','w')
miss=[]
for r in rows:
    i=int(r['id'])
    if i not in F: miss.append(i); continue
    c,fam,k,sa,ru,n=F[i]
    out.write(json.dumps(dict(id=i,label=r['label'],file=r['file'],line=int(r['line']),concept=c,family=fam,kind=k,same_as=sa,rules=ru,note=n[:200]))+'\n')
for (name,file,line,c,fam,k,sa,n) in T:
    out.write(json.dumps(dict(type=name,file=file,line=line,concept=c,family=fam,kind=k,same_as=sa,note=n[:200]))+'\n')
out.close()
fo=open(base+'p1/p11.findings.jsonl','w')
for d in FD: fo.write(json.dumps(d)+'\n')
fo.close()
extra=set(F)-{int(r['id']) for r in rows}
print('missing',miss,'extra',extra,'rows',len(rows),'types',len(T),'findings',len(FD))
