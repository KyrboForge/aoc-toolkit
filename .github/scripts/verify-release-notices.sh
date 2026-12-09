#!/usr/bin/env bash
# Verify-only check of downloaded release assets (issue #105).
# usage: verify-release-notices.sh <assets-dir> <repo-root>
# Env: EXPECTED_MPL_CRATES (space-separated names; default: MPL-2.0 crates of the locked graph, see docs/releasing.md).
# Archives are treated as untrusted data: nothing is executed, members are only listed or streamed.
set -euo pipefail
dir="${1:?assets directory}" root="${2:?repository root}"
mpl_crates="${EXPECTED_MPL_CRATES:-cssparser cssparser-macros dtoa-short option-ext selectors}"
fail() { echo "::error::$*" >&2; exit 1; }
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1; }

[[ -d "$dir" && -f "$root/LICENSE" && -f "$root/Cargo.lock" ]] || fail "Bad directory or repository root"
for crate in $mpl_crates; do
  [[ "$crate" =~ ^[A-Za-z0-9_-]+$ ]] || fail "Invalid crate name"
  grep -qxF "name = \"$crate\"" "$root/Cargo.lock" || fail "MPL crate $crate is not in Cargo.lock; update EXPECTED_MPL_CRATES"
done

targets="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-apple-darwin aarch64-apple-darwin x86_64-pc-windows-msvc aarch64-pc-windows-msvc"
prefix=""
for target in $targets; do
  case "$target" in
    *windows*) ext=zip binary=aoc.exe;;
    *) ext=tar.gz binary=aoc;;
  esac
  found=("$dir"/*-"$target"."$ext")
  [[ ${#found[@]} -eq 1 && -f "${found[0]}" && ! -L "${found[0]}" ]] || fail "Expected exactly one $target .$ext archive"
  path="${found[0]}" archive="$(basename "$path")"
  p="${archive%-"$target"."$ext"}"
  [[ -n "$p" && ( -z "$prefix" || "$p" == "$prefix" ) ]] || fail "Inconsistent asset prefix in $archive"
  prefix="$p"

  # Checksum: exact "<hash>  <name>\n" for the final archive, LF only.
  [[ -f "$path.sha256" && ! -L "$path.sha256" ]] || fail "Missing checksum for $archive"
  [[ "$(printf '%s  %s\n' "$(sha256 "$path")" "$archive")" == "$(cat "$path.sha256")" ]] || fail "Invalid checksum for $archive"
  [[ "$(wc -l <"$path.sha256" | tr -d ' ')" == 1 ]] || fail "Checksum for $archive is not one LF line"
  if grep -q $'\r' "$path.sha256"; then fail "Checksum for $archive contains CR"; fi

  # Inventory: exactly these four regular files (tar lists them as ./name, zip as name).
  case "$ext" in
    zip) names="$(unzip -Z1 "$path")"; extract() { unzip -p "$path" "$1"; };;
    *) names="$(tar -tzf "$path" | sed 's|^\./||' | grep -vx '')"; extract() { tar -xOzf "$path" "./$1" 2>/dev/null || tar -xOzf "$path" "$1"; };;
  esac
  [[ "$(printf '%s\n' "$names" | sort | tr '\n' ' ')" == "LICENSE README.md THIRD_PARTY_NOTICES.md $binary " ]] || fail "Unexpected inventory in $archive: ${names//$'\n'/ }"

  # Compare through temp files: command substitution would strip trailing newlines.
  tmp="$(mktemp)"; trap 'rm -f "$tmp"' EXIT
  extract README.md >"$tmp"; [[ -s "$tmp" ]] || fail "Empty README.md in $archive"
  extract LICENSE >"$tmp"; cmp -s "$tmp" "$root/LICENSE" || fail "LICENSE in $archive differs from the repository LICENSE"
  extract THIRD_PARTY_NOTICES.md >"$tmp"
  [[ -s "$tmp" ]] || fail "Empty THIRD_PARTY_NOTICES.md in $archive"
  if grep -q $'\r' "$tmp"; then fail "Notice in $archive contains CR"; fi
  [[ "$(head -n 1 "$tmp")" == '# Third-party notices for aoc-toolkit' ]] || fail "Notice heading in $archive"
  grep -qF "for \`$target\`" "$tmp" || fail "Notice in $archive is not for $target"
  # Only section titles can signal an unresolved license; license bodies legitimately say "unknown".
  titles="$(grep -E '^## ' "$tmp" || true)"
  if grep -qE '\b(UNKNOWN|UNLICENSED|UNACCEPTED|NOASSERTION)\b' <<<"$titles"; then fail "Unresolved license in $archive"; fi
  grep -qE '^## License: (Apache-2.0|MIT)$' "$tmp" || fail "No license sections in $archive"
  grep -qF 'Apache License' "$tmp" || fail "Apache-2.0 text missing in $archive"
  grep -qF 'Permission is hereby granted' "$tmp" || fail "MIT text missing in $archive"
  grep -qF 'Mozilla Public License Version 2.0' "$tmp" || fail "MPL-2.0 text missing in $archive"
  if grep -qE '/(Users|home|private|runner|opt)/|[A-Za-z]:\\|file://' "$tmp"; then fail "Absolute path in notice of $archive"; fi
  for crate in $mpl_crates; do
    rows="$(grep -E '^- `' "$tmp" | grep -F "\`$crate " || true)"
    grep -qE '\[MPL Source Code Form\]\(<https://[^ <>]+>\)' <<<"$rows" || fail "$crate lacks an MPL Source Code Form link in $archive"
  done
  # Every MPL-2.0 row, including crates not listed above, needs a source link.
  awk '/^## /{mpl=($0=="## License: MPL-2.0")} mpl && /^- `/ && !/\[MPL Source Code Form\]\(<https:\/\/[^ <>]+>\)/{bad=1} END{exit bad}' "$tmp" || fail "MPL-2.0 row without source link in $archive"
done
[[ "$(find "$dir" -type f | wc -l | tr -d ' ')" == 12 ]] || fail "Expected exactly 12 files in $dir"
echo "Verified $prefix: 6 archives with third-party notices"
