"""Drive me-mcp over stdio JSON-RPC: initialize -> tools/list -> tools/call x3 (testnet).
Usage: python -X utf8 scripts/mcp_smoke.py <keys.json> <role> <to_address> <amount_umec> <did_address>
Only the *address* fields of the key file are read here; the server container reads the mnemonic itself.
"""
import json, os, subprocess, sys

keys, role, to, amount, did_addr = sys.argv[1:6]
env = dict(os.environ, KEYS=keys, ME_KEYS_FILE="/keys.json", ME_KEY_ROLE=role, CONTAINER_NAME="harbor-mcp-smoke")
here = os.path.dirname(os.path.abspath(__file__))
p = subprocess.Popen([os.environ.get("GIT_BASH", r"C:\Program Files\Gitinash.exe"), os.path.join(here, "..", "docker.sh"), "target/release/me-mcp"],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=True, encoding="utf-8")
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
        if not line: raise SystemExit("server closed: " + p.stderr.read()[-500:])
        r = json.loads(line)
        if r.get("id") == _id: return r
def tool(name, args):
    r = call("tools/call", {"name": name, "arguments": args})
    return r.get("result") or r

print("initialize:", json.dumps(call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "smoke", "version": "0"}})["result"]["serverInfo"]))
call("notifications/initialized", notify=True)
print("tools:", [t["name"] for t in call("tools/list")["result"]["tools"]])
r = tool("get_me_id_status", {"address": did_addr}); print("get_me_id_status:", r["content"][0]["text"], "isError=", r.get("isError"))
r = tool("send_mec", {"to": to, "amount_umec": 10_000_000}); print("send_mec(over cap):", r["content"][0]["text"], "isError=", r.get("isError"))
r = tool("send_mec", {"to": to, "amount_umec": int(amount)}); txt = r["content"][0]["text"]; print("send_mec:", txt, "isError=", r.get("isError"))
h = json.loads(txt)["tx"]["hash"]
r = tool("get_tx", {"hash": h}); print("get_tx:", r["content"][0]["text"], "isError=", r.get("isError"))
p.stdin.close(); p.wait(timeout=20)
