"""python mkprompt_supp.py <group r|sb|hb|hc|g|hr> <nn> -> writes runs/supp_20261207/<g>_<nn>/prompt_round1.txt and prints it.
r  = docs + human reminder (tools/supp/reminder.txt) + task   (same as original (b) plus one sentence; model: Sonnet via `claude -p`)
hb = docs + task            (identical text to original (b); model: Haiku via `claude -p`)
hc = docs + tool + task     (identical text to original (c); model: Haiku via `claude -p`, lint loop)
g  = docs + generic reminder (tools/supp/reminder_generic.txt) + task, Sonnet via `claude -p`; same position as r
hr = same text as r, Haiku via `claude -p`
sb = docs + task            (identical text to original (b); model: Sonnet via `claude -p`; harness control for r)"""
import os, sys
g, nn = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(os.path.dirname(here))
rd = lambda f: open(os.path.join(root, 'prompts', f), encoding='utf8').read().rstrip('\n')
run = os.path.join(root, 'runs', 'supp_20261207', f'{g}_{nn}'); os.makedirs(run, exist_ok=True)
path = (run + '/raw_round1.txt').replace(chr(92), '/')
task = rd('task_full.md').replace('{PATH}', path)
rem = open(os.path.join(here, 'reminder.txt'), encoding='utf8').read().strip()
gen = open(os.path.join(here, 'reminder_generic.txt'), encoding='utf8').read().strip()
parts = {'r': [rd('docs_b.md'), rem, '## Task\n\n' + task],
         'hb': [rd('docs_b.md'), '## Task\n\n' + task],
         'sb': [rd('docs_b.md'), '## Task\n\n' + task],
         'g': [rd('docs_b.md'), gen, '## Task\n\n' + task],
         'hr': [rd('docs_b.md'), rem, '## Task\n\n' + task],
         'ng': [rd('docs_b.md'), gen, '## Task\n\n' + task],               # n=30 prereg arm: same text as g
         'nl': [rd('docs_b.md'), rd('tool_c.md'), '## Task\n\n' + task],   # n=30 prereg arm: same text as c / hc
         'hc': [rd('docs_b.md'), rd('tool_c.md'), '## Task\n\n' + task]}[g]
txt = '\n\n'.join(parts) + '\n'
open(os.path.join(run, 'prompt_round1.txt'), 'w', encoding='utf8', newline='\n').write(txt)
sys.stdout.write(txt)
