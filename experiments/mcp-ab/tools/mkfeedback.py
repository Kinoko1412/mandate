"""python mkfeedback.py <g> <nn> <k> -> feedback message for round k+1 (lint output of round k, raw) saved to feedback_round<k+1>.txt and printed."""
import os, sys
g, nn, k = sys.argv[1], sys.argv[2], int(sys.argv[3])
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
run = os.path.join(root, 'runs', 'full', f'{g}_{nn}')
lint = open(os.path.join(run, f'lint_round{k}.json'), encoding='utf8').read().strip()
nxt = (os.path.join(run, f'raw_round{k+1}.txt')).replace(chr(92), '/')
txt = (f'lint_contract output for your round-{k} files (raw, unchanged):\n\n{lint}\n\n'
       f'Fix what is a real problem and reply with the complete updated files in the same output format (the reply starts with the `MODEL:` line). '
       f'Deliver it with exactly one Write call to the file `{nxt}`, then answer `done`. Do not use any other tool.')
open(os.path.join(run, f'feedback_round{k+1}.txt'), 'w', encoding='utf8', newline='\n').write(txt)
sys.stdout.write(txt)
