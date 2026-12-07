#!/bin/sh
# Usage: ./run_judge.sh <candidate_dir_with_src/> <out_dir>
# Judges one candidate contract (its src/ replaces judge/src). Runs inside docker (own volumes mcpab-target / mcpab-registry),
# no network access to ME chain (the only network use is crates.io on first build).
# Writes <out_dir>/judge_log.txt (raw cargo output), <out_dir>/judge_wasm.json, and prints score line.
set -u
HERE="$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd)"
CAND="$(cd "$1" && pwd -W 2>/dev/null || pwd)"
OUT="$(mkdir -p "$2" && cd "$2" && pwd -W 2>/dev/null || pwd)"
MSYS_NO_PATHCONV=1 docker run --rm -i --name "${CONTAINER_NAME:-mcpab-judge}" \
  -v "$HERE/judge:/judge:ro" -v "$CAND:/cand:ro" -v "$OUT:/out" \
  -v mcpab-target:/target -v mcpab-registry:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/target/judge -e CARGO_BUILD_JOBS=2 \
  mcpab-judge:1 sh -c '
set -u
rm -rf /work && mkdir /work && cp -r /judge/Cargo.toml /judge/Cargo.lock /judge/tests /work/ && cp -r /cand/src /work/src
cd /work
cargo test --test attack -- --test-threads=1 > /out/judge_log.txt 2>&1; echo "cargo_test_exit=$?" >> /out/judge_log.txt
rm -f /target/judge/wasm32-unknown-unknown/release/me_payment.wasm /out/me_payment.wasm
RUSTFLAGS="-C link-arg=--import-undefined" cargo build --release --target wasm32-unknown-unknown --lib > /out/judge_wasm_build.txt 2>&1; wexit=$?; echo "wasm_build_exit=$wexit" >> /out/judge_wasm_build.txt
# copy only a wasm built by THIS run (2026-12-07 fix: a failed build used to pick up the wasm of the previous candidate from the shared volume) - no single quotes inside this sh -c block
[ "$wexit" = 0 ] && cp /target/judge/wasm32-unknown-unknown/release/me_payment.wasm /out/me_payment.wasm 2>/dev/null
' 
rm -f "$OUT/judge_wasm.json"
if [ -f "$OUT/me_payment.wasm" ]; then python -X utf8 "$HERE/tools/wasm_float_scan.py" "$OUT/me_payment.wasm" > "$OUT/judge_wasm.json"; else echo '{"error":"no wasm built"}' > "$OUT/judge_wasm.json"; fi
python -X utf8 "$HERE/tools/score.py" "$OUT"
