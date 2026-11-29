#!/bin/sh
# The file of escouade-connector for a release (RP-6, docs/PRIVATE-NETWORK.md § 4.6), and its SHA-256 beside it; the
# Release signs it afterwards (the updater's key: `.sig`), as escouade-server's archives.
#
#   sh scripts/connector-package.sh <program> <version> <linux|macos|windows> <x64|arm64> <out folder>
#
# - Linux and macOS: escouade-connector-<version>-<os>-<arch>.tar.gz, the folder `escouade-connector/` holding the
#   program, the licence, connector.example.toml and the unit of systemd (deploy/connector/escouade-connector.service),
#   as deploy/connector/install.sh, deploy/connector/Dockerfile and `escouade-connector update` read it. The same bytes
#   for the same files (sorted, owned by 0, dated by SOURCE_DATE_EPOCH or the commit), GNU tar.
# - Windows: escouade-connector-<version>-windows-x64.exe, the program itself (signed by Artifact Signing before).
set -eu
bin=${1:?usage: connector-package.sh <program> <version> <linux|macos|windows> <x64|arm64> <out>}
version=${2:?version}
os=${3:?linux, macos or windows}
arch=${4:?x64 or arm64}
out=${5:?out folder}
case $os in linux | macos | windows) ;; *) echo "connector-package.sh: linux, macos or windows, not $os" >&2; exit 1 ;; esac
case $arch in x64 | arm64) ;; *) echo "connector-package.sh: arch x64 or arm64, not $arch" >&2; exit 1 ;; esac
[ "$os" != windows ] || [ "$arch" = x64 ] || { echo "connector-package.sh: Windows x64 alone" >&2; exit 1; }
[ -f "$bin" ] || { echo "connector-package.sh: no program at $bin" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ "$os" = windows ]; then
  name=escouade-connector-$version-windows-x64.exe
  cp "$bin" "$out/$name"
else
  name=escouade-connector-$version-$os-$arch.tar.gz
  epoch=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct 2>/dev/null || date +%s)}
  stage=$(mktemp -d)
  trap 'rm -rf "$stage"' EXIT INT TERM
  p=$stage/escouade-connector
  mkdir -p "$p"
  cp "$bin" "$p/escouade-connector"
  cp "$root/LICENSE" "$p/LICENSE"
  cp "$root/crates/escouade-connector/connector.example.toml" "$p/connector.example.toml"
  cp "$root/deploy/connector/escouade-connector.service" "$p/escouade-connector.service"
  # GNU tar: on macOS, `gtar` (the BSD tar has neither --sort nor --owner).
  gnutar=tar
  command -v gtar >/dev/null 2>&1 && gnutar=gtar
  tarred() { "$gnutar" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" "$@"; }
  (
    cd "$stage"
    tarred --mode=u=rwX,go=rX --exclude=escouade-connector/escouade-connector -cf "$stage/a.tar" escouade-connector
    tarred --mode=0755 -rf "$stage/a.tar" escouade-connector/escouade-connector
  )
  gzip -n -9 <"$stage/a.tar" >"$out/$name"
fi
# sha256sum, or shasum on macOS: the same output.
if command -v sha256sum >/dev/null 2>&1; then (cd "$out" && sha256sum "$name" >"$name.sha256"); else (cd "$out" && shasum -a 256 "$name" >"$name.sha256"); fi
echo "$out/$name"
cat "$out/$name.sha256"
