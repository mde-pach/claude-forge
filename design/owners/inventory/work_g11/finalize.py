import json,re,collections,glob
exec(open('work_g11/build.py').read())
def ext(name, more):
    for k in C:
        if k['concept'].startswith(name): k['implementations']+=more; return
    raise SystemExit('no '+name)
ext("migration-only pack activation", [Y+p+"/pack.yaml:4" for p in ["aws-xray-sdk","boto","cx-oracle","databricks-cli","duckduckgo-search","eventlet","fuzzywuzzy","google-generativeai","httpx","influxdb","nose","oauth2client","pandas-profiling","pinecone-client","marshmallow","opencensus"]])
ext("service pack (code talks", [Y+p+"/pack.yaml:1" for p in ["memcached","minio","mongodb","mssql","nats","neo4j","opensearch"]]+[P+"testcontainers/data/compose-services.yaml:37"])
ext("items gated on one dependency version range", [T+"prisma/rules/generated-client-import.yaml:7", T+"prisma/rules/no-metrics-preview.yaml:7", T+"react/pack.yaml:1", T+"react/rules/no-forward-ref.yaml:3", T+"react/rules/act-from-react.yaml:3", T+"tailwind/pack.yaml:9", T+"tailwind/rules/apply-reference.yaml:4", T+"tailwind/rules/config-referenced.yaml:4", T+"tailwind/rules/no-tailwind-directives.yaml:4", T+"tailwind/rules/plugin-directive.yaml:4", T+"zod/pack.yaml:10", T+"zod/rules/error-param.yaml:16", T+"zod/rules/function-input-output.yaml:17", T+"zod/rules/no-deep-partial.yaml:17", T+"zod/rules/record-key-value.yaml:14", T+"nextjs/rules/proxy-not-middleware.yaml:2", T+"nextjs/rules/revalidate-tag-profile.yaml:2", T+"nextjs/rules/stable-cache-imports.yaml:2", T+"nextjs/rules/no-dynamic-io.yaml:11"])
ext("how a Python manager adds a dependency", [Y+p+"/pack.yaml:12" for p in ["fuzzywuzzy","google-generativeai","oauth2client","pandas-profiling","pinecone-client"]]+[Y+"flask/pack.yaml:54", Y+"orjson/pack.yaml:15"])
ext("script written twice for whole and files mode", [T+"bun/rules/test.yaml:7", T+"eslint/rules/ts-version.yaml:6", T+"aws-cdk/rules/context-committed.yaml:6", T+"graphql-codegen/rules/up-to-date.yaml:7", T+"nextjs/rules/parallel-route-default.yaml:10"])
# remap
cl_of=collections.defaultdict(set)
for i,k in enumerate(C):
    for s in k['implementations']:
        p,l=ipath(s); cl_of[p].add(i)
unm=[r for r in rs if r['file'] not in cl_of]
single=set((r['file'],r.get('line')) for r in unm)
concepts_total=len(C)+len(single)
# ---- findings
F=[]
for f in sorted(glob.glob('p1/*.findings.jsonl')):
    for l in open(f):
        try: x=json.loads(l)
        except: continue
        if (x.get('family') or x.get('topic'))=='pack-data': x['_src']=f[3:6]; F.append(x)
DOCWORDS=('stale','comment','documentation','referenced doc','spec references','rule ids named','pack description','what pnpm','names of the destructive','what migration-present','vue-tsc version','yarn tool absent','t3-env env files','no-pass-with-no-tests scope','typescript pack code entries','what a setup action does','substitutes vs pick','tools a rule is about','where the stale-lock path','locks data documentation','environment setup comment','uv tool comment','duplicated description text','missing referenced','bun lock command')
def norm_code(x):
    k=x['code']; con=x.get('concept','').lower()
    if k=='PACKDUP': return 'DUP'
    if k=='PACKDRIFT':
        if any(w in con for w in DOCWORDS): return 'DOC'
        if con in ('setup titles','setup titles and conditions'): return 'NAME'
        return 'DUP'
    if k=='ENGINE':
        if any(w in con for w in ('text parsing','logic in shell','logic written as shell','exit 77','number of alembic','deprecated ruff settings','config read by regex','pytest run mode','lint the newest','settings that moved','state files','config file must','compose config','dependency extras')): return 'DR8'
        if 'operations' in con: return 'INV4'
        return 'DR3'
    if k=='TESTHOOK': return 'KNOB'
    return k
merged=collections.OrderedDict()
for x in F:
    code=norm_code(x); key=(code,x['at'])
    if key in merged:
        m=merged[key]; m['others']=sorted(set(m['others'])|set(x.get('others') or []))
        if x.get('what') and x['what'] not in m['what']: m['what']+=' | '+x['what']
        if x.get('input') and str(x['input']) not in m['input']: m['input']+=' | '+str(x['input'])
        sev=['smell','drift','defect']; m['severity']=max(m['severity'],x.get('severity','smell'),key=sev.index)
        m['orig']=sorted(set(m['orig'])|{x['code']})
    else:
        merged[key]=dict(code=code,at=x['at'],others=list(x.get('others') or []),what=x.get('what',''),evidence=x.get('evidence',''),severity=x.get('severity','smell'),input=str(x.get('input','') or ''),concept=x.get('concept',''),orig=[x['code']],reader=x['_src'])
