import os,re,json,collections
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'; os.chdir(R)
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/scan.py').read().split("crates=sorted")[0])
items=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/items.json'))
used=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/used.json'))
frags=collections.defaultdict(list) # crate -> (owner, text, file, line)
def blockend(s,b):
    d=0;k=b
    while k<len(s):
        if s[k]=='{': d+=1
        elif s[k]=='}':
            d-=1
            if d==0: return k
        k+=1
    return len(s)
for c in sorted(os.listdir('crates')):
    if not os.path.exists(f'crates/{c}/src/lib.rs'): continue
    for root,ds,fs in os.walk(f'crates/{c}/src'):
        if '/bin' in root: continue
        for fn in fs:
            if not fn.endswith('.rs'): continue
            f=os.path.join(root,fn); s=strip(open(f).read())
            # impl blocks
            spans=[]
            for m in re.finditer(r'(?m)^\s*impl\b([^{;]*)\{',s):
                head=m.group(1)
                h=head.split(' for ')[-1] if ' for ' in head else head
                h=re.sub(r'^\s*<[^{]*?>\s*','',h) if h.strip().startswith('<') else h
                h=re.sub(r'\bwhere\b.*','',h,flags=re.S)
                ids=re.findall(r'\b([A-Z]\w*)\b',h)
                owner=ids[0] if ids else None
                b=m.end()-1; e=blockend(s,b); spans.append((b,e,owner))
            for m in re.finditer(r'(?m)^\s*pub\s+(struct|enum|trait|union)\s+(\w+)',s):
                k=m.end()
                # find body start: '{' or '(' or ';'
                mm=re.compile(r'[{(;]').search(s,k)
                if not mm: continue
                if mm.group(0)=='{':
                    e=blockend(s,mm.start()); body=s[k:e]
                elif mm.group(0)=='(':
                    e=s.index(';',k); body=s[k:e]
                else: body=s[k:mm.start()]
                if m.group(1)=='struct' and mm.group(0)=='{':
                    body=' '.join(re.findall(r'\bpub\s+\w+\s*:\s*([^\n]*)',body))+' '+s[k:mm.start()]
                frags[c].append((m.group(2),body,f,s.count('\n',0,m.start())+1,None))
                if m.group(1)=='trait': spans.append((mm.start(),blockend(s,mm.start()),m.group(2)))
            for m in re.finditer(r'\bpub\s+(?:(?:const|async|unsafe)\s+)*fn\s+(\w+)',s):
                k=m.end(); d=0;j=k
                while j<len(s):
                    ch=s[j]
                    if ch in '(<[': d+=1
                    elif ch in ')>]': d-=1
                    elif ch in '{;' and d<=0: break
                    j+=1
                sigt=s[k:j]
                owner=m.group(1); meth=None
                for b,e,o in spans:
                    if b<m.start()<e: owner=o; meth=m.group(1)
                frags[c].append((owner,sigt,f,s.count('\n',0,m.start())+1,meth))
            for m in re.finditer(r'\bpub\s+(type|const|static)\s+(\w+)([^;]*);',s):
                frags[c].append((m.group(2),m.group(3),f,s.count('\n',0,m.start())+1,None))
needed=collections.defaultdict(set)
names=collections.defaultdict(set)
for it in items:
    c=it['crate']
    if it['kind'] in ('mod','use-glob'): continue
    names[c].add(it['name'])
    if used[str(it['id'])]: needed[c].add(it['name'])
    if it['kind']=='use' and used[str(it['id'])]:
        needed[c].add(it['target'][-1])
via={}
extwords={}
for root,ds,fs in os.walk('crates'):
    for fn in fs:
        if fn.endswith('.rs'):
            p=os.path.join(root,fn); extwords[p]=set(re.findall(r'(?:\.|::)\s*(\w+)',open(p).read()))
_ec={}
def extcall(c,meth):
    k=(c,meth)
    if k not in _ec:
        _ec[k]=any(meth in w for p,w in extwords.items() if not (p.startswith(f'crates/{c}/src/') and '/bin/' not in p))
    return _ec[k]
changed=True
while changed:
    changed=False
    for c,fl in frags.items():
        for owner,t,f,l,meth in fl:
            if owner not in needed[c]: continue
            if meth and not extcall(c,meth): continue
            for w in set(re.findall(r'\b([A-Za-z_]\w*)\b',t)):
                if w in names[c] and w not in needed[c]:
                    needed[c].add(w); via[(c,w)]=(owner,f,l); changed=True
json.dump({f'{c}|{w}':v for (c,w),v in via.items()},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/via.json','w'))
print(len(via))
for k,v in list(via.items())[:400]: print(k,v)
