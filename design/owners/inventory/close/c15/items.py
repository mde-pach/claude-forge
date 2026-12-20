import re,os,json,sys
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
out=[]
for d,_,fs in os.walk(R+'/crates/forge-packs/src'):
  for f in sorted(fs):
    if not f.endswith('.rs'): continue
    p=os.path.join(d,f); rel=os.path.relpath(p,R)
    impl=None; depth=0; impl_depth=None
    for i,l in enumerate(open(p),1):
      s=l.strip()
      m=re.match(r'^(pub(\([^)]*\))?\s+)?impl(<[^>]*>)?\s+(?:([\w:<>, ]+?)\s+for\s+)?([\w:]+)',s)
      if m and not s.startswith('//'):
        impl=m.group(5) + ((' as '+m.group(4).strip()) if m.group(4) else '')
        impl_depth=depth
      m=re.match(r'^(pub(\([^)]*\))?\s+)?(const\s+)?(async\s+)?(unsafe\s+)?fn\s+(\w+)',s)
      if m:
        name=m.group(6); lab=(impl.split(' as ')[0]+'::'+name) if impl and depth>impl_depth else name
        out.append({'file':rel,'line':i,'label':lab,'k':'fn'})
      m=re.match(r'^(pub(\([^)]*\))?\s+)?(struct|enum|trait|type|union)\s+(\w+)',s)
      if m: out.append({'file':rel,'line':i,'label':m.group(4),'k':m.group(3)})
      depth+=l.count('{')-l.count('}')
      if impl and depth<=impl_depth and '}' in l: impl=None
for o in out: print(json.dumps(o))
