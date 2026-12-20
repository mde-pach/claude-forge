import json,collections
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/'
recs=[json.loads(l) for l in open(D+'ledger.jsonl')]
byc={r['concept']:r for r in recs}
canon=[l.rstrip('\n').split('\t') for l in open(D+'canon.tsv')]
log=[]
# 1. severity outside vocabulary
for r in recs:
    for x in r['findings']:
        if x.get('severity') not in ('smell','drift','defect'):
            log.append("FIX | severity %r -> 'smell' | %s | %s %s | patches/f2-split-a.jsonl:187 add_finding wrote a value outside the vocabulary (smell|drift|defect); 27 of the ledger's 28 DR13 findings are smell and the finding states a policy-home placement with no failing input"%(x['severity'],r['concept'],x['code'],x['at']))
            x['severity']='smell'
# 2. group column: map family -> group by majority of existing rows
fg=collections.defaultdict(collections.Counter)
for row in canon:
    if row[1] in byc and row[2].startswith('g'): fg[byc[row[1]]['family']][row[2]]+=1
for row in canon:
    if not row[2].startswith('g') and row[1] in byc:
        g=fg[byc[row[1]]['family']].most_common(1)[0][0]
        log.append('FIX | canon group %r -> %r for raw %r (family %s; majority group of that family)'%(row[2],g,row[0],byc[row[1]]['family'])); row[2]=g
# 3. records with no canon row get an identity row
have={row[1] for row in canon}
for c in sorted(set(byc)-have):
    r=byc[c]; g=fg[r['family']].most_common(1)[0][0]
    canon.append([c,c,g,r['definition']])
    log.append('FIX | canon identity row added for record %r (no canon row; record came from %s; group %s): same treatment as f2-split-a canon op for "whether a path is strictly below a directory"'%(c,','.join(r['sources']),g))
with open(D+'ledger.jsonl','w') as out:
    for c in sorted(byc): out.write(json.dumps(byc[c],ensure_ascii=False)+'\n')
with open(D+'canon.tsv','w') as out:
    for row in canon: out.write('\t'.join(row)+'\n')
with open(D+'patches/apply.log','a') as out: out.write('\n'.join(log)+'\n')
print('\n'.join(log))
