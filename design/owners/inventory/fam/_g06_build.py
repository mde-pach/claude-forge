import json,re,collections
exec(open('_g06_multi.py').read())
rows=json.load(open("_g06_allrows.json")); fs=json.load(open("_g06_allfinds.json"))
fams={"notes-text-output","report-status"}
def loc(s):
    m=re.match(r'(crates/[^:\s]+|spec/[^:\s]+|docs/[^:\s]+)(?::(\d+))?',s or '')
    return (m.group(1), int(m.group(2)) if m.group(2) else None) if m else (s,None)
F=[]
def add(code,at,others,what,evidence,severity,input_,src):
    F.append(dict(code=code,at=at,others=others or [],what=what,evidence=evidence or "",severity=severity or "smell",input=input_ or "",_src=src))
# 1 findings of the families
for f in fs:
    fam=f.get('family')
    if fam in fams:
        at=f.get('at') or f"{f.get('file')}:{f.get('line')}"
        add(f['code'],at,f.get('others') or f.get('same_as'),f.get('what') or f.get('summary'),f.get('evidence'),f.get('severity'),f.get('input'),f['_src'])
# 2 spec findings about our spec items
items={r['item'] for r in rows if r['family']=='spec' and r.get('topic') in fams}
for f in fs:
    if f.get('family')!='spec': continue
    txt=f.get('at','')+' '+' '.join(f.get('others',[]))
    if any(re.search(r'\b'+re.escape(i)+r'\b',txt) for i in items) or '11-outputs' in f.get('at',''):
        add(f['code'],f['at'],f.get('others'),f['what'],f.get('evidence'),f.get('severity'),f.get('input'),f['_src'])
# 3 new findings from this merge
NEW=[
 ("INV8","crates/forge-core/src/failure.rs:30",[],"forge-core failure.rs holds a #[cfg(test)] unit-test module; INV8 forbids unit tests in library crates (behaviour is tested through the binary).","#[cfg(test)] mod tests { use super::reason; #[test] fn declared_lines_win_wherever_they_are()","smell",""),
 ("DUP","crates/forge-app/src/check.rs:298",["crates/forge-app/src/report/text.rs:10"],"forge check's notes_text re-implements heading_list: no 'Notes: none' line when empty and no continuation indent for multi-line notes.","out.push_str(\"Notes:\\n\"); for n in notes { writeln!(out, \"  {n}\") }  vs  heading_list: '{heading}: none' / indent '    ' for continuation lines","drift","forge check (text) with no notes: no Notes line; forge status: 'Notes: none'"),
 ("DUP","crates/forge-model/src/deps.rs:39",["crates/forge-sdk/src/version.rs:44","crates/forge-model/src/ports.rs:203"],"Two DepVersion types (forge-model, forge-sdk) render an unreadable version differently.","forge-model: DepVersion::Unreadable => \"an unreadable version\"; forge-sdk: DepVersion::Unknown => \"unknown\"","drift","a dependency whose version cannot be read: reason text 'an unreadable version' in plan reasons, 'unknown' in pack code messages"),
 ("DUP","crates/forge-tools/src/audit.rs:63",["crates/forge-core/src/failure.rs:11","crates/forge-tools/src/provided.rs:70","crates/forge-tools/src/provision.rs:562"],"Process-output summaries beside failure::reason: unreadable takes the first 3 lines ' / '-joined ('no output'); provided and install_package take the last line by position, which failure.rs's own header forbids ('never one line picked by position').","lines...take(3)... join(\" / \")  /  out.both().lines().rev().find(|l| !l.trim().is_empty())  /  stderr.lines().rev()...unwrap_or(\"no error message\")","drift","install failing with stderr 'error: x\\nhint: y': install note says 'hint: y'; failure::reason would give 'error: x | hint: y'"),
 ("DUP","crates/forge-app/src/report/text.rs:176",["crates/forge-app/src/apply/tour.rs:147","crates/forge-core/src/ids.rs:202"],"Last id segment computed with rsplit('/') instead of the id type's last().","m.id.rsplit('/').next().unwrap_or(&m.id)","smell",""),
 ("DR7","crates/forge-app/src/report/sources/mod.rs:266",["crates/forge-app/src/report/mod.rs:201","crates/forge-app/src/report/mod.rs:287"],"Progress counts by the produced text of other lines ('open', 'unsatisfied').","m.state == \"open\"; a.status == \"unsatisfied\"","drift","strum word of AuditStatus::Unsatisfied renamed: Recommended setup counts 0 unsatisfied audits"),
]
for n in NEW: add(*n,src="merge")
# 4 rule tags of rows not covered by a finding at the same place
sel=[r for r in rows if r['family'] in fams and r.get('file')]
def covered(code,file,line):
    for f in F:
        p,l=loc(f['at'])
        if f['code']==code and p==file and (l is None or line is None or abs(l-line)<=12): return True
    return False
