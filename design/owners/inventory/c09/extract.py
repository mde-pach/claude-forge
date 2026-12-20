import re,os,json,sys,glob
root=sys.argv[1]
out=[]
for f in sorted(glob.glob(root+'/crates/*/src/**/*.rs',recursive=True)):
    lines=open(f).read().split('\n')
    rel=os.path.relpath(f,root)
    for i,l in enumerate(lines):
        if 'thiserror::Error' in l and 'derive' in l:
            j=i+1
            while not re.match(r'\s*(pub(\([a-z]+\))? )?(enum|struct) ',lines[j]): j+=1
            m=re.match(r'\s*(pub(\([a-z]+\))? )?(enum|struct) (\w+)',lines[j]); name=m.group(4); kind=m.group(3)
            # collect body
            body=[];k=j;depth=0;started=False
            while True:
                s=lines[k]; body.append((k+1,s))
                depth+=s.count('{')-s.count('}')
                if '{' in s: started=True
                if (started and depth<=0) or (not started and s.rstrip().endswith(';')): break
                k+=1
            # type-level error attr
            attrs=[lines[x] for x in range(i,j)]
            out.append(dict(file=rel,line=j+1,name=name,kind=kind,vis=(m.group(1) or '').strip(),attrs=attrs,body=body))
json.dump(out,open(sys.argv[2],'w'),indent=0)
for o in out: print(o['file'],o['line'],o['kind'],o['name'],o['vis'])
print(len(out))
