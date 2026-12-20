import sys,collections
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
sites=collections.OrderedDict()
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/gaps/err-03.txt'):
    f,n,_=l.split(':',2); sites.setdefault(f,[]).append(int(n))
pat=sys.argv[1]; B=int(sys.argv[2]) if len(sys.argv)>2 else 8
for f,ns in sites.items():
    if pat not in f: continue
    L=open(R+f).read().split('\n')
    rs=[]
    for n in sorted(ns):
        a,b=max(1,n-B),min(len(L),n+4)
        if rs and a<=rs[-1][1]+1: rs[-1][1]=b
        else: rs.append([a,b])
    print('=====',f,ns)
    for a,b in rs:
        for i in range(a,b+1): print(('>' if i in ns else ' ')+str(i)+' '+L[i-1])
        print('  --')
