import json,re,collections
exec(open('multi.py').read())
sel=json.load(open('sel.json')); extra=json.load(open('extra.json'))
F=json.load(open('findings_merged.json'))
loc=lambda r: f"{r.get('file')}:{r.get('line')}"
# map impl locations -> canonical
m2c={}
for m in MULTI:
    for s in m['implementations']:
        p=s.split(' ')[0]; m2c.setdefault(p,m['concept'])
concepts=collections.OrderedDict()
def lab(r): return r.get('label') or r.get('name') or r.get('type') or r.get('fn') or '?'
used_extra=0
for r in sel+extra:
    l=loc(r)
    c=m2c.get(l)
    if r in extra and not c: continue
    if r in extra: used_extra+=1
    c=c or (r.get('concept') or '').strip().lower()
    concepts.setdefault(c,[]).append(f"{l} {r.get('kind')} {lab(r)}")
for m in MULTI:
    lst=concepts.setdefault(m['concept'],[])
    for s in m['implementations']:
        if not any(x.split(' ')[0]==s.split(' ')[0] for x in lst): lst.append(s)
clist=[{"concept":c,"implementations":v} for c,v in concepts.items()]
multi=[{k:m[k] for k in ["concept","owner_now","owner_should","implementations","differences","enforce"]} for m in MULTI]
out={"group":"g05-servers","families":["servers"],"rows_read":len(sel)+len(extra),"rows_in_family":len(sel),"rows_from_other_families_used":used_extra,
     "concepts_total":len(clist),"concepts":clist,"multi":multi,
     "findings":[{k:f[k] for k in ["code","at","others","what","evidence","severity","input"]} for f in F]}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g05-servers.json','w'),indent=1)
# md
esc=lambda s:(s or '').replace('|','\\|').replace('\n',' ')
md=["# g05-servers: servers family inventory","",f"Rows read: {out['rows_read']} ({len(sel)} in family, {len(extra)} candidate rows from other families, {used_extra} folded in). Concepts: {len(clist)}. Concepts with more than one implementation or no owner: {len(multi)}. Findings after merge: {len(F)}.","","## Concepts with more than one implementation","","| Concept | Owner now | Owner it should have | Implementations | Differences (input -> answers) | Only door |","|---|---|---|---|---|---|"]
for m in multi:
    md.append("| "+" | ".join([esc(m['concept']),esc(m['owner_now']),esc(m['owner_should']),"<br>".join(esc(i) for i in m['implementations']),"<br>".join(esc(d) for d in m['differences']),esc(m['enforce'])])+" |")
md+=["","## Findings by code",""]
by=collections.defaultdict(list)
for f in F: by[f['code']].append(f)
md.append("| Code | Severity | At | Others | What | Input |"); md.append("|---|---|---|---|---|---|")
for code in sorted(by):
    for f in sorted(by[code],key=lambda f:({'defect':0,'drift':1,'smell':2}.get(f['severity'],3),f['at'])):
        md.append("| "+" | ".join([code,f['severity'] or '',esc(f['at']),"<br>".join(esc(o) for o in f['others']),esc(f['what']),esc(f['input'])])+" |")
open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g05-servers.md','w').write("\n".join(md)+"\n")
print(out['rows_read'],len(clist),len(multi),len(F),used_extra)
print(collections.Counter(f['severity'] for f in F))
json.dump({"multi":multi,"rows_read":out['rows_read'],"concepts_total":len(clist),"rule_findings":len(F),"defects":[f"{f['code']} {f['at']}: {f['what'][:200]} INPUT: {f['input'][:250]}" for f in F if f['severity']=='defect']},open('ret.json','w'))
