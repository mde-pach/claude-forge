import re,os,json
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
locs=set()
for it in items:
    m=re.match(r'(\S+?):(\d+) ',it['evidence'])
    if m: locs.add((m.group(1),int(m.group(2))))
rx=re.compile(r'^pub (?:async |const |unsafe )*(fn|struct|enum|trait|type|const|static|mod|use)\b')
for c in sorted(os.listdir(root+'/crates')):
    if c=='forge-cli': continue
    for dp,dn,fn in os.walk(root+'/crates/'+c+'/src'):
        for f in fn:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f); rel=p[len(root)+1:]
            intest=False
            for i,l in enumerate(open(p),1):
                if l.startswith('#[cfg(test)]'): intest=True
                if intest: continue
                if rx.match(l) and (rel,i) not in locs:
                    print(f"{rel}:{i}: {l.strip()[:110]}")
