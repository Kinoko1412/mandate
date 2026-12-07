#!/bin/sh
# usage: step.sh g nn k  -> wait for raw_round<k>, process, and (if lint findings remain) print the feedback message for round k+1
cd "$(dirname "$0")/.." || exit 1
tools/wait_raw.sh runs/full/$1_$2/raw_round$3.txt || exit 1
python -X utf8 tools/process_round.py $1 $2 $3 | tee runs/full/$1_$2/step_round$3.txt
case "$1" in c|d) if ! grep -q 'lint_findings=0' runs/full/$1_$2/step_round$3.txt; then echo ----FEEDBACK----; python -X utf8 tools/mkfeedback.py $1 $2 $3; fi;; esac
