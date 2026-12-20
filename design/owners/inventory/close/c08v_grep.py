import json,re,os,collections
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/crates'
files=collections.defaultdict(str)
for c in os.listdir(root):
    for dp,dn,fn in os.walk(root+'/'+c):
        if '/target' in dp: continue
        for f in fn:
            if f.endswith('.rs'): files[c]+=open(os.path.join(dp,f),errors='ignore').read()+'\n'
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
res=[]
for it in items:
    path=it['item'].split(' (')[0]; parts=path.split('::'); crate=parts[0].replace('_','-'); name=parts[-1]
    rx=re.compile(r'\b'+re.escape(name)+r'\b')
    others=[c for c in files if c!=crate and rx.search(files[c])]
    # also check path-qualified mention
    rxp=re.compile(re.escape(parts[0])+r'::')
    withcrate=[c for c in others if rxp.search(files[c])]
    res.append((it['item'],it['verdict'],others,withcrate))
bad_used=[r for r in res if r[1] in('used',) and not r[3]]
sus_unused=[r for r in res if r[1] in('unused','unused-reexport','own-tests-only') and r[3]]
print('used with no name hit in crate-importing crate:',len(bad_used))
for r in bad_used: print(' ',r[0],r[2])
print('unused with name hit in crate-importing crate:',len(sus_unused))
for r in sus_unused: print(' ',r[0],r[1],r[3])
