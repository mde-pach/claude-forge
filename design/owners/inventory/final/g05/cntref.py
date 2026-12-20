exec(open('gather.py').read().split("# p1 findings")[0])
n=[]
for f in sorted(glob.glob('ver/g*.json')):
    g=os.path.basename(f)[:3]; v=json.load(open(f))
    ref=set()
    for x in v['verdicts']:
        m=re.match(r'\s*([A-Za-z]+)(\d+)',x['claim'])
        if m and x['verdict']=='refuted' and m.group(1).upper().startswith('F'): ref.add(int(m.group(2)))
    d=json.load(open(glob.glob('fam/%s*.json'%g)[0]))
    for i in ref:
        if i>=len(d['findings']): continue
        x=d['findings'][i]
        c=cn(x.get('concept'))
        if not c and not (x.get('concept') and known(x.get('concept'))):
            p=place(x.get('at','')); c=cn(p[1]) if p else None
        if c: n.append((g,i,c,x['code'],x['at']))
for f in sorted(glob.glob('conv/fresh-r*.json')):
    for i,x in enumerate(json.load(open(f))['fresh']):
        if x.get('verdict')=='refuted' and cn(x.get('concept')): n.append((f,i,cn(x['concept'])))
for x in n: print(x)
print(len(n))
