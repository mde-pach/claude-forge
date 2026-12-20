import json,re,collections
exec(open('_g11_merge.py').read())
exec(open('_g11_manual.py').read())
raw=json.load(open('_g11_raw.json'))
ri=json.load(open('_g11_rowitems.json'))
KINDDEF={'pack':'when pack %s is active and what it covers','ecosystem':'the facts, signals, locks and environments ecosystem %s declares',
 'rule':'what rule %s checks','policy':'what policy %s guards','capability':'the procedure capability %s gives the agent',
 'catalogue':'what catalogue %s lists','role':'which files role %s names','tool':'how Forge resolves, runs and reads tool %s',
 'command model':'how Forge parses a %s command line','data':'what pack data %s holds','setup':'what setup %s writes'}
def descriptive(n):
    if len(n)>60 or n.endswith('.'): return True
    if ': ' in n or ' — ' in n: return True
    if re.match(r'^[\w./@-]+ (pack|rule|policy|capability|catalogue|role|tool|command model|data|setup)\b',n): return True
    if re.match(r'^(rule|policy|setup|tool|command|capability|pack|role|data|ecosystem) ',n): return True
    for k in ('command-line model of','guard command model of',", the project's own",'ecosystem signals','as a tool','pack activation','deprecated/renamed package','service pack (','found on PATH',' command model'):
        if k in n: return True
    return False
def desc_of(n):
    for sep in (' — ',': '):
        if sep in n: return n.split(sep,1)[1]
    return n
canon={}; defs={}; why={}
unres=[]
for n in raw:
    items=[tuple(x) for x in ri[n]['rowitems'] if x[0]!='other']
    if n in R:
        canon[n]=R[n]; why[n]='manual'
    elif len(items)==1:
        it=items[0]
        if it in M: canon[n]=M[it]; why[n]='merge'
        elif descriptive(n):
            cn='%s %s'%it; canon[n]=cn; why[n]='item'
            d=desc_of(n).strip()
            defs.setdefault(cn,(KINDDEF[it[0]]%it[1])+': '+d)
        else:
            canon[n]=n; why[n]='short'
            defs.setdefault(n,(KINDDEF[it[0]]%it[1])+': '+n)
    else:
        canon[n]=n; why[n]='self'; unres.append((n,items,ri[n]['rowitems']))
for k,v in D.items(): defs[k]=v
for k,v in DM.items(): defs[k]=v
json.dump({'canon':canon,'why':why},open('_g11_canon.json','w'),indent=0)
print(collections.Counter(why.values()))
print('canonicals',len(set(canon.values())))
for n,a,b in unres: print('UNRES',n,a,b)
missing=[c for c in set(canon.values()) if c not in defs]
print('nodef',len(missing)); print(missing[:80])
import re as _re
def clean(s): return _re.sub(r'\s+',' ',s).strip()
rows=[]
for n in sorted(raw,key=str.lower):
    cn=canon[n]; d=defs[cn]
    if len(d)>240: d=d[:237].rstrip()+'…'
    rows.append((clean(n),clean(cn),clean(d)))
assert len(set(r[0] for r in rows))==len(rows)
with open('names-g11-pack-data.tsv','w') as f:
    for r in rows: f.write('\t'.join(r)+'\n')
print('wrote',len(rows))