for r in sel:
    for c in (r.get('rules') or []):
        if c in ('DUP',): continue
        if not covered(c,r['file'],r.get('line')):
            add(c,f"{r['file']}:{r.get('line')}",r.get('same_as'),f"{r['concept']}: {r.get('note','')}".strip(': '),"(reader tag on "+(r.get('label') or '')+")","smell","",src=r['_src']+"#row")
# dedupe: same code + same file + line within 3
out=[]
for f in F:
    p,l=loc(f['at'])
    dup=None
    for g in out:
        q,k=loc(g['at'])
        if g['code']==f['code'] and p==q and ((l is None and k is None) or (l is not None and k is not None and abs(l-k)<=3)):
            dup=g;break
    if dup:
        dup['others']=sorted(set(dup['others'])|set(f['others'])-{dup['at']})
        if f['what'] not in dup['what'] and len(dup['what'])<1500: dup['what']+=" | "+f['what']
        if not dup['input'] and f['input']: dup['input']=f['input']
        rank={'defect':0,'drift':1,'smell':2}
        if rank.get(f['severity'],3)<rank.get(dup['severity'],3): dup['severity']=f['severity']
    else: out.append(dict(f))
for f in out: f.pop('_src',None)
print(len(F),len(out),collections.Counter(f['code'] for f in out),collections.Counter(f['severity'] for f in out))
# concepts: multi + singletons
inmulti=set()
for c in M:
    for i in c['implementations']:
        for mm in re.finditer(r'(crates/[^\s:,]+):(\d+)',i): inmulti.add((mm.group(1),int(mm.group(2))))
singles=collections.OrderedDict()
for r in sel:
    if (r['file'],r.get('line')) in inmulti: continue
    singles.setdefault(r['concept'].lower(),[]).append(f"{r['file']}:{r.get('line')} {r.get('label') or ''} ({r.get('kind')})")
spec=collections.OrderedDict()
for r in rows:
    if r['family']=='spec' and r.get('topic') in fams:
        spec.setdefault(r['concept'].lower(),[]).append(f"spec {r['item']}")
concepts=[{"concept":c['concept'],"implementations":c['implementations'],"multi":True} for c in M]
concepts+=[{"concept":k,"implementations":v,"multi":False} for k,v in singles.items()]
concepts+=[{"concept":"spec: "+k,"implementations":v,"multi":False} for k,v in spec.items()]
multi=[{k:v for k,v in c.items() if not k.startswith('_')} for c in M]
doc={"group":"g06-output","families":["notes-text-output","report-status"],"rows_read":len(sel)+sum(len(v) for v in spec.values()),
     "concepts_total":len(concepts),"concepts":concepts,"multi":multi,"findings":out}
json.dump(doc,open("g06-output.json","w"),indent=1,ensure_ascii=False)
print(doc['rows_read'],doc['concepts_total'],len(multi))
# singles with >1 impl not in multi
for k,v in singles.items():
    if len(v)>1: print("SINGLEMULTI",k,v)
