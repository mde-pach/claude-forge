import json,re,subprocess,glob,os
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
L=[json.loads(l) for l in open('../ledger-g12-spec-docs.jsonl')]
SPECT={}
for f in sorted(glob.glob(R+'spec/*.md')):
    cur=None
    for l in open(f):
        m=re.match(r'\s*-\s+\*\*(\d\d\.\d+)\*\*\s*(.*)',l)
        if m: cur=m.group(1); SPECT[cur]=m.group(2); continue
        if cur and l.startswith('  ') and l.strip(): SPECT[cur]+=' '+l.strip()
        else: cur=None
def grep(s):
    try: o=subprocess.run(['git','-C',R,'grep','-n','-F',s,'--','crates/*/src/*','crates/*/src/**'],capture_output=True,text=True).stdout
    except Exception: return []
    return [x for x in o.split('\n') if x][:4]
for r in L:
    if r['owner_now']!='none' or not r.get('spec_items'): continue
    print('##',r['concept'])
    for s in r['spec_items']:
        t=SPECT.get(s['item'],'')
        print('  ',s['item'],t[:300])
        lits=set(re.findall(r'`([^`]{4,60})`',t))
        for li in list(lits)[:5]:
            for h in grep(li): print('     [%s]'%li,h[:170])
    for i in r['implementations']: print('   I',i['at'],i['kind'])
