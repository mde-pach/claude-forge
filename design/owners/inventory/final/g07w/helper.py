import sys,os
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g07w/gather.py').read().split("# p1 findings")[0])
def look(at):
    p=place(at); 
    return p, (canon.get(p[1].strip()) if p and isinstance(p[1],str) else None)
