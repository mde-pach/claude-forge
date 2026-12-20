import re,sys,os,collections,difflib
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
            lines=[re.sub(r'\s+','',l) for l in re.sub(r'//[^\n]*','',body).split('\n')]
            lines=[l for l in lines if l and l not in ('}','{','});',')','})')]
            if len(lines)<6: continue
            fns.append((p.replace(root,''),t[:m.start()].count('\n')+2,m.group(4),lines))
out=[]
for i in range(len(fns)):
    for j in range(i+1,len(fns)):
        a,b=fns[i][3],fns[j][3]
        if abs(len(a)-len(b))>max(len(a),len(b))*0.3: continue
        r=difflib.SequenceMatcher(None,a,b,autojunk=False).ratio()
        if r>=0.8: out.append((round(r,2),fns[i][:3],fns[j][:3]))
for o in sorted(out,reverse=True): print(o)
