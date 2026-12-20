import json, collections, shutil, os, csv, sys
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/'
P=D+'patches/'
DRY = '--dry' in sys.argv
recs=[json.loads(l) for l in open(D+'ledger.jsonl')]
byc={r['concept']:r for r in recs}
assert len(byc)==len(recs)
canon=[l.rstrip('\n').split('\t') for l in open(D+'canon.tsv')]
log=[]; cnt=collections.Counter()
def L(*a): log.append(' | '.join(str(x) for x in a))
# verdicts
ver={}
for f in ['ver-0.jsonl','ver-1.jsonl']:
    for l in open(P+f):
        v=json.loads(l); k=(v['patch'],v['line'])
        if k in ver: L('VERDICT-DUP',k)
        ver[k]=v
redirect={}
def R(c):
    seen=[]
    while c in redirect and c not in seen: seen.append(c); c=redirect[c]
    return c
setby=collections.defaultdict(dict)  # concept -> field -> (patch,line,value)
def fkey(x): return (x.get('code'),x.get('at'),x.get('what'))
def do(op,src):
    o=op['op']
    if o=='none': cnt['none']+=1; return
    if o=='merge':
        into=R(op['into'])
        if into!=op['into']: L('REDIRECT',src,'merge into',op['into'],'->',into)
        if into not in byc: L('CONFLICT',src,'merge into missing',into); cnt['merge-skipped']+=1; return
        t=byc[into]
        for f0 in op['from']:
            f=R(f0)
            if f==into: L('DEDUP',src,'merge',f0,'already folded into',into); cnt['merge-dedup']+=1; continue
            if f not in byc: L('CONFLICT',src,'merge from missing',f0); cnt['merge-skipped']+=1; continue
            s=byc.pop(f)
            ats={i['at']:i['kind'] for i in t['implementations']}
            for i in s['implementations']:
                if i['at'] in ats:
                    if ats[i['at']]!=i['kind']: L('MERGE-KIND',src,into,'<-',f,i['at'],'kept',ats[i['at']],'dropped',i['kind'])
                    continue
                t['implementations'].append(i); ats[i['at']]=i['kind']
            fk={fkey(x) for x in t['findings']}
            for x in s['findings']:
                x=dict(x); x['concept']=into
                if fkey(x) in fk: continue
                t['findings'].append(x); fk.add(fkey(x))
            di={d.get('input') for d in t['differences']}
            for d in s['differences']:
                if d.get('input') not in di: t['differences'].append(d); di.add(d.get('input'))
            for so in s.get('sources',[]):
                if so not in t['sources']: t['sources'].append(so)
            if s['status']!=t['status']: L('MERGE-STATUS',src,into,t['status'],'<-',f,s['status'],'kept into (later set ops decide)')
            redirect[f]=into
            for row in canon:
                if row[1]==f: row[1]=into
            cnt['merge']+=1
        return
    if o=='canon':
        c=R(op['canonical'])
        if any(r[0]==op['raw'] for r in canon):
            for r in canon:
                if r[0]==op['raw'] and r[1]!=c: L('CANON-CHANGE',src,op['raw'],r[1],'->',c); r[1]=c
        else:
            rec=byc.get(c)
            g=''; 
            canon.append([op['raw'],c,{'pack-data':'g11'}.get(rec['family'],rec['family']) if rec else '',rec['definition'] if rec else ''])
        cnt['canon']+=1; return
    if o=='add_record':
        rec=op['record']; c=rec['concept']
        if R(c) in byc: L('CONFLICT',src,'add_record exists',c); cnt['add_record-skipped']+=1; return
        byc[c]=rec; cnt['add_record']+=1
        if not any(r[1]==c for r in canon): canon.append([c,c,rec.get('family',''),rec.get('definition','')]); L('CANON-ADD',src,c)
        return
    c0=op['concept']; c=R(c0)
    if c!=c0: L('REDIRECT',src,o,c0,'->',c)
    if c not in byc: L('CONFLICT',src,o,'concept missing',c); cnt[o+'-skipped']+=1; return
    r=byc[c]
    if o=='set':
        for k,v in op['fields'].items():
            if k in setby[c] and setby[c][k][2]!=v:
                extra=''
                if k=='implementations':
                    lost=sorted({x['at'] for x in setby[c][k][2]}-{x['at'] for x in v})
                    extra='lost sites: %s'%lost if lost else 'no site lost'
                L('OVERRIDE',src,c,k,'was set by',setby[c][k][:2],'now replaced',extra)
            elif k=='implementations' and c!=c0:
                lost=sorted({x['at'] for x in r[k]}-{x['at'] for x in v})
                L('REDIRECT-SET',src,c,'implementations of merged record replaced; lost sites: %s'%lost)
            r[k]=v; setby[c][k]=(src[0],src[1],v)
        cnt['set']+=1; return
    if o=='drop_finding':
        m=op['match']; keep=[]; n=0
        for x in r['findings']:
            if all(x.get(k)==v for k,v in m.items()): n+=1
            else: keep.append(x)
        if n==0:
            # relax: code+at only
            keep=[];
            for x in r['findings']:
                if x.get('code')==m.get('code') and x.get('at')==m.get('at'): n+=1
                else: keep.append(x)
            L('RELAXED' if n else 'CONFLICT',src,'drop_finding',c,m.get('code'),m.get('at'),'matched',n,'by code+at' if n else 'nothing')
        if n>1: L('NOTE',src,'drop_finding matched',n,c,m.get('code'),m.get('at'))
        r['findings']=keep; cnt['drop_finding']+=n; cnt['drop_finding-ops']+=1; return
    if o=='drop_difference':
        b=len(r['differences']); r['differences']=[d for d in r['differences'] if d.get('input')!=op['input']]
        n=b-len(r['differences'])
        if n==0: L('CONFLICT',src,'drop_difference no match',c,op['input'][:80])
        cnt['drop_difference']+=n; return
    if o=='add_finding':
        x=dict(op['finding']); x['concept']=c; x.setdefault('family',r['family'])
        if fkey(x) in {fkey(y) for y in r['findings']}: L('DEDUP',src,'add_finding exists',c,x.get('code'),x.get('at')); cnt['add_finding-dup']+=1; return
        r['findings'].append(x); cnt['add_finding']+=1; return
    L('UNKNOWN',src,o)
