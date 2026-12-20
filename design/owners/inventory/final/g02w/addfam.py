exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g02w/locidx.py').read())
raw=json.load(open('final/g02w/raw.json'))
vers={}
for f in sorted(glob.glob('ver/g*.json')):
    g=os.path.basename(f).split('-')[0]
    d=json.load(open(f))
    for i,v in enumerate(d['verdicts']):
        m=re.match(r'^(M|F)(\d+)\b',v['claim']) or re.match(r'^(finding|multi)\s*[\[#]\s*(\d+)',v['claim'])
        if m:
            k={'finding':'F','multi':'M'}.get(m.group(1),m.group(1))
            vers.setdefault('fam/%s:%s%s'%(g,k,m.group(2)),[]).append(dict(v,_src='ver/%s:%d'%(g,i)))
n=0; away=[]
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f).split('-')[0]
    d=json.load(open(f))
    for i,x in enumerate(d.get('findings',[])):
        if CG(x.get('concept')): continue
        loc=locate(x.get('at',''))
        src='fam/%s:F%d'%(g,i)
        if loc and loc[0][1]=='g02':
            x=dict(x,_src=src,_kind='findings',_ver=vers.get(src,[]),_byloc=True)
            raw[loc[0][0]]['fam'].append(x); n+=1
        elif g=='g02':
            away.append((src,loc[0] if loc else None,x.get('at'),x.get('code'),x.get('what','')[:150],[v['verdict'] for v in vers.get(src,[])]))
json.dump(raw,open('final/g02w/raw.json','w'),indent=0)
json.dump(away,open('final/g02w/away.json','w'),indent=0)
print(n,len(away))
for a in away: print(a)
