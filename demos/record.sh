#!/usr/bin/env bash
# Records the demo tapes. Usage: demos/record.sh [tape-name...]
# Optional tools: vhs, ttyd, ffmpeg (see demos/README.md).
set -euo pipefail

[ "$#" -gt 0 ] || set -- dashboard quickstart workflow benchmark themes
for name in "$@"; do
  case $name in
    dashboard|quickstart|workflow|benchmark|themes) ;;
    *) echo "record: unknown tape: $name" >&2; exit 1 ;;
  esac
done

for tool in vhs ttyd ffmpeg; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "record: $tool is not installed, see demos/README.md" >&2
    exit 1
  }
done

toolkit=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd -P)
cd "$toolkit"
lock=docs/assets/.record.lock
lock_held=false
sandbox=
cleanup() {
  set +e
  if [ -n "$sandbox" ]; then
    rm -rf -- "$sandbox"
  fi
  if [ "$lock_held" = true ]; then
    rmdir "$lock"
  fi
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir -p docs/assets
if ! mkdir "$lock" 2>/dev/null; then
  echo "record: could not acquire recording lock: $lock" >&2
  exit 1
fi
lock_held=true

cargo build --locked --offline --release
mkdir -p docs/assets/demos docs/assets/screenshots
for name in "$@"; do
  sandbox=$(/bin/bash demos/setup.sh "${CARGO_TARGET_DIR:-$toolkit/target}/release/aoc")
  env -i HOME="$HOME" PATH="$PATH" TERM=xterm-256color LANG="${LANG:-C}" \
    AOC_DEMO_DIR="$sandbox" vhs "demos/$name.tape"
  rm -rf -- "$sandbox"
  sandbox=
done
