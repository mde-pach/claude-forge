import sys,re
def body(path,line):
    L=open(path).read().split('\n')
    i=int(line)-1
    # include preceding attrs/doc
    j=i
    while j>0 and (L[j-1].strip().startswith('#[') or L[j-1].strip().startswith('///')): j-=1
    out=[];depth=0;started=False
    for k in range(j,len(L)):
        out.append(L[k])
        if k>=i:
            depth+=L[k].count('{')-L[k].count('}')
            if '{' in L[k]: started=True
            if (started and depth<=0) or (not started and L[k].rstrip().endswith(';')): break
        if len(out)>70: out.append('...');break
    return '\n'.join(out)
for a in sys.argv[1:]:
    p,l=a.rsplit(':',1); print(f'=== {a}'); print(body(p,l))
