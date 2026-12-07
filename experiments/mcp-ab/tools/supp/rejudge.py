"""python rejudge.py : re-judge every existing round of the supplementary batches 1-2 (groups r sb hb hc g hr) with the fixed
run_judge.sh (commit 687ae01), overwriting judge_round<k>/. Same mkdir lock as process_supp.py (one mcpab2-judge container at a time).
Writes runs/supp_20261207/rejudge_log.txt: old vs new score line per round."""
import glob, json, os, re, subprocess, sys, time
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(os.path.dirname(here))
base = os.path.join(root, 'runs', 'supp_20261207')
LOCK = os.environ.get('MCPAB2_LOCK') or os.path.join(os.environ.get('TEMP', '/tmp'), 'mcpab2.lock')
def line(p):
    if not os.path.exists(p): return 'none'
    s = json.load(open(p)); return ' '.join(f'{k}={v}' for k, v in s['results'].items())
log = open(os.path.join(base, 'rejudge_log.txt'), 'w', encoding='utf8')
for run in sorted(glob.glob(os.path.join(base, '*_*'))):
    name = os.path.basename(run)
    if not re.fullmatch(r'(r|sb|hb|hc|g|hr)_\d\d', name): continue
    for rd in sorted(glob.glob(os.path.join(run, 'round*'))):
        k = re.search(r'round(\d+)$', rd).group(1)
        if not os.path.isdir(os.path.join(rd, 'src')): continue
        jd = os.path.join(run, f'judge_round{k}'); old = line(os.path.join(jd, 'score.json'))
        while True:
            try: os.mkdir(LOCK); break
            except FileExistsError: time.sleep(3)
        try:
            p = subprocess.run(['sh', os.path.join(root, 'run_judge.sh'), rd, jd], capture_output=True, text=True,
                               env=dict(os.environ, CONTAINER_NAME='mcpab2-judge'))
        finally: os.rmdir(LOCK)
        new = line(os.path.join(jd, 'score.json'))
        log.write(f'{name} r{k} {"SAME" if old == new else "CHANGED"}\n  old: {old}\n  new: {new}\n'); log.flush()
        print(name, k, 'SAME' if old == new else 'CHANGED', flush=True)
print('REJUDGE_DONE')
