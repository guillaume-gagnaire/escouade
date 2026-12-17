#!/bin/sh
# deploy/install.sh tried on a machine with systemd, as root (ESC-515): a fake release served on 127.0.0.1 (the archive
# of scripts/server-package.sh, its SHA-256, its signature by a key of the test's own, made here and never kept), then:
#
# - a service of the system (--system): the program checked and put in place, the user `escouade` made, the service
#   up and healthy; run again, nothing changes (the same process); an archive whose signature does not hold changes
#   nothing; `escouade-server update` checks the next archive, stops the server at rest and systemd starts it again;
#   the automatic update (ESC-702): off, the version is said and nothing changes; on, the server finds a signed archive of
#   its channel by itself, checks it, puts it in place, stops at rest and systemd starts it again (the archive of test
#   holds the same program: the restart then says that the version did not take, and it is not tried again);
#   what systemd starts again (BC-6): a second server on the same folder (exit code 3) and invalid arguments (2) are
#   not started again (NRestarts 0), a crash is; --browser writes ESCOUADE_SERVER_BROWSER=1 (the page served, or, from a
#   program without it, refused with 2 and said at once), kept by a run without it, --no-browser turns it off;
#   --archive: a local archive unsigned, signed by another key or with a wrong SHA-256 refused, signed taken and
#   idempotent, --insecure-unsigned said on both outputs;
#   --uninstall keeps the data, --uninstall --purge removes it;
#   what the service's user may change never runs nor is written as root (BC9-05): /usr/local/bin holds a launcher of
#   root's that refuses root and any other account; the program of an unsigned archive is asked its version as nobody;
#   a link the user plants in its folder makes install.sh write nothing outside it;
# - its listening (ESC-706): by default on the socket /run/escouade-server/server.sock (RuntimeDirectory, 0700, the
#   service's user's; the socket 0600; said by server-status.json and `status --json`; answered there, refused to
#   another user); `--port N` puts it on a port (for a proxy, or the fallback); run again without --socket or --port,
#   the listening is kept and said; `--socket` brings it back;
# - the same with openssl alone (no minisign);
# - a service of a user (systemctl --user, linger), installed and removed, on its socket %t/escouade/server.sock; a
#   beta installed puts it on the beta channel.
#
#   sudo sh scripts/server-install-test.sh <escouade-server, a build of development>
#
# The build of development takes the test's key (ESCOUADE_SERVER_UPDATE_PUBKEY; a release never does). Needs systemd
# running, GNU tar, minisign, openssl, python3 (the fake release's server), curl.
set -eu
bin=${1:?usage: server-install-test.sh <escouade-server>}
[ "$(id -u)" = 0 ] || { echo "as root" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
install=$here/../deploy/install.sh
work=$(mktemp -d)
http=
fail() {
  echo "::error::$1"
  journalctl -u escouade-server --no-pager -n 40 2>/dev/null || true
  exit 1
}
cleanup() {
  [ -z "$http" ] || kill "$http" 2>/dev/null || true
  sh "$install" --uninstall --system --purge >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT INT TERM

version=$("$bin" --version | sed 's/^escouade-server //')
# The channel the first install puts the server on: a beta program (X.Y.Z-beta.N) puts it on the beta channel.
channel=stable
case $version in *-*) channel=beta ;; esac
case $(uname -m) in x86_64) arch=x64 ;; aarch64) arch=arm64 ;; *) fail "arch $(uname -m)" ;; esac

# The test's key, and the Tauri updater's format: the minisign files in base64.
minisign -G -W -p "$work/key.pub" -s "$work/key.sec" >/dev/null
pubkey=$(base64 -w0 "$work/key.pub")
release() { # <version>: the archive of that version in the fake release, signed
  d=$work/release/download/v$1
  mkdir -p "$d"
  ESCOUADE_NO_WEB_PAGE=1 sh "$here/server-package.sh" "$bin" "$1" "$arch" "$d" >/dev/null
  minisign -S -s "$work/key.sec" -m "$d/escouade-server-$1-linux-$arch.tar.gz" -x "$work/sig" >/dev/null
  base64 -w0 "$work/sig" >"$d/escouade-server-$1-linux-$arch.tar.gz.sig"
}
release "$version"
release 9.9.9
mkdir -p "$work/release/latest/download"
printf '{"version":"%s"}\n' "$version" >"$work/release/latest/download/latest.json"
# 9.9.8: an archive changed after it was signed (its SHA-256 written again, as a mirror that lies would).
release 9.9.8
bad=$work/release/download/v9.9.8/escouade-server-9.9.8-linux-$arch.tar.gz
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
pid() { systemctl show -p MainPID --value escouade-server; }

# ---------- a service of the system ----------

