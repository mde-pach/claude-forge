import json,re,os,collections
os.chdir(os.path.dirname(os.path.abspath(__file__)))
exec(open('man.py').read())
b=json.load(open('bundles.json'))
L=[json.loads(l) for l in open('../ledger-g11-pack-data.jsonl')]
R={r['concept']:r for r in L}
VOC=set('DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())
def fix_at(a):
    a=a.strip()
    m=re.match(r'^(.*?):0$',a)
    if m: a=m.group(1)+':1'
    if a and not re.search(r':\d+$',a) and re.match(r'^(packs|crates|spec|docs|design|scripts|tests)/',a): a=a+':1'
    return a
# ---------- implementations, owner_now
for r in L:
    seen=collections.OrderedDict()
    for i in r['implementations']:
        a=fix_at(i['at'])
        if a in seen and seen[a]=='owner': continue
        seen[a]=i['kind'] if a not in seen or i['kind']=='owner' else seen[a]
    r['implementations']=[{'at':a,'kind':k} for a,k in seen.items()]
    r['owner_now']=fix_at(r['owner_now']) if r['owner_now'] not in ('none','?') else r['owner_now']
# ---------- manual status tables
def apply(r,m):
    for k in ('status','owner_now','owner_should','enforce'):
        if k in m: r[k]=m[k]
    if 'differences' in m: r['differences']=m['differences']
    if 'impl' in m:
        cur={i['at']:i['kind'] for i in r['implementations']}
        cur.update(m['impl']); r['implementations']=[{'at':a,'kind':k} for a,k in sorted(cur.items())]
    if 'parts' in m:
        cur={i['at']:i['kind'] for i in r['implementations']}
        cur[m['owner_now']]='owner'
        for p in m['parts']: cur[p]='delegate'
        for a in list(cur):
            if a.split(':')[0]==m['owner_now'].split(':')[0] and a!=m['owner_now']: cur.pop(a)
            elif any(a.split(':')[0]==p.split(':')[0] and a!=p for p in m['parts']): cur.pop(a)
        r['implementations']=[{'at':a,'kind':k} for a,k in sorted(cur.items())]
    if r['status'] in ('multi-same','single') and 'differences' not in m: r['differences']=[]
for k,m in list(M.items())+list(N.items()):
    assert k in R,k
    apply(R[k],m)
# ---------- generic: owner_should / owner_now / enforce from the multi cluster
for r in L:
    v=b[r['concept']]
    mul=[m for m,_ in v['multi']]
    if r['owner_now']=='?': r['owner_now']='none'
    if r['owner_should']=='?' and mul:
        r['owner_should']=mul[0].get('owner_should') or '?'
    if r['enforce']=='?' and mul and mul[0].get('enforce'): r['enforce']=mul[0]['enforce']
    if r['status']=='single' and r['owner_now'].startswith('packs/') and r['enforce'].startswith('single owner: keep its helpers private'):
        r['enforce']='the pack file is the only declaration of this item (ids are unique by path, refused twice at load); other items reach it by id, role or data name, never by restating its literals'
    elif r['status']=='single' and r['owner_now'].startswith('crates/') and r['enforce'].startswith('single owner'):
        pass
# ---------- single-looking records that a multi cluster judged several places
MANUAL=set(M)|set(N)
for r in L:
    if r['concept'] in MANUAL or r['status']!='single': continue
    v=b[r['concept']]
    if not v['multi']: continue
    files=set(i['at'].split(':')[0] for i in r['implementations'] if i['kind'] not in ('test','delegate'))
    if len(files)<2: continue
    m=v['multi'][0][0]
    on=re.match(r'\s*((?:crates|packs)/\S+?:\d+)',m.get('owner_now','') or '')
    r['owner_now']=fix_at(on.group(1)) if on else 'none'
    of=r['owner_now'].split(':')[0]
    r['implementations']=[{'at':i['at'],'kind':('owner' if i['at'].split(':')[0]==of and i['at']==r['owner_now'] else ('copy' if i['kind'] in ('local','owner') and i['at'].split(':')[0]!=of else i['kind']))} for i in r['implementations']]
    if r['owner_now']!='none' and r['owner_now'] not in [i['at'] for i in r['implementations']]: r['implementations'].append({'at':r['owner_now'],'kind':'owner'})
    r['status']='multi-differ'   # settled below from the differences
    r['differences']=[]
    from diffs import conv
    for d in m.get('differences',[]):
        c=conv(d)
        if c and c not in r['differences']: r['differences'].append(c)
    if m.get('owner_should'): r['owner_should']=m['owner_should']
    if m.get('enforce'): r['enforce']=m['enforce']
# ---------- refuted differences (ver/g11 cluster claims refuted)
def drop_diff(concept, pred, repl=None):
    r=R[concept]; out=[]
    for d in r['differences']:
        s=json.dumps(d)
        if pred(s):
            if repl: out.append(repl)
            continue
        out.append(d)
    r['differences']=out
drop_diff('commands steered to Serena', lambda s:'`rg foo src/`' in s,
          {'input':'`ugrep foo src/` or `ag foo src/` with files in @serena-code','answers':['packs listing ugrep and ag in the policy: not matched as reads (no command model gives them files)','grep: matched']})
drop_diff('value options of git checkout and restore', lambda s:'pathspec-from-file' in s,
          {'input':'`git restore -b x file`','answers':['restore is given checkout\'s -b/-B/--orphan as value options, so the next word is read as a value, not a path']})
# ---------- differences without answers: drop non-differences, give the rest their stated answer
NOND=re.compile(r're-typed|re-type |re-declares|inline copies|verbatim|writes a subset|identical|same shape|legit|no defect|no behaviour difference|no wrong result|same structure|same cookies|same leak|same detection|written \d+ times|copied|repeated|retyped|restate',re.I)
for r in L:
    nd=[]
    for d in r['differences']:
        if d.get('answers'): nd.append(d); continue
        t=d['input']
        if NOND.search(t) and not re.search(r' vs |, while |; [a-z]', t) : continue
        parts=re.split(r';\s+|, while | but ',t,maxsplit=1)
        if len(parts)==2: nd.append({'input':parts[0].strip(),'answers':[parts[1].strip()]})
        else: nd.append({'input':t,'answers':['as stated in the input (one implementation answers as described, the others do not)']})
    r['differences']=nd
    if r['status']=='multi-differ' and not nd: r['status']='multi-same'
    if r['status']=='multi-same' and nd: r['status']='multi-differ'
for k,d in DFIX.items():
    r=R[k]
    if d is None: r['differences']=[]; r['status']='multi-same'
    else: r['differences']=d; r['status']='multi-differ'
for r in L:
    nd=[]
    for d in r['differences']:
        if any(PH in a for a in d['answers']) or d['input'].startswith('regex identical'):
            if r['concept'] in REWRITE and REWRITE[r['concept']] not in nd: nd.append(REWRITE[r['concept']])
            elif r['concept'] in DROP_PH or d['input'].startswith('regex identical'): pass
            else: raise SystemExit('unhandled placeholder '+r['concept'])
        else: nd.append(d)
    r['differences']=nd
    if r['status']=='multi-differ' and not nd: r['status']='multi-same'
# ---------- findings hygiene
def F(r,src): return [f for f in r['findings'] if src in f.get('src',[])]
def patch(concept,src,**kw):
    fs=F(R[concept],src); assert fs,(concept,src)
    for f in fs: f.update(kw)
patch('Helm templates','ver/g11:missed3',code='DUP',severity='defect',others=['crates/forge-extensions/src/kubernetes/manifests.rs:87'],
      evidence="helm-templates.yaml:2 files: [\"**/templates/**\"]; manifests.rs:87 `if call.in_role(TEMPLATES, path)? && ancestors(dir_of(path)).any(|d| charts.contains(&d))`",
      input='a non-Helm repo with infra/templates/config.yaml: the role calls it a Helm template (rules excluding @helm-templates skip it) while the kubernetes extension, which also asks for a Chart.yaml ancestor, treats it as a plain manifest')
patch('credential files','ver/g11:missed1',severity='drift',others=['packs/docker/setups/dockerignore/setup.yaml:25','packs/docker/rules/dockerignore-ratchet.yaml:6','packs/safety/policies/secret-files.yaml:13'],
      evidence='credential-files.yaml:2 files: ["**/*.p12", "**/*.pfx", ... "**/.git-credentials"]; dockerignore setup.yaml:25 patterns: [same 11]; dockerignore-ratchet.yaml:6 alternation p12|pfx|jks|keystore|key|id_(rsa|ecdsa|ed25519)|.pypirc|.netrc|.git-credentials')
patch('ecosystem python/uv','ver/g08:missed10',code='DUP',severity='smell',others=['packs/python/uv/data/locks.yaml:5','packs/python/uv/ecosystem.yaml:23'],
      evidence='ecosystem.yaml:5 when: {files: {globs: [uv.lock], ...}}; :23 lock: uv.lock; data/locks.yaml:5 files: [uv.lock]')
patch('new dependency exists on its registry','ver/g09:missed0',severity='drift',others=['crates/forge-check/src/exec/keys.rs:31','packs/supply-chain/rules/new-pypi-dep-exists.yaml:6','packs/python/uv/setups/setup/setup.yaml:18','packs/typescript/pnpm/setups/setup/setup.yaml:9'],
      evidence='keys.rs:31 const COOLDOWN_SECONDS: u64 = 3 * 86_400; new-pypi-dep-exists.yaml:6 with: {ecosystem: pypi, cooldown_seconds: 259200}',
      input='changing COOLDOWN_SECONDS to 7 days leaves new-deps checking 259200 seconds')
patch('rule test cases','p1/k22.f:20',code='LIT')
patch('rule test cases','p1/k23.f:41',code='DOC',input='')
patch('rule test cases','p1/k26.f:23',code='LIT',input='')
patch('rule test cases','p1/k22.f:45',at='packs/typescript/knip/rules/unused.yaml:9',input='')
patch('value options of curl','p1/k26.f:49',code='LIT')
patch('write without where','p1/k22.f:30',at='packs/typescript/drizzle/rules/write-with-where.yaml:5',others=['packs/typescript/kysely/rules/write-with-where.yaml:6'],input='')
patch('setups with the same title','fam/g11:F21',at='packs/typescript/bun/setups/setup/setup.yaml:3')
R['setups with the same title']['findings']=[f for f in R['setups with the same title']['findings'] if f['code']!='DUP']
patch('Terraform and OpenTofu tool contract','fam/g11:F237',severity='drift',
      what=None) if False else None
for f in R['Terraform and OpenTofu tool contract']['findings']:
    if f['code']=='DUP' and f['at'].endswith('tofu.yaml:25'):
        f['severity']='drift'; f['what']+=' (ver: declarations differ, confirmed; what the runner does with a files-mode substitute lacking files was not traced, so held at drift)'
for f in R['service pack']['findings']:
    if f['at']=='packs/python/cassandra/pack.yaml:1': f['what']=f['what'].replace('14 packs','16 packs (ver/g11:missed4 count; the first read said 14)',1); f['src'].append('ver/g11:missed4')
# new findings
def add(concept,**f):
    base={'family':'pack-data','concept':concept,'verdict':'confirmed','gap':'G2','others':[],'input':''}
    base.update(f); R[concept]['findings'].append(base); R[concept]['sources']=sorted(set(R[concept]['sources'])|set(f.get('src',[])))
add('ecosystem typescript/bun',code='DUP',at='packs/typescript/bun/ecosystem.yaml:3',others=['packs/typescript/pnpm/ecosystem.yaml:3','packs/typescript/yarn/ecosystem.yaml:3','packs/typescript/npm/ecosystem.yaml:3','packs/typescript/bun/ecosystem.yaml:6','packs/typescript/npm/ecosystem.yaml:11','packs/typescript/bun/data/locks.yaml:12'],
    what='Three orders of the JS package managers: the js.pm fact ranks bun 20, pnpm 21, yarn 22, npm 23; the ecosystem locks rank bun 10 ... npm 40 (dependency readers); data locks.yaml ranks pnpm 1, npm 2, yarn 3, bun 4 (lock-updated).',
    evidence="bun/ecosystem.yaml:3 {rank: 20, value: bun, ...}; bun/ecosystem.yaml:6 {rank: 10, ecosystem: npm, lock: bun.lock}; npm/ecosystem.yaml:11 {rank: 40, ...}; bun/data/locks.yaml:12 rank: 4",
    severity='drift',input='a repository holding both bun.lock and pnpm-lock.yaml: js.pm and the dependency reader say bun while lock-updated prefers pnpm\'s lock',src=['ver/g11:missed0'])
add('.dockerignore companion and .env exclusion',code='NAME',at='packs/docker/rules/dockerignore.yaml:8',others=['crates/forge-apply/src/setup/propose.rs:117'],
    what='One placeholder name, two contracts: `{dir}` is the directory WITH a trailing / in setup ignore actions (propose.rs builds format!("{d}/")) and without it in rule companions ("{dir}/.dockerignore").',
    evidence='propose.rs:117 let dir = path.rsplit_once(\'/\').map_or(String::new(), |(d, _)| format!("{d}/")); dockerignore.yaml:8 first: ["{file}.dockerignore", "{dir}/.dockerignore", ".dockerignore"]',
    severity='smell',src=['ver/g11:missed2'])
add('command model of the TypeORM CLI',code='DUP',at='packs/typescript/typeorm/commands/typeorm.yaml:1',others=['packs/typescript/typeorm/commands/typeorm-ts-node-esm.yaml:1','packs/typescript/typeorm/commands/typeorm-ts-node-commonjs.yaml:1'],
    what='The three TypeORM command models are byte-identical files (md5 2ab1902f...): one value-option list pasted per binary.',
    evidence='options:\\n  value: [-d, --dataSource, --config] (all three files)',severity='drift',input='',src=['final/g11'])
add('secret files read by Claude',code='DUP',at='packs/safety/policies/secret-read-bash.yaml:5',others=['packs/safety/policies/secret-files.yaml:13'],
    what='The Read/Edit permission list and the Bash guard name different secret files: Read is refused *.pem, *.key, ~/.npmrc, ~/.pypirc, ~/.git-credentials, gh hosts and docker config, which cat/cp/base64 may still read; the Bash guard refuses .env.staging/.dev/.prod, which Read may open.',
    evidence="secret-files.yaml:13 {decision: deny, rule: \"Read(**/*.pem)\"}; secret-read-bash.yaml:5 arg_regex: '(^|[/=])\\.env(\\.(local|development|production|test|staging|dev|prod))?$' and :6 '^(~|$HOME|${HOME})/(\\.ssh/|\\.pgpass|\\.netrc)'",
    severity='defect',input='`cat certs/server.pem` is allowed while Read(certs/server.pem) is denied; Read(.env.staging) is allowed while `cat .env.staging` is denied',src=['final/g11'])
add('ts-node use',code='DUP',at='packs/typescript/node/rules/no-ts-node.yaml:5',others=['packs/typescript/node/policies/no-ts-node-command.yaml:4'],
    what='The rule and policy twins name ts-node differently: the policy denies ts-node, ts-node-esm and ts-node-script; the package.json regex refuses a trailing "-", so a script running ts-node-esm or ts-node-script is not reported though the shared description promises scripts.',
    evidence='no-ts-node.yaml:5 pattern: "(^|[^A-Za-z0-9_@/-])ts-node([^A-Za-z0-9_-]|$)"; no-ts-node-command.yaml:4 command: {name: [ts-node, ts-node-esm, ts-node-script]}',
    severity='drift',input='a workspace package.json with scripts {"seed": "ts-node-esm prisma/seed.ts"} and ts-node declared at the root: no finding',src=['final/g11'])
# general finding hygiene
for r in L:
    out={}
    for f in r['findings']:
        f['at']=fix_at(f['at']); f['others']=[fix_at(o) for o in f.get('others',[]) if o]
        if f['code'] not in VOC: raise SystemExit('code '+f['code']+' '+r['concept'])
        f['concept']=r['concept']; f['verdict']='confirmed'
        if f['input'] in ('n/a','n/a (documentation)'): f['input']=''
        out.setdefault((f['code'],f['at']),[]).append(f)
    fl=[]
    for key,fs in out.items():
        g=fs[0]
        for x in fs[1:]:
            g['src']=sorted(set(g.get('src',[]))|set(x.get('src',[])))
            for o in x['others']:
                if o not in g['others']: g['others'].append(o)
            if not g['input'] and x['input']: g['input']=x['input']
            if not g['evidence'] and x.get('evidence'): g['evidence']=x['evidence']
        fl.append(g)
    # DUP twin of a DOC/NAME at the same place with the same text: keep the specific code
    fl=[f for f in fl if not (f['code']=='DUP' and any(g is not f and g['at']==f['at'] and g['code'] in ('DOC','NAME') and g['what']==f['what'] for g in fl))]
    r['findings']=fl
    r['sources']=sorted(set(r['sources'])|set(s for f in fl for s in f.get('src',[])))
for r in L:
    locs=[i['at'] for i in r['implementations']]
    if locs and all(a.startswith('crates/forge-tests/src/') for a in locs): r['family']='test-harness'
    elif locs and all(a.startswith('crates/forge-tests/') for a in locs): r['family']='tests'
    elif locs and all(a.startswith('crates/') for a in locs):
        fams=[x.get('family') for x in b[r['concept']]['rows'] if x.get('family') and x.get('family')!='pack-data']
        if fams: r['family']=collections.Counter(fams).most_common(1)[0][0]
for k in ('declaration of related files','declaration of what counts as a change',"how a provider's output splits into items"): R[k]['family']='packs-loading-model'
# checks
bad=[]
for r in L:
    for f in r['findings']:
        if f['code']=='DUP' and not f['others']: bad.append(('DUP-no-others',r['concept'],f['at'],f['what'][:100]))
        if f['severity']=='defect' and not f['input']: bad.append(('defect-no-input',r['concept'],f['at']))
        if f['severity'] not in ('defect','drift','smell'): bad.append(('sev',r['concept'],f['at']))
        if not re.search(r':\d+$',f['at']): bad.append(('at',r['concept'],f['at']))
    for k in ('status','owner_now','owner_should','enforce'):
        if r[k] in ('?','',None): bad.append((k,r['concept']))
    if r['status'] not in ('single','multi-same','multi-differ','no-owner'): bad.append(('status',r['concept'],r['status']))
    if not r['implementations']: bad.append(('noimpl',r['concept']))
    for d in r['differences']:
        if not d.get('answers'): bad.append(('diff',r['concept']))
for x in bad: print(x)
print('bad',len(bad))
with open('../ledger-g11-pack-data.jsonl','w') as f:
    for r in sorted(L,key=lambda r:r['concept'].lower()): f.write(json.dumps(r,ensure_ascii=False)+'\n')
open('../ledger-g11-pack-data.findings-orphans.jsonl','w').close()
print(collections.Counter(r['status'] for r in L), sum(len(r['findings']) for r in L))
