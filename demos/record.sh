#!/usr/bin/env bash
# Records the demo tapes. Usage: demos/record.sh [tape-name...]
# Requires vhs and ffmpeg; ttyd is optional (VHS 2.0 does not need it) and gifsicle
# optimizes GIFs when installed (see demos/README.md). Nothing is uploaded.
set -euo pipefail

# Without arguments, record only the published GIFs.
[[ "$#" -gt 0 ]] || set -- hero benchmark workflow
for name in "$@"; do
  case $name in
    hero|benchmark|workflow|watch|submit|quickstart|tests|themes) ;;
    *) echo "record: unknown tape: $name" >&2; exit 1 ;;
  esac
done

for tool in vhs ffmpeg; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "record: $tool is not installed, see demos/README.md" >&2
    exit 1
  }
done

have_gifsicle=true
command -v gifsicle >/dev/null 2>&1 || {
  have_gifsicle=false
  echo "record: warning: gifsicle not found, GIFs are not optimized (brew install gifsicle)" >&2
}

toolkit=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd -P)
cd "$toolkit"
lock=docs/assets/.record.lock
lock_held=false
sandbox=
cleanup() {
  set +e
  if [[ -n "$sandbox" ]]; then
    rm -rf -- "$sandbox"
  fi
  if [[ "$lock_held" = true ]]; then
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

# Release speed, but with live submission compiled out: recordings must never be able to send.
CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo build --locked --offline --release
mkdir -p docs/assets/demos docs/assets/screenshots
for name in "$@"; do
  sandbox=$(/bin/bash demos/setup.sh "${CARGO_TARGET_DIR:-$toolkit/target}/release/aoc")
  env -i HOME="$HOME" PATH="$PATH" TERM=xterm-256color LANG="${LANG:-C}" \
    AOC_DEMO_DIR="$sandbox" vhs "demos/$name.tape"
  rm -rf -- "$sandbox"
  sandbox=
  # Optimize every GIF the tape writes, deterministically, and report sizes.
  while read -r _ gif; do
    case $gif in *.gif) ;; *) continue ;; esac
    before=$(wc -c <"$gif" | tr -d ' ')
    if [[ "$have_gifsicle" = true ]]; then
      gifsicle -O3 --lossy=80 --colors 128 --no-comments --no-names -o "$gif.opt" "$gif"
      mv -- "$gif.opt" "$gif"
    fi
    echo "record: $gif $before -> $(wc -c <"$gif" | tr -d ' ') bytes"
  done < <(grep '^Output ' "demos/$name.tape")
done
