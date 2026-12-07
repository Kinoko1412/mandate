"""python process_supp.py <g> <nn> <k>  (supplementary run; same logic as tools/process_round.py)
sha256 of raw_round<k>.txt, extract src -> round<k>/, (group hc) real me-mcp lint_contract -> lint_round<k>.json,
judge with the unchanged run_judge.sh (container mcpab2-judge) -> judge_round<k>/.
Docker: a mkdir lock (MCPAB2_LOCK, outside the repo) guarantees one mcpab2-* container at a time across parallel pipelines."""
import hashlib, json, os, re, subprocess, sys, time
g, nn, k = sys.argv[1], sys.argv[2], sys.argv[3]
here = os.path.dirname(os.path.abspath(__file__)); tools = os.path.dirname(here); root = os.path.dirname(tools)
run = os.path.join(root, 'runs', 'supp_20261207', f'{g}_{nn}')
raw = os.path.join(run, f'raw_round{k}.txt')
if not os.path.exists(raw):
    print(f'{g}_{nn} r{k}: NO RAW FILE'); sys.exit(3)
b = open(raw, 'rb').read()
open(raw + '.sha256', 'w').write(hashlib.sha256(b).hexdigest() + '\n')
t = b.decode('utf8', 'replace')
model = (re.search(r'^MODEL:\s*(.*)$', t, re.M) or [None, '?'])[1].strip()
out = os.path.join(run, f'round{k}')
r = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(tools, 'extract.py'), raw, out], capture_output=True, text=True)
nfiles = int(re.search(r'(\d+) files', r.stdout).group(1)) if r.returncode == 0 else 0
LOCK = os.environ.get('MCPAB2_LOCK') or os.path.join(os.environ.get('TEMP', '/tmp'), 'mcpab2.lock')
class lock:
    def __enter__(self):
        while True:
            try: os.mkdir(LOCK); break
            except FileExistsError: time.sleep(3)
        for _ in range(360):
            ps = subprocess.run(['docker', 'ps', '--format', '{{.Names}}'], capture_output=True, text=True).stdout.split()
            if not any(n.startswith(('harbor-melint', 'mcpab')) for n in ps): break
            time.sleep(5)
    def __exit__(self, *a): os.rmdir(LOCK)
lint = None
if g in ('hc', 'nl') and nfiles:
    with lock():
        p = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(here, 'mcp_lint2.py'), out], capture_output=True, text=True, encoding='utf8')
    open(os.path.join(run, f'lint_round{k}.json'), 'w', encoding='utf8').write(p.stdout)
    try: lint = json.loads(p.stdout)
    except Exception: lint = {'error': p.stdout[:200] + p.stderr[:200]}
jd = os.path.join(run, f'judge_round{k}'); os.makedirs(jd, exist_ok=True)
if nfiles:
    with lock():
        env = dict(os.environ, CONTAINER_NAME='mcpab2-judge')
        p = subprocess.run(['sh', os.path.join(root, 'run_judge.sh'), out, jd], capture_output=True, text=True, env=env)
    score = p.stdout.strip().splitlines()[-1] if p.stdout.strip() else 'JUDGE_ERR ' + p.stderr[-200:]
else:
    score = 'NO_SRC_EXTRACTED'
lintsum = '' if lint is None else (' lint=ERR' if 'error' in lint else f' lint_findings={len(lint["findings"])} {[ (f["rule"], f["severity"]) for f in lint["findings"]]}')
line = f'{g}_{nn} r{k} model="{model}" files={nfiles}{lintsum} | {score}'
open(os.path.join(run, f'step_round{k}.txt'), 'w', encoding='utf8').write(line + '\n')
print(line)
