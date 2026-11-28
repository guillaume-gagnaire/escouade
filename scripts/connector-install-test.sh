#!/bin/sh
# deploy/connector/install.sh tried on a machine with systemd, as root (RP-6, ESC-602), as scripts/server-install-test.sh
# tries the server's: a fake release served on 127.0.0.1 (the archive of scripts/connector-package.sh, its SHA-256, its
# signature by a key of the test's own, made here and never kept), then:
#
# - installed: the program checked and put in /usr/local/bin, connector.toml written, the unit hardened (DynamicUser,
#   ProtectSystem=strict, ProtectHome, NoNewPrivileges, RestrictAddressFamilies, no capability), nothing started nor
#   enabled before the pairing; run again, nothing changes; an archive whose signature does not hold changes nothing;
# - started: run by an account of its own made by systemd (not root), no capability, no new privileges, the system
#   read-only, its state folder its own (what root wrote there before, as `sudo escouade-connector pair` does, given to
#   it); its journal says it waits for the pairing;
# - `escouade-connector update`: --check changes nothing; an older version and a changed archive refused; --to the
#   next one checked, put in place, the old one kept as .old, the service started again by systemd;
# - the automatic update (auto_update = true, a look every 2 s): found, checked, staged, the service stopped at rest,
#   put in place by ExecStartPre=+ (root), started again; the archive of test holds the same program, so the next start
#   says that it did not take, and it is not tried again (no loop of restarts);
# - --uninstall keeps connector.toml and the state, --uninstall --purge removes them.
#
#   sudo sh scripts/connector-install-test.sh <escouade-connector, a build of development for Linux>
#
# The build of development takes the test's key (ESCOUADE_CONNECTOR_UPDATE_PUBKEY) and reads a release in plain HTTP on
# the loopback (a release never does). Needs systemd running, GNU tar, minisign, python3 (the fake release's server),
# curl. No network but 127.0.0.1.
set -eu
bin=${1:?usage: connector-install-test.sh <escouade-connector>}
[ "$(id -u)" = 0 ] || { echo "as root" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
install=$here/../deploy/connector/install.sh
work=$(mktemp -d)
chmod 755 "$work"
http=
fail() {
  echo "::error::$1"
  journalctl -u escouade-connector --no-pager -n 40 -o cat 2>/dev/null || true
  exit 1
}
cleanup() {
  [ -z "$http" ] || kill "$http" 2>/dev/null || true
  rm -rf /etc/systemd/system/escouade-connector.service.d
  sh "$install" --uninstall --purge >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT INT TERM

version=$("$bin" version | sed 's/^escouade-connector //')
case $(uname -m) in x86_64) arch=x64 ;; aarch64) arch=arm64 ;; *) fail "arch $(uname -m)" ;; esac

minisign -G -W -p "$work/key.pub" -s "$work/key.sec" >/dev/null
pubkey=$(base64 -w0 "$work/key.pub")
release() { # <version>: the archive of that version in the fake release, signed (its trusted comment names it)
  d=$work/release/download/v$1
  mkdir -p "$d"
  sh "$here/connector-package.sh" "$bin" "$1" linux "$arch" "$d" >/dev/null
  minisign -S -s "$work/key.sec" -m "$d/escouade-connector-$1-linux-$arch.tar.gz" -x "$work/sig" >/dev/null
  base64 -w0 "$work/sig" >"$d/escouade-connector-$1-linux-$arch.tar.gz.sig"
}
latest() { printf '{"version":"%s"}\n' "$1" >"$work/release/latest/download/escouade-connector.json"; }
release "$version"
release 9.9.9
mkdir -p "$work/release/latest/download"
latest "$version"
# 9.9.8: an archive changed after it was signed (its SHA-256 written again, as a mirror that lies would).
release 9.9.8
bad=$work/release/download/v9.9.8/escouade-connector-9.9.8-linux-$arch.tar.gz
printf 'x' >>"$bad"
(cd "$(dirname "$bad")" && sha256sum "$(basename "$bad")" >"$(basename "$bad").sha256")

python3 -u -m http.server 0 --bind 127.0.0.1 --directory "$work/release" >"$work/http.log" 2>&1 &
http=$!
for _ in $(seq 1 50); do
  port=$(sed -n 's/.*port \([0-9]*\).*/\1/p' "$work/http.log" | head -1)
  [ -n "$port" ] && break
  sleep 0.2
done
[ -n "${port:-}" ] || fail "the fake release is not served"
url=http://127.0.0.1:$port
export ESCOUADE_INSTALL_URL="$url" ESCOUADE_INSTALL_PUBKEY="$pubkey"
pid() { systemctl show -p MainPID --value escouade-connector; }
prop() { systemctl show -p "$1" --value escouade-connector; }