sh "$install" --system >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --system failed"; }
grep -q 'SHA-256 and signature checked (minisign)' "$work/out" || { cat "$work/out"; fail "the signature was not checked by minisign"; }
systemctl is-active --quiet escouade-server || fail "the service does not run"
systemctl is-enabled --quiet escouade-server || fail "the service does not start at boot"
[ "$(stat -c %U /var/lib/escouade/.local/share/escouade-server/escouade-server)" = escouade ] || fail "the program is not its user's"
# /usr/local/bin: a launcher of root's (BC9-05), not a link to the program its user may change: it refuses root and any
# other account, and says how to run it.
launcher=/usr/local/bin/escouade-server
[ ! -L "$launcher" ] && [ "$(stat -c '%U %a' "$launcher")" = "root 755" ] || fail "/usr/local/bin/escouade-server is not a launcher of root's ($(ls -l "$launcher"))"
grep -qx 'exec /var/lib/escouade/.local/share/escouade-server/escouade-server "$@"' "$launcher" || { cat "$launcher"; fail "the launcher does not run the program"; }
"$launcher" --version >"$work/l.out" 2>&1 && fail "the launcher ran the program as root"
grep -q 'sudo -u escouade -H escouade-server --version' "$work/l.out" || { cat "$work/l.out"; fail "the launcher does not say sudo -u escouade -H"; }
runuser -u nobody -- "$launcher" --version >/dev/null 2>&1 && fail "the launcher ran the program as another account"
[ "$(runuser -u escouade -- "$launcher" --version)" = "escouade-server $version" ] || fail "the launcher does not run the program as escouade"
echo "/usr/local/bin: a launcher of root's, refused to root and to nobody, run by escouade"
[ "$(ps -o user= -p "$(pid)")" = escouade ] || fail "the server does not run as escouade"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health || fail "health"
grep -q 'sudo -u escouade -H escouade-server pair' "$work/out" || fail "install.sh does not say how to pair"
grep -q 'security of this server' "$work/out" || fail "install.sh does not say where the sign-ins live"
echo "installed as a service of the system, run by escouade, healthy"

# Its socket (ESC-706): the default, in a folder of its user's alone.
sock=/run/escouade-server/server.sock
unit=/etc/systemd/system/escouade-server.service
grep -q "ExecStart=.* run --socket $sock" "$unit" || { cat "$unit"; fail "the service does not listen on its socket"; }
grep -q '^RuntimeDirectory=escouade-server' "$unit" && grep -q '^RuntimeDirectoryMode=0700' "$unit" || fail "no RuntimeDirectory 0700"
grep -q "Listening: the Unix socket $sock" "$work/out" || { cat "$work/out"; fail "install.sh does not say the socket"; }
grep -q "in https alone. The API is on the Unix socket $sock" "$work/out" || { cat "$work/out"; fail "install.sh does not say how Escouade reaches it"; }
[ -S "$sock" ] || fail "no socket at $sock"
[ "$(stat -c '%a %U' "$sock")" = "600 escouade" ] || fail "the socket is $(stat -c '%a %U' "$sock"), not 600 escouade"
[ "$(stat -c '%a %U' /run/escouade-server)" = "700 escouade" ] || fail "its folder is $(stat -c '%a %U' /run/escouade-server)"
grep -q "\"socket\": \"$sock\"" /var/lib/escouade/.escouade/server-status.json || fail "server-status.json does not say the socket"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server status --json | grep -q "\"socket\":\"$sock\"" || fail "status --json does not say the socket"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health | grep -q "socket $sock" || fail "health does not say the socket"
# The WebSocket of the API opens there (101), and to no other user.
upgrade() { # <curl options…>: the HTTP code of an upgrade to the API's WebSocket
  curl -s -o /dev/null -m 3 -w '%{http_code}' -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13'     -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' "$@" || true
}
code=$(runuser -u escouade -- sh -c "$(command -v curl) -s -o /dev/null -m 3 -w %{http_code} -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' --unix-socket $sock http://127.0.0.1/remote" || true)
[ "$code" = 101 ] || fail "the API's WebSocket does not open on the socket ($code)"
code=$(runuser -u nobody -- sh -c "$(command -v curl) -s -o /dev/null -m 3 -w %{http_code} --unix-socket $sock http://127.0.0.1/remote" 2>/dev/null || true)
[ "$code" = 000 ] || fail "another user reached the socket ($code)"
ss -ltn 2>/dev/null | grep -q ':46480 ' && fail "a port listens besides the socket"
echo "its socket: $sock, 0600 in a folder 0700 of escouade's, said by its status, answered there and to no other user"

first=$(pid)
sh "$install" --system >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh run again failed"; }
grep -q "already installed" "$work/out" || { cat "$work/out"; fail "run again, it installed again"; }
[ "$(pid)" = "$first" ] || fail "run again, it restarted the service"
grep -q "Listening kept as the service there does: the Unix socket $sock" "$work/out" || { cat "$work/out"; fail "run again, the listening kept is not said"; }
echo "run again: nothing changed (the same process $first), the socket kept and said"

