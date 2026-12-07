#!/bin/sh
# runs r/sb 01..10 alternately (r_01 was the pilot, run by hand first), one claude -p at a time, 20 s apart
cd "$(dirname "$0")/../.." || exit 1
for nn in 01 02 03 04 05 06 07 08 09 10; do
  for g in r sb; do [ "$g$nn" = r01 ] && continue;  sh tools/supp/run_sonnet.sh $g $nn; sleep 20; done
done
echo BATCH_DONE
