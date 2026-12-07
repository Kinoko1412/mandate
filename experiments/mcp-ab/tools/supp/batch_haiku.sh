#!/bin/sh
# runs hb/hc 02..10 alternately, one claude -p at a time, 20 s apart
cd "$(dirname "$0")/../.." || exit 1
for nn in 02 03 04 05 06 07 08 09 10; do
  for g in hb hc; do sh tools/supp/run_haiku.sh $g $nn; sleep 20; done
done
echo BATCH_DONE