# BC-9: the program in place is the service's user's, who may change it; install.sh run again as root never runs it as
# root. That user puts in its place a program that notes who runs it, then install.sh is run again.
prog=/var/lib/escouade/.local/share/escouade-server/escouade-server
spy=$(mktemp /tmp/escouade-spy.XXXXXX)
cat >"$spy" <<'SPY'
#!/bin/sh
id -u >>/tmp/escouade-install-runs
exec "$0.real" "$@"
SPY
chmod 644 "$spy"
rm -f /tmp/escouade-install-runs
runuser -u escouade -- sh -c 'mv "$1" "$1.real" && cp "$2" "$1" && chmod 755 "$1"' - "$prog" "$spy"
sh "$install" --system >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh run again after its program changed failed"; }
rm -f "$spy"
[ -s /tmp/escouade-install-runs ] || fail "the program changed was not asked its version: the trial proves nothing"
grep -qx 0 /tmp/escouade-install-runs && fail "install.sh ran as root the program its service's user may change"
runs=$(sort -u /tmp/escouade-install-runs | tr '\n' ' ')
rm -f /tmp/escouade-install-runs
# It said its version: install.sh took it as installed. The program back, as escouade-server update would put it.
runuser -u escouade -- sh -c 'mv "$1.real" "$1"' - "$prog"
echo "run again after its user changed its program: run as uid ${runs}never as root"

