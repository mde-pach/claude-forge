import json,glob,re,collections
F={'guard-commands','hooks-session','capabilities'}
names=json.load(open('work_n07/names.json'))
ks=sorted(names,key=lambda s:s.lower())
idx={i:k for i,k in enumerate(ks)}
# notes
notes=collections.defaultdict(list)
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.items.jsonl')+glob.glob('close/*.findings.jsonl')):
    for l in open(f):
        try: r=json.loads(l)
        except: continue
        if isinstance(r,dict) and r.get('family') in F and r.get('concept'):
            t=r.get('note') or r.get('what') or r.get('verdict_why') or ''
            if t: notes[r['concept']].append(t)
fd=json.load(open('fam/g07-session.json'))
for c in fd['concepts']+fd['multi']:
    t=c.get('owner_should') or ''
    imp=c['implementations'][0] if c.get('implementations') else ''
    notes[c['concept']].append((imp+' ; '+t) if imp else t)
for f in glob.glob('conv/fresh-r*.json'):
    for x in json.load(open(f))['fresh']:
        notes[x['concept']].append(x['what'])
docs=json.load(open('work_n07/docs.json'))
assigned={}
defs={}
for line in open('work_n07/clusters.txt'):
    line=line.rstrip('\n')
    if not line: continue
    can,d,ids=line.split('\t')
    if can in defs: raise SystemExit('dup canonical '+can)
    defs[can]=d
    for i in ids.split():
        i=int(i); k=idx[i]
        if k in assigned: raise SystemExit(f'twice {i} {k} {assigned[k]} {can}')
        assigned[k]=can
PROPER=re.compile(r'^(Claude|Bash|Forge|MCP|HTTP|JSON|ANSI|UTF|Stop|PreToolUse|PostToolUse|SessionStart|SessionEnd|UserPromptSubmit|SubagentStart|SubagentStop|PermissionRequest|Notification|PostToolBatch|Edit|Read|Write|Layer|OSC|TypeScript)\b')
def norm(k):
    c=k[5:] if k.startswith('spec: ') else k
    c=c.strip()
    if not PROPER.match(c) and c[:1].isupper() and not c[:2].isupper(): c=c[0].lower()+c[1:]
    return c
def clean(t):
    t=re.sub(r'\s+',' ',t).strip()
    m=re.match(r'(.{20,220}?[.;])(\s|$)',t)
    if m: t=m.group(1)
    return t[:220]
lower={}
for k in ks:
    if k in assigned: continue
    c=norm(k)
    # case-insensitive collisions with another singleton or canonical
    key=c.lower()
    hit=[x for x in defs if x.lower()==key]
    if hit: c=hit[0]
    elif key in lower: c=lower[key]
    else:
        lower[key]=c
        n=[x for x in (notes.get(k) or []) if not x.startswith('crates/') and len(x)>25]
        dd=docs.get(k,'')
        d=clean(dd) if len(dd)>20 else (clean(n[0]) if n else '')
        if not d: d=clean(dd) or (clean((notes.get(k) or [''])[0]))
        if not d or d==c: d='spec item: '+c if k.startswith('spec: ') else c
        m=re.match(r'(crates/\S+?):(\d+)\s*(.*?)\s*(\((\w[\w-]*)\))?\s*;?\s*$',d)
        if m: d=f"{c}, as {(m.group(3) or 'the item').strip()} at {m.group(1)}:{m.group(2)} answers it"
        elif len(d)<20 and d!=c: d=f"{c} ({d.rstrip('.')})"
        elif d==c: d=f"{c} (named in the ledger; no further definition)" if not k.startswith('spec: ') else d
        defs[c]=d
    assigned[k]=c
with open('final/names-g07-session.tsv','w') as o:
    for k in ks:
        c=assigned[k]; d=defs[c].replace('\t',' ')
        o.write(f"{k}\t{c}\t{d}\n")
print('raw',len(ks),'canon',len(set(assigned.values())))
# collapsed singletons by case
cc=collections.Counter(assigned.values())
print([ (c,n) for c,n in cc.items() if n>1 and c not in [l.split('\t')[0] for l in open('work_n07/clusters.txt') if l.strip()]])
