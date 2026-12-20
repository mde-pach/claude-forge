import json,re,collections,os,sys
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/'
recs=[json.loads(l) for l in open(D+'ledger.jsonl')]
old=json.load(open(D+'stats.before-fix.json')) if os.path.exists(D+'stats.before-fix.json') else json.load(open(D+'stats.json'))
canon=[l.rstrip('\n').split('\t') for l in open(D+'canon.tsv')]
acct=json.load(open(D+'accounting.json'))
MECH=re.compile(r"clippy|disallowed[-_](methods|types)|scripts/ci|architecture\.py|pub\(crate\)|only (it|the owner|\w+) (can )?(construct|make|build)|private (constructor|field)|refus\w* (at|on|by the) load|loader|schema|deny_unknown|test (that )?enumerat|enumerates|#\[non_exhaustive\]|newtype",re.I)
TESTM=re.compile(r"\bs\d\d_\d+|#\[test\]|\bunit test\b|forge-tests|tests?/[\w/.-]+\.rs|\bvisibility\b|\bspec lint\b|\bcriterion\b|pack test case|\btest case\b",re.I)
def enf(r):
    e=r.get('enforce'); return e if isinstance(e,str) else json.dumps(e)
def placeholder(e): return (not e) or e.strip() in ('?','-','none','None','null','') or e.strip().lower().startswith('none')
MULTI=('multi-same','multi-differ','no-owner')
names={r['concept'] for r in recs}
canon_c=collections.Counter(); 
for row in canon: canon_c[row[1]]+=0
cset={row[1] for row in canon}
F=[(r,x) for r in recs for x in r['findings']]
st={}
st['concepts']=len(recs)
st['canonical_concepts']=len(cset)
st['canonical_with_exactly_one_record']=sum(1 for c in cset if c in names)
st['canonical_without_record']=sorted(cset-names)
st['records_not_in_canon']=sorted(names-cset)
st['by_status']=dict(collections.Counter(r['status'] for r in recs))
fam=collections.defaultdict(lambda:{'concepts':0,'findings':0,'defects':0,'by_status':collections.Counter()})
for r in recs:
    f=fam[r['family']]; f['concepts']+=1; f['findings']+=len(r['findings']); f['defects']+=sum(1 for x in r['findings'] if x.get('severity')=='defect'); f['by_status'][r['status']]+=1
st['by_family']={k:dict(v,by_status=dict(v['by_status'])) for k,v in sorted(fam.items())}
st['implementations_by_kind']=dict(collections.Counter(i['kind'] for r in recs for i in r['implementations']))
st['findings']=len(F)
st['findings_by_severity']=dict(collections.Counter(x.get('severity') for r,x in F))
st['findings_by_code']=dict(collections.Counter(x.get('code') for r,x in F).most_common())
cs=collections.defaultdict(collections.Counter)
for r,x in F: cs[x.get('code')][x.get('severity')]+=1
st['findings_by_code_and_severity']={k:dict(v) for k,v in sorted(cs.items(),key=lambda kv:-sum(kv[1].values()))}
st['defects']=sum(1 for r,x in F if x.get('severity')=='defect')
st['concepts_with_a_defect']=sum(1 for r in recs if any(x.get('severity')=='defect' for x in r['findings']))
st['concepts_with_findings']=sum(1 for r in recs if r['findings'])
none=[r['concept'] for r in recs if placeholder(enf(r))]
nomech=[r['concept'] for r in recs if not placeholder(enf(r)) and not MECH.search(enf(r)) and not TESTM.search(enf(r))]
st['concepts_with_no_enforcement']={'enforce_none':len(none),'enforce_none_list':none,
  'enforce_names_no_mechanism (no clippy/CI script/visibility/load refusal/schema/test named)':len(nomech),'enforce_names_no_mechanism_list':nomech,
  'multi_or_no_owner_without_concrete_enforce':sum(1 for r in recs if r['status'] in MULTI and (placeholder(enf(r)) or not (MECH.search(enf(r)) or TESTM.search(enf(r))))),
  'not_single_today (multi-same + multi-differ + no-owner: nothing keeps one owner now)':sum(1 for r in recs if r['status'] in MULTI)}
st['source_findings_accounting']=dict(collections.Counter(v[0] for v in acct.values()))
st['source_findings_total']=len(acct)
st['unaccounted_before_assembly']=old.get('unaccounted_before_assembly')
st['unaccounted_after_assembly']=sum(1 for v in acct.values() if v[0]=='UNACCOUNTED')
st['generated_from']='ledger.jsonl after patches f1-refuted, f2-split-a, f2-split-b, f3-single, f4-enforce with ver-0/ver-1 verdicts (patches/apply.log)'
if not os.path.exists(D+'stats.before-fix.json'):
    import shutil; shutil.copy(D+'stats.json',D+'stats.before-fix.json')
json.dump(st,open(D+'stats.json','w'),indent=1,ensure_ascii=False)
for k,v in st.items():
    if isinstance(v,(int,str)) or k in('by_status','findings_by_severity','implementations_by_kind','source_findings_accounting'): print(k,v)
print('no-enf',{k:(v if not isinstance(v,list) else len(v)) for k,v in st['concepts_with_no_enforcement'].items()})
print('canon w/o record',len(st['canonical_without_record']),'records not in canon',len(st['records_not_in_canon']))
