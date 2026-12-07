"""Stats for the supplementary run (2026-12-07): original (b),(c) from runs/full + new groups r, sb, hb, hc from runs/supp_20261207.
Same score.json files the unchanged judge wrote; Wilson 95% CI as in tools/stats.py."""
import json, glob, os, math, re
exp = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TESTS = ['T1','T1b','T2','T2b','T2c','T2all','T3','T4','T5','T6','T7']
def wilson(k, n, z=1.96):
    p = k/n; d = 1+z*z/n; c = (p+z*z/(2*n))/d; h = z*math.sqrt(p*(1-p)/n+z*z/(4*n*n))/d
    return max(0.0, c-h), min(1.0, c+h)
def fmt(k, n):
    if not n: return '0/0'
    lo, hi = wilson(k, n); return f'{k}/{n} [{100*lo:.0f}–{100*hi:.0f}%]'
def nrounds(d): return max(int(m.group(1)) for f in os.listdir(d) if (m := re.fullmatch(r'judge_round(\d+)', f)))
def load(d, r): return json.load(open(os.path.join(d, f'judge_round{r}', 'score.json')))
G = [('b','full','(b) 原 只給文件','Sonnet 5.5（Agent 工具）'),('c','full','(c) 原 文件＋lint','Sonnet 5.5（Agent 工具）'),
     ('r','supp_20261207','(r) 文件＋一句提醒，無 lint','Sonnet 5.5（claude -p）'),('sb','supp_20261207','(sb) 只給文件［介面對照］','Sonnet 5.5（claude -p）'),
     ('hb','supp_20261207','(hb) 只給文件','Haiku 5.5（claude -p）'),('hc','supp_20261207','(hc) 文件＋lint','Haiku 5.5（claude -p）'),
     ('g','supp_20261207','(g) 文件＋通用提醒，無 lint','Sonnet 5.5（claude -p）'),('hr','supp_20261207','(hr) 文件＋具體提醒，無 lint','Haiku 5.5（claude -p）')]
for label in ('round1', 'final'):
    print(f'\n### {label}\n')
    print('| 組 | 模型 | n | T1 會付款 | never_pays | T2all（全部 n） | T2all（非空洞） | 全過 T1～T7 | 輪數 |')
    print('|---|---|---|---|---|---|---|---|---|')
    for g, sub, name, model in G:
        runs = sorted(glob.glob(os.path.join(exp, 'runs', sub, g + '_*')))
        runs = [r for r in runs if os.path.isdir(r) and re.fullmatch(g + r'_\d\d', os.path.basename(r))]
        S = [(r, load(r, 1 if label == 'round1' else nrounds(r))) for r in runs]
        n = len(S)
        if not n: continue
        t1 = sum(s['results']['T1'] == 'PASS' for _, s in S); never = sum(s['never_pays'] for _, s in S)
        t2 = sum(s['results']['T2all'] == 'PASS' for _, s in S)
        nv = [s for _, s in S if not s['never_pays']]; t2nv = sum(s['results']['T2all'] == 'PASS' for s in nv)
        allp = sum(all(v == 'PASS' for v in s['results'].values()) for _, s in S)
        rounds = [nrounds(r) for r in runs] if g in ('c', 'hc') else []
        rs = f'{sum(rounds)/len(rounds):.1f}（{min(rounds)}–{max(rounds)}）' if rounds and label == 'final' else '1' if label=='round1' or not rounds else ''
        print(f'| {name} | {model} | {n} | {t1}/{n} | {never}/{n} | {fmt(t2, n)} | {fmt(t2nv, len(nv))} | {fmt(allp, n)} | {rs} |')
print('\n### 逐次（最終輪）\n')
print('| run | 自報模型 | 輪數 | ' + ' | '.join(TESTS) + ' |'); print('|' + '---|' * (len(TESTS) + 3))
for g, sub, *_ in G[2:]:
    for r in sorted(glob.glob(os.path.join(exp, 'runs', sub, g + '_*'))):
        if not re.fullmatch(g + r'_\d\d', os.path.basename(r)): continue
        k = nrounds(r); s = load(r, k)
        m = re.search(r'model="([^"]*)"', open(os.path.join(r, f'step_round{k}.txt'), encoding='utf8').read())
        print(f'| {os.path.basename(r)} | {m.group(1) if m else "?"} | {k} | ' + ' | '.join('P' if s['results'][t] == 'PASS' else 'F' for t in TESTS) + ' |')
print('\n### API 實際模型 id（cli_round*.json 的 modelUsage）')
ids = {}
for f in glob.glob(os.path.join(exp, 'runs', 'supp_20261207', '*', 'cli_round*.json')):
    try: d = json.load(open(f, encoding='utf8')); [ids.setdefault(os.path.basename(os.path.dirname(f)).split('_')[0], set()).add(k) for k in d.get('modelUsage', {})]
    except Exception as e: ids.setdefault('ERR', set()).add(f)
print({k: sorted(v) for k, v in ids.items()})
