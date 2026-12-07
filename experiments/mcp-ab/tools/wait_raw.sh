#!/bin/sh
# wait until file exists, is >3000 bytes, and unchanged for 12 s (sub-agent finished writing)
f="$1"; last=-1; stable=0
for i in $(seq 1 55); do
  if [ -f "$f" ]; then s=$(stat -c %s "$f"); if [ "$s" -gt 3000 ] && [ "$s" = "$last" ]; then stable=$((stable+2)); else stable=0; fi; last=$s; fi
  [ $stable -ge 12 ] && { echo "ready $s"; exit 0; }
  sleep 2
done; echo "timeout last=$last"; exit 1
