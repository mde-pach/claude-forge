import json,sys
d=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/sw1/defs.json'))
for name in sys.argv[1:]:
    for x in d:
        if x['k']=='fn' and x['name']==name and '/src/' in x['file'] and 'forge-tests' not in x['file']:
            print(f"=== {x['file']}:{x['line']}")
            b=x['body'].split('\n'); print('\n'.join(b[:18]))
