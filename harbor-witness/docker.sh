#!/bin/sh
# Run a command in rust:1-slim-bookworm with this folder mounted at /src. Own volumes (hw-*) so other agents' caches are untouched.
# Usage: ./docker.sh "cargo test"   (override volumes/container with TARGET_VOL, REGISTRY_VOL, CONTAINER_NAME)
HERE="$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd)"
KEYARGS=""
if [ -n "$KEYS" ]; then KEYARGS="-v $KEYS:/keys.json:ro"; fi
MSYS_NO_PATHCONV=1 docker run --rm -i --name "${CONTAINER_NAME:-hw-build}" \
  -v "$HERE:/src" -v "${TARGET_VOL:-hw-target}:/src/contract/target" -v "${REGISTRY_VOL:-hw-cargo-registry}:/usr/local/cargo/registry" \
  $KEYARGS -e CARGO_BUILD_JOBS=2 -w /src/contract rust:1-slim-bookworm sh -c "$*"
