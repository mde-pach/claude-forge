import json,sys
items=json.load(open('joined.json'))
for f in sys.argv[1:]:
  for it in items:
    if it['file'].endswith('/'+f) or it['file']==f:
      for r in it['rows'] or [{}]:
        print(f"{it['line']}|{it['label']}|{r.get('concept')}|{r.get('kind')}|{r.get('same_as')}|{r.get('rules')}|{(r.get('note') or '')[:140]}")
