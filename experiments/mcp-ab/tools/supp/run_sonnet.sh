#!/bin/sh
# usage: run_sonnet.sh <r|sb> <nn>  -- one fresh `claude -p --model $SONNET_MODEL` session per run, single round (no lint).
set -u
G=$1; NN=$2; MODEL=${SONNET_MODEL:-claude-sonnet-5-5}
EXP="$(cd "$(dirname "$0")/../.." && pwd)"; RUN="$EXP/runs/supp_20261207/${G}_${NN}"
python -X utf8 "$EXP/tools/supp/mkprompt_supp.py" "$G" "$NN" > /dev/null
cd "$RUN" || exit 1
claude -p --model $MODEL --tools Write --allowedTools Write --strict-mcp-config --output-format json < prompt_round1.txt > cli_round1.json 2> cli_round1.err
python -X utf8 "$EXP/tools/supp/process_supp.py" "$G" "$NN" 1
