import json,sys
it=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/sw21/items.json'))
maxl=int(sys.argv[1])
for n in sys.argv[2:]:
    for o in it:
        if o['kind']=='fn' and o['name']==n and 'forge-tests/' not in o['file'] and '/tests/' not in o['file']:
            b=o['body'].split('\n')
            print(f"## {o['file']}:{o['line']} [{o['impl']}]"); print('\n'.join(b[:maxl]))
    print('==========')
