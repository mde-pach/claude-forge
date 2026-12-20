import os, re, json, sys, collections
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
os.chdir(R)
def strip(src):
    # remove comments and string/char literals, keep newlines
    out=[];i=0;n=len(src)
    while i<n:
        c=src[i]
        if src.startswith('//',i):
            j=src.find('\n',i); j=n if j<0 else j; out.append(' '*(j-i)); i=j; continue
        if src.startswith('/*',i):
            j=src.find('*/',i+2); j=n if j<0 else j+2; out.append(re.sub(r'[^\n]',' ',src[i:j])); i=j; continue
        m=re.match(r'b?r(#*)"',src[i:i+10])
        if m and (i==0 or not (src[i-1].isalnum() or src[i-1]=='_')):
            h=m.group(1); end='"'+h; j=src.find(end,i+len(m.group(0))); j=n if j<0 else j+len(end)
            out.append(re.sub(r'[^\n]',' ',src[i:j])); i=j; continue
        if c=='"':
            j=i+1
            while j<n and src[j]!='"':
                j+= 2 if src[j]=='\\' else 1
            j+=1; out.append(re.sub(r'[^\n]',' ',src[i:j])); i=j; continue
        if c=="'":
            m=re.match(r"'(\\.|[^\\'])'|'\\u\{[0-9a-fA-F]+\}'|'\\x..'",src[i:i+12])
            if m: out.append(' '*len(m.group(0))); i+=len(m.group(0)); continue
        out.append(c); i+=1
    return ''.join(out)

def expand_use(tree, prefix):
    # returns list of (segments, alias) ; tree string without 'use'
    tree=tree.strip()
    res=[]
    # split top-level
    if '{' in tree:
        k=tree.index('{'); head=tree[:k].rstrip(':').strip(); body=tree[k+1:tree.rindex('}')]
        segs=prefix+[s for s in head.split('::') if s]
        parts=[];d=0;cur=''
        for ch in body:
            if ch=='{': d+=1
            if ch=='}': d-=1
            if ch==',' and d==0: parts.append(cur);cur=''
            else: cur+=ch
        parts.append(cur)
        for p in parts:
            if p.strip(): res+=expand_use(p,segs)
        return res
    alias=None
    m=re.match(r'(.*?)\s+as\s+(\w+)$',tree,re.S)
    if m: tree,alias=m.group(1).strip(),m.group(2)
    segs=prefix+[s.strip() for s in tree.split('::') if s.strip()]
    if segs and segs[-1]=='self': segs=segs[:-1]
    if alias is None: alias=segs[-1] if segs else None
    res.append((segs,alias))
    return res

crates=sorted(d for d in os.listdir('crates') if os.path.exists(f'crates/{d}/src/lib.rs'))
items=[]  # dict
def modfile(base_file, name):
    d=os.path.dirname(base_file); b=os.path.basename(base_file)
    if b not in ('lib.rs','mod.rs','main.rs'):
        d=os.path.join(d, b[:-3])
    for p in (f'{d}/{name}.rs', f'{d}/{name}/mod.rs'):
        if os.path.exists(p): return p
    return None
ITEM=re.compile(r'\bpub\s+(?:(?:const|async|unsafe|extern\s+"C")\s+)*(fn|struct|enum|trait|const|static|type|mod|use|union)\b\s*')
def parse_file(crate, path, modpath, public):
    src=open(path).read(); s=strip(src)
    walk(crate,path,src,s,0,len(s),modpath,public)
def walk(crate,path,src,s,start,end,modpath,public):
    depth=0;i=start
    while i<end:
        c=s[i]
        if c=='{': depth+=1; i+=1; continue
        if c=='}': depth-=1; i+=1; continue
        if depth==0:
            m=ITEM.match(s,i)
            if m and (i==0 or not (s[i-1].isalnum() or s[i-1]=='_')):
                kind=m.group(1); line=s.count('\n',0,i)+1
                j=m.end()
                if kind=='use':
                    k=s.index(';',j); tree=s[j:k]
                    for segs,alias in expand_use(tree,[]):
                        if alias=='*' or segs[-1:]==['*']:
                            items.append(dict(crate=crate,mod=modpath,name='*',kind='use-glob',file=path,line=line,target=segs,public=public,text=src.splitlines()[line-1].strip()))
                        else:
                            items.append(dict(crate=crate,mod=modpath,name=alias,kind='use',file=path,line=line,target=segs,public=public,text=src.splitlines()[line-1].strip()))
                    i=k+1; continue
                nm=re.match(r'(\w+)',s[j:]); name=nm.group(1)
                rec=dict(crate=crate,mod=modpath,name=name,kind=kind,file=path,line=line,public=public,text=src.splitlines()[line-1].strip())
                items.append(rec)
                if kind=='mod':
                    rest=s[j+len(name):].lstrip()
                    if rest.startswith('{'):
                        b=s.index('{',j); d=0;k=b
                        while True:
                            if s[k]=='{': d+=1
                            elif s[k]=='}':
                                d-=1
                                if d==0: break
                            k+=1
                        walk(crate,path,src,s,b+1,k,modpath+[name],public)
                        i=k+1; continue
                    else:
                        f=modfile(path,name)
                        if f: parse_file(crate,f,modpath+[name],public)
                i=j; continue
            # private mod declarations: follow to find reexported sources? not needed
        i+=1
for c in crates:
    parse_file(c,f'crates/{c}/src/lib.rs',[],True)
for k,it in enumerate(items): it['id']=k
json.dump(items,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/items_raw.json','w'),indent=0)
print(len(items)); print(collections.Counter(i['crate'] for i in items))
print(collections.Counter(i['kind'] for i in items))
