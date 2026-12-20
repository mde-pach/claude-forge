import re,os,json,sys,collections
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
items=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c08-api.items.jsonl')]
have=collections.defaultdict(set)
for it in items:
    path=it['item'].split(' (')[0]
    parts=path.split('::')
    have[parts[0]].add(parts[-1])
    ev=it['evidence']
rx=re.compile(r'^pub (?:async |const |unsafe )*(fn|struct|enum|trait|type|const|static|mod)\s+([A-Za-z_][A-Za-z0-9_]*)')
miss=[]
for c in sorted(os.listdir(root+'/crates')):
    src=root+'/crates/'+c+'/src'
    cr=c.replace('-','_')
    if c=='forge-cli': continue
    for dp,dn,fn in os.walk(src):
        for f in fn:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f)
            intest=False
            for i,l in enumerate(open(p),1):
                if '#[cfg(test)]' in l: intest=True
                if intest: continue
                m=rx.match(l)
                if m and m.group(2) not in have[cr]:
                    miss.append(f"{p[len(root)+1:]}:{i}: {l.strip()[:100]}")
print(len(miss)); print('\n'.join(miss))
