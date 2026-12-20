import re,os,json,sys
root='.'
fn=re.compile(r'^\s*(pub(\([^)]*\))?\s+)?(const\s+)?(async\s+)?(unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)')
ty=re.compile(r'^\s*(pub(\([^)]*\))?\s+)?(struct|enum|trait|type)\s+([A-Za-z_][A-Za-z0-9_]*)')
out=[]
for dp,dn,fs in os.walk('crates'):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f)
        lines=open(p).read().split('\n')
        for i,l in enumerate(lines):
            m=fn.match(l)
            if m:
                # body: until matching brace at same indent
                ind=len(l)-len(l.lstrip())
                body=[]
                for j in range(i,min(i+400,len(lines))):
                    body.append(lines[j])
                    if j>i and lines[j].startswith(' '*ind+'}') and len(lines[j])-len(lines[j].lstrip())==ind: break
                    if j==i and l.rstrip().endswith(';'): break
                out.append(dict(k='fn',name=m.group(6),file=p,line=i+1,indent=ind,body='\n'.join(body)))
            m=ty.match(l)
            if m: out.append(dict(k=m.group(3),name=m.group(4),file=p,line=i+1))
json.dump(out,open(sys.argv[1],'w'))
print(len(out))
