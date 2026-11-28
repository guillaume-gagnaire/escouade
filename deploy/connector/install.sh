#!/bin/sh
# escouade-connector as a service of systemd (https://escouade.dev/docs/server/), the connector of a private network for
# escouade-server: a channel out to the server, the agents' connections to the hosts of connector.toml alone.
#
#   curl -fsSLo install-connector.sh https://github.com/guillaume-gagnaire/escouade/releases/latest/download/install-connector.sh
#   less install-connector.sh              # read it first
#   sudo sh install-connector.sh           # the program, the service (not started), connector.toml to write
#   sudo sh install-connector.sh --uninstall [--purge]
#
# It downloads the archive of the release for this machine (Linux x64 or arm64, a static program), checks its SHA-256
# and its signature (the key of Escouade's updater, below: with `minisign` if it is there, else `openssl`), puts the
# program in /usr/local/bin and the unit of its service in /etc/systemd/system: an account of its own made by systemd
# without shell (DynamicUser), the system read-only, no home, no capability, IPv4 and IPv6 alone. Nothing is started
# before the pairing:
#
#   sudoedit /etc/escouade-connector/connector.toml        # the ceiling: allow = [...]
#   sudo escouade-connector pair <address> <code>         # from Space settings › Private network
#   sudo systemctl enable --now escouade-connector
#
# Run again, it changes only what differs (another version: the service, if it runs, started again on it). The update
# is by hand (`sudo escouade-connector update`), or automatic with auto_update = true in connector.toml.
#
# Options:
#   --version X.Y.Z   this version (else the latest release's)
#   --uninstall       removes the service and the program; keeps connector.toml and the key
#   --purge           with --uninstall: removes connector.toml, the key and the pairing too
#   -h, --help
#
# For the tests only: ESCOUADE_INSTALL_URL (another address of the releases) and ESCOUADE_INSTALL_PUBKEY (another key,
# in base64 as tauri.conf.json holds one).
set -eu

REPO_URL=https://github.com/guillaume-gagnaire/escouade/releases
# The public key of the app's updater (plugins.updater.pubkey of src-tauri/tauri.conf.json), which signs the
# connector's archives too: escouade-connector checks its own updates with it.
UPDATER_PUBKEY=dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU3NzMxM0UzRTI4MkZDRjYKUldUMi9JTGk0eE56Vi93TCs0dEUyL1hBOXEwOEU0RmYvUFgrbWpHa0tWNVFLR1lLdVltRXNvaHYK
SERVICE=escouade-connector
BIN=/usr/local/bin/escouade-connector
UNIT=/etc/systemd/system/$SERVICE.service
CONF_DIR=/etc/escouade-connector

url=${ESCOUADE_INSTALL_URL:-$REPO_URL}
pubkey=${ESCOUADE_INSTALL_PUBKEY:-$UPDATER_PUBKEY}
version=
uninstall=0
purge=0

say() { printf '%s\n' "$*"; }
die() {
  printf 'install-connector.sh: %s\n' "$*" >&2
  exit 1
}
usage() { sed -n '2,/^set -eu/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case $1 in
    --version) version=${2:?--version needs a version}; shift ;;
    --version=*) version=${1#*=} ;;
    --uninstall) uninstall=1 ;;
    --purge) purge=1 ;;
    -h | --help) usage; exit 0 ;;
    *) die "unknown option: $1 (--help)" ;;
  esac
  shift
done
version=${version#v}
[ "$purge" = 0 ] || [ "$uninstall" = 1 ] || die "--purge goes with --uninstall"
case $version in
  '' | [0-9]*.[0-9]*.[0-9]*) ;;
  *) die "--version: \"$version\" is not a version (X.Y.Z)" ;;
esac
case $version in *[!0-9A-Za-z.-]*) die "--version: \"$version\" is not a version (X.Y.Z)" ;; esac

[ "$(uname -s)" = Linux ] || die "this installs the service of Linux (Windows: escouade-connector install)"
case $(uname -m) in
  x86_64 | amd64) arch=x64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) die "no escouade-connector for $(uname -m) (Linux x64 and arm64)" ;;
esac
[ "$(id -u)" = 0 ] || die "a service of the system, as root: sudo sh install-connector.sh"
command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ] ||
  die "systemd is not running here: use the image (ghcr.io/guillaume-gagnaire/escouade/escouade-connector)"

