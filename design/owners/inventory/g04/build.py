import json,re,collections
exec(open('multi.py').read())
rows=json.load(open('all.json'))
fnd=json.load(open('fnd.json'))
# pulled-in rows from other families used in multi implementations
other=json.load(open('other.json'))
def loc(d):
    if d.get('file') and d.get('line') is not None: return f"{d['file']}:{d['line']}"
    return d.get('file') or d.get('item')
locmap={}; alias={}
for c in M:
    for i in c['implementations']:
        locmap[i.split(' ')[0]]=c['concept']
    for a in c['_aliases']: alias[a.lower()]=c['concept']
    alias[c['concept'].lower()]=c['concept']
mine=set(loc(d) for d in rows)
pulled=[d for d in other if loc(d) in locmap and loc(d) not in mine]
allrows=rows+pulled
canon={}
for d in allrows:
    l=loc(d); c=d['concept'].strip().lower()
    canon_c=locmap.get(l) or alias.get(c) or c
    canon.setdefault(canon_c,[]).append(l)
concepts=[{"concept":k,"rows":v,"multi":k in {c['concept'] for c in M}} for k,v in sorted(canon.items())]
# findings
def norm(s): return (s or '').replace('crates/','')
out=[];seen={}
for d in fnd:
    at=d.get('at') or f"{d.get('file')}:{d.get('line')}"
    if not at.startswith('crates/') and not at.startswith('packs/') and '/' in at and not at.startswith('spec'): at='crates/'+at
    key=(d['code'],at)
    f={"code":d['code'],"at":at,"others":d.get('others') or d.get('same_as') or [],"what":d.get('what') or d.get('summary'),
       "evidence":d.get('evidence',''),"severity":d.get('severity'),"input":d.get('input',''),"concept":d.get('concept')}
    if key in seen:
        g=seen[key]; g['others']=sorted(set(g['others'])|set(f['others']))
        if f['what'] not in g['what']: g['what']+=' || '+f['what']
        continue
    seen[key]=f; out.append(f)
new=json.load(open('newf.json'))
for f in new:
    key=(f['code'],f['at'])
    if key in seen:
        g=seen[key]; g['what']+=' || '+f['what']; g['severity']=f['severity']; g['input']=f['input'] or g['input']; continue
    seen[key]=f; out.append(f)
for c in M: c.pop('_aliases')
res={"group":"g04-tools","families":["tool-run","tool-resolution-provision"],
     "rows_read":len(rows)+len(fnd)+len(pulled),"rows_in_group":len(rows),"findings_in":len(fnd),"pulled_rows":len(pulled),
     "concepts_total":len(concepts),"concepts":concepts,"multi":M,"findings":out}
json.dump(res,open('../fam/g04-tools.json','w'),indent=1,ensure_ascii=False)
print(len(rows),len(fnd),len(pulled),len(concepts),len(M),len(out))
print(collections.Counter(f['code'] for f in out))
