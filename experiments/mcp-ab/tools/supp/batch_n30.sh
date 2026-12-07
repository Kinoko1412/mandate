#!/bin/sh
# usage: batch_n30.sh <ng|nl>  -- preregistered n=30 arm, Sonnet 5.5 via claude -p, runs 01..30 in order, 20 s apart.
# ng: single round (run_single.sh); nl: lint loop (run_loop.sh). Results are not inspected until both arms finish.
cd "$(dirname "$0")/../.." || exit 1
for i in $(seq 1 30); do nn=$(printf %02d $i)
  case "$1" in ng) sh tools/supp/run_single.sh ng $nn claude-sonnet-5-5;; nl) sh tools/supp/run_loop.sh nl $nn claude-sonnet-5-5;; esac
  sleep 20
done
echo BATCH_DONE $1
