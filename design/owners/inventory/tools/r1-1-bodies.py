import re,sys,os,hashlib,collections
root=sys.argv[1]
fns=[]
for dp,_,fs in os.walk(root):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f)
        if '/tests/' not in p and 'forge-tests/src' not in p: continue
        t=open(p).read()
        for m in re.finditer(r'\n(\s*)(pub(\([a-z]+\))?\s+)?fn\s+(\w+)[^{;]*\{',t):
            i=m.end(); d=1
            while d and i<len(t):
                c=t[i]; d+= c=='{'; d-= c=='}'; i+=1
            body=t[m.end():i-1]
            norm=re.sub(r'//[^\n]*','',body); norm=re.sub(r'\s+','',norm)
            if len(norm)<60: continue
            fns.append((p.replace(root,''),t[:m.start()].count('\n')+2,m.group(4),norm))
by=collections.defaultdict(list)
for f in fns: by[hashlib.md5(f[3].encode()).hexdigest()].append(f)
for k,v in by.items():
    if len(v)>1: print([ (a,b,c) for a,b,c,_ in v])
