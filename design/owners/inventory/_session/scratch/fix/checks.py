import json,re,collections,sys
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/'
LED=sys.argv[1] if len(sys.argv)>1 else D+'ledger.jsonl'
CAN=sys.argv[2] if len(sys.argv)>2 else D+'canon.tsv'
exec(open('/private/tmp/claude-503/-Users-maximedepachtere-project-claude-forge/dfa494d4-3804-4235-87bc-076a6556cae9/scratchpad/fix/stats.py').read().split("names={r")[0].replace("open(D+'ledger.jsonl')","open(LED)").replace("open(D+'canon.tsv')","open(CAN)"))
BROAD=re.compile(r"\bCI\b|private|pub fn|pub\(|visib|lint|rustdoc|refus|\bload|schema|\btest|clippy|grep|deny|#!?\[|architecture\.py|scripts/",re.I)
M=[r for r in recs if r['status'] in MULTI]
strict=[r for r in M if placeholder(enf(r)) or not MECH.search(enf(r))]
broad=[r for r in M if placeholder(enf(r)) or not (MECH.search(enf(r)) or TESTM.search(enf(r)) or BROAD.search(enf(r)))]
ph=[r['concept'] for r in M if placeholder(enf(r)) or len(enf(r).strip())<3]
print('C2 multi/no-owner',len(M),'| no mechanism (f4 MECH regex)',len(strict),'| no mechanism (broad: +test/CI/visibility/lint/load)',len(broad),'| placeholders',ph)
own=collections.defaultdict(set); oc=collections.defaultdict(set); cp=collections.defaultdict(set)
for r in recs:
    for i in r['implementations']:
        if i['kind']=='owner': own[i['at']].add(r['concept'])
        if i['kind'] in('owner','copy'): oc[i['at']].add(r['concept'])
        if i['kind']=='copy': cp[i['at']].add(r['concept'])
multi_own=[a for a,s in own.items() if len(s)>1]
print('C3 sites owner in >1 record',len(multi_own),'| owner/copy in >=2 records',sum(1 for s in oc.values() if len(s)>1),'| owner in one, copy in another',sum(1 for a in own if a in cp and (cp[a]-own[a])))
def file(at): return re.sub(r':\d+.*$','',at)
sm=[r for r in recs if r['status']=='single' and len({file(i['at']) for i in r['implementations'] if i['kind'] in('owner','copy')})>1]
sm_own=[r for r in recs if r['status']=='single' and len({file(i['at']) for i in r['implementations'] if i['kind']=='owner'})>1]
sm_cp=[r for r in recs if r['status']=='single' and any(i['kind']=='copy' for i in r['implementations'])]
print('C4 single with owner/copy sites in >1 file',len(sm),'| single with owners in >1 file',len(sm_own),'| single with any copy',len(sm_cp))
cset=collections.Counter(row[1] for row in canon)
names=collections.Counter(r['concept'] for r in recs)
print('C5 canonical concepts',len(cset),'| with !=1 record',sum(1 for c in cset if names[c]!=1),'| records with no canon row',sum(1 for c in names if c not in cset),'| duplicate record names',sum(1 for v in names.values() if v>1))
print('C6 defects',sum(1 for r in recs for x in r['findings'] if x.get('severity')=='defect'),'| without input',sum(1 for r in recs for x in r['findings'] if x.get('severity')=='defect' and not str(x.get('input') or '').strip()))
print('extra: severities',dict(collections.Counter(x.get('severity') for r in recs for x in r['findings'])),'| multi-* with <2 impl sites',sum(1 for r in recs if r['status'] in('multi-same','multi-differ') and len({i['at'] for i in r['implementations']})<2),'| multi-differ without differences',sum(1 for r in recs if r['status']=='multi-differ' and not r['differences']))
if '-v' in sys.argv:
    json.dump({'multi_own':{a:sorted(own[a]) for a in multi_own},'single_multifile':[r['concept'] for r in sm],'broad':[r['concept'] for r in broad],'single_multi_owner':[r['concept'] for r in sm_own]},open('/private/tmp/claude-503/-Users-maximedepachtere-project-claude-forge/dfa494d4-3804-4235-87bc-076a6556cae9/scratchpad/fix/checks.json','w'),indent=1)
