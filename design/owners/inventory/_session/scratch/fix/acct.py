import sys,os
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/asm')
os.chdir(os.path.dirname(os.path.abspath(__file__)))
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/asm/verify.py').read().replace("sys.path.insert(0,'.')",""))
