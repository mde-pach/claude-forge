import os,re,json,collections,subprocess
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'; os.chdir(R)
items=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/items.json'))
used=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/used.json'))
# word index of files per crate (excluding own lib)
files={}
for root,ds,fs in os.walk('crates'):
    for f in fs:
        if f.endswith('.rs'): files[os.path.join(root,f)]=set(re.findall(r'\b\w+\b',open(os.path.join(root,f)).read()))
sus=[]
for it in items:
    if used[str(it['id'])]: continue
    c=it['crate']
    hits=[f for f,w in files.items() if it['name'] in w and not (f.startswith(f'crates/{c}/src/') and '/bin/' not in f)]
    if hits: sus.append((it['crate'],'::'.join(it['mod']+[it['name']]),it['kind'],hits[:4],len(hits)))
print(len(sus))
for s in sus: print(s)
print('=====REFINED')
deps={}
for c in os.listdir('crates'):
    t=open(f'crates/{c}/Cargo.toml').read()
    deps[c]=set(re.findall(r'^(forge-[a-z]+)\s*[=.]',t,re.M))|{c}
for s in sus:
    c=s[0]; it_name=s[1].split('::')[-1]
    real=[]
    for f,w in files.items():
        oc=f.split('/')[1]
        if c not in deps[oc]: continue
        if f.startswith(f'crates/{c}/src/') and '/bin/' not in f: continue
        if it_name in w and c.replace('-','_') in w: real.append(f)
    if real: print(s[0],s[1],s[2],real)