# ---------- uninstall ----------

if [ "$uninstall" = 1 ]; then
  if [ -f "$UNIT" ]; then
    systemctl disable --now "$SERVICE" >/dev/null 2>&1 || true
    rm -f "$UNIT"
    systemctl daemon-reload || true
    say "The service $SERVICE is stopped and removed."
  fi
  rm -f "$BIN" "$BIN.old" "$BIN.new"
  say "The program is removed."
  if [ "$purge" = 1 ]; then
    # The key: zeros over it, then removed (as `escouade-connector unpair`).
    for key in /var/lib/private/$SERVICE/connector.key /var/lib/$SERVICE/connector.key; do
      if [ -f "$key" ]; then
        dd if=/dev/zero of="$key" bs=64 count=1 conv=notrunc 2>/dev/null || true
      fi
    done
    rm -rf "/var/lib/private/$SERVICE" "/var/lib/$SERVICE" "$CONF_DIR"
    say "connector.toml, the key and the pairing are removed."
  else
    say "Kept: $CONF_DIR and the key in /var/lib/$SERVICE (--uninstall --purge removes them)."
  fi
  exit 0
fi

# ---------- tools ----------

if command -v curl >/dev/null 2>&1; then
  fetch() { curl -fsSL --proto '=https,http' --retry 3 -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
  fetch() { wget -q -O "$2" "$1"; }
else
  die "curl or wget is needed"
fi
for tool in tar sha256sum base64 sed install; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is needed"
done
if command -v minisign >/dev/null 2>&1; then
  verifier=minisign
elif command -v openssl >/dev/null 2>&1 && openssl list -digest-algorithms 2>/dev/null | grep -qi blake2b512; then
  verifier=openssl
else
  die "minisign or openssl (3 or newer) is needed to check the signature: apt install minisign (or openssl)"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

# `file` signed as the Tauri updater signs (`sig`: the minisign signature file, in base64), by the key `pubkey`, its
# trusted comment naming `name` (the signed archive of another version served under this one's name is refused).
verify() {
  file=$1
  sig=$2
  name=$3
  printf '%s' "$pubkey" | base64 -d >"$tmp/key.txt" 2>/dev/null || return 1
  base64 -d <"$sig" >"$tmp/sig.txt" 2>/dev/null || return 1
  comment=$(sed -n 3p "$tmp/sig.txt")
  case "$comment	" in *"file:$name	"* | *"file:$name "*) ;; *) return 1 ;; esac
  key_line=$(sed -n 2p "$tmp/key.txt")
  if [ "$verifier" = minisign ]; then
    minisign -V -q -P "$key_line" -m "$file" -x "$tmp/sig.txt" >/dev/null 2>&1
    return
  fi
  # openssl: the signature (ED: Ed25519 over the BLAKE2b-512 of the file), then the global one over it and the trusted
  # comment; the key's id checked against the signature's.
  printf '%s' "$key_line" | base64 -d >"$tmp/pk.bin" 2>/dev/null || return 1
  sed -n 2p "$tmp/sig.txt" | base64 -d >"$tmp/s.bin" 2>/dev/null || return 1
  [ "$(head -c 2 "$tmp/pk.bin")" = Ed ] && [ "$(head -c 2 "$tmp/s.bin")" = ED ] || return 1
  [ "$(head -c 10 "$tmp/pk.bin" | tail -c 8 | od -An -tx1)" = "$(head -c 10 "$tmp/s.bin" | tail -c 8 | od -An -tx1)" ] || return 1
  { printf '\060\052\060\005\006\003\053\145\160\003\041\000'; tail -c 32 "$tmp/pk.bin"; } >"$tmp/pk.der"
  openssl pkey -pubin -inform DER -in "$tmp/pk.der" -out "$tmp/pk.pem" 2>/dev/null || return 1
  tail -c 64 "$tmp/s.bin" >"$tmp/s.raw"
  openssl dgst -blake2b512 -binary "$file" >"$tmp/h.bin" || return 1
  openssl pkeyutl -verify -pubin -inkey "$tmp/pk.pem" -rawin -in "$tmp/h.bin" -sigfile "$tmp/s.raw" >/dev/null 2>&1 || return 1
  comment=${comment#trusted comment: }
  sed -n 4p "$tmp/sig.txt" | base64 -d >"$tmp/g.bin" 2>/dev/null || return 1
  { cat "$tmp/s.raw"; printf '%s' "$comment"; } >"$tmp/g.msg"
  openssl pkeyutl -verify -pubin -inkey "$tmp/pk.pem" -rawin -in "$tmp/g.msg" -sigfile "$tmp/g.bin" >/dev/null 2>&1
}

