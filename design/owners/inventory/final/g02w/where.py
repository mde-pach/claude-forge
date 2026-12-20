import sys
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g02w/locidx.py').read())
for a in sys.argv[1:]:
    fi,_,ln=a.partition(':'); fi=os.path.normpath(fi)
    L=idx.get(fi,[])
    hits=[t for t in L if str(t[0])==ln] if ln else L
    print(a,'=>',hits if hits else ('nearest',locate(a)))
