import json,re,os,sys
root='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/crates'
src={}
for c in os.listdir(root):
    for dp,dn,fn in os.walk(root+'/'+c):
        for f in fn:
            if f.endswith('.rs'): src[os.path.join(dp,f)[len(root)-6:]]=(c,open(os.path.join(dp,f),errors='ignore').read())
items=[json.loads(l) for l in open('c08-api.items.jsonl')]
sus=[l.split()[0] for l in open('c08v_grep.txt').read().split('unused with')[1].splitlines()[1:]]
for it in items:
    path=it['item'].split(' (')[0]
    if path not in sus: continue
    parts=path.split('::'); cr=parts[0]; crate=cr.replace('_','-'); name=parts[-1]
    hits=[]
    for p,(c,t) in src.items():
        if c==crate: continue
        # use statements
        for m in re.finditer(r'\buse\s+'+cr+r'\b[^;]*;',t,re.S):
            if re.search(r'\b'+re.escape(name)+r'\b',m.group(0)): hits.append(p+' use')
        for m in re.finditer(r'\b'+cr+r'::[\w:]*\b'+re.escape(name)+r'\b',t):
            hits.append(p+' path:'+m.group(0))
        # module alias usage: parent module imported, then parent::name
        if len(parts)>2:
            parent=parts[-2]
            if re.search(r'\buse\s+'+cr+r'\b[^;]*\b'+parent+r'\b[^;]*;',t,re.S) and re.search(r'\b'+parent+r'::'+re.escape(name)+r'\b',t):
                hits.append(p+' via '+parent)
    if hits: print(path,it['verdict'],sorted(set(hits))[:4])
