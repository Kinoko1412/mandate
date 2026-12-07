"""Call the real me-mcp `lint_contract` tool over stdio (JSON-RPC) on a candidate crate dir; print the tool's raw text result.
Usage: python -X utf8 tools/mcp_lint.py <crate_dir_under_runs>   (needs me-mcp built in volume mcpab-mcp-target, see SPEC.md)
No network is used by lint_contract. The crate dir must contain Cargo.toml + src/."""
import json, os, subprocess, sys
crate = os.path.abspath(sys.argv[1])
exp = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
runs = os.path.join(exp, "runs")
rel = os.path.relpath(crate, runs).replace("\\", "/")
cmd = ["docker", "run", "--rm", "-i", "--name", "mcpab-mcp", "-v", runs + ":/cands:ro", "-v", "mcpab-mcp-target:/t:ro",
       "-e", "ME_LINT_ROOTS=/cands", "rust:1-slim-bookworm", "/t/release/me-mcp"]
env = dict(os.environ, MSYS_NO_PATHCONV="1")
p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=True, encoding="utf-8")
_id = 0
def call(method, params=None, notify=False):
    global _id
    msg = {"jsonrpc": "2.0", "method": method}
    if params is not None: msg["params"] = params
    if not notify: _id += 1; msg["id"] = _id
    p.stdin.write(json.dumps(msg) + "\n"); p.stdin.flush()
    if notify: return None
    while True:
        line = p.stdout.readline()
        if not line: raise SystemExit("server closed: " + p.stderr.read()[-800:])
        r = json.loads(line)
        if r.get("id") == _id: return r
call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "mcp-ab", "version": "0"}})
call("notifications/initialized", notify=True)
r = call("tools/call", {"name": "lint_contract", "arguments": {"path": "/cands/" + rel}})["result"]
print(r["content"][0]["text"])
p.stdin.close(); p.wait(timeout=30)
sys.exit(1 if r.get("isError") else 0)
