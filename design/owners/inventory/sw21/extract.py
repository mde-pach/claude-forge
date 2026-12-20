import os,re,json,sys
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
out=[]
fnre=re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)')
tyre=re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(struct|enum|trait|type)\s+([A-Za-z_][A-Za-z0-9_]*)')
implre=re.compile(r'^\s*impl(?:<[^>]*>)?\s+(?:([A-Za-z0-9_:<>]+)\s+for\s+)?([A-Za-z0-9_]+)')
def strip(s):
    # remove strings and comments crudely
    s=re.sub(r'//.*','',s)
    return s
for dp,dn,fn in os.walk(os.path.join(root,'crates')):
    if '/target' in dp: continue
    for f in fn:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f); rel=os.path.relpath(p,root)
        lines=open(p,encoding='utf8',errors='replace').read().split('\n')
        impl=None; impldepth=None; depth=0
        i=0
        while i<len(lines):
            l=lines[i]; sl=strip(l)
            m=implre.match(l)
            if m and depth<=1: impl=(m.group(2),m.group(1)); 
            m=fnre.match(l); t=tyre.match(l)
            if m:
                # collect body
                j=i; d=0; started=False; body=[]
                while j<len(lines):
                    s=strip(lines[j]); body.append(lines[j])
                    d+=s.count('{')-s.count('}')
                    if '{' in s: started=True
                    if started and d<=0: break
                    if not started and s.rstrip().endswith(';'): break
                    j+=1
                out.append(dict(kind='fn',name=m.group(1),file=rel,line=i+1,end=j+1,impl=impl[0] if impl and l.startswith((' ','\t')) else None,trait=impl[1] if impl and l.startswith((' ','\t')) else None,body='\n'.join(body)))
            elif t:
                out.append(dict(kind=t.group(1),name=t.group(2),file=rel,line=i+1))
            depth+=sl.count('{')-sl.count('}')
            if depth==0: impl=None
            i+=1
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/sw21/items.json','w'))
print(len(out), sum(1 for o in out if o['kind']=='fn'))
