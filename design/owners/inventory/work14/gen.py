import json, sys
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/work14')
from fns import F
from tys import T
base='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
rows=[l.rstrip('\n').split('\t') for l in open(base+'/lists/p14.tsv')][1:]
out=open(base+'/p1/p14.jsonl','w')
missing=[]
for r in rows:
    i=int(r[0]); f=r[1]; line=int(r[2]); label=r[4]
    if i not in F: missing.append(i); continue
    c,fam,kind,same,rules,note=F[i]
    out.write(json.dumps({"id":i,"label":label,"file":f,"line":line,"concept":c,"family":fam,"kind":kind,"same_as":same,"rules":rules,"note":note[:200]})+"\n")
# types
seen=set()
for l in open(base+'/work14/types.txt'):
    path,ln,rest=l.split(':',2)
    import re
    m=re.search(r'(struct|enum|trait|type|const|static) ([A-Z_][A-Za-z_0-9]*)',rest)
    name=m.group(2)
    if rest.startswith('    ') and m.group(1)=='type': continue  # associated types
    fname=path.split('/')[-1]
    key=(fname,name)
    if key not in T: print('NO TYPE',path,ln,name); continue
    if (path,name) in seen: continue
    seen.add((path,name))
    c,fam,kind,same,note=T[key]
    out.write(json.dumps({"type":name,"file":path,"line":int(ln),"concept":c,"family":fam,"kind":kind,"same_as":same,"note":note[:200]})+"\n")
out.close()
print('missing fn ids',missing, 'types',len(seen))
