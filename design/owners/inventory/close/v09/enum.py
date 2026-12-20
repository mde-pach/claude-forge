import re,json,sys,subprocess,os
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
os.chdir(root)
out=subprocess.run(r"grep -rnE '^\s*(pub(\([a-z]+\))? )?(enum|struct) [A-Za-z0-9]+' crates/*/src",shell=True,capture_output=True,text=True).stdout
# error types = named *Error or derive Error nearby
res=[]
for line in out.splitlines():
    f,ln,txt=line.split(':',2); ln=int(ln)
    m=re.search(r'(enum|struct) ([A-Za-z0-9]+)',txt); kind,name=m.groups()
    src=open(f).read().splitlines()
    pre='\n'.join(src[max(0,ln-6):ln-1])
    is_err = name.endswith('Error') or re.search(r'derive\([^)]*\bError\b',pre) or name=='Issues'
    if not is_err: continue
    if kind=='struct':
        res.append((f,ln,name,None)); continue
    depth=0; i=ln-1
    started=False
    while i<len(src):
        s=src[i]
        if i>ln-1 and depth==1:
            mm=re.match(r'\s*([A-Z][A-Za-z0-9]*)\s*[({,]?',s)
            if mm and not s.strip().startswith('//') and not s.strip().startswith('#'): res.append((f,i+1,name,mm.group(1)))
        depth+=s.count('{')-s.count('}')
        if '{' in s: started=True
        if started and depth==0: break
        i+=1
for r in res: print(json.dumps(r))
