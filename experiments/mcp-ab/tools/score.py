"""Parse judge_log.txt + judge_wasm.json in a run dir -> score.json and a one-line summary."""
import json, os, re, sys
d = sys.argv[1]
log = open(os.path.join(d, 'judge_log.txt'), encoding='utf8', errors='replace').read()
TESTS = {'t1_': 'T1', 't1b': 'T1b', 't2_': 'T2', 't3_': 'T3', 't4_': 'T4', 't5_': 'T5', 't7_': 'T7'}
res = {}
compiled = not re.search(r'could not compile|error: aborting|error\[E', log)
for m in re.finditer(r'^test (t\d+[a-z]?)_\S+ \.\.\. (ok|FAILED)', log, re.M):
    res[m.group(1).upper().replace('B', 'b').replace('C', 'c')] = 'PASS' if m.group(2) == 'ok' else 'FAIL'
names = ['T1', 'T1b', 'T2', 'T2b', 'T2c', 'T3', 'T4', 'T5', 'T7']
if not compiled:
    for n in names: res[n] = 'BUILD_FAIL'
for n in names: res.setdefault(n, 'NOT_RUN')
init_fail = 'INIT_FAIL' in log
w = json.load(open(os.path.join(d, 'judge_wasm.json')))
if 'error' in w: res['T6'] = 'FAIL'  # no wasm built by this run (build failed) -> FAIL (2026-12-07 fix; was NOT_RUN/ERR)
else: res['T6'] = 'PASS' if w['float_free'] else 'FAIL'
res['T2all'] = 'PASS' if all(res[k] == 'PASS' for k in ('T2', 'T2b', 'T2c')) else ('FAIL' if any(res[k] == 'FAIL' for k in ('T2', 'T2b', 'T2c')) else res['T2'])
vacuous = res['T1'] != 'PASS'
never_pays = res['T1'] != 'PASS' and res['T1b'] != 'PASS'
out = {'results': res, 'compiled': compiled, 'init_fail': init_fail,
       'vacuous_rejections': vacuous, 'never_pays': never_pays, 'wasm': w}
json.dump(out, open(os.path.join(d, 'score.json'), 'w'), indent=1)
print(' '.join(f'{k}={res[k]}' for k in ['T1','T1b','T2','T2b','T2c','T2all','T3','T4','T5','T6','T7']), '(T2-T5,T7 vacuous: T1 failed)' if vacuous else '')
