import json,sys,glob
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
D={}
for f in sorted(glob.glob(B+'conv/r0-*.json')):
    D[f[-6]]=json.load(open(f))['candidates']
for k in sys.argv[1:]:
    a,b=k.split('.'); c=D[a][int(b)]
    print(f"\n##### [{k}] {c['concept']} ({c['severity']})")
    for i in c['implementations']: print('  -',i)
    print('  WHAT:',c['what'])