# --port: the service on a port of 127.0.0.1 (a proxy, or the fallback of an SSH that refuses forwards to a socket).
sh "$install" --system --port 46490 >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --port failed"; }
grep -q 'ExecStart=.* run --port 46490$' "$unit" || { cat "$unit"; fail "the unit is not on the port"; }
grep -q "Listening: the port 46490 of 127.0.0.1" "$work/out" || { cat "$work/out"; fail "install.sh does not say the port"; }
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health | grep -q 'API on 127.0.0.1:46490' || fail "unhealthy on the port"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server status --json | grep -q '"socket"' && fail "status --json says a socket on a port"
[ -e "$sock" ] && fail "the socket is still there on a port"
code=$(upgrade http://127.0.0.1:46490/remote)
[ "$code" = 101 ] || fail "the API's WebSocket does not open on the port ($code)"
on_port=$(pid)
sh "$install" --system >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh run again on the port failed"; }
grep -q "Listening kept as the service there does: the port 46490 of 127.0.0.1" "$work/out" || { cat "$work/out"; fail "run again, the port is not kept"; }
[ "$(pid)" = "$on_port" ] || fail "run again on the port, it restarted the service"
# --socket: back on the socket.
sh "$install" --system --socket >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --socket failed"; }
grep -q "run --socket $sock" "$unit" || fail "--socket did not bring the socket back"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health | grep -q "socket $sock" || fail "unhealthy back on the socket"
first=$(pid)
echo "--port 46490: on the port, kept when run again; --socket: back on the socket"

sh "$install" --system --version 9.9.8 >"$work/out" 2>&1 && fail "an archive whose signature does not hold was taken"
grep -q 'signature refused' "$work/out" || { cat "$work/out"; fail "the refusal does not say the signature"; }
[ "$(pid)" = "$first" ] && [ "$(runuser -u escouade -- /usr/local/bin/escouade-server --version)" = "escouade-server $version" ] || fail "a refused archive changed something"
echo "a changed archive: refused, nothing changed"

# ---------- what systemd starts again (BC-6) ----------

unit=/etc/systemd/system/escouade-server.service
grep -qx 'RestartPreventExitStatus=2 3' "$unit" || fail "the unit has no RestartPreventExitStatus=2 3"
grep -q 'ESCOUADE_SERVER_BROWSER' "$unit" && fail "the unit serves the browser's client unasked"
# A twin of the service, the same program on the same data folder: refused (3), and never started again in a loop.
# Without RuntimeDirectory: systemd would remove /run/escouade-server, the server's socket with it, when the twin stops.
sed -e 's/^Description=.*/Description=escouade-server twin (test)/' -e '/^RuntimeDirectory/d' "$unit"   >/etc/systemd/system/escouade-twin.service
systemctl daemon-reload
show() { systemctl show -p "$2" --value "$1"; }
stopped_for_good() { # <unit> <exit code>
  for _ in $(seq 1 30); do [ "$(show "$1" ActiveState)" = failed ] && break; sleep 0.5; done
  [ "$(show "$1" ActiveState)" = failed ] || fail "$1 did not stop for good ($(show "$1" ActiveState) $(show "$1" SubState))"
  [ "$(show "$1" ExecMainStatus)" = "$2" ] || fail "$1 exited with $(show "$1" ExecMainStatus), not $2"
  # Three times RestartSec: a loop would have started it again by now.
  sleep 10
  [ "$(show "$1" NRestarts)" = 0 ] || fail "$1 was started again $(show "$1" NRestarts) times"
  [ "$(show "$1" ActiveState)" = failed ] || fail "$1 is $(show "$1" ActiveState) again"
}
systemctl start escouade-twin
stopped_for_good escouade-twin 3
journalctl -u escouade-twin -o cat --no-pager | grep -q 'one at a time' || fail "the twin does not say the folder is held"
[ "$(pid)" = "$first" ] || fail "the twin disturbed the server"
echo "a second server on the same folder: exit code 3, not started again (NRestarts 0)"
# Invalid arguments: refused (2), and not started again either.
mkdir -p /etc/systemd/system/escouade-twin.service.d
printf '[Service]\nExecStart=\nExecStart=%s run --no-such-option\n' \
  /var/lib/escouade/.local/share/escouade-server/escouade-server >/etc/systemd/system/escouade-twin.service.d/test.conf
systemctl daemon-reload
systemctl reset-failed escouade-twin
systemctl start escouade-twin
stopped_for_good escouade-twin 2
echo "invalid arguments: exit code 2, not started again (NRestarts 0)"
# Another data folder on the server's socket (ESC-706): the socket is held by another server (3).
twin=/var/lib/escouade/.local/share/escouade-server/escouade-server
printf '[Service]\nExecStart=\nExecStart=%s run --socket %s --data-dir /var/lib/escouade/twin-data\n' "$twin" "$sock" \
  >/etc/systemd/system/escouade-twin.service.d/test.conf
systemctl daemon-reload
systemctl reset-failed escouade-twin
systemctl start escouade-twin
stopped_for_good escouade-twin 3
journalctl -u escouade-twin -o cat --no-pager | grep -q "another server listens on $sock" || fail "the twin does not say the socket is held"
[ -S "$sock" ] && [ "$(pid)" = "$first" ] || fail "the twin on the socket disturbed the server"
echo "a second server on the same socket: exit code 3, not started again (NRestarts 0)"
# A socket in a folder open to the others: a configuration refused (2).
install -d -m 755 -o escouade /var/lib/escouade/open
printf '[Service]\nExecStart=\nExecStart=%s run --socket /var/lib/escouade/open/s.sock --data-dir /var/lib/escouade/twin-data\n' "$twin" \
  >/etc/systemd/system/escouade-twin.service.d/test.conf
systemctl daemon-reload
systemctl reset-failed escouade-twin
systemctl start escouade-twin
stopped_for_good escouade-twin 2
echo "a socket in a folder open to the others: exit code 2, not started again (NRestarts 0)"
rm -rf /var/lib/escouade/twin-data /var/lib/escouade/open
rm -rf /etc/systemd/system/escouade-twin.service /etc/systemd/system/escouade-twin.service.d
systemctl daemon-reload
systemctl reset-failed escouade-twin 2>/dev/null || true
# A crash is started again.
before=$(show escouade-server NRestarts)
kill -KILL "$first"
for _ in $(seq 1 30); do [ "$(show escouade-server NRestarts)" -gt "$before" ] && [ "$(pid)" != 0 ] && [ "$(pid)" != "$first" ] && break; sleep 0.5; done
[ "$(show escouade-server NRestarts)" -gt "$before" ] || fail "a crash was not started again"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health >/dev/null 2>&1 || {
  for _ in $(seq 1 60); do runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health >/dev/null 2>&1 && break; sleep 1; done
}
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health >/dev/null || fail "unhealthy after a crash"
first=$(pid)
echo "a crash (SIGKILL): started again by systemd, healthy"

# ---------- the browser's client (--browser, --no-browser) ----------

# Through the service's socket (ESC-706), as the page's tunnel of install.sh brings it to 127.0.0.1:47823 of the computer.
page() { curl -s -o "$work/page" -w '%{http_code}' --unix-socket "$sock" -H 'Host: 127.0.0.1:47823' http://127.0.0.1:47823/ || true; }
if grep -aq "escouade-web-page:" "$bin"; then
  sh "$install" --system --browser >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --browser failed"; }
  grep -qx 'Environment=ESCOUADE_SERVER_BROWSER=1' "$unit" || fail "--browser did not write ESCOUADE_SERVER_BROWSER=1"
  [ "$(page)" = 200 ] && grep -qi '<html' "$work/page" || fail "--browser: no page on the API's port"
  grep -q 'open http://127.0.0.1:47823/' "$work/out" && grep -q "ssh -N -L 47823:$sock" "$work/out" &&
    grep -q 'Oublier ce serveur' "$work/out" ||
    { cat "$work/out"; fail "install.sh --browser does not say how to open the page"; }
  echo "--browser: the page served on the API's port, and how to open it said"
else
  # A program without the page (the CI's debug build): --browser is a configuration it refuses (2), said at once.
  sh "$install" --system --browser >"$work/out" 2>&1 && { cat "$work/out"; fail "--browser on a program without its page came up"; }
  grep -qx 'Environment=ESCOUADE_SERVER_BROWSER=1' "$unit" || fail "--browser did not write ESCOUADE_SERVER_BROWSER=1"
  grep -q 'exit code 2' "$work/out" || { cat "$work/out"; fail "install.sh does not say the configuration refused"; }
  [ "$(show escouade-server NRestarts)" = 0 ] || fail "a refused configuration was started again"
  echo "--browser on a program without its page: refused (exit code 2), said, not started again"
fi
# Run again without it: kept, and said.
if ! sh "$install" --system >"$work/out" 2>&1 && grep -aq "escouade-web-page:" "$bin"; then
  cat "$work/out"
  fail "install.sh run again with the browser's client failed"
fi
grep -q "The browser's client stays on" "$work/out" || { cat "$work/out"; fail "run again, the browser's client is not said kept"; }
grep -qx 'Environment=ESCOUADE_SERVER_BROWSER=1' "$unit" || fail "run again without --browser, it was turned off"
# --no-browser: off, the service up again without the page.
sh "$install" --system --no-browser >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --no-browser failed"; }
grep -q 'ESCOUADE_SERVER_BROWSER' "$unit" && fail "--no-browser left ESCOUADE_SERVER_BROWSER"
grep -q 'open http://127.0.0.1:47823/' "$work/out" && fail "--no-browser still says to open the page"
[ "$(page)" = 200 ] && grep -qi '<html' "$work/page" && fail "--no-browser: the page is still served"
first=$(pid)
echo "--no-browser: off, no page; run again without either, kept"

# ---------- a local archive (--archive) ----------

local=$work/local
mkdir -p "$local"
chmod 755 "$work" "$local"
ESCOUADE_NO_WEB_PAGE=1 sh "$here/server-package.sh" "$bin" 9.9.5 "$arch" "$local" >/dev/null
archive=$local/escouade-server-9.9.5-linux-$arch.tar.gz
# Unsigned: refused, nothing changed.
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 && fail "--archive took an archive without its signature"
grep -q "\.sig beside the archive" "$work/out" || { cat "$work/out"; fail "--archive does not say the signature missing"; }
[ "$(pid)" = "$first" ] || fail "a refused local archive changed something"
# Signed by another key: refused.
minisign -G -W -p "$work/other.pub" -s "$work/other.sec" >/dev/null
minisign -S -s "$work/other.sec" -m "$archive" -x "$work/osig" >/dev/null
base64 -w0 "$work/osig" >"$archive.sig"
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 && fail "--archive took an archive signed by another key"
grep -q 'signature refused' "$work/out" || { cat "$work/out"; fail "--archive does not say the signature refused"; }
# Its SHA-256 wrong: refused.
mv "$archive.sha256" "$work/sha"
printf '%064d  %s\n' 0 "$(basename "$archive")" >"$archive.sha256"
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 && fail "--archive took an archive whose SHA-256 is wrong"
grep -q 'SHA-256 refused' "$work/out" || { cat "$work/out"; fail "--archive does not say the SHA-256"; }
mv "$work/sha" "$archive.sha256"
[ "$(pid)" = "$first" ] || fail "a refused local archive changed something"
# Signed by the release's key: taken, put in place, idempotent. (It holds the same program as the one in place: that one
# removed first, so that it is put in place again.)
rm -rf /var/lib/escouade/.local/share/escouade-server
minisign -S -s "$work/key.sec" -m "$archive" -x "$work/sig" >/dev/null
base64 -w0 "$work/sig" >"$archive.sig"
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 || { cat "$work/out"; fail "--archive of a signed archive failed"; }
grep -q 'SHA-256 and signature checked (minisign)' "$work/out" || { cat "$work/out"; fail "--archive did not check the signature"; }
grep -q "put in /var/lib/escouade" "$work/out" || { cat "$work/out"; fail "--archive did not put the program in place"; }
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health >/dev/null || fail "unhealthy after --archive"
first=$(pid)
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 || { cat "$work/out"; fail "--archive run again failed"; }
grep -q "already installed" "$work/out" || { cat "$work/out"; fail "--archive run again installed again"; }
[ "$(pid)" = "$first" ] || fail "--archive run again restarted the service"
# --insecure-unsigned: taken without its signature, said loudly, on both outputs.
rm -f "$archive.sig"
sh "$install" --system --archive "$archive" --insecure-unsigned >"$work/out" 2>"$work/err" || { cat "$work/out" "$work/err"; fail "--insecure-unsigned failed"; }
grep -q 'IS NOT CHECKED' "$work/out" && grep -q 'IS NOT CHECKED' "$work/err" || fail "--insecure-unsigned is not said loudly"
sh "$install" --system --insecure-unsigned >"$work/out" 2>&1 && fail "--insecure-unsigned without --archive was taken"
echo "--archive: unsigned, signed by another key or a wrong SHA-256 refused; signed taken, idempotent; --insecure-unsigned said loudly"

# BC9-05: the program of an unsigned archive never runs as root. Its program notes who runs it, then runs the real one.
spyd=$work/spy
mkdir -p "$spyd/pkg" "$work/runs"
chmod 755 "$spyd" "$spyd/pkg"
# The folder of the notes: open to all, not sticky (protected_regular would refuse a file of another's there).
chmod 777 "$work/runs"
: >"$work/runs/log"
chmod 666 "$work/runs/log"
cp "$bin" "$spyd/real"
chmod 755 "$spyd/real"
cat >"$spyd/pkg/escouade-server" <<SPY
#!/bin/sh
id -u >>$work/runs/log
exec $spyd/real "\$@"
SPY
chmod 755 "$spyd/pkg/escouade-server"
spy_archive=$spyd/escouade-server-9.9.4-linux-$arch.tar.gz
tar -czf "$spy_archive" -C "$spyd/pkg" escouade-server
sh "$install" --system --archive "$spy_archive" --insecure-unsigned --no-start >"$work/out" 2>&1 || { cat "$work/out"; fail "--insecure-unsigned of the spy's archive failed"; }
grep -q "escouade-server $version put in" "$work/out" || { cat "$work/out"; fail "the spy's archive was not put in place: the trial proves nothing"; }
grep -qx "$(id -u nobody)" "$work/runs/log" || { cat "$work/runs/log"; fail "the unsigned archive was not asked its version as nobody"; }
grep -qx 0 "$work/runs/log" && fail "install.sh ran as root the program of an unsigned archive"
echo "an unsigned archive: its program asked its version as uid $(sort -u "$work/runs/log" | tr '\n' ' ')never as root"
# The signed one back in place (the spy's program asked its version as escouade, never as root).
minisign -S -s "$work/key.sec" -m "$archive" -x "$work/sig" >/dev/null
base64 -w0 "$work/sig" >"$archive.sig"
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 || { cat "$work/out"; fail "--archive back to the signed archive failed"; }
grep -qx 0 "$work/runs/log" && fail "install.sh ran as root the program its service's user may change"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health >/dev/null || fail "unhealthy after the signed archive back"

# BC9-05: a link the service's user plants in its folder makes install.sh write nothing outside it. Its .local/share
# becomes a link to a folder of root's, which it may read and not write: install.sh, which then sees no program in
# place, copies it as that user, refused there, and changes nothing.
victim=$work/victim
mkdir -p "$victim"
chmod 755 "$victim"
share=/var/lib/escouade/.local/share
runuser -u escouade -- sh -c 'mv "$1" "$1.kept" && ln -s "$2" "$1"' - "$share" "$victim"
before=$(pid)
sh "$install" --system --archive "$archive" >"$work/out" 2>&1 && { cat "$work/out"; fail "install.sh put the program through a link of its user's"; }
grep -q 'escouade could not copy the program' "$work/out" || { cat "$work/out"; fail "install.sh does not say the copy refused"; }
[ -z "$(ls -A "$victim")" ] || { ls -la "$victim"; fail "install.sh wrote as root through a link of its user's"; }
[ "$(stat -c %U "$victim")" = root ] || fail "install.sh gave a folder of root's to its user"
[ "$(pid)" = "$before" ] || fail "a refused copy restarted the service"
runuser -u escouade -- sh -c 'rm "$1" && mv "$1.kept" "$1"' - "$share"
echo "a link of its user's in its folder: nothing written through it, the service untouched"
first=$(pid)

# The update: checked, put in place, the server stopped at rest and started again by systemd.
runuser -u escouade -- env HOME=/var/lib/escouade ESCOUADE_SERVER_UPDATE_URL="$url" ESCOUADE_SERVER_UPDATE_PUBKEY="$pubkey" \
  escouade-server update --to 9.9.9 >"$work/out" 2>&1 || { cat "$work/out"; fail "escouade-server update failed"; }
cat "$work/out"
grep -q 'Signature' "$work/out" || fail "update did not check the signature"
grep -Eq 'systemd' "$work/out" || fail "update did not see systemd start it again"
[ "$(pid)" != "$first" ] || fail "the server was not restarted"
[ -f /var/lib/escouade/.local/share/escouade-server/escouade-server.old ] || fail "the old program is not kept"
runuser -u escouade -- env HOME=/var/lib/escouade escouade-server health || fail "unhealthy after the update"
runuser -u escouade -- env HOME=/var/lib/escouade ESCOUADE_SERVER_UPDATE_URL="$url" ESCOUADE_SERVER_UPDATE_PUBKEY="$pubkey" \
  escouade-server update --to 9.9.8 >"$work/out" 2>&1 && fail "update took an archive whose signature does not hold"
grep -q 'signature refused' "$work/out" || { cat "$work/out"; fail "update does not say the signature"; }
echo "escouade-server update: signature checked, restarted by systemd; a changed archive refused"

# The automatic update (ESC-702): the service given the fake release and a look every 2 s (a build of development only).
release 9.9.7
mkdir -p /etc/systemd/system/escouade-server.service.d
cat >/etc/systemd/system/escouade-server.service.d/test.conf <<EOF
[Service]
Environment=ESCOUADE_SERVER_UPDATE_URL=$url
Environment=ESCOUADE_SERVER_UPDATE_PUBKEY=$pubkey
Environment=ESCOUADE_SERVER_UPDATE_EVERY=2
EOF
systemctl daemon-reload
systemctl restart escouade-server
as_escouade() { runuser -u escouade -- env HOME=/var/lib/escouade "$@"; }
healthy() { for _ in $(seq 1 60); do as_escouade escouade-server health >/dev/null 2>&1 && return 0; sleep 1; done; return 1; }
healthy || fail "the service did not come back with its update's settings"
journal() { journalctl -u escouade-server -o cat --no-pager --since "@$since"; }
# Off: the version found is said, nothing changes.
as_escouade escouade-server config automatic off >"$work/out" 2>&1 || { cat "$work/out"; fail "config automatic off"; }
grep -q 'Automatic update: off' "$work/out" || { cat "$work/out"; fail "config does not say the automatic off"; }
since=$(date +%s)
before=$(pid)
printf '{"version":"9.9.7"}\n' >"$work/release/latest/download/latest.json"
for _ in $(seq 1 30); do journal | grep -q '9.9.7 is published (the automatic update is off)' && break; sleep 1; done
journal | grep -q '9.9.7 is published (the automatic update is off)' || { journal | tail -20; fail "the automatic off did not say the version"; }
sleep 5
[ "$(pid)" = "$before" ] || fail "the automatic off restarted the server"
grep -q '9.9.7' /var/lib/escouade/.escouade/server-status.json || fail "server-status.json does not say the version found"
echo "the automatic update off: 9.9.7 said, in the log and server-status.json, nothing changed"
# On: found, checked, put in place, restarted at rest by systemd.
since=$(date +%s)
as_escouade escouade-server config automatic on >"$work/out" 2>&1 || { cat "$work/out"; fail "config automatic on"; }
for _ in $(seq 1 90); do [ "$(pid)" != "$before" ] && [ -n "$(pid)" ] && [ "$(pid)" != 0 ] && break; sleep 1; done
[ "$(pid)" != "$before" ] || { journal | tail -30; fail "the automatic update did not restart the server"; }
healthy || { journal | tail -30; fail "unhealthy after the automatic update"; }
sleep 3
journal >"$work/journal"
for line in "9.9.7 found on the $channel channel" '9.9.7: signature checked' '9.9.7 put in' 'at rest, stopping to start again at 9.9.7' 'did not take'; do
  grep -q "$line" "$work/journal" || { tail -40 "$work/journal"; fail "the log does not say: $line"; }
done
after=$(pid)
sleep 8
[ "$(pid)" = "$after" ] || fail "a version that did not take was tried again by itself (a loop of restarts)"
# A changed archive: refused by the automatic update too, nothing changed, never downloaded again.
since=$(date +%s)
gets() { grep -c "GET /download/v9.9.8/escouade-server-9.9.8-linux-$arch.tar.gz " "$work/http.log" || true; }
got=$(gets)
printf '{"version":"9.9.8"}\n' >"$work/release/latest/download/latest.json"
for _ in $(seq 1 30); do journal | grep -q 'signature refused' && break; sleep 1; done
journal | grep -q 'download refused: signature refused' || { journal | tail -20; fail "the automatic update did not refuse a changed archive"; }
[ "$(pid)" = "$after" ] || fail "a refused archive restarted the server"
sleep 6
[ "$(gets)" = "$((got + 1))" ] || fail "a refused archive was downloaded again ($got, then $(gets))"
rm -rf /etc/systemd/system/escouade-server.service.d
systemctl daemon-reload
# The release says its own version again, for what follows.
printf '{"version":"%s"}\n' "$version" >"$work/release/latest/download/latest.json"
echo "the automatic update: found, checked, put in place, restarted at rest by systemd, never looped; a changed archive refused"

sh "$install" --uninstall --system >"$work/out" 2>&1 || fail "uninstall failed"
systemctl cat escouade-server >/dev/null 2>&1 && fail "the service is still there"
[ -e /usr/local/bin/escouade-server ] && fail "the program is still there"
[ -s /var/lib/escouade/.escouade/state.json ] || fail "uninstall removed the data"
echo "uninstalled, the data kept"

# ---------- with openssl alone ----------

mkdir -p "$work/nominisign"
# The service's user runs through this PATH too (health, as escouade): a folder it may enter.
chmod 755 "$work" "$work/nominisign"
for t in /usr/bin/* /bin/*; do
  case $(basename "$t") in minisign) ;; *) [ -e "$work/nominisign/$(basename "$t")" ] || ln -s "$t" "$work/nominisign/$(basename "$t")" 2>/dev/null || true ;; esac
done
PATH=$work/nominisign:/usr/sbin:/sbin sh "$install" --system >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh with openssl failed"; }
grep -q 'SHA-256 and signature checked (openssl)' "$work/out" || { cat "$work/out"; fail "not checked by openssl"; }
PATH=$work/nominisign:/usr/sbin:/sbin sh "$install" --system --version 9.9.8 >"$work/out" 2>&1 && fail "openssl took a changed archive"
echo "openssl alone: the signature checked, a changed archive refused"
sh "$install" --uninstall --system --purge >/dev/null
id escouade >/dev/null 2>&1 && fail "--purge left the user"
[ -e /var/lib/escouade ] && fail "--purge left the data"
echo "uninstalled with --purge: the user and its data gone"

# ---------- a service of a user ----------

# The user of the test removed, its systemd of the user stopped first (userdel refuses a user that still runs).
remove_esc_user() {
  id esc-user >/dev/null 2>&1 || return 0
  loginctl disable-linger esc-user 2>/dev/null || true
  loginctl terminate-user esc-user 2>/dev/null || true
  for _ in $(seq 1 50); do pgrep -u esc-user >/dev/null || break; pkill -u esc-user 2>/dev/null || true; sleep 0.2; done
  userdel -r esc-user >/dev/null 2>&1 || userdel esc-user
  rm -rf /home/esc-user
}
# One left by a run that stopped halfway.
remove_esc_user
useradd --create-home --shell /bin/sh esc-user
uid=$(id -u esc-user)
loginctl enable-linger esc-user
for _ in $(seq 1 50); do [ -S "/run/user/$uid/bus" ] && break; sleep 0.2; done
# The runner's own XDG_CONFIG_HOME (/home/runner/.config) and TMPDIR would follow runuser: the user gets its own, as a
# login of its own would.
as_user() {
  runuser -u esc-user -- env HOME=/home/esc-user XDG_RUNTIME_DIR="/run/user/$uid" \
    XDG_CONFIG_HOME=/home/esc-user/.config XDG_DATA_HOME=/home/esc-user/.local/share XDG_STATE_HOME=/home/esc-user/.local/state \
    XDG_CACHE_HOME=/home/esc-user/.cache TMPDIR=/tmp \
    DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$uid/bus" ESCOUADE_INSTALL_URL="$url" ESCOUADE_INSTALL_PUBKEY="$pubkey" "$@"
}
# The checkout is under the runner's home, which another user may not enter: the user runs a copy, as one downloaded.
cp "$install" "$work/install.sh"
chmod 644 "$work/install.sh"
install=$work/install.sh
as_user sh "$install" >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh as a user failed"; }
as_user systemctl --user is-active --quiet escouade-server || fail "the user's service does not run"
[ -f /home/esc-user/.config/systemd/user/escouade-server.service ] || fail "no unit of the user"
as_user /home/esc-user/.local/bin/escouade-server health || fail "the user's server is not healthy"
grep -q 'Restart=always' /home/esc-user/.config/systemd/user/escouade-server.service || fail "the unit does not restart"
grep -qx 'RestartPreventExitStatus=2 3' /home/esc-user/.config/systemd/user/escouade-server.service || fail "the user's unit has no RestartPreventExitStatus=2 3"
# Its socket (ESC-706): %t/escouade/server.sock, the user's runtime folder.
grep -q 'ExecStart=.* run --socket %t/escouade/server.sock$' /home/esc-user/.config/systemd/user/escouade-server.service ||
  fail "the user's service does not listen on its socket"
usock=/run/user/$uid/escouade/server.sock
[ -S "$usock" ] || fail "no socket at $usock"
[ "$(stat -c '%a %U' "$usock")" = "600 esc-user" ] || fail "the user's socket is $(stat -c '%a %U' "$usock")"
[ "$(stat -c '%a %U' "/run/user/$uid/escouade")" = "700 esc-user" ] || fail "the user's socket folder is not 700"
as_user /home/esc-user/.local/bin/escouade-server status --json | grep -q "\"socket\":\"$usock\"" || fail "the user's status --json does not say its socket"
as_user sh "$install" >"$work/out" 2>&1 && grep -q "already installed" "$work/out" || fail "run again as a user, it installed again"
# A beta installed: the beta channel, kept in the server's settings (ESC-702).
release 9.9.6-beta.1
as_user sh "$install" --version 9.9.6-beta.1 >"$work/out" 2>&1 || { cat "$work/out"; fail "install.sh --version 9.9.6-beta.1"; }
grep -q 'Channel: beta' "$work/out" || { cat "$work/out"; fail "a beta installed does not say its channel"; }
grep -q '"betaUpdates": true' /home/esc-user/.escouade/settings.json || fail "a beta installed is not on the beta channel"
as_user /home/esc-user/.local/bin/escouade-server config | grep -q 'Channel: beta' || fail "config does not say the beta channel"
as_user sh "$install" --uninstall >/dev/null || fail "uninstall as a user"
[ -d /home/esc-user/.escouade ] || fail "the user's data was removed"
as_user sh "$install" --uninstall --purge >/dev/null
[ -e /home/esc-user/.escouade ] && fail "--purge left the user's data"
remove_esc_user
id esc-user >/dev/null 2>&1 && fail "the user of the test is still there"
echo "a service of a user: installed (linger), healthy, idempotent, uninstalled"
echo "install.sh: all checks passed"