order=[('f1-refuted','f1-refuted.jsonl'),('f2-split-a','f2-split-a.jsonl'),('f2-split-b','f2-split-b.jsonl'),('f3-single','f3-single.jsonl'),('f4-enforce','f4-enforce.jsonl')]
for name,fn in order:
    for i,l in enumerate(open(P+fn),1):
        op=json.loads(l); v=ver.pop((name,i),None)
        if v:
            if v['verdict']=='reject': L('REJECT',name,i,op['op'],op.get('concept') or op.get('into')); cnt['rejected']+=1; continue
            if v['verdict']=='correct':
                rc=v['replacement']; oc=op.get('concept') or op.get('into') or op.get('item')
                L('CORRECT',name,i,op['op'],oc,'->',rc['op'],rc.get('concept'))
                op=rc; cnt['corrected']+=1
        do(op,(name,i))
for k in ver: L('VERDICT-UNUSED',k)
# post: finding concept fields
for c,r in byc.items():
    for x in r['findings']: x['concept']=c
print(cnt); print(len(byc))
if not DRY:
    if not os.path.exists(D+'ledger.before-fix.jsonl'): shutil.copy(D+'ledger.jsonl',D+'ledger.before-fix.jsonl')
    if not os.path.exists(D+'canon.before-fix.tsv'): shutil.copy(D+'canon.tsv',D+'canon.before-fix.tsv')
    with open(D+'ledger.jsonl','w') as out:
        for c in sorted(byc): out.write(json.dumps(byc[c],ensure_ascii=False)+'\n')
    with open(D+'canon.tsv','w') as out:
        for row in canon: out.write('\t'.join(row)+'\n')
    with open(P+'apply.log','w') as out:
        out.write('counts '+json.dumps(cnt)+'\n'); out.write('\n'.join(log)+'\n')
json.dump(dict(cnt),open('/private/tmp/claude-503/-Users-maximedepachtere-project-claude-forge/dfa494d4-3804-4235-87bc-076a6556cae9/scratchpad/fix/cnt.json','w'))
LOG=log
print(collections.Counter(x.split(' | ')[0] for x in log))
for x in log:
    if not x.startswith(('MERGE-KIND','MERGE-STATUS','OVERRIDE','REDIRECT','REJECT','CORRECT')): print(x[:300])
