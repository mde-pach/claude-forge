import re,os,json,collections
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
byfile=collections.defaultdict(set); anyname=collections.defaultdict(set)
for it in items:
    path=it['item'].split(' (')[0]; parts=path.split('::')
    m=re.match(r'(\S+?):(\d+) ',it['evidence'])
    if m: byfile[m.group(1)].add(parts[-1])
    anyname[parts[0]].add(parts[-1])
rx=re.compile(r'^pub (?:async |const |unsafe )*(?:fn|struct|enum|trait|type|const|static|mod)\s+([A-Za-z_]\w*)')
for c in sorted(os.listdir(root+'/crates')):
    if c=='forge-cli': continue
    cr=c.replace('-','_')
    for dp,dn,fn in os.walk(root+'/crates/'+c+'/src'):
        for f in fn:
            if not f.endswith('.rs'): continue
            p=os.path.join(dp,f); rel=p[len(root)+1:]
            intest=False
            for i,l in enumerate(open(p),1):
                if l.startswith('#[cfg(test)]'): intest=True
                if intest: continue
                m=rx.match(l)
                if m and m.group(1) not in byfile[rel]:
                    # find in root reexport items
                    ok=any(it['item'].startswith(f"{cr}::{m.group(1)} ") for it in items) or any(it['item'].split(' (')[0].endswith('::'+m.group(1)) and it['evidence'].startswith(f'crates/{c}/src/lib.rs') for it in items)
                    if not ok: print(f"{rel}:{i}: {l.strip()[:100]}")
