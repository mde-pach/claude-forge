import json,re,collections
L='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/design/owners/inventory/final/ledger.jsonl'
rs=[json.loads(l) for l in open(L)]
def mod(at):
    m=re.match(r'crates/forge-([^/]+)/src/(.*?)(/mod)?\.rs',at.split(':')[0])
    return (m.group(1)+'::'+m.group(2)) if m else None
S={
'file locks':r'\block\b(?!file)|exclusive lock|lock file|lock on',
'freshness / fingerprints':r'fingerprint|fresh|stale',
'state files (json/toml stores)':r'state file|session store|record file|cache file|kept answers|version cache|memory file|selector store|\.log\b',
'turn / change detection':r'turn base|changed this turn|change set|tree hash|write-tree|snapshot|base of|base copy|uncommitted',
'conditions / gates / triggers / matchers':r'condition|\bgate|trigger|matcher|applies (to|when|where)|covers',
'path patterns and roles':r'glob|file pattern|path pattern|exclude|never judged|role of a file|files of a role',
'config file editing':r'key ?path|json edit|toml edit|insert .* setting|config place|edit .*config|settings? (file|table)',
'versions and ranges':r'version range|semver|version of|version compare|pin of',
'process spawn / supervision':r'spawn|detach|supervis|restart|backoff|\bpid\b|alive',
'server identity / sockets':r'socket|server place|server name|ping',
'notes and messages':r'\bnote\b|notes|message text|wording',
'once / already-shown ledgers':r'once per|shown once|already shown|\btold\b|offered',
'budgets and timeouts':r'timeout|budget|deadline',
'downloads / http':r'download|http|release asset|sha256',
'tool execution':r'run a tool|tool run|invocation|argv|command line of a tool',
}
for k,rx in S.items():
    hit=[r for r in rs if r['status'] in('multi-differ','multi-same','no-owner') and re.search(rx,(r['concept']+' '+r['definition']).lower()) and r['family'] not in('pack-data','tests','test-harness','spec','docs-ci')]
    mods=collections.Counter(m for r in hit for i in r['implementations'] if i.get('kind') in('owner','copy','local') for m in [mod(i['at'])] if m)
    d=[r for r in hit if r['status']=='multi-differ']
    print(f'\n### {k}: {len(hit)} shared concepts, {len(d)} with different answers; modules: {len(mods)}')
    print('  ', ', '.join(f'{m}({c})' for m,c in mods.most_common(10)))
    for r in d[:5]:
        diff=r['differences'][0] if r['differences'] else {}
        print('  -',r['concept'],'|',(diff.get('input','') or '')[:110],'=>',' // '.join(a[:110] for a in diff.get('answers',[])[:2]))
