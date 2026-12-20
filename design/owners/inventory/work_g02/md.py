import json
d=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g02-documents.json'))
esc=lambda s: str(s).replace('|','\\|').replace('\n',' ')
o=[]
o.append('# g02-documents: documents-config\n')
o.append(f"Rows read: {d['rows_read']} (490 documents-config rows + 55 rows of other families pointing into them). Canonical concepts: {len(d['concepts'])}. Concepts with more than one implementation or no owner: {len(d['multi'])}. Findings after merge: {len(d['findings'])}.\n")
o.append('## Concepts with more than one implementation\n')
o.append('| Concept | Owner now | Owner it should have | Implementations | Differences (input → answers) | Only door |')
o.append('|---|---|---|---|---|---|')
for m in d['multi']:
    o.append('| '+' | '.join([esc(m['concept']),esc(m['owner_now']),esc(m['owner_should']),'<br>'.join(esc(i) for i in m['implementations']),'<br>'.join(esc(x) for x in m['differences']),esc(m['enforce'])])+' |')
o.append('\n## Findings by code\n')
o.append('| Code | Severity | At | Others | What | Input |')
o.append('|---|---|---|---|---|---|')
order={'defect':0,'drift':1,'smell':2}
for f in sorted(d['findings'], key=lambda f:(f['code'],order.get(f['severity'],3),f['at'])):
    o.append('| '+' | '.join([f['code'],f['severity'],esc(f['at']),'<br>'.join(esc(x) for x in f['others']),esc(f['what']),esc(f['input'])])+' |')
open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g02-documents.md','w').write('\n'.join(o)+'\n')
print(len(o))