# ---------- installed, not started ----------

sh "$install" >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh failed"; }
grep -q 'SHA-256 and signature checked (minisign)' "$work/out" || { cat "$work/out"; fail "the signature was not checked"; }
[ "$(/usr/local/bin/escouade-connector version)" = "escouade-connector $version" ] || fail "the program is not in place"
[ -f /etc/escouade-connector/connector.toml ] || fail "no connector.toml"
[ -f /etc/systemd/system/escouade-connector.service ] || fail "no unit"
systemctl is-active --quiet escouade-connector && fail "started before the pairing"
systemctl is-enabled --quiet escouade-connector 2>/dev/null && fail "enabled before the pairing"
grep -q 'sudo escouade-connector pair' "$work/out" || fail "install.sh does not say how to pair"
[ "$(prop DynamicUser)" = yes ] || fail "DynamicUser=$(prop DynamicUser)"
[ "$(prop ProtectSystem)" = strict ] || fail "ProtectSystem=$(prop ProtectSystem)"
[ "$(prop ProtectHome)" = yes ] || fail "ProtectHome=$(prop ProtectHome)"
[ "$(prop NoNewPrivileges)" = yes ] || fail "NoNewPrivileges=$(prop NoNewPrivileges)"
[ "$(prop RestrictAddressFamilies)" = "AF_INET AF_INET6" ] || fail "RestrictAddressFamilies=$(prop RestrictAddressFamilies)"
[ -z "$(prop CapabilityBoundingSet)" ] || fail "CapabilityBoundingSet=$(prop CapabilityBoundingSet)"
[ -z "$(prop AmbientCapabilities)" ] || fail "AmbientCapabilities=$(prop AmbientCapabilities)"
echo "installed: the program checked and in place, the unit hardened, nothing started before the pairing"
if command -v systemd-analyze >/dev/null 2>&1; then
  systemd-analyze security escouade-connector --no-pager 2>/dev/null | tail -1 || true
fi

sh "$install" >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh run again failed"; }
grep -q "already installed" "$work/out" || { cat "$work/out"; fail "run again, it installed again"; }
sh "$install" --version 9.9.8 >"$work/out" 2>&1 && fail "an archive whose signature does not hold was taken"
grep -q 'signature refused' "$work/out" || { cat "$work/out"; fail "the refusal does not say the signature"; }
[ "$(/usr/local/bin/escouade-connector version)" = "escouade-connector $version" ] || fail "a refused archive changed the program"
echo "run again: nothing changed; a changed archive refused"

# ---------- started ----------

# What root writes into the state before the first start (`sudo escouade-connector pair` does), given to the service.
install -d -m 0700 /var/lib/escouade-connector
printf 'probe' >/var/lib/escouade-connector/probe
chmod 600 /var/lib/escouade-connector/probe
printf 'allow = ["gitlab.example.internal:22"]\nauto_update = false\n' >/etc/escouade-connector/connector.toml
since=$(date +%s)
systemctl start escouade-connector || fail "the service does not start"
journal() { journalctl -u escouade-connector -o cat --no-pager --since "@$since"; }
for _ in $(seq 1 30); do journal | grep -q '"event":"not-paired"' && break; sleep 0.5; done
journal | grep -q '"event":"not-paired"' || fail "the service does not say it waits for the pairing"
systemctl is-active --quiet escouade-connector || fail "the service does not run"
first=$(pid)
user=$(ps -o user= -p "$first" | tr -d ' ')
[ -n "$user" ] && [ "$user" != root ] || fail "the service runs as ${user:-nobody}"
grep -q '^CapEff:[[:space:]]*0000000000000000$' "/proc/$first/status" || fail "the service has capabilities: $(grep CapEff "/proc/$first/status")"
grep -q '^NoNewPrivs:[[:space:]]*1$' "/proc/$first/status" || fail "NoNewPrivs is not set"
owner=$(stat -c %u /var/lib/private/escouade-connector/probe 2>/dev/null || stat -c %u /var/lib/escouade-connector/probe)
[ "$owner" = "$(stat -c %u "/proc/$first")" ] || fail "the state written by root is not the service's (owner $owner)"
echo "started: run by $user (not root), no capability, no new privileges; the state written by root is its own"

# ---------- escouade-connector update ----------

