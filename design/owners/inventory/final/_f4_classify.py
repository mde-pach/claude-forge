import json,re,sys
recs=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
MECH=re.compile(r"clippy|disallowed[-_](methods|types)|scripts/ci|architecture\.py|pub\(crate\)|only (it|the owner|\w+) (can )?(construct|make|build)|private (constructor|field)|refus\w* (at|on|by the) load|loader|schema|deny_unknown|test (that )?enumerat|enumerates|#\[non_exhaustive\]|newtype",re.I)
def enf(r):
    e=r.get('enforce'); return e if isinstance(e,str) else json.dumps(e)
m=[r for r in recs if r['status'] in('multi-same','multi-differ','no-owner')]
bad=[r for r in m if not MECH.search(enf(r) or '')]
if __name__=='__main__':
    print(len(m),len(bad))
    crit=set(l.split('\t')[0] for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/critic2/_c2_multi_nomech.txt'))
    names=set(r['concept'] for r in bad)
    print('crit not in bad',len(crit-names), list(crit-names)[:20])
    print('crit not in ledger', len(crit-set(r['concept'] for r in m)))
