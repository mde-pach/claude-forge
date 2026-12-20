import json,os,subprocess
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
OUT='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
rows=json.load(open(OUT+'c15w/rows.json'))
files=sorted(subprocess.run(['find','packs/typescript','-type','f'],cwd=R,capture_output=True,text=True).stdout.split())
def ev(f,pat=None):
    lines=open(os.path.join(R,f),errors='replace').read().split('\n')
    for i,l in enumerate(lines,1):
        s=l.strip()
        if not s: continue
        if pat is None and (s.startswith('#') or s.startswith('//') or s in ('{','}')): continue
        if pat is not None and pat not in l: continue
        return f'{f}:{i} "{s[:140]}"'
    for i,l in enumerate(lines,1):
        if l.strip(): return f'{f}:{i} "{l.strip()[:140]}"'
    return f'{f}:1 (empty)'
T='packs/typescript/'
over={
 T+'bun/commands/bun.yaml':('correct','same_as misses pnpm.yaml and yarn.yaml: install/i carries the identical value-option list (npm, pnpm, yarn, bun: 9 subcommands, one list incl. --userconfig/--omit npm flags)','value: [-w, --workspace'),
 T+'npm/commands/npm.yaml':('correct','same_as misses pnpm.yaml and yarn.yaml: install and ci value lists are the same list as pnpm add/install/global add, yarn add/install/global add and bun install','value: [-w, --workspace, --prefix'),
 T+'pnpm/commands/pnpm.yaml':('correct','same_as misses npm.yaml and bun.yaml: add/install/global add carry the list npm install/ci and bun install carry','value: [-w, --workspace, --prefix'),
 T+'yarn/commands/yarn.yaml':('correct','same_as misses npm.yaml and bun.yaml (same install value list, see c15-ts DUP)','value: [-w, --workspace, --prefix'),
 T+'apollo/rules/csrf-prevention.yaml':('correct','same_as empty but the rule is apollo/no-stacktrace with key csrfPrevention/false instead of includeStacktraceInErrorResponses/true (diff: lines 7, 13, 16, 18 only)','csrfPrevention'),
 T+'apollo/rules/no-stacktrace.yaml':('correct','same_as empty but it is a copy of apollo/csrf-prevention differing in the option key and literal','includeStacktraceInErrorResponses'),
 T+'drizzle/rules/ownership-scope.yaml':('correct','same_as empty; its route-input-read / route-input-expr / route-input utils (lines 7-20) are verbatim prisma/ownership-scope\'s','route-input-read:'),
 T+'prisma/rules/ownership-scope.yaml':('correct','same_as empty; route-input utils verbatim drizzle/ownership-scope\'s; one of 7 request-input readers (c15-ts DUP)','route-input-read:'),
 T+'stripe/rules/no-client-price.yaml':('correct','same_as empty; request-read util is one of 7 hand-written request-input readers that differ (bare searchParams not a read here, it is in zod)','request-read:'),
 T+'zod/rules/no-loose-request-schema.yaml':('correct','same_as empty; request-read util copies stripe/no-client-price\'s and adds a receiver type check, bare searchParams and Object.fromEntries','request-read:'),
 T+'prisma/rules/no-raw-input-data.yaml':('correct','same_as empty; raw-input util is a third request-input reader (json/body/fromEntries only, no query/searchParams)','raw-input:'),
 T+'rules/no-hardcoded-session-secret.yaml':('correct','note empty; it spells test exclusion with literal globs (!**/*.test.*, !e2e/**) instead of !@ts-tests/!@e2e-tests, so tests/e2e/** (in @e2e-tests) is in scope here and not in its siblings','!e2e/**'),
 T+'mikro-orm/rules/no-global-context.yaml':('correct','same_as lists the alias-block family only; scope also re-spells application code with literal globs (!e2e/**) that differ from @e2e-tests (tests/e2e/**)','!e2e/**'),
 T+'eslint/rules/ts-version.yaml':('correct','note misses that when_changed hard-codes 4 lock names: npm-shrinkwrap.json and bun.lockb absent, a sixth copy of the managers\' lock names','when_changed:'),
 T+'biome/setups/biome-config/setup.yaml':('correct','note covers titles only; the setup has no Biome version condition, so a Biome 1.x project without biome.json gets the Biome-2-only template','when:'),
 T+'biome/setups/biome-config/biome.json':('correct','row has no note; the template pins $schema 2.6.4 (tool verified 2.6.3) and uses Biome 2 keys (assist, linter.rules.preset) for any Biome version','$schema'),
 T+'better-auth/rules/schema-check.yaml':('agree','row notes {fact:db.host} in shell; c15-ts adds DR3 finding: the three migration-present siblings express the same local-db gate as when: facts','{fact:db.host}'),
 T+'jest/policies/no-test-path-pattern-command.yaml':('agree','same_as right; identical description shared with the rule (c15-ts DUP adds this pair to node/npm pairs)','description:'),
 T+'jest/rules/no-test-path-pattern.yaml':('agree','same_as right; description identical to the policy\'s','description:'),
 T+'mariadb/pack.yaml':('agree','service-pack template row right; description doubles "through" (c15-ts DUP lists all 16 TS service packs)','description:'),
 T+'minio/pack.yaml':('agree','service-pack template; doubled "through ... through a client it declares"','description:'),
 T+'mongodb/pack.yaml':('agree','service-pack template; doubled "through ... through a client it declares"','description:'),
 T+'localstack/pack.yaml':('agree','service-pack template; description chains two clauses before "through a client it declares"','description:'),
}
items=[]
for f in files:
    row=rows.get(f)
    if f in over:
        v,why,pat=over[f]; e=ev(f,pat)
    else:
        v='agree'
        if row is None: v='correct'; why='no p1 row'
        else:
            k=row.get('kind'); sa=row.get('same_as') or []
            why=f"second read agrees with p1 row ({k}{'; copy of '+str(len(sa))+' file(s)' if sa else '; owner of its concept'})"
            n=(row.get('note') or '').strip()
            if n: why+=f"; note holds: {n[:120]}"
        e=ev(f)
    items.append({'item':f,'verdict':v,'why':why,'evidence':e})
with open(OUT+'c15-ts.items.jsonl','w') as o:
    for it in items: o.write(json.dumps(it,ensure_ascii=False)+'\n')
print(len(items), sum(1 for i in items if i['verdict']=='correct'))
