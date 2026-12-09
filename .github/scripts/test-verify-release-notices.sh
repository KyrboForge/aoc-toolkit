#!/usr/bin/env bash
# Offline self-test for verify-release-notices.sh using synthetic archives only.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
targets="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-apple-darwin aarch64-apple-darwin x86_64-pc-windows-msvc aarch64-pc-windows-msvc"
export EXPECTED_MPL_CRATES="mplone mpltwo"

mkdir "$work/repo"
printf 'Synthetic LICENSE\n' >"$work/repo/LICENSE"
printf 'name = "mplone"\nname = "mpltwo"\n' >"$work/repo/Cargo.lock"

# shellcheck disable=SC2016 # backticks are literal Markdown in the synthetic notices
# notice <target> <mode>: mode "ok" or a defect to inject.
notice() {
  printf '# Third-party notices for aoc-toolkit\n\nThird-party Cargo dependencies for `%s`. See LICENSE for the application license.\n\n' "$1"
  printf '## License: MIT\n\n- `dep 1.0.0` (declared: MIT)\n\n    Permission is hereby granted, free of charge\n\n'
  printf '## License: Apache-2.0\n\n- `dep2 1.0.0` (declared: Apache-2.0)\n\n    Apache License\n\n'
  printf '## License: MPL-2.0\n\n'
  printf -- '- `mplone 1.0.0` (declared: MPL-2.0) — [MPL Source Code Form](<https://crates.io/api/v1/crates/mplone/1.0.0/download>)\n\n'
  if [[ "$2" == nolink ]]; then printf -- '- `mpltwo 1.0.0` (declared: MPL-2.0)\n\n'
  else printf -- '- `mpltwo 1.0.0` (declared: MPL-2.0) — [MPL Source Code Form](<https://crates.io/api/v1/crates/mpltwo/1.0.0/download>)\n\n'; fi
  printf '    Mozilla Public License Version 2.0\n'
}

# build <dir> <defect>: defect in ok|nonotice|nolicense|badsum|nolink
build() {
  local out="$1" defect="$2" target stage name ext bin
  mkdir -p "$out"
  for target in $targets; do
    case "$target" in *windows*) ext=zip bin=aoc.exe;; *) ext=tar.gz bin=aoc;; esac
    name="aoc-toolkit-v0.0.0-$target"
    stage="$work/stage"; rm -rf "$stage"; mkdir "$stage"
    printf 'binary\n' >"$stage/$bin"; printf 'readme\n' >"$stage/README.md"
    cp "$work/repo/LICENSE" "$stage/LICENSE"
    [[ "$defect" == nonotice ]] || notice "$target" "$defect" >"$stage/THIRD_PARTY_NOTICES.md"
    [[ "$defect" != nolicense ]] || rm "$stage/LICENSE"
    if [[ $ext == zip ]]; then (cd "$stage" && zip -qr "$out/$name.zip" .); else tar -czf "$out/$name.tar.gz" -C "$stage" .; fi
    local sum; sum="$( (sha256sum "$out/$name.$ext" 2>/dev/null || shasum -a 256 "$out/$name.$ext") | cut -d ' ' -f 1)"
    printf '%s  %s\n' "$sum" "$name.$ext" >"$out/$name.$ext.sha256"
  done
  [[ "$defect" != badsum ]] || printf '%064d  aoc-toolkit-v0.0.0-x86_64-unknown-linux-gnu.tar.gz\n' 0 >"$out/aoc-toolkit-v0.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256"
}

check() { "$here/verify-release-notices.sh" "$1" "$work/repo" >/dev/null 2>&1; }
build "$work/ok" ok
check "$work/ok" || { echo "FAIL: valid assets rejected"; exit 1; }
for defect in nonotice nolicense badsum nolink; do
  build "$work/$defect" "$defect"
  if check "$work/$defect"; then echo "FAIL: $defect accepted"; exit 1; fi
done
echo "verify-release-notices self-test passed"
