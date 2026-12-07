"""Drive me-mcp over stdio: initialize -> tools/list -> lint_contract (allowed path) -> lint_contract (refused path).
Usage: python -X utf8 scripts/mcp_lint_smoke.py <repo_root> [contract_subdir=contracts/kya-cw]
Needs target/release/me-mcp already built in the TARGET_VOL volume (default melint-target). No network is used.
"""
import json, os, subprocess, sys

repo = os.path.abspath(sys.argv[1])
sub = sys.argv[2] if len(sys.argv) > 2 else "contracts/kya-cw"
env = dict(os.environ, CONTAINER_NAME="harbor-melint-smoke", TARGET_VOL=os.environ.get("TARGET_VOL", "melint-target"),
           EXTRA_MOUNTS=f"-v {repo}:/repo:ro", ME_LINT_ROOTS="/repo/contracts", MSYS_NO_PATHCONV="1")
here = os.path.dirname(os.path.abspath(__file__))
bash = os.environ.get("GIT_BASH", r"C:\Program Files\Git\bin\bash.exe")
p = subprocess.Popen([bash, os.path.join(here, "..", "docker.sh"), "target/release/me-mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.PIPE, env=env, text=True, encoding="utf-8")
_id = 0
def call(method, params=None, notify=False):
    global _id
    msg = {"jsonrpc": "2.0", "method": method}
    if params is not None: msg["params"] = params
    if not notify:
        _id += 1; msg["id"] = _id
    p.stdin.write(json.dumps(msg) + "\n"); p.stdin.flush()
    if notify: return None
    while True:
        line = p.stdout.readline()
        if not line: raise SystemExit("server closed: " + p.stderr.read()[-800:])
        r = json.loads(line)
        if r.get("id") == _id: return r
call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "lint-smoke", "version": "0"}})
call("notifications/initialized", notify=True)
print("tools:", [t["name"] for t in call("tools/list")["result"]["tools"]])
r = call("tools/call", {"name": "lint_contract", "arguments": {"path": "/repo/" + sub}})["result"]
print("lint_contract isError=", r.get("isError"))
rep = json.loads(r["content"][0]["text"])
print(json.dumps({k: rep[k] for k in ("files_scanned", "summary")}), )
for f in rep["findings"]:
    print(f'  {f["severity"]} {f["rule"]} {f["file"]}:{f["line"]}:{f["column"]} ({f["symbol"]})')
r = call("tools/call", {"name": "lint_contract", "arguments": {"path": "/repo"}})["result"]
print("outside roots ->", r.get("isError"), r["content"][0]["text"])
r = call("tools/call", {"name": "lint_contract", "arguments": {"path": "/repo/contracts/../harbor"}})["result"]
print("dotdot ->", r.get("isError"), r["content"][0]["text"])
p.stdin.close(); p.wait(timeout=30)
