#!/bin/sh
# usage: batch_single.sh <group> <model-id>  -- runs <group>_01..10 sequentially, 20 s apart
cd "$(dirname "$0")/../.." || exit 1
for nn in 01 02 03 04 05 06 07 08 09 10; do sh tools/supp/run_single.sh $1 $nn $2; sleep 20; done
echo BATCH_DONE $1
