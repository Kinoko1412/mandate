#!/bin/sh
# usage: run_haiku.sh <hb|hc> <nn>   -- one fresh `claude -p` session per run; (hc) lint loop via --resume, max 5 rounds.
# claude -p is given only the Write tool (--tools Write), no MCP servers (--strict-mcp-config), cwd = the run dir.
set -u
G=$1; NN=$2; MODEL=${HAIKU_MODEL:-claude-haiku-5-5}
EXP="$(cd "$(dirname "$0")/../.." && pwd)"; RUN="$EXP/runs/supp_20261207/${G}_${NN}"
[ -n "${START_K:-}" ] || python -X utf8 "$EXP/tools/supp/mkprompt_supp.py" "$G" "$NN" > /dev/null
cd "$RUN" || exit 1
CP="claude -p --model $MODEL --tools Write --allowedTools Write --strict-mcp-config --output-format json"
[ -n "${START_K:-}" ] || $CP < prompt_round1.txt > cli_round1.json 2> cli_round1.err
python -X utf8 "$EXP/tools/supp/inline_fallback.py" . 1
SID=$(python -X utf8 -c "import json,sys;print(json.load(open('cli_round1.json',encoding='utf8'))['session_id'])")
k=${START_K:-1}
while :; do
  [ -f raw_round$k.txt ] || { echo "${G}_${NN} r$k: NO RAW FILE, stop"; echo "${G}_${NN} r$k NO_RAW" > step_round$k.txt; break; }
  python -X utf8 "$EXP/tools/supp/process_supp.py" "$G" "$NN" $k
  [ "$G" = hc ] || break
  grep -q 'lint_findings=0' step_round$k.txt && break
  [ $k -ge 5 ] && break
  python -X utf8 "$EXP/tools/supp/mkfeedback_supp.py" "$G" "$NN" $k > /dev/null
  sleep 15
  k=$((k+1))
  $CP --resume "$SID" < feedback_round$k.txt > cli_round$k.json 2> cli_round$k.err
  python -X utf8 "$EXP/tools/supp/inline_fallback.py" . $k
done
