#!/bin/sh
# Run any command inside the rust:1-slim-bookworm container (native Windows gnu toolchain cannot build).
# Usage: ./docker.sh "cargo test"   |   KEYS=/path/keys.json ./docker.sh "..." mounts keys read-only at /keys.json
# Env passthrough: any ME_* variable already exported in the calling shell, plus ME_LINT_ROOTS.
# Optional: TARGET_VOL / REGISTRY_VOL (cache volume names), EXTRA_MOUNTS (raw extra docker args, e.g. "-v C:/x:/repo:ro").
HERE="$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd)"
KEYARGS=""
if [ -n "$KEYS" ]; then KEYARGS="-v $KEYS:/keys.json:ro"; fi
MSYS_NO_PATHCONV=1 docker run --rm -i --name "${CONTAINER_NAME:-harbor-build}" \
  -v "$HERE:/src" -v "${TARGET_VOL:-harbor-target}:/src/target" -v "${REGISTRY_VOL:-harbor-cargo-registry}:/usr/local/cargo/registry" \
  $KEYARGS $EXTRA_MOUNTS -e ME_KEYS_FILE -e ME_KEY_ROLE -e ME_MNEMONIC -e ME_REST_URL -e ME_CHAIN_ID -e ME_LINT_ROOTS -e CARGO_BUILD_JOBS \
  -w /src rust:1-slim-bookworm sh -c "$*"
