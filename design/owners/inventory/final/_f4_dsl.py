import sys,json,re,glob,os
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_build import *
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/f4w/'
order=json.load(open(D+'order.json'))
byc={r['concept']:r for r in target}
def parse_dec(path):
    out={}
    for l in open(path):
        l=l.rstrip('\n')
        if not l.strip() or l.startswith('%'): continue
        k,rest=l.split('|',1)
        out[int(k)]=[x for x in rest.split('||') if x.strip()]
    return out
def loc_of_type(t):
    return TYPE_DEF.get(t,[None])[0]
def expand(r,mechs):
    owner,osrc=owner_prefix(r)
    d=derive(r,owner) or {'sites':[],'scopes':[]}
    sites=d['sites']; site_scopes=d['scopes'] or ([scope_of(owner)] if owner else ['product'])
    parts=[]; problems=[]; checks=[]
    for mch in mechs:
        mch=mch.strip()
        if mch=='A':
            if not d.get('rx'): problems.append('A without auto c'); continue
            mechs=mechs  # expand the auto token as an explicit c
            parts.extend(expand(r,['c:'+d['rx']])[1]); checks.append(('c',d['rx'],len(d['hits'])))
        elif mch.startswith('a:'):
            t=mch[2:].strip(); at=loc_of_type(t)
            cr=crate_of(owner) or crate_of(at or '') or 'the owner crate'
            parts.append(f'(a) visibility: `{t}`{(" (today "+at+")") if at else " (new type)"} is the owner\'s type: fields private and its constructor pub(crate) in {owner or cr}, so only {cr} makes one; every other site takes or returns a `{t}` instead of rebuilding it')
        elif mch.startswith('b:') or mch.startswith('bt:'):
            kind='types' if mch.startswith('bt:') else 'methods'; path=mch.split(':',1)[1].strip()
            parts.append(f'(b) clippy.toml disallowed-{kind} += {{ path = "{path}", reason = "{r["concept"]}: go through {owner}" }}; the one #[expect(clippy::disallowed_{kind})] sits in {owner}')
        elif mch.startswith('c') or mch.startswith('C'):
            guard=mch.startswith('C')
            mm=re.match(r'^[cC](?:\{([\w,]+)\})?(?:\[([^\]]*)\])?:(.*)$',mch,re.S)
            if not mm: problems.append('bad c '+mch); continue
            scopes=mm.group(1).split(',') if mm.group(1) else site_scopes
            allowed=[a.strip() for a in mm.group(2).split(',') if a.strip()] if mm.group(2) is not None else ([owner] if owner else [])
            rx=mm.group(3)
            try: re.compile(rx)
            except re.error as e: problems.append(f'bad rx {rx}: {e}'); continue
            hits=[]
            c_=re.compile(rx)
            for sc_ in scopes:
                for p in SCOPES[sc_]:
                    if any(p.startswith(a) for a in allowed): continue
                    for i,l in enumerate(lines(p) or [],1):
                        if sc_=='packs' and re.match(r'^tests:',l): break
                        if c_.search(l): hits.append(f'{p}:{i}')
            sc=' + '.join(SCOPE_EXPR[s] for s in scopes)
            al='('+', '.join(f'"{a}"' for a in allowed)+(',)' if len(allowed)==1 else ')') if allowed else '()'
            parts.append(f'(c) scripts/ci/architecture.py criterion "{r["concept"]}: one owner" = count_lines(r"{rx}", {sc}, {al}), target 0 (today {len(hits)} line(s): {", ".join(hits[:4])}{" ..." if len(hits)>4 else ""})')
            checks.append(('c',rx,len(hits)))
            if not hits and not guard: problems.append(f'c no hits {rx}')
            if len(hits)>40: problems.append(f'c many hits {len(hits)} {rx}')
        elif mch.startswith('d:'): parts.append('(d) '+mch[2:].strip())
        elif mch.startswith('e:'): parts.append('(e) '+mch[2:].strip())
        elif mch=='same':
            ss=', '.join(f'{p}:{n}' for p,n in sites[:5])
            parts.append(f'(e) a forge-tests bundled-pack test loads every bundled pack and compares the ast-grep rule objects of all rules (each `rule`/`utils` sub-object and `regex` value as canonical JSON); it fails when one sub-object of this concept appears in two rule files unless it is read from the one shared definition ({owner or "named by owner_should"}); today it lists {ss}')
        elif mch=='perpack':
            ss=', '.join(f'{p}' for p,n in sites[:6])
            parts.append(f'(e) per-pack ownership is the design (each pack owns its library syntax): a forge-tests bundled-pack test enumerates every rule of every bundled pack and fails when two rules in different packs have equal `description` text or equal ast-grep `rule` objects (canonical JSON), and each of these rules carries its own pack `tests:` cases (refused at load by crates/forge-packs/src/load/checks.rs::tests when missing); today: {ss}')
        elif mch.startswith('spec:'):
            item=mch[5:].strip(); nn,mm_=item.split('.')
            fn=f's{int(nn):02d}_{mm_}_'
            rx=r'\bfn '+fn
            hits=[]
            for p in TESTS+PROD:
                for i,l in enumerate(lines(p) or [],1):
                    if re.search(rx,l): hits.append(f'{p}:{i}')
            al=owner or 'crates/forge-tests/tests/forge'
            parts.append(f'(e)+(c) tests are named after their spec item: scripts/ci/architecture.py criterion "spec {item} pinned once" = files_matching(r"{rx}", [p for p in rust_files(True) if not p.startswith("{al}")]), target 0 — every test of item {item} lives under {al} (today {len(hits)} test fn(s): {", ".join(hits[:4])})')
            checks.append(('c',rx,len(hits)))
        elif mch.startswith('name:'):
            nm=mch[5:].strip()
            rx=r'^\s*pub\s+(struct|enum|trait|type|fn|mod|const)\s+'+re.escape(nm)+r'\b'
            files=sorted({p for p in PROD for l in (lines(p) or []) if re.search(rx,l)})
            crates=sorted({crate_of(p) for p in files})
            parts.append(f'(c) scripts/ci/architecture.py criterion "exported name `{nm}` means one thing" = number of crates whose product sources match r"{rx}" (crate-private items excluded), target 1 (today {len(crates)}: {", ".join(crates)}); the other crates rename theirs or make it pub(crate)')
            checks.append(('c',rx,len(crates)))
        elif mch.startswith('x:'): parts.append(mch[2:].strip())
        else: problems.append('unknown '+mch)
    return owner,parts,problems,checks,d
