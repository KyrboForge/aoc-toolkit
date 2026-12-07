#!/usr/bin/env bash
# Builds a throwaway, offline demo sandbox with the real `aoc` binary.
# Usage: demos/setup.sh <absolute-sandbox-dir> <aoc-binary>
set -euo pipefail

die() {
  echo "demo setup: $*" >&2
  exit 1
}

[ "$#" -eq 2 ] || die "usage: setup.sh <absolute-sandbox-dir> <aoc-binary>"
sandbox=$1
aoc_binary=$2
demos=$(cd "$(dirname "$0")" && pwd)
toolkit=$(dirname "$demos")
fixtures=$demos/fixtures
marker=.aoc-demo-sandbox

case $sandbox in
  /*) ;;
  *) die "sandbox must be an absolute path" ;;
esac
# The path is written unquoted into env.sh and shown on screen.
case $sandbox in
  *[!A-Za-z0-9/._-]*) die "sandbox path may only contain letters, digits, / . _ -" ;;
esac
[ -x "$aoc_binary" ] || die "aoc binary is not executable: $aoc_binary"

if [ -e "$sandbox" ] || [ -L "$sandbox" ]; then
  if [ -L "$sandbox" ] || [ ! -O "$sandbox" ] || [ ! -f "$sandbox/$marker" ]; then
    die "refusing to touch $sandbox: this script did not create it"
  fi
  rm -rf "$sandbox"
fi
mkdir "$sandbox" # fails on a race instead of reusing someone else's directory
: >"$sandbox/$marker"
mkdir "$sandbox/bin" "$sandbox/home" "$sandbox/tmp" "$sandbox/toolkit" "$sandbox/.cargo" "$sandbox/aoc-demo"

cp "$aoc_binary" "$sandbox/bin/aoc"
# A local copy keeps the checkout location out of cargo's terminal output.
cp -R "$toolkit/Cargo.toml" "$toolkit/Cargo.lock" "$toolkit/src" "$toolkit/templates" "$sandbox/toolkit/"
# Generated projects stay untouched; cargo redirects the toolkit dependency here.
printf '[patch.crates-io]\naoc-toolkit = { path = "toolkit" }\n' >"$sandbox/.cargo/config.toml"

# Pin the toolchain locations before HOME moves into the sandbox.
{
  printf 'export CARGO_HOME=%q\n' "${CARGO_HOME:-$HOME/.cargo}"
  printf 'export RUSTUP_HOME=%q\n' "${RUSTUP_HOME:-$HOME/.rustup}"
  printf 'export CARGO_TARGET_DIR=%q\n' "${AOC_DEMO_TARGET_DIR:-$sandbox/target}"
  cat <<ENV
export AOC_DEMO_DIR=$sandbox
export HOME=$sandbox/home
export XDG_CONFIG_HOME=$sandbox/home/.config
export XDG_DATA_HOME=$sandbox/home/.local/share
export XDG_CACHE_HOME=$sandbox/home/.cache
export TMPDIR=$sandbox/tmp
export PATH=$sandbox/bin:\$PATH
export AOC_TOOLKIT_CACHE_DIR=$sandbox/cache
export SESSION_ID=demo-session
export CARGO_NET_OFFLINE=true
export HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9
export http_proxy=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9
export NO_PROXY= no_proxy=
export COLORTERM=truecolor
unset AOC_THEME AOC_ICONS NO_COLOR ALL_PROXY all_proxy
PS1='$ '
ENV
} >"$sandbox/env.sh"
# shellcheck disable=SC1091
. "$sandbox/env.sh"

# Synthetic account: the cache maps the fake session to a fake account id.
if command -v sha256sum >/dev/null 2>&1; then
  fingerprint=$(printf %s "$SESSION_ID" | sha256sum)
else
  fingerprint=$(printf %s "$SESSION_ID" | shasum -a 256)
fi
cache=$AOC_TOOLKIT_CACHE_DIR
mkdir -p "$cache/sessions" "$cache/inputs/123/2024" "$cache/stars/123"
printf 123 >"$cache/sessions/${fingerprint%% *}.txt"
for day in 1 2 3; do
  cp "$fixtures/data/day$day.txt" "$cache/inputs/123/2024/$day.txt"
done
cp "$fixtures/stars-2024.json" "$cache/stars/123/2024.json"

# The directory name is the benchmark history project id used by the fixtures.
cd "$sandbox/aoc-demo"
aoc init --name aoc-demo
cp "$sandbox/toolkit/Cargo.lock" Cargo.lock
for day in 1 2 3; do
  aoc new --year 2024 --day "$day"
done
cp "$fixtures/solvers/day1.rs" src/2024/day1.rs
cp "$fixtures/solvers/day2.rs" src/2024/day2.rs
# Day 3 keeps the generated template (registered, never run); day 4 has no solver.

expect_failure() {
  if "$@"; then
    die "expected this command to fail: $*"
  fi
}
aoc run --year 2024 --day 1
expect_failure aoc run --year 2024 --day 2
aoc test --year 2024 --day 1
expect_failure aoc test --year 2024 --day 2

mkdir -p .aoc-toolkit/benchmarks/rust/runs
cp "$fixtures"/benchmarks/*.json .aoc-toolkit/benchmarks/rust/runs/
aoc bench history >/dev/null

echo "demo sandbox ready: $sandbox (source env.sh, then cd aoc-demo)"
