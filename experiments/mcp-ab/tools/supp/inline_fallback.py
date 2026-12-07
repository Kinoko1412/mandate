"""python inline_fallback.py <run_dir> <k>: if the model answered in its reply text instead of calling Write, save that reply
(cli_round<k>.json 'result') unchanged as raw_round<k>.txt and leave a marker delivered_inline_round<k>.txt. Content is not edited."""
import json, os, sys
run, k = sys.argv[1], sys.argv[2]
raw = os.path.join(run, f'raw_round{k}.txt')
if os.path.exists(raw): sys.exit(0)
try: res = json.load(open(os.path.join(run, f'cli_round{k}.json'), encoding='utf8')).get('result', '')
except Exception as e: print('fallback: no cli json', e); sys.exit(1)
if '// FILE: src/' not in res: print('fallback: reply has no source files'); sys.exit(1)
open(raw, 'w', encoding='utf8', newline='').write(res)
open(os.path.join(run, f'delivered_inline_round{k}.txt'), 'w').write('model replied inline instead of using Write; raw_round%s.txt = cli result text, unchanged\n' % k)
print(f'fallback: round {k} reply saved from inline text')
