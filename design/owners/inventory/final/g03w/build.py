import json,re,collections,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g03w')
exec(open('adj.py').read())
D=json.load(open('drafts.json'))
R=json.load(open('raw.json'))
CM=json.load(open('../../close/codes-map.json'))
VOC=set('DUP DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())|{'INV%d'%i for i in range(1,9)}|{'DR%d'%i for i in range(1,17)}
FAMS={'paths-files','state-cache','git-change-turn','documents-config','units-placement','project-facts','conditions-plan','tool-run','tool-resolution-provision','servers','notes-text-output','report-status','guard-commands','hooks-session','capabilities','packs-loading-model','apply-writing','ecosystems','extensions','sdk','cli-composition','other','test-harness','tests','pack-data','spec','docs-ci'}
def np(p):
    p=(p or '').strip().replace('/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/','')
    parts=[]
    for seg in p.split('/'):
        if seg=='..' and parts: parts.pop()
        elif seg=='.': continue
        else: parts.append(seg)
    return '/'.join(parts)
PATHRE=re.compile(r'((?:crates|packs|spec|docs|design|scripts|tests|fixtures|schemas|npm|python|\.github|\.config)/[\w./@+-]+\.\w+(?::\d+)?)|((?:ARCHITECTURE|README|SPECS|CONTRIBUTING)\.md(?::\d+)?)')
def pathof(s):
    m=PATHRE.search(np(s or ''))
    return m.group(0) if m else None
PRI=['dead','copy','owner','delegate','glue','local','test']
def modof(at):
    if not at or at=='none': return None
    f=at.split(':')[0]
    m=re.match(r'crates/([\w-]+)/src/(.*)\.rs$',f)
    if m:
        cr=m.group(1).replace('-','_'); mod=m.group(2)
        mod=re.sub(r'/mod$','',mod); 
        if mod in ('lib','main'): return cr
        return cr+'::'+mod.replace('/','::')
    m=re.match(r'crates/([\w-]+)/tests/(.*)\.rs$',f)
    if m: return m.group(1).replace('-','_')+' tests::'+m.group(2).replace('/','::')
    if f.startswith('packs/'): return 'pack data '+f
    if f.startswith('spec/'): return 'spec '+f
    return f
def split_diff(s):
    s=s if isinstance(s,str) else json.dumps(s)
    depth=0; tick=False; q=False; cut=None
    for i,ch in enumerate(s):
        if ch=='`': tick=not tick
        elif ch in '[({' and not tick: depth+=1
        elif ch in '])}' and not tick: depth=max(0,depth-1)
        elif ch==':' and not tick and depth==0 and i+1<len(s) and s[i+1]==' ':
            pre=s[:i]
            if pre.count("'")%2==0 and pre.count('"')%2==0: cut=i; break
    if cut is None: return {'input':s.strip(),'answers':[]}
    inp,rest=s[:cut],s[cut+2:]
    parts=[]; depth=0; tick=False; buf=''
    for ch in rest:
        if ch=='`': tick=not tick
        if ch in '[({' and not tick: depth+=1
        if ch in '])}' and not tick: depth=max(0,depth-1)
        if ch==';' and depth==0 and not tick: parts.append(buf.strip()); buf=''
        else: buf+=ch
    if buf.strip(): parts.append(buf.strip())
    return {'input':inp.strip(),'answers':parts}
AGREE=re.compile(r'^(identical|agree today|same answer today|same list today|none|same message shape|same units and paths|same `>=|identical tail|same answers today|report and check agree)',re.I)
REF_DROP={('DEAD','crates/forge-model/src/units.rs:138')}
out=[]; orphans=[]; stats=collections.Counter(); review=[]
for c in sorted(D):
    x=D[c]; m=A.get(c,{})
    impls={}; spec=set()
    for at,i in x['impls'].items():
        a=np(at)
        if not a or a.startswith('spec/') and re.match(r'spec/\d\d\.\d+$',a):
            if a: spec.add(a[5:])
            continue
        if a=='spec' or re.match(r'^\d\d\.\d+',a): 
            for l in i['labels']: spec.update(re.findall(r'\d\d\.\d+',l))
            continue
        p=pathof(a)
        if not p:
            for l in i['labels']:
                p=pathof(l)
                if p: break
        if not p: continue
        if p.startswith('spec/') and not re.search(r'\.md',p): continue
        ks=set(k for k in i['kinds'] if k in PRI)
        if any(n.startswith('[multi]') for n in i['notes']) and not ks:
            mm=[re.search(r'\((owner|delegate|copy|dead|glue|local|test)',n) for n in i['notes']]
            ks={y.group(1) for y in mm if y}
        e=impls.setdefault(p,set()); e|=ks
    REMAP={'crates/forge-model/src/plan.rs:928':'crates/forge-model/src/plan.rs:933'}
    impls={REMAP.get(k_,k_):v for k_,v in impls.items()}
    for at,k in m.get('add',[]):
        impls.setdefault(at,set()).add(k)
    # findings-only: take locations from fresh implementations
    for fr in x['fresh']:
        for s in fr.get('implementations',[]):
            p=pathof(s)
            if p:
                k='copy' if '(copy' in s else ('owner' if '(owner' in s else 'local')
                impls.setdefault(p,set()).add(k)
    # normalise finding list
    finds={}
    for f in x['finds']+[dict(fr,code=fr.get('code') or 'DUP') for fr in x['fresh']]+m.get('new_findings',[]):
        code=f.get('code') or ''
        code=CM.get(code,code)
        if code not in VOC: stats['badcode:'+code]+=1; continue
        at=f.get('at') or ((f.get('file') or '')+(':%s'%f['line'] if f.get('line') else ''))
        at=np(at)
        if not at and fr: at=pathof(json.dumps(f.get('implementations',''))) or ''
        key=(code,at)
        if key in REF_DROP: stats['refuted_drop']+=1; continue
        sev=f.get('severity') or 'smell'
        if sev not in ('defect','drift','smell'): sev={'high':'defect','medium':'drift','low':'smell'}.get(sev,'smell')
        fam=f.get('family') if f.get('family') in FAMS else ('units-placement' if 'unit' in c else 'conditions-plan')
        rec={'code':code,'family':fam,'concept':c,'at':at,'others':sorted(set(np(o) for o in (f.get('others') or []) if isinstance(o,str) and o.strip())),
             'what':(f.get('what') or f.get('summary') or '').strip(),'evidence':(f.get('evidence') or '').strip(),'severity':sev,
             'input':(f.get('input') or '').strip(),'verdict':'confirmed','gap':f.get('gap') or 'G2','_src':[f['_src']]}
        if key in finds:
            old=finds[key]; old['_src']+=rec['_src']; old['others']=sorted(set(old['others'])|set(rec['others']))
            if not old['input'] and rec['input']: old['input']=rec['input']
            if PRI and ['smell','drift','defect'].index(rec['severity'])>['smell','drift','defect'].index(old['severity']): old['severity']=rec['severity']
            if len(rec['evidence'])>len(old['evidence']): old['evidence']=rec['evidence']
        else: finds[key]=rec
    if not impls and finds:
        for f in finds.values():
            if re.match(r'crates/.+:\d+$',f['at']): impls.setdefault(f['at'],set()).add('local')
            for o in f['others']:
                if re.match(r'crates/.+:\d+$',o): impls.setdefault(o,set()).add('local')
        if 'now' not in m and c.startswith('name `'):
            m=dict(m); m['now']=next(iter(finds.values()))['at']
    # status
    multi=[mr for mr in x['multi']]
    code_impls=[p for p in impls]
    status=m.get('status')
    if not status:
        if not code_impls: status='no-owner'
        else: status='single'
    # owner_now
    now=m.get('now')
    if not now:
        for mr in multi:
            p=pathof(mr.get('owner_now') or '')
            if p: now=p; break
    if not now:
        cands=[p for p,k in impls.items() if 'owner' in k and not p.endswith(':1') and ':' in p]
        cands+= [p for p,k in impls.items() if 'owner' in k]
        cands+= [p for p,k in impls.items() if k&{'delegate','glue','local'} and ':' in p]
        cands+= [p for p,k in impls.items() if 'dead' in k]
        now=cands[0] if cands else 'none'
    if now!='none': impls.setdefault(now,set())
    # kinds final
    impl_list=[]
    for p,ks in impls.items():
        k=m.get('kinds',{}).get(p)
        if not k:
            if p==now and 'dead' not in ks: k='owner'
            else:
                k=next((q for q in PRI if q in ks),None)
                if k=='owner' and status.startswith('multi') and p!=now and ':1'!=p[-2:]:
                    k='copy' if not any(t in ks for t in ('delegate','glue')) else 'delegate'
                if not k: k='copy' if status.startswith('multi') else 'local'
        if status=='single' and k=='copy': review.append((c,p))
        impl_list.append({'at':p,'kind':k})
    impl_list.sort(key=lambda d:(d['kind']!='owner',d['at']))
    # differences
    diffs=[]
    if 'diffs' in m:
        diffs=[{'input':i,'answers':a_} for i,a_ in m['diffs']]
    elif status=='multi-differ':
        for mr in multi:
            for d in mr.get('differences') or []:
                s=d if isinstance(d,str) else json.dumps(d)
                if any(z in s for z in m.get('drop_diff',[])): continue
                if AGREE.match(s.strip()): continue
                sd=split_diff(d if isinstance(d,str) else json.dumps(d))
                if sd not in diffs: diffs.append(sd)
    if status=='multi-differ' and not diffs: review.append((c,'NO DIFFS'))
    # owner_should
    should=m.get('should')
    if not should:
        prose=' '.join(mr.get('owner_should') or '' for mr in multi)
        cm=re.search(r'\b(forge-[a-z]+)\b',prose)
        base=modof(now)
        if cm and base and not base.startswith(cm.group(1).replace('-','_')):
            # different crate named: crate + following token if module-like
            tok=re.search(cm.group(1)+r'\s+([a-z_]+(?:/[a-z_]+)*|[A-Z]\w+)',prose)
            should=cm.group(1).replace('-','_')+('::'+tok.group(1).replace('/','::') if tok and tok.group(1)[0].islower() else '')
        else:
            should=base or (cm.group(1).replace('-','_') if cm else 'none')
    # enforce
    enforce=m.get('enforce')
    if not enforce:
        for mr in multi:
            if mr.get('enforce') and 'spec lint' not in (mr.get('enforce') or '') or (mr.get('enforce') and status=='multi-same'): enforce=mr['enforce']; break
    if not enforce:
        if status=='single':
            enforce='Already one door: %s is the only implementation; keep its helpers private and its type constructed only in %s (pub(crate) fields), enforced by the unreachable_pub lint.'%(now,should)
        elif status=='no-owner':
            enforce='No code answers it: it is a spec statement or pack data; the owning spec item states it once and other chapters cite its number (spec lint in scripts/ci).' if spec else 'Name the owner first; then one private implementation in it.'
        else:
            others=[i['at'] for i in impl_list if i['kind'] in ('copy',)]
            enforce='Keep %s as the only door (pub(crate) internals, a type only it makes); delete the copies %s and route their callers to it; CI pattern check against re-implementing it outside %s.'%(now,', '.join(others) or '(none)',should)
    # hygiene on findings
    flist=[]
    for k_,fx in m.get('fix',{}).items():
        if k_ in finds:
            f=finds[k_]
            if 'severity' in fx: f['severity']=fx['severity']
            if 'input' in fx: f['input']=fx['input']
            if 'what_add' in fx: f['what']+=fx['what_add']
    for k_,f in finds.items():
        if f['code']=='DUP' and not f['others']:
            f['others']=[i['at'] for i in impl_list if i['at']!=f['at']][:8]
            stats['dup_others_filled']+=1
        if f['severity']=='defect' and not f['input'] and m.get('finding_input'): f['input']=m['finding_input']
        if f['severity']=='defect' and not f['input']:
            stats['defect_noinput']+=1; review.append((c,'DEFECT NO INPUT '+f['at']+' '+f['what'][:80]))
        flist.append(f)
    srcs=sorted(set(x['srcs'])|{s for f in flist for s in f['_src']})
    for f in flist: f.pop('_src')
    fam_ct=collections.Counter(r.get('family') for r in R['out'][c]['rows'] if r.get('family') in FAMS)
    fam=fam_ct.most_common(1)[0][0] if fam_ct else (flist[0]['family'] if flist else 'conditions-plan')
    if fam=='spec':
        o=now
        if re.search(r'forge-model/src/(units)',o): fam='units-placement'
        elif re.search(r'forge-model/src/(facts|deps|roles|files)',o): fam='project-facts'
        elif re.search(r'forge-model/src/',o): fam='conditions-plan'
        elif re.search(r'forge-packs/src/load/eco|model/ecosystem|model/support|load/support|load/globs',o): fam='project-facts'
        elif re.search(r'forge-packs/',o): fam='conditions-plan'
        elif re.search(r'forge-check/',o): fam='conditions-plan'
        else: fam='conditions-plan'
    rec={'concept':c,'definition':x['def'] or c,'family':fam,'implementations':impl_list,'owner_now':now,'owner_should':should,
         'status':status,'differences':diffs,'findings':flist,'enforce':enforce,'sources':srcs}
    if spec: rec['spec_items']=sorted(spec)
    if m.get('notes'): rec['notes']=m['notes']
    if x['raws'] and len(x['raws'])>1: rec['merged_names']=x['raws']
    out.append(rec); stats[status]+=1
with open('../ledger-g03-model.jsonl','w') as f:
    for r in out: f.write(json.dumps(r,ensure_ascii=False)+'\n')
open('../ledger-g03-model.findings-orphans.jsonl','w').write('')
print(stats); print(len(out))
for r in review: print('REVIEW',r)
