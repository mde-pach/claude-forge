import sys,json,glob
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_dsl import *
from _f4_set import PLACE
OUT='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/f4-enforce.jsonl'
dec={}
for f in sorted(glob.glob(D+'dec*.txt')): dec.update(parse_dec(f))
ops=[]
for k,c in enumerate(order):
    r=byc[c]; ms=dec[k]
    o,parts,probs,checks,d=expand(r,ms)
    assert not probs,(k,c,probs)
    old=enf(r) or ''
    text=' '.join(parts)
    if old and not PLACE.match(old) and old.strip() not in ('None','?','-'):
        text+=f' Design kept from the ledger: {old}'
    ev=[]
    for i in r['implementations'][:4]:
        p,n,t=site(i['at'])
        if t is not None: ev.append(f'{p}:{n} ({i["kind"]}) "{t.strip()[:110]}"')
    vc='; '.join(f'regex {rx} matches {n} line(s) outside the allowed path today' for _,rx,n in checks)
    why=f'Previous enforce "{old[:120]}" names no machine-checkable mechanism (f4 recompute: no clippy/scripts/ci/visibility/loader/schema/enumerating-test named, or a placeholder). Sites read: '+' | '.join(ev)+('. Verified by running the regex over the worktree: '+vc if vc else '')+'.'
    ops.append({'op':'set','concept':c,'fields':{'enforce':text},'why':why})
with open(OUT,'w') as f:
    for o in ops: f.write(json.dumps(o,ensure_ascii=False)+'\n')
print(len(ops))
