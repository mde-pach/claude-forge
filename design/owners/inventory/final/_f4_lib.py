import json,re,os,sys
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_classify import recs,m,bad,enf,MECH
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
_cache={}
def lines(path):
    if path not in _cache:
        try: _cache[path]=open(os.path.join(REPO,path),encoding='utf-8',errors='replace').read().splitlines()
        except Exception: _cache[path]=None
    return _cache[path]
def site(at):
    m_=re.match(r'^([^:]+)(?::(\d+))?',at)
    p=m_.group(1); n=int(m_.group(2)) if m_.group(2) else 0
    L=lines(p)
    if L is None: return p,n,None
    if n<=0 or n>len(L): return p,n,(L[0] if L else '')
    return p,n,L[n-1]
