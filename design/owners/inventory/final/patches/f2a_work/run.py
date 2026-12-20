import sys
sys.path.insert(0,'.')
import lib
for f in ['d01','d02','d03','d04','d05','d06','d07','d08','d09']:
    exec(open(f+'.py').read().replace('from lib import *',''),lib.__dict__)
lib.write()
