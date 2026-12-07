"""Verify me-mcp over stdio: initialize -> tools/list -> tools/call lint_contract.
Usage:  python verify_stdio.py [--server-path P] -- <command that starts me-mcp>
Docker (server sees the contract at /work, the default path):
  python verify_stdio.py -- docker run -i --rm -e ME_LINT_ROOTS=/work -v "$PWD/me-lint/tests/fixtures/kya_cw_before:/work:ro" me-mcp
cargo install (pass the absolute contract dir and export ME_LINT_ROOTS to it; without ME_LINT_ROOTS me-mcp refuses to lint):
  python verify_stdio.py --server-path "$PWD/me-lint/tests/fixtures/kya_cw_before" -- me-mcp
Exit 0 when lint_contract reports at least one ME001 finding.
"""
import json, subprocess, sys, argparse

ap = argparse.ArgumentParser()
ap.add_argument("--server-path", default=None, help="path as seen by the server (docker: /work)")
ap.add_argument("cmd", nargs=argparse.REMAINDER)
a = ap.parse_args()
cmd = a.cmd[1:] if a.cmd and a.cmd[0] == "--" else a.cmd
if not cmd:
    sys.exit(__doc__)
path = a.server_path or "/work"

p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                     text=True, encoding="utf-8")
_id = 0
def rpc(method, params=None, notify=False):
    global _id
    m = {"jsonrpc": "2.0", "method": method}
    if params is not None: m["params"] = params
    if not notify:
        _id += 1; m["id"] = _id
    p.stdin.write(json.dumps(m) + "\n"); p.stdin.flush()
    if notify: return None
    while True:
        line = p.stdout.readline()
        if not line: sys.exit("server closed stdout; stderr: " + p.stderr.read())
        r = json.loads(line)
        if r.get("id") == _id: return r

r = rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "verify", "version": "0"}})
print("initialize ->", r["result"]["serverInfo"])
rpc("notifications/initialized", notify=True)
r = rpc("tools/list")
print("tools/list  ->", [t["name"] for t in r["result"]["tools"]])
r = rpc("tools/call", {"name": "lint_contract", "arguments": {"path": path}})
res = r["result"]
if res.get("isError"):
    sys.exit("lint_contract error: " + res["content"][0]["text"])
rep = json.loads(res["content"][0]["text"])
fs = rep.get("findings", [])
print("lint_contract ->", len(fs), "findings")
for f in fs:
    print(f"  {f.get('rule')} {f.get('severity')} {f.get('file')}:{f.get('line')}  {str(f.get('message'))[:90]}")
p.stdin.close(); p.terminate()
ok = any(f.get("rule") == "ME001" for f in fs)
print("RESULT:", "OK (ME001 reported)" if ok else "UNEXPECTED (no ME001)")
sys.exit(0 if ok else 1)