# merge same concept+at near duplicates across codes for lock ops (INV4 at locks.rs:22 from p05 and ENGINE k25/k23)
FN=list(merged.values())
# new findings from this merge
new=[
 dict(code='DUP',at='packs/python/rules/ssrf-user-url.yaml:20',others=['packs/python/rules/ssrf-user-url.yaml:32','packs/python/rules/path-traversal.yaml:62'],what='The request-input regex differs inside ssrf-user-url itself: line 20 lists args|form|values|GET|POST|query_params|path_params|json|data, line 32 adds get_json.',evidence='grep: ssrf-user-url.yaml:20 vs :32',severity='defect',input='Flask route: url = request.get_json()["u"]; requests.get(url) is a request read only for the line-32 branch',concept='request input of a Python web handler',orig=['merge'],reader='g11'),
 dict(code='DUP',at='packs/python/rules/log-pii.yaml:18',others=['packs/python/rules/log-pii.yaml:23'],what='log-pii carries two secret-name lists: line 18 has pwd and auth_header, line 23 does not.',evidence='grep log-pii.yaml:18 vs :23',severity='defect',input='logger.info("x", extra={"pwd": p}) vs a positional pwd: one branch flags, the other not',concept='names that denote a secret',orig=['merge'],reader='g11'),
 dict(code='DUP',at='packs/typescript/bun/data/locks.yaml:12',others=['packs/typescript/npm/data/locks.yaml:13','packs/typescript/pnpm/data/locks.yaml:12','packs/typescript/yarn/data/locks.yaml:12','packs/typescript/bun/ecosystem.yaml:6','packs/typescript/npm/ecosystem.yaml:11','packs/typescript/pnpm/ecosystem.yaml:8'],what='Two rank orders of the same JS locks: data locks ranks pnpm 1, npm 2, yarn 3, bun 4 (lock-updated); ecosystem locks rank bun 10, pnpm 20, yarn 30, npm 40 (dependency readers).',evidence='grep rank in data/locks.yaml and ecosystem.yaml',severity='drift',input='repo with bun.lock and package-lock.json: the lock named to the agent (npm) and the lock read for dependencies (bun) differ',concept='lock files and lock command of a package manager',orig=['merge'],reader='g11'),
 dict(code='DOC',at='crates/forge-extensions/src/docker/nonroot.rs:108',others=['crates/forge-check/src/exec/records.rs:17'],what='Correction to the p09 row: CRLF does not make the two record readers differ (str::lines strips the trailing \\r in both); they differ only in whitespace classes (\\s vs [ \\t]) and blank lines inside a continuation. The duplicate reader remains (DR9).',evidence='nonroot.rs:111 strip_suffix(\\r); records.rs:17 text.lines()',severity='smell',input='RUN a \\\\<FF> (form feed after the backslash): nonroot continues, records() does not',concept='logical records of a Dockerfile',orig=['merge'],reader='g11'),
 dict(code='DR4',at='crates/forge-guard/src/decider/ephemeral.rs:203',others=['packs/python/uv/commands/uv.yaml:50','packs/python/commands/uvx.yaml:5'],what='exec.remote is an Option with an English engine fallback "a version or source" equal to the pack value: meaning carried by an Option plus an engine text literal.',evidence='exec.remote.as_deref().unwrap_or("a version or source")',severity='smell',input='a command model without exec.remote gets engine prose',concept='text naming a remote launch spec',orig=['merge'],reader='g11'),
]
FN+=new
json_out=dict(group='g11-pack-data',families=['pack-data'],rows_read=len(rs),rows_pack_data=len(pd),rows_other_families=len(extra),concepts_total=concepts_total,clusters=len(C),singleton_concepts=len(single),
 concepts=[dict(concept=k['concept'],n_impl=len(k['implementations'])) for k in C]+[dict(concept=r['concept'],n_impl=1,at=r['file']+(':%s'%r['line'] if r.get('line') else '')) for r in {(r['file'],r.get('line')):r for r in unm}.values()],
 multi=C, findings=FN)
json.dump(json_out,open('fam/g11-pack-data.json','w'),indent=1,ensure_ascii=False)
# md
def esc(s): return str(s).replace('|','\\|').replace('\n',' ')
L=['# g11 pack-data: merged inventory','',f'Rows read: {len(rs)} ({len(pd)} pack-data, {len(extra)} from other families pointing into pack data). Concepts: {concepts_total} ({len(C)} with more than one implementation or no clear owner, {len(single)} single). Findings after dedupe: {len(FN)}.','',
 '## Concepts with more than one implementation','','| # | Concept | Owner now | Owner it should have | Implementations | Differences (input → answers) | Make the owner the only door |','|---|---|---|---|---|---|---|']
for i,k in enumerate(C,1):
    L.append(f"| {i} | {esc(k['concept'])} | {esc(k['owner_now'])} | {esc(k['owner_should'])} | {esc('; '.join(k['implementations']))} | {esc(' • '.join(k['differences']))} | {esc(k['enforce'])} |")
L+=['','## Findings by code','']
bycode=collections.defaultdict(list)
for x in FN: bycode[x['code']].append(x)
L.append('| Code | Count | defect | drift | smell |'); L.append('|---|---|---|---|---|')
for code in sorted(bycode):
    xs=bycode[code]; L.append(f"| {code} | {len(xs)} | {sum(x['severity']=='defect' for x in xs)} | {sum(x['severity']=='drift' for x in xs)} | {sum(x['severity']=='smell' for x in xs)} |")
L+=['','| Code | Severity | At | Others | What | Input |','|---|---|---|---|---|---|']
sevo={'defect':0,'drift':1,'smell':2}
for x in sorted(FN,key=lambda x:(x['code'],sevo.get(x['severity'],3),x['at'])):
    L.append(f"| {x['code']} | {x['severity']} | {esc(x['at'])} | {esc('; '.join(x['others'])[:400])} | {esc(x['what'][:600])} | {esc(x['input'][:300])} |")
open('fam/g11-pack-data.md','w').write('\n'.join(L)+'\n')
print(len(C),concepts_total,len(single),len(FN),collections.Counter(x['code'] for x in FN),collections.Counter(x['severity'] for x in FN))
