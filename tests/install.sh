#!/bin/sh
# Offline installer contract checks using a fake curl and a synthetic archive.
set -eu
root=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/aoc-installer-test.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp/tools" "$tmp/source" "$tmp/dist"
cat > "$tmp/tools/uname" <<'EOF'
#!/bin/sh
case "$1" in -m) echo x86_64 ;; -s) echo Linux ;; *) exit 1 ;; esac
EOF
cat > "$tmp/tools/curl" <<'EOF'
#!/bin/sh
set -eu
out=
url=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output) out=$2; shift 2 ;;
        --write-out|--proto|--proto-redir) shift 2 ;;
        https://*) url=$1; shift ;;
        *) shift ;;
    esac
done
case "$url" in
    */releases/latest) printf '%s' 'https://github.com/KyrboForge/aoc-toolkit/releases/tag/v1.2.3' ;;
    */releases/download/v1.2.3/*) cp "$FIXTURES/${url##*/}" "$out" ;;
    *) exit 1 ;;
esac
EOF
cat > "$tmp/source/aoc" <<'EOF'
#!/bin/sh
[ "$1" = --version ] || exit 1
echo 'aoc 1.2.3'
EOF
chmod +x "$tmp/tools/uname" "$tmp/tools/curl" "$tmp/source/aoc"
asset=aoc-toolkit-v1.2.3-x86_64-unknown-linux-gnu.tar.gz
tar -czf "$tmp/dist/$asset" -C "$tmp/source" .
if command -v sha256sum >/dev/null 2>&1; then
    (cd "$tmp/dist" && sha256sum "$asset" > "$asset.sha256")
else
    (cd "$tmp/dist" && shasum -a 256 "$asset" > "$asset.sha256")
fi
export FIXTURES="$tmp/dist"
export PATH="$tmp/tools:$PATH"
run() { sh "$root/install.sh" --bin-dir "$tmp/bin" "$@"; }
reject() { if run "$@"; then echo 'Expected installer failure' >&2; exit 1; fi; }

sh -n "$root/install.sh"
run --help
run
[ "$("$tmp/bin/aoc" --version)" = 'aoc 1.2.3' ]
reject
run --version 1.2.3 --force
cp "$tmp/bin/aoc" "$tmp/original"
printf 'corrupt' >> "$tmp/dist/$asset"
reject --version v1.2.3 --force
cmp "$tmp/bin/aoc" "$tmp/original"
reject --version '../invalid'
reject --version 'v1.2.3
../invalid'
rm "$tmp/bin/aoc"
printf 'not an executable\n' > "$tmp/bin/aoc"
reject --force
[ "$(cat "$tmp/bin/aoc")" = "not an executable" ]
rm "$tmp/bin/aoc"
ln -s "$tmp/original" "$tmp/bin/aoc"
reject --force
[ -L "$tmp/bin/aoc" ]
