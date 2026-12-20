import json
exec(open('v1.py').read()); exec(open('v2.py').read()); exec(open('v3.py').read())
out={"verdicts":V,"missed":M}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g01-paths-state.json','w'),indent=1,ensure_ascii=False)
from collections import Counter
print(len(V),Counter(x['verdict'] for x in V),len(M))
