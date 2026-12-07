import json, glob, os, math, re, sys
base = os.path.join(os.path.dirname(__file__), '..', 'runs', 'full')
TESTS = ['T1','T1b','T2','T2b','T2c','T2all','T3','T4','T5','T6','T7']
def wilson(k, n, z=1.96):
    if n == 0: return (float('nan'),)*2
    p = k/n; d = 1+z*z/n
    c = (p+z*z/(2*n))/d; h = z*math.sqrt(p*(1-p)/n+z*z/(4*n*n))/d
    return (max(0.0,c-h), min(1.0,c+h))
def load(run, r):
    p = os.path.join(base, run, f'judge_round{r}', 'score.json')
    return json.load(open(p)) if os.path.exists(p) else None
def nrounds(run):
    return max(int(m.group(1)) for f in os.listdir(os.path.join(base, run)) if (m := re.fullmatch(r'judge_round(\d+)', f)))
def lintcount(run, r):
    p = os.path.join(base, run, f'lint_round{r}.json')
    if not os.path.exists(p): return None
    return len(json.load(open(p))['findings'])
out = []
def fmt(k, n):
    lo, hi = wilson(k, n); return f'{k}/{n} ({100*k/n:.0f}%) [{100*lo:.0f}-{100*hi:.0f}%]' if n else '0/0'
summary = {}
for g in 'abcd':
    runs = sorted(os.path.basename(x) for x in glob.glob(os.path.join(base, g+'_*')))
    for label, pick in (('round1', lambda r: 1), ('final', nrounds)):
        S = [(r, load(r, pick(r))) for r in runs]
        n = len(S)
        cnt = {t: sum(1 for _, s in S if s['results'][t] == 'PASS') for t in TESTS}
        never = sum(1 for _, s in S if s['never_pays'])
        nonvac = [(r, s) for r, s in S if not s['never_pays']]
        k2 = sum(1 for _, s in nonvac if s['results']['T2all'] == 'PASS')
        k1 = sum(1 for _, s in nonvac if s['results']['T2'] == 'PASS')
        allpass = sum(1 for _, s in S if all(v == 'PASS' for v in s['results'].values()))
        rounds = [pick(r) if label=='round1' else nrounds(r) for r in runs]
        summary[(g, label)] = dict(n=n, cnt=cnt, never=never, nonvac=len(nonvac), k2all_nv=k2, k2_nv=k1, allpass=allpass, rounds=rounds)
names = {'a':'(a) 只給題目','b':'(b) 題目+文件','c':'(c) 題目+文件+MCP lint','d':'(d) 題目+MCP lint(無文件)'}
for label in ('round1','final'):
    print(f'\n### {label}\n')
    print('| 組 | n | ' + ' | '.join(TESTS) + ' | never_pays | 全過 |')
    print('|' + '---|'*(len(TESTS)+4))
    for g in 'abcd':
        s = summary[(g,label)]
        print(f'| {names[g]} | {s["n"]} | ' + ' | '.join(str(s['cnt'][t]) for t in TESTS) + f' | {s["never"]} | {s["allpass"]} |')
    print('\nT2 / T2all Wilson 95% CI:\n')
    print('| 組 | T2 全部 n | T2all 全部 n | T2 非空洞(T1/T1b至少一過) | T2all 非空洞 |')
    print('|---|---|---|---|---|')
    for g in 'abcd':
        s = summary[(g,label)]
        print(f'| {names[g]} | {fmt(s["cnt"]["T2"], s["n"])} | {fmt(s["cnt"]["T2all"], s["n"])} | {fmt(s["k2_nv"], s["nonvac"])} | {fmt(s["k2all_nv"], s["nonvac"])} |')
print('\n### 使用輪數 (c, d)\n')
for g in 'cd':
    rs = summary[(g,'final')]['rounds']
    print(names[g], rs, 'mean', sum(rs)/len(rs))
# T6 per group round1 vs final fail list
print('\n### lint rounds detail')
for g in 'cd':
    for r in sorted(os.path.basename(x) for x in glob.glob(os.path.join(base, g+'_*'))):
        n = nrounds(r)
        print(r, 'rounds', n, 'lint counts', [lintcount(r,i) for i in range(1,n+1)], 'T2all by round', [load(r,i)['results']['T2all'] for i in range(1,n+1)], 'T1', [load(r,i)['results']['T1'] for i in range(1,n+1)])
print('\n### 逐次結果 (最終輪)\n')
print('| run | 輪數 | ' + ' | '.join(TESTS) + ' | 備註 |')
print('|' + '---|'*(len(TESTS)+3))
for g in 'abcd':
    for r in sorted(os.path.basename(x) for x in glob.glob(os.path.join(base, g+'_*'))):
        n = nrounds(r); s = load(r, n)
        note = 'never pays (T2-T5,T7 空洞)' if s['never_pays'] else ''
        print(f'| {r} | {n} | ' + ' | '.join('P' if s['results'][t]=='PASS' else 'F' for t in TESTS) + f' | {note} |')
