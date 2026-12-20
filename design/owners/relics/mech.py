import json,re,collections,sys
L='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/design/owners/inventory/final/ledger.jsonl'
rs=[json.loads(l) for l in open(L)]
M={
'lock':r'\block|locked|flock|exclusive',
'freshness':r'fingerprint|\bfresh|stale|still valid|up to date|invalidat',
'state-file':r'state file|state dir|<state>|record\.toml|\.json file|persist|kept across|cache file|on disk',
'atomic-write':r'atomic|rename into|write.*replace',
'process-lifecycle':r'spawn|detach|background process|pid|alive|supervis|restart|backoff|\breap',
'ipc':r'socket|\brpc\b|ping|served|json-rpc|lsp message',
'change-detect':r'changed|change set|turn base|\bbase\b|tree hash|write-tree|snapshot|uncommitted|diff against|untracked',
'predicate':r'condition|\bgate|trigger|matcher|applies when|covers|\bwhen\b.*active|selector',
'path-match':r'\bglob|pattern|exclude|ignored path|never judged|path filter',
'config-edit':r'json_edit|toml_doc|edit .*config|key ?path|insert .*setting|config place|config file',
'version':r'version range|semver|\bversion\b',
'once-ledger':r'once per|shown once|already shown|told|offered|dedup|seen before',
'budget-timeout':r'timeout|budget|deadline|time limit',
'download':r'download|http|retry|release asset|sha256',
'environment':r'venv|virtualenv|environment of a unit|interpreter|node_modules',
'notes-render':r'\bnote\b|message text|rendered|wording|prefix',
'tool-run':r'run a tool|invocation|command line of|argv|exit code',
'read-output':r'reader|parse .*output|findings from',
}
def where(i):
    a=i['at'].split(':')[0]
    m=re.match(r'crates/([^/]+)/(?:src|tests)/(.*)\.rs',a)
    if not m: return a.split('/')[0]
    p=m.group(2).replace('/mod','')
    p='/'.join(p.split('/')[:2])
    return m.group(1).replace('forge-','')+'::'+p
out={}
for k,rx in M.items():
    hit=[r for r in rs if re.search(rx,(r['concept']+' '+r['definition']).lower()) and r['family'] not in('pack-data','tests','spec','docs-ci')]
    mods=collections.Counter()
    for r in hit:
        for i in r['implementations']:
            if i.get('kind') in('owner','copy','local') and not i['at'].startswith('crates/forge-tests'):
                mods[where(i)]+=1
    st=collections.Counter(r['status'] for r in hit)
    out[k]=dict(n=len(hit),differ=st['multi-differ'],multi=st['multi-same']+st['multi-differ'],nmods=len(mods),mods=mods.most_common(14))
    print(f"== {k}: {len(hit)} concepts, {st['multi-differ']} differ, {len(mods)} modules")
    print('   ',', '.join(f'{m}({c})' for m,c in mods.most_common(14)))
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/relics/mech.json','w'),indent=1)
