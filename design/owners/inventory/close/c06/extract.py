import re,subprocess,json,os,sys
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
L='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06-list.txt'
out=[]
for ln in open(L):
    f,n,rest=ln.split(':',2)
    n=int(n)
    m=re.search(r'\b(const|static)\s+(\w+)',rest)
    name=m.group(2)
    vis='pub(crate)' if 'pub(crate)' in rest else ('pub' if re.match(r'\s*pub\b',rest) else 'priv')
    lines=open(os.path.join(R,f)).read().split('\n')
    # collect def until ; at depth 0
    txt='';i=n-1;depth=0
    while i<len(lines):
        s=lines[i];txt+=s.strip()+' '
        depth+=s.count('[')+s.count('(')+s.count('{')-s.count(']')-s.count(')')-s.count('}')
        if s.rstrip().endswith(';') and depth<=0: break
        i+=1
        if i-n>40: txt+='...';break
    # usage count
    crate=f.split('/')[1]
    r=subprocess.run(['grep','-rnw',name,'crates/','--include=*.rs'],cwd=R,capture_output=True,text=True).stdout.strip().split('\n')
    r=[x for x in r if x and not x.startswith(f+':'+str(n)+':')]
    same=[x for x in r if x.startswith(f+':')]
    other=[x for x in r if not x.startswith(f+':')]
    # doc comment above
    j=n-2;doc=[]
    while j>=0 and (lines[j].strip().startswith('///') or lines[j].strip().startswith('#[')):
        doc.insert(0,lines[j].strip());j-=1
    out.append(dict(at=f"{f}:{n}",name=name,vis=vis,def_=txt[:700],doc=' '.join(doc)[:400],uses_same=len(same),uses_other=[x.split(':')[0]+':'+x.split(':')[1] for x in other][:8],n_other=len(other)))
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c06/consts.json','w'),indent=0)
print(len(out))
