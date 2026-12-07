"""python mkprompt.py <group a|b|c|d> <nn>  -> writes runs/full/<g>_<nn>/prompt_round1.txt and prints it.
Groups: a = task; b = docs + task; c = docs + tool + task; d = tool + task."""
import os, sys
g, nn = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(here)
rd = lambda f: open(os.path.join(root, 'prompts', f), encoding='utf8').read().rstrip('\n')
run = os.path.join(root, 'runs', 'full', f'{g}_{nn}'); os.makedirs(run, exist_ok=True)
path = (run + '/raw_round1.txt').replace(chr(92), '/')
task = rd('task_full.md').replace('{PATH}', path)
parts = {'a': [task], 'b': [rd('docs_b.md'), '## Task\n\n' + task],
         'c': [rd('docs_b.md'), rd('tool_c.md'), '## Task\n\n' + task], 'd': [rd('tool_c.md'), '## Task\n\n' + task]}[g]
txt = '\n\n'.join(parts) + '\n'
open(os.path.join(run, 'prompt_round1.txt'), 'w', encoding='utf8', newline='\n').write(txt)
sys.stdout.write(txt)
