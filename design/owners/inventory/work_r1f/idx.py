import json,glob,re,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
items=[]
def add(src,concept,text):
    items.append((src,concept,text))
for f in sorted(glob.glob(B+'fam/g*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:3]
    for c in d.get('concepts',[]): add(g+':concept',c['concept'],json.dumps(c))
    for c in d.get('multi',[]): add(g+':multi',c['concept'],json.dumps(c))
    for c in d.get('findings',[]): add(g+':find',c.get('concept',''),json.dumps(c))
for f in sorted(glob.glob(B+'ver/g*.json')):
    d=json.load(open(f)); g='v'+f.split('/')[-1][1:3]
    for c in d.get('verdicts',[]): add(g+':verd',c.get('claim','')[:80],json.dumps(c))
    for c in d.get('missed',[]): add(g+':missed',(c if isinstance(c,str) else json.dumps(c))[:80],json.dumps(c))
for f in sorted(glob.glob(B+'ver/g08/*')):
    try: d=json.load(open(f))
    except: continue
    add('v08x:'+f.split('/')[-1],'',json.dumps(d))
for f in sorted(glob.glob(B+'conv/fresh-*.json')):
    if f.endswith('fresh-r1.json'): continue
    d=json.load(open(f))
    for c in d['fresh']: add('fresh0',c['concept'],json.dumps(c))
ref=re.compile(r'((?:crates|packs|tests|spec|docs|scripts|design|xtask|\.github)[\w/.\-]*?\.(?:rs|yaml|yml|md|toml|sh|py))(?::(\d+))?')
idx=[]
for s,c,t in items:
    refs=[(m.group(1),int(m.group(2)) if m.group(2) else None) for m in ref.finditer(t)]
    idx.append((s,c,t,refs))
json.dump(idx,open(B+'work_r1f/idx.json','w'))
print(len(idx))