# ---------- the version and its archive ----------

if [ -z "$version" ]; then
  fetch "$url/latest/download/escouade-connector.json" "$tmp/latest.json" ||
    die "the latest release is not readable at $url"
  version=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"v\{0,1\}\([0-9][0-9A-Za-z.-]*\)".*/\1/p' "$tmp/latest.json" | head -1)
  [ -n "$version" ] || die "no version in escouade-connector.json"
fi
name=escouade-connector-$version-linux-$arch.tar.gz

installed=
if [ -x "$BIN" ]; then
  installed=$("$BIN" version 2>/dev/null | sed -n 's/^escouade-connector //p' || true)
fi
changed=0
say "Downloading $name…"
base=$url/download/v$version
fetch "$base/$name" "$tmp/$name" || die "$base/$name is not readable"
fetch "$base/$name.sha256" "$tmp/$name.sha256" || die "$base/$name.sha256 is not readable"
fetch "$base/$name.sig" "$tmp/$name.sig" || die "$base/$name.sig is not readable"
expected=$(cut -d' ' -f1 <"$tmp/$name.sha256")
actual=$(sha256sum "$tmp/$name" | cut -d' ' -f1)
[ -n "$expected" ] && [ "$expected" = "$actual" ] || die "SHA-256 refused: the archive is not the release's. Nothing is changed."
verify "$tmp/$name" "$tmp/$name.sig" "$name" ||
  die "signature refused ($verifier): the archive does not come from Escouade's release. Nothing is changed."
say "SHA-256 and signature checked ($verifier)."
mkdir -p "$tmp/x"
tar -xzf "$tmp/$name" -C "$tmp/x" --no-same-owner
src=$tmp/x/escouade-connector
[ -f "$src/escouade-connector" ] && [ -f "$src/escouade-connector.service" ] ||
  die "the archive holds no escouade-connector and its unit"

if [ "$installed" = "$version" ] && cmp -s "$src/escouade-connector" "$BIN"; then
  say "escouade-connector $version is already installed in $BIN."
else
  install -d -m 0755 "$(dirname "$BIN")"
  install -m 0755 "$src/escouade-connector" "$BIN.new"
  if [ -f "$BIN" ]; then mv -f "$BIN" "$BIN.old"; fi
  mv -f "$BIN.new" "$BIN"
  changed=1
  say "escouade-connector $version put in $BIN${installed:+ (the old one, $installed, kept as $BIN.old)}."
fi

# ---------- connector.toml and the service ----------

install -d -m 0755 "$CONF_DIR"
if [ ! -f "$CONF_DIR/connector.toml" ]; then
  install -m 0644 "$src/connector.example.toml" "$CONF_DIR/connector.toml"
  say "$CONF_DIR/connector.toml: an example, to write (the ceiling: allow = [...])."
fi
if ! cmp -s "$src/escouade-connector.service" "$UNIT"; then
  install -m 0644 "$src/escouade-connector.service" "$UNIT"
  systemctl daemon-reload
  changed=1
  say "The unit $UNIT is written."
fi
if [ "$changed" = 1 ] && systemctl is-active --quiet "$SERVICE"; then
  systemctl restart "$SERVICE"
  say "The service $SERVICE, running, is started again on $version."
fi

if systemctl is-enabled --quiet "$SERVICE" 2>/dev/null; then
  say "The service $SERVICE is enabled: sudo systemctl status $SERVICE"
else
  say ""
  say "Not started: pair it first."
  say "  sudoedit $CONF_DIR/connector.toml                 # the ceiling: allow = [...]"
  say "  sudo escouade-connector pair <address> <code>     # from Space settings › Private network"
  say "  sudo escouade-connector check                     # each host of the ceiling resolves and answers"
  say "  sudo systemctl enable --now $SERVICE"
  say "Its journal: journalctl -u $SERVICE"
fi
