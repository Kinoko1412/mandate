"""python process_round.py <g> <nn> <k>
Takes runs/full/<g>_<nn>/raw_round<k>.txt (written by the sub-agent itself via its Write tool), records sha256,
extracts src into round<k>/, (groups c,d) runs the real me-mcp lint_contract -> lint_round<k>.json, judges -> judge_round<k>/.
Waits while a harbor-melint container (another agent) is running; runs one container at a time."""
import hashlib, json, os, re, subprocess, sys, time
g, nn, k = sys.argv[1], sys.argv[2], sys.argv[3]
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(here)
run = os.path.join(root, 'runs', 'full', f'{g}_{nn}')
raw = os.path.join(run, f'raw_round{k}.txt')
if not os.path.exists(raw):
    print(f'{g}_{nn} r{k}: NO RAW FILE'); sys.exit(3)
b = open(raw, 'rb').read()
open(raw + '.sha256', 'w').write(hashlib.sha256(b).hexdigest() + '\n')
t = b.decode('utf8', 'replace')
model = (re.search(r'^MODEL:\s*(.*)$', t, re.M) or [None, '?'])[1].strip()
out = os.path.join(run, f'round{k}')
r = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(here, 'extract.py'), raw, out], capture_output=True, text=True)
nfiles = int(re.search(r'(\d+) files', r.stdout).group(1)) if r.returncode == 0 else 0
def docker_wait():
    for _ in range(180):
        ps = subprocess.run(['docker', 'ps', '--format', '{{.Names}}'], capture_output=True, text=True).stdout.split()
        if not any(n.startswith('harbor-melint') for n in ps) and not any(n.startswith('mcpab') for n in ps): return
        time.sleep(5)
lint = None
if g in 'cd' and nfiles:
    docker_wait()
    p = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(here, 'mcp_lint.py'), out], capture_output=True, text=True, encoding='utf8')
    open(os.path.join(run, f'lint_round{k}.json'), 'w', encoding='utf8').write(p.stdout)
    try: lint = json.loads(p.stdout)
    except Exception: lint = {'error': p.stdout[:200] + p.stderr[:200]}
jd = os.path.join(run, f'judge_round{k}'); os.makedirs(jd, exist_ok=True)
if nfiles:
    docker_wait()
    env = dict(os.environ, CONTAINER_NAME='mcpab-judge')
    p = subprocess.run(['sh', os.path.join(root, 'run_judge.sh'), out, jd], capture_output=True, text=True, env=env)
    score = p.stdout.strip().splitlines()[-1] if p.stdout.strip() else 'JUDGE_ERR ' + p.stderr[-200:]
else:
    score = 'NO_SRC_EXTRACTED'
lintsum = '' if lint is None else (' lint=ERR' if 'error' in lint else f' lint_findings={len(lint["findings"])} {[ (f["rule"], f["severity"]) for f in lint["findings"]]}')
print(f'{g}_{nn} r{k} model="{model}" files={nfiles}{lintsum} | {score}')
