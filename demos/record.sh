#!/usr/bin/env bash
# Records the demo tapes. Usage: demos/record.sh [tape-name...]
# Optional tools: vhs, ttyd, ffmpeg (see demos/README.md).
set -euo pipefail

toolkit=$(cd "$(dirname "$0")/.." && pwd)
for tool in vhs ttyd ffmpeg; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "record: $tool is not installed, see demos/README.md" >&2
    exit 1
  }
done
[ "$#" -gt 0 ] || set -- dashboard quickstart workflow benchmark themes

cd "$toolkit"
cargo build --locked --release
export AOC_DEMO_DIR=${AOC_DEMO_DIR:-/tmp/aoc-toolkit-demo}
mkdir -p docs/assets/demos docs/assets/screenshots
for name in "$@"; do
  # A fresh sandbox per tape, so tapes do not depend on each other.
  bash demos/setup.sh "$AOC_DEMO_DIR" "${CARGO_TARGET_DIR:-$toolkit/target}/release/aoc"
  vhs "demos/$name.tape"
done