up() { ESCOUADE_CONNECTOR_UPDATE_URL="$url" ESCOUADE_CONNECTOR_UPDATE_PUBKEY="$pubkey" /usr/local/bin/escouade-connector update "$@"; }
latest 9.9.9
up --check >"$work/out" 2>&1 || { cat "$work/out"; fail "update --check failed"; }
grep -q '9.9.9 is available' "$work/out" || { cat "$work/out"; fail "update --check does not say 9.9.9"; }
[ ! -e /usr/local/bin/escouade-connector.old ] || fail "update --check changed something"
up --to 1.0.0 >"$work/out" 2>&1 && fail "update took an older version"
grep -q 'older than this program' "$work/out" || { cat "$work/out"; fail "the refusal does not say older"; }
up --to 9.9.8 >"$work/out" 2>&1 && fail "update took an archive whose signature does not hold"
grep -q 'signature of escouade-connector-9.9.8' "$work/out" || { cat "$work/out"; fail "update does not say the signature"; }
[ "$(pid)" = "$first" ] && [ ! -e /usr/local/bin/escouade-connector.old ] || fail "a refused update changed something"
up --to 9.9.9 >"$work/out" 2>&1 || { cat "$work/out"; fail "update --to 9.9.9 failed"; }
cat "$work/out"
grep -q 'Signature checked' "$work/out" || fail "update did not say the signature"
grep -q 'started again by systemd' "$work/out" || fail "update did not start the service again"
[ -f /usr/local/bin/escouade-connector.old ] || fail "the old program is not kept"
for _ in $(seq 1 20); do [ "$(pid)" != "$first" ] && [ "$(pid)" != 0 ] && break; sleep 0.5; done
[ "$(pid)" != "$first" ] && systemctl is-active --quiet escouade-connector || fail "the service was not started again"
echo "update: --check, an older and a changed archive refused; 9.9.9 checked, the old one kept, started again by systemd"

# ---------- the automatic update ----------

release 9.9.7
latest 9.9.7
mkdir -p /etc/systemd/system/escouade-connector.service.d
cat >/etc/systemd/system/escouade-connector.service.d/test.conf <<EOF
[Service]
Environment=ESCOUADE_CONNECTOR_UPDATE_URL=$url
Environment=ESCOUADE_CONNECTOR_UPDATE_PUBKEY=$pubkey
Environment=ESCOUADE_CONNECTOR_UPDATE_EVERY=2
EOF
printf 'allow = ["gitlab.example.internal:22"]\nauto_update = true\n' >/etc/escouade-connector/connector.toml
rm -f /usr/local/bin/escouade-connector.old
systemctl daemon-reload
since=$(date +%s)
systemctl restart escouade-connector
before=$(pid)
for _ in $(seq 1 60); do journal | grep -q 'update-did-not-take' && break; sleep 0.5; done
journal >"$work/journal"
for line in '"event":"update-staged"' '"event":"update-restart"' 'put in place: 9.9.7 (signature checked again)' '"event":"update-did-not-take"'; do
  grep -q "$line" "$work/journal" || { tail -40 "$work/journal"; fail "the journal does not say: $line"; }
done
[ -f /usr/local/bin/escouade-connector.old ] || fail "the automatic update did not keep the old program"
[ ! -e /var/lib/private/escouade-connector/update ] || fail "the staged file is still there"
after=$(pid)
[ "$after" != "$before" ] || fail "the service was not started again"
sleep 8
[ "$(pid)" = "$after" ] || fail "a version that did not take was tried again by itself (a loop of restarts)"
journal | grep -q 'did not take before' || fail "the next look does not say it skips that version"
rm -rf /etc/systemd/system/escouade-connector.service.d
systemctl daemon-reload
echo "the automatic update: staged, the service stopped at rest, put in place by ExecStartPre=+, started again, never looped"

# ---------- uninstalled ----------

sh "$install" --uninstall >"$work/out" 2>&1 || fail "uninstall failed"
systemctl cat escouade-connector >/dev/null 2>&1 && fail "the service is still there"
[ -e /usr/local/bin/escouade-connector ] && fail "the program is still there"
[ -f /etc/escouade-connector/connector.toml ] || fail "uninstall removed connector.toml"
[ -e /var/lib/private/escouade-connector ] || [ -e /var/lib/escouade-connector ] || fail "uninstall removed the state"
sh "$install" --uninstall --purge >/dev/null 2>&1 || fail "uninstall --purge failed"
[ -e /etc/escouade-connector ] && fail "--purge left connector.toml"
[ -e /var/lib/private/escouade-connector ] && fail "--purge left the state"
echo "uninstalled: connector.toml and the state kept; --purge removes them"
echo "install-connector.sh: all checks passed"
