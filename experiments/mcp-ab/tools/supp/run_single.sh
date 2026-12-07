#!/bin/sh
# usage: run_single.sh <group> <nn> <model-id>  -- one fresh `claude -p` session, single round (no lint), inline-reply fallback.
set -u
G=$1; NN=$2; MODEL=$3
EXP="$(cd "$(dirname "$0")/../.." && pwd)"; RUN="$EXP/runs/supp_20261207/${G}_${NN}"
python -X utf8 "$EXP/tools/supp/mkprompt_supp.py" "$G" "$NN" > /dev/null
cd "$RUN" || exit 1
claude -p --model $MODEL --tools Write --allowedTools Write --strict-mcp-config --output-format json < prompt_round1.txt > cli_round1.json 2> cli_round1.err
python -X utf8 "$EXP/tools/supp/inline_fallback.py" . 1
[ -f raw_round1.txt ] || { echo "${G}_${NN} r1 NO_RAW" | tee step_round1.txt; exit 0; }
python -X utf8 "$EXP/tools/supp/process_supp.py" "$G" "$NN" 1
