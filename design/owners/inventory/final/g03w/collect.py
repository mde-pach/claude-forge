import json,glob,re,collections,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
def norm(s): return re.sub(r'\s+',' ',s or '').strip()
canon={}; home={}; defs={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    if len(p)<3: continue
    canon[norm(p[0])]=norm(p[1]); home[norm(p[1])]=p[2]
    if p[2]=='g03' and len(p)>3: defs.setdefault(norm(p[1]),norm(p[3]))
# also canonical names themselves map to self
for c in list(home): canon.setdefault(c,c)
G='g03'
mine=set(c for c,g in home.items() if g==G)
def look(c):
    c=norm(c); return canon.get(c)
def normpath(p):
    if not p: return p
    p=p.replace('/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/','')
    parts=[]
    for seg in p.split('/'):
        if seg=='..' and parts: parts.pop()
        elif seg=='.': continue
        else: parts.append(seg)
    return '/'.join(parts)
out=collections.defaultdict(lambda: {'rows':[],'finds':[],'multi':[],'fam':[],'missed':[],'fresh':[]})
unmapped=collections.Counter()
loc2con={}
def jl(f):
    for i,l in enumerate(open(f),1):
        l=l.strip()
        if not l: continue
        try: yield i,json.loads(l)
        except: pass
# rows
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.items.jsonl')):
    if f.endswith('.findings.jsonl'): continue
    b=f.split('/')[-1].replace('.jsonl','')
    for i,r in jl(f):
        if not isinstance(r,dict): continue
        c=r.get('concept') or r.get('item')
        if not c: continue
        if r.get('topic') and r.get('item'): loc2con[('SPEC',r['item'])]=r.get('concept')
        fi=normpath(r.get('file') or '')
        if fi and r.get('line'): loc2con[(fi,int(r['line']))]=c
        cc=look(c)
        if cc is None: unmapped[c]+=1; continue
        if cc in mine:
            r=dict(r); r['_src']=('p1/' if f.startswith('p1') else 'close/')+b+':'+str(i); r['_raw']=c
            out[cc]['rows'].append(r)
# findings
def addfind(r,src):
    c=r.get('concept')
    cc=look(c) if c else None
    if cc is None and not c:
        at=normpath(r.get('at') or ((r.get('file') or '')+(':'+str(r['line']) if r.get('line') else '')))
        m=re.match(r'(.*?):(\d+)',at or '')
        ms=re.search(r'\((\d\d\.\d+)',at or '')
        if not m and ms and ('SPEC',ms.group(1)) in loc2con:
            c=loc2con[('SPEC',ms.group(1))]; cc=look(c)
        if m:
            fl=m.group(1); ln=int(m.group(2))
            if (fl,ln) in loc2con: c=loc2con[(fl,ln)]
            else:
                cands=[(l,cn) for (f2,l),cn in loc2con.items() if f2==fl and l<=ln]
                if cands: c=max(cands)[1]; r=dict(r); r['_placed']='nearest'
            if c: cc=look(c)
    if cc is None: unmapped['F:'+str(c)]+=1; return
    if cc in mine:
        r=dict(r); r['_src']=src; r['_raw']=c; out[cc]['finds'].append(r)
for f in sorted(glob.glob('p1/*.findings.jsonl')+glob.glob('close/*.findings.jsonl')):
    b=f.split('/')[-1].replace('.findings.jsonl','')
    for i,r in jl(f):
        if isinstance(r,dict):
            if r.get('verdict')=='refuted': continue
            addfind(r,('p1/' if f.startswith('p1') else 'close/')+b+'-f:'+str(i))
# fam
refuted={}
for f in glob.glob('ver/*.json'):
    g=f.split('/')[-1][:3]
    d=json.load(open(f))
    for v in d.get('verdicts',[]):
        if v.get('verdict')=='refuted': refuted.setdefault(g,[]).append(v)
for f in sorted(glob.glob('fam/g*.json')):
    g=f.split('/')[-1][:3]; d=json.load(open(f))
    for j,c in enumerate(d.get('concepts',[])):
        cc=look(c['concept'])
        if cc in mine: out[cc]['fam'].append(dict(c,_src='fam/%s:C%d'%(g,j),_raw=c['concept']))
        elif cc is None: unmapped['C:'+c['concept']]+=1
    for j,c in enumerate(d.get('multi',[])):
        cc=look(c['concept'])
        if cc in mine: out[cc]['multi'].append(dict(c,_src='fam/%s:M%d'%(g,j),_raw=c['concept']))
        elif cc is None: unmapped['M:'+c['concept']]+=1
    for j,c in enumerate(d.get('findings',[])):
        addfind(c,'fam/%s:F%d'%(g,j))
# ver missed (dicts) and close ver missed
for f in sorted(glob.glob('ver/*.json')+glob.glob('close/*.ver.json')):
    d=json.load(open(f)); g=f.replace('.json','')
    for j,m in enumerate(d.get('missed',[])):
        if isinstance(m,dict):
            if m.get('verdict')=='refuted': continue
            addfind(m,g+':missed%d'%j)
        else:
            out['__strmissed__']['missed'].append({'_src':g+':missed%d'%j,'text':m})
for f in sorted(glob.glob('conv/fresh-r*.json')):
    d=json.load(open(f)); g=f.replace('.json','')
    for j,m in enumerate(d.get('fresh',[])):
        if m.get('verdict','confirmed')=='refuted': continue
        cc=look(m.get('concept'))
        if cc in mine: out[cc]['fresh'].append(dict(m,_src=g+':%d'%j))
        elif cc is None: unmapped['R:'+str(m.get('concept'))]+=1
json.dump({'mine':sorted(mine),'defs':defs,'out':out,'refuted':refuted},open('final/g03w/raw.json','w'),indent=0)
print(len(mine), sum(1 for c in mine if c in out), 'missing', [c for c in mine if c not in out][:20])
print('unmapped',len(unmapped), unmapped.most_common(15))
print('rows',sum(len(v['rows']) for v in out.values()),'finds',sum(len(v['finds']) for v in out.values()),'multi',sum(len(v['multi']) for v in out.values()),'fresh',sum(len(v['fresh']) for v in out.values()))
