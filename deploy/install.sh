#!/bin/sh
# escouade-server as a systemd service, without Docker (https://escouade.dev/docs/server/).
#
#   curl -fsSLO https://github.com/guillaume-gagnaire/escouade/releases/latest/download/install.sh
#   less install.sh                     # read it first
#   sh install.sh                       # a service of this user (systemctl --user), started at boot (linger)
#   sudo sh install.sh --system         # a service of the system, run by the user `escouade` (made if missing)
#
#   sh install.sh --uninstall [--purge] # the service and the program gone; the data kept, unless --purge
#   sh install.sh --browser             # the page of the browser's client served too (--no-browser turns it off)
#   sh install.sh --archive escouade-server-2.3.0-linux-x64.tar.gz   # a local archive, its .sha256 and .sig beside it
#
# It downloads the archive of the release for this machine (Linux x64 or arm64), checks its SHA-256 and its signature
# (the key of Escouade's updater, below: with `minisign` if it is there, else `openssl`), puts the program in place,
# writes the unit of the service and starts it. Run again, it changes only what differs (another version, another
# unit); the data is never touched but by --purge.
#
# The service is started again after a failure (exit code 1, a crash) and after an update stops it on its new version,
# never when starting again would change nothing: invalid arguments or configuration (exit code 2) and a data folder
# held by another server (exit code 3) leave it stopped (RestartPreventExitStatus), said by journalctl.
#
# The service listens on a Unix socket by default (ESC-706): $XDG_RUNTIME_DIR/escouade/server.sock for a service of the
# user, /run/escouade-server/server.sock for one of the system, each in a folder 0700 that is its user's alone: the
# other accounts of the machine cannot reach the API, nor take its place while it restarts. Escouade on your computer
# reaches a server in https alone: put a TLS proxy of this machine (Caddy, nginx) in front of a port of 127.0.0.1, with
# --port N (a proxy of another account cannot reach the socket), and its domain in ESCOUADE_SERVER_ALLOW_HOSTS (the guide
# says how). Run again on an installation, it keeps how the service listens unless --socket or --port is given.
#
# The server then updates itself (ESC-702): it looks for a version of its channel shortly after it starts and every 15
# minutes, checks its signature as below, puts it in place and restarts at rest only, under systemd. A beta installed
# (--version X.Y.Z-beta.N) puts it on the beta channel. `escouade-server config` turns it off or changes the channel.
#
# Options:
#   --version X.Y.Z   this version (else the latest release's); a beta (X.Y.Z-beta.N) puts the server on the beta channel
#   --system          a service of the system (as root), run by --user (default: escouade)
#   --user NAME       with --system: the user that runs it
#   --socket          the API on the service's Unix socket (the default of a new installation)
#   --port N          the API on 127.0.0.1:N instead of a socket (46480: the usual port; for a proxy, or the fallback)
#   --no-start        installs without starting the service
#   --browser         serves the page of the browser's client on the API's port (ESCOUADE_SERVER_BROWSER=1 in the unit),
#                     kept by the next runs until --no-browser
#   --no-browser      turns it off
#   --owner LINE      the computer that takes this new server (ESC-874): the line « escouade-owner:ed25519:… » that
#                     Escouade gives in « Ajouter un serveur » (Add a server), written in the unit as ESCOUADE_OWNER and
#                     kept by the next runs; without it, the log gives a claim code at the start
#   --archive FILE    installs this local archive (built from the sources, or downloaded apart) instead of downloading
#                     one: FILE.sha256 and FILE.sig beside it are checked as a download's; refused without them
#   --insecure-unsigned  with --archive, for a trial only: the signature NOT checked, said loudly
#   --uninstall       removes the service and the program, keeps the data
#   --purge           with --uninstall: removes the data too (~/.escouade; with --system, the user and its home)
#   -h, --help
#
# For the tests only: ESCOUADE_INSTALL_URL (another address of the releases) and ESCOUADE_INSTALL_PUBKEY (another key,
# in base64 as tauri.conf.json holds one).
set -eu

REPO_URL=https://github.com/guillaume-gagnaire/escouade/releases
# The public key of the app's updater (plugins.updater.pubkey of src-tauri/tauri.conf.json), which signs the server's
# archives too: escouade-server checks its own updates with it.
UPDATER_PUBKEY=dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU3NzMxM0UzRTI4MkZDRjYKUldUMi9JTGk0eE56Vi93TCs0dEUyL1hBOXEwOEU0RmYvUFgrbWpHa0tWNVFLR1lLdVltRXNvaHYK
SERVICE=escouade-server

url=${ESCOUADE_INSTALL_URL:-$REPO_URL}
pubkey=${ESCOUADE_INSTALL_PUBKEY:-$UPDATER_PUBKEY}
version=
system=0
user=escouade
start=1
uninstall=0
purge=0
browser=
owner=
archive=
unsigned=0
# How the API listens: socket, port, or empty (a new installation: the socket; one there: as it is).
listen=
DEFAULT_PORT=46480
port=$DEFAULT_PORT
# The local port proposed for the browser's page (ESC-75): an uncommon one, kept to Escouade alone. The page's key
# belongs to the origin http://127.0.0.1:<port>: whatever another program serves there, before or after, acts as it.
PAGE_PORT=47823

say() { printf '%s\n' "$*"; }
die() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}
usage() { sed -n '2,/^set -eu/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case $1 in
    --version) version=${2:?--version needs a version}; shift ;;
    --version=*) version=${1#*=} ;;
    --system) system=1 ;;
    --user) user=${2:?--user needs a name}; shift ;;
    --user=*) user=${1#*=} ;;
    --socket) listen=socket ;;
    --port) listen=port; port=${2:?--port needs a port}; shift ;;
    --port=*) listen=port; port=${1#*=} ;;
    --no-start) start=0 ;;
    --uninstall) uninstall=1 ;;
    --purge) purge=1 ;;
    --browser) browser=1 ;;
    --no-browser) browser=0 ;;
    --owner) owner=${2:?--owner needs the line of Escouade}; shift ;;
    --owner=*) owner=${1#*=} ;;
    --archive) archive=${2:?--archive needs a file}; shift ;;
    --archive=*) archive=${1#*=} ;;
    --insecure-unsigned) unsigned=1 ;;
    -h | --help) usage; exit 0 ;;
    *) die "unknown option: $1 (--help)" ;;
  esac
  shift
done
version=${version#v}
[ "$purge" = 0 ] || [ "$uninstall" = 1 ] || die "--purge goes with --uninstall"
# The line as Escouade copies it (ESCOUADE_OWNER=… too): a public key, nothing secret; its form checked here, its key by
# the server at its start.
owner=${owner#ESCOUADE_OWNER=}
case "$owner" in
  "" | escouade-owner:ed25519:*) ;;
  *) die "--owner: not a line of Escouade (escouade-owner:ed25519:…)" ;;
esac
case "$owner" in *[!A-Za-z0-9:_-]*) die "--owner: not a line of Escouade (escouade-owner:ed25519:…)" ;; esac
[ "$unsigned" = 0 ] || [ -n "$archive" ] || die "--insecure-unsigned goes with --archive"
if [ -n "$archive" ]; then
  [ -z "$version" ] || die "--archive and --version: the archive says its version"
  [ -f "$archive" ] || die "--archive: no file at $archive"
  # Read before any `cd`, and by a user of the system's service too.
  case $archive in /*) ;; *) archive=$(pwd)/$archive ;; esac
fi
case $version in
  '' | [0-9]*.[0-9]*.[0-9]*) ;;
  *) die "--version: \"$version\" is not a version (X.Y.Z)" ;;
esac
case $user in
  *[!a-z0-9_-]* | '') die "--user: \"$user\" is not a user name" ;;
esac
[ "$system" = 0 ] || [ "$user" != root ] || die "--user: the service never runs as root (its agents would)"
case $port in
  '' | *[!0-9]*) die "--port: \"$port\" is not a port" ;;
esac
[ "$port" -ge 1 ] && [ "$port" -le 65535 ] || die "--port: \"$port\" is not a port"

[ "$(uname -s)" = Linux ] || die "escouade-server runs on Linux"
case $(uname -m) in
  x86_64 | amd64) arch=x64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) die "no escouade-server for $(uname -m) (Linux x64 and arm64 only)" ;;
esac
command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ] ||
  die "systemd is not running here: use the Docker image (https://escouade.dev/docs/server/)"

# Where it goes.
if [ "$system" = 1 ]; then
  [ "$(id -u)" = 0 ] || die "--system installs as root: sudo sh install.sh --system"
  home=$(getent passwd "$user" | cut -d: -f6 || true)
  [ -n "$home" ] || home=/var/lib/$user
  bin_link=/usr/local/bin/escouade-server
  unit_dir=/etc/systemd/system
  ctl() { systemctl "$@"; }
  as_user() { runuser -u "$user" -- env HOME="$home" "$@"; }
  pair_cmd="sudo -u $user -H escouade-server pair"
else
  [ "$(id -u)" != 0 ] || die "as root, install a service of the system: sh install.sh --system"
  user=$(id -un)
  home=$HOME
  bin_link=$home/.local/bin/escouade-server
  unit_dir=${XDG_CONFIG_HOME:-$home/.config}/systemd/user
  ctl() { systemctl --user "$@"; }
  as_user() { "$@"; }
  pair_cmd="escouade-server pair"
fi
dir=$home/.local/share/escouade-server
data=$home/.escouade
unit=$unit_dir/$SERVICE.service

# How the API listens: as asked; else as the service there does (never changed behind the user's back); else the socket.
kept=0
if [ -z "$listen" ] && [ "$uninstall" = 0 ]; then
  if [ -f "$unit" ]; then
    if grep -q -- '--socket' "$unit"; then
      listen=socket
    else
      listen=port
      was=$(sed -n 's/^ExecStart=.* --port \([0-9][0-9]*\).*/\1/p' "$unit" | head -1)
      port=${was:-$DEFAULT_PORT}
    fi
    kept=1
  else
    listen=socket
  fi
fi
if [ "$system" = 1 ]; then
  socket_path=/run/$SERVICE/server.sock
  socket_arg=$socket_path
else
  socket_path=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/escouade/server.sock
  # In the unit, systemd's own name of the user's runtime folder ($XDG_RUNTIME_DIR).
  socket_arg=%t/escouade/server.sock
fi
if [ "$listen" = socket ]; then
  exec_args="run --socket $socket_arg"
  listening="the Unix socket $socket_path"
  proxy_hint=" The socket
     is this service's account's alone: for a proxy of another account, run install.sh again with --port $DEFAULT_PORT."
  page_tunnel="ssh -N -L $PAGE_PORT:$socket_path <this server>"
else
  # The usual port is written as before (`run`): an installation of before ESC-706 keeps its very unit.
  if [ "$port" = "$DEFAULT_PORT" ]; then exec_args=run; else exec_args="run --port $port"; fi
  listening="the port $port of 127.0.0.1"
  proxy_hint=
  page_tunnel="ssh -N -L $PAGE_PORT:127.0.0.1:$port <this server>"
fi

# ---------- uninstall ----------

if [ "$uninstall" = 1 ]; then
  if [ "$system" = 0 ] && [ -z "${XDG_RUNTIME_DIR:-}" ]; then
    export XDG_RUNTIME_DIR=/run/user/$(id -u)
  fi
  if [ -f "$unit" ]; then
    ctl disable --now "$SERVICE" >/dev/null 2>&1 || true
    rm -f "$unit"
    ctl daemon-reload || true
    say "The service $SERVICE is stopped and removed."
  fi
  # In the service's user's folder: removed as that user while it exists (BC9-05).
  if [ "$system" = 0 ] || id "$user" >/dev/null 2>&1; then
    as_user rm -rf "$dir" "$dir.new" "$dir.old"
  else
    rm -rf "$dir" "$dir.new" "$dir.old"
  fi
  if [ -L "$bin_link" ] || [ -f "$bin_link" ]; then rm -f "$bin_link"; fi
  say "The program is removed."
  if [ "$purge" = 1 ]; then
    if [ "$system" = 1 ] && id "$user" >/dev/null 2>&1; then
      pkill -u "$user" >/dev/null 2>&1 || true
      userdel -r "$user" >/dev/null 2>&1 || userdel "$user"
      rm -rf "$home"
      say "The user $user and its home ($home: Escouade's data, the harnesses and their sign-ins) are removed."
    else
      rm -rf "$data"
      say "Escouade's data ($data) is removed. The harnesses' own folders (~/.claude…) are theirs: left as they are."
    fi
  else
    say "Escouade's data is kept in $data (sh install.sh --uninstall --purge removes it)."
  fi
  exit 0
fi

# ---------- tools ----------

if command -v curl >/dev/null 2>&1; then
  fetch() { curl -fsSL --proto '=https,http' --retry 3 -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
  fetch() { wget -q -O "$2" "$1"; }
elif [ -z "$archive" ]; then
  die "curl or wget is needed"
fi
for tool in tar sha256sum base64 sed cmp; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is needed"
done
if [ "$unsigned" = 1 ]; then
  verifier=none
elif command -v minisign >/dev/null 2>&1; then
  verifier=minisign
elif command -v openssl >/dev/null 2>&1 && openssl list -digest-algorithms 2>/dev/null | grep -qi blake2b512; then
  verifier=openssl
else
  die "minisign or openssl (3 or newer) is needed to check the signature: apt install minisign (or openssl)"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

# `file` signed as the Tauri updater signs (`sig`: the minisign signature file, in base64), by the key `pubkey`.
verify() {
  file=$1
  sig=$2
  printf '%s' "$pubkey" | base64 -d >"$tmp/key.txt" 2>/dev/null || return 1
  base64 -d <"$sig" >"$tmp/sig.txt" 2>/dev/null || return 1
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
  comment=$(sed -n 3p "$tmp/sig.txt")
  comment=${comment#trusted comment: }
  sed -n 4p "$tmp/sig.txt" | base64 -d >"$tmp/g.bin" 2>/dev/null || return 1
  { cat "$tmp/s.raw"; printf '%s' "$comment"; } >"$tmp/g.msg"
  openssl pkeyutl -verify -pubin -inkey "$tmp/pk.pem" -rawin -in "$tmp/g.msg" -sigfile "$tmp/g.bin" >/dev/null 2>&1
}

# ---------- the version and its archive ----------

if [ -z "$version" ] && [ -z "$archive" ]; then
  fetch "$url/latest/download/latest.json" "$tmp/latest.json" || die "the latest release is not readable at $url"
  version=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"v\{0,1\}\([0-9][0-9A-Za-z.-]*\)".*/\1/p' "$tmp/latest.json" | head -1)
  [ -n "$version" ] || die "no version in latest.json"
fi
installed=
# Asked as its user: with --system, the program in place is the service's user's (escouade-server update replaces it),
# and what that user may change never runs as root (BC-9).
if [ -x "$dir/escouade-server" ]; then
  installed=$(as_user "$dir/escouade-server" --version 2>/dev/null | sed -n 's/^escouade-server //p' || true)
fi

check_sha256() { # <archive> <its .sha256>
  expected=$(cut -d' ' -f1 <"$2")
  actual=$(sha256sum "$1" | cut -d' ' -f1)
  [ -n "$expected" ] && [ "$expected" = "$actual" ]
}
# The archive checked, opened in $src: root's, never the owner's that the archive names; readable by the service's
# user (who copies it in place) and by `nobody` (who asks an archive its version), writable by none of them.
unpack() {
  mkdir -p "$tmp/x"
  tar --no-same-owner -xzf "$1" -C "$tmp/x"
  chmod -R u+rwX,go=rX "$tmp/x"
  chmod 711 "$tmp"
  src=$tmp/x
  [ -f "$src/escouade-server" ] || src=$tmp/x/escouade-server
  [ -f "$src/escouade-server" ] || die "the archive holds no escouade-server"
}
# The version of the program of an archive just opened (--archive), asked of it. With --system, never as root (BC9-05):
# as `nobody`, who owns nothing here; without that account, read in the archive's name, its program not run.
archive_version() {
  if [ "$system" = 0 ]; then
    "$src/escouade-server" --version 2>/dev/null | sed -n 's/^escouade-server //p' || true
  elif id nobody >/dev/null 2>&1; then
    (cd / && runuser -u nobody -- env HOME=/nonexistent "$src/escouade-server" --version) 2>/dev/null |
      sed -n 's/^escouade-server //p' || true
  else
    say "No account nobody here: the version read in the archive's name, its program not run as root." >&2
    printf '%s\n' "$name" | sed -n 's/^escouade-server-\([0-9][0-9A-Za-z.-]*\)-linux-[a-z0-9]*\.tar\.gz$/\1/p'
  fi
}

src=
if [ -n "$archive" ]; then
  # A local archive (--archive): its SHA-256 and its signature beside it, checked as a download's.
  name=$(basename "$archive")
  if [ "$unsigned" = 1 ]; then
    # Said loudly, on both outputs: nothing proves where this program comes from, and it runs with the sign-ins here.
    loud="
!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!
!!  WARNING: --insecure-unsigned: THE SIGNATURE OF $name IS NOT CHECKED.
!!  Nothing proves where this program comes from, and it runs with the accounts signed in on this server.
!!  For a trial only, never on a server that holds real work: install a signed archive to leave this state.
!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!
"
    say "$loud"
    printf '%s\n' "$loud" >&2
    if [ -f "$archive.sha256" ]; then
      check_sha256 "$archive" "$archive.sha256" || die "SHA-256 refused: $archive is not the archive its .sha256 names. Nothing is changed."
      say "SHA-256 checked; the signature NOT checked (--insecure-unsigned)."
    fi
  else
    [ -f "$archive.sha256" ] || die "no $archive.sha256 beside the archive: refused unchecked (--insecure-unsigned, for a trial only). Nothing is changed."
    [ -f "$archive.sig" ] || die "no $archive.sig beside the archive: refused unsigned (--insecure-unsigned, for a trial only). Nothing is changed."
    check_sha256 "$archive" "$archive.sha256" || die "SHA-256 refused: $archive is not the archive its .sha256 names. Nothing is changed."
    verify "$archive" "$archive.sig" || die "signature refused ($verifier): $archive is not signed by Escouade's release key. Nothing is changed."
    say "SHA-256 and signature checked ($verifier)."
  fi
  unpack "$archive"
  version=$(archive_version)
  [ -n "$version" ] || die "the program of $archive does not run here (Linux $arch). Nothing is changed."
fi

changed=0
if [ "$installed" = "$version" ] && { [ -z "$src" ] || as_user cmp -s "$src/escouade-server" "$dir/escouade-server"; }; then
  say "escouade-server $version is already installed in $dir."
else
  if [ -z "$src" ]; then
    name=escouade-server-$version-linux-$arch.tar.gz
    say "Downloading $name…"
    base=$url/download/v$version
    fetch "$base/$name" "$tmp/$name" || die "$base/$name is not readable"
    fetch "$base/$name.sha256" "$tmp/$name.sha256" || die "$base/$name.sha256 is not readable"
    fetch "$base/$name.sig" "$tmp/$name.sig" || die "$base/$name.sig is not readable"
    check_sha256 "$tmp/$name" "$tmp/$name.sha256" || die "SHA-256 refused: the archive is not the release's. Nothing is changed."
    verify "$tmp/$name" "$tmp/$name.sig" || die "signature refused ($verifier): the archive does not come from Escouade's release. Nothing is changed."
    say "SHA-256 and signature checked ($verifier)."
    unpack "$tmp/$name"
  fi
  if [ "$system" = 1 ]; then
    if ! id "$user" >/dev/null 2>&1; then
      useradd --system --create-home --home-dir "$home" --shell /bin/bash "$user"
      say "User $user made (home $home)."
    fi
    # A user there without its home: made by root, then its alone (its parent is root's, as /var/lib).
    [ -d "$home" ] || install -d -m 0750 -o "$user" -g "$(id -gn "$user")" "$home"
  fi
  # Put in place by the service's user itself (BC9-05): the folder is its own, so a link it planted there (or swapped in
  # while this runs) leads nowhere it may not write already. Never written by root, never followed by root.
  as_user mkdir -p "$(dirname "$dir")" || die "$user cannot write in $(dirname "$dir"): its home ($home) must be its own"
  as_user rm -rf "$dir.new"
  as_user cp -R "$src" "$dir.new" || die "$user could not copy the program into $dir.new. Nothing else is changed."
  as_user rm -rf "$dir.old"
  as_user sh -c '[ ! -d "$1" ] || mv "$1" "$1.old"' - "$dir"
  as_user mv "$dir.new" "$dir"
  changed=1
  say "escouade-server $version put in $dir."
fi
if [ "$system" = 1 ]; then
  # The program is its user's, as the app is: `escouade-server update`, run by it, puts the next version in place. All
  # of $home/.local is made by that user (above), so nothing there is root's to give back: no `chown -R` by root.
  as_user mkdir -p "$home/.local/share" "$home/.local/bin"
  # In /usr/local/bin, a launcher of root's rather than a link to that program: it runs it as its user alone. A
  # `sudo escouade-server …` would otherwise run as root a program the service's user (its agents) may change (BC9-05).
  cat >"$tmp/launcher" <<LAUNCHER
#!/bin/sh
# Written by install.sh --system (https://escouade.dev/docs/server/); written again by the next run.
# escouade-server is the program of the user $user, who may change it (escouade-server update): it runs as that user
# alone, never as root nor as another account.
if [ "\$(id -u)" != "\$(id -u $user 2>/dev/null)" ]; then
  printf '%s\n' "escouade-server runs as its user $user alone, never as \$(id -un): sudo -u $user -H escouade-server \$*" >&2
  exit 1
fi
exec $dir/escouade-server "\$@"
LAUNCHER
  mkdir -p "$(dirname "$bin_link")"
  if [ -L "$bin_link" ] || ! cmp -s "$tmp/launcher" "$bin_link"; then
    install -m 0755 -o root -g root "$tmp/launcher" "$bin_link.new"
    mv -f "$bin_link.new" "$bin_link"
  fi
else
  mkdir -p "$(dirname "$bin_link")"
  if [ "$(readlink "$bin_link" 2>/dev/null || true)" != "$dir/escouade-server" ]; then
    ln -sfn "$dir/escouade-server" "$bin_link"
  fi
fi

# ---------- the service ----------

# The browser's client: as asked; else as the unit in place has it, and said (never turned off without a word).
if [ -z "$browser" ]; then
  browser=0
  if [ -f "$unit" ] && grep -qx 'Environment=ESCOUADE_SERVER_BROWSER=1' "$unit"; then
    browser=1
    say "The browser's client stays on, as the service had it (--no-browser turns it off)."
  fi
fi
# The computer that takes it: as asked; else as the unit in place has it.
if [ -z "$owner" ] && [ -f "$unit" ]; then
  owner=$(sed -n 's/^Environment=ESCOUADE_OWNER=//p' "$unit" | head -n 1)
fi
mkdir -p "$unit_dir"
if [ "$system" = 1 ]; then
  cat >"$tmp/unit" <<EOF
# Written by install.sh (https://escouade.dev/docs/server/); written again by the next run.
[Unit]
Description=Escouade server (escouade-server)
Documentation=https://escouade.dev/docs/server/
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=$user
Group=$(id -gn "$user")
WorkingDirectory=$home
ExecStart=$dir/escouade-server $exec_args
# The folder of its socket (ESC-706): /run/$SERVICE, 0700, its user's alone.
RuntimeDirectory=$SERVICE
RuntimeDirectoryMode=0700
# The clean stop: SIGTERM to the server alone, which stops its agents itself (each resumes its session).
KillMode=mixed
TimeoutStopSec=90
# Started again after a crash, and after \`escouade-server update\` or its automatic update stops it on its new version.
Restart=always
RestartSec=3
# Never when that would change nothing: 2, invalid arguments or configuration; 3, the data folder held by another
# server (the exit codes of escouade-server --help).
RestartPreventExitStatus=2 3
UMask=0077
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=full
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF
else
  cat >"$tmp/unit" <<EOF
# Written by install.sh (https://escouade.dev/docs/server/); written again by the next run.
[Unit]
Description=Escouade server (escouade-server)
Documentation=https://escouade.dev/docs/server/

[Service]
Type=simple
ExecStart=$dir/escouade-server $exec_args
# The clean stop: SIGTERM to the server alone, which stops its agents itself (each resumes its session).
KillMode=mixed
TimeoutStopSec=90
# Started again after a crash, and after \`escouade-server update\` or its automatic update stops it on its new version.
Restart=always
RestartSec=3
# Never when that would change nothing: 2, invalid arguments or configuration; 3, the data folder held by another
# server (the exit codes of escouade-server --help).
RestartPreventExitStatus=2 3
UMask=0077
NoNewPrivileges=yes

[Install]
WantedBy=default.target
EOF
fi
if [ "$browser" = 1 ]; then
  sed -i '/^ExecStart=/a\
# The page of the browser'"'"'s client on the API'"'"'s port (install.sh --browser; --no-browser turns it off).\
Environment=ESCOUADE_SERVER_BROWSER=1' "$tmp/unit"
fi
if [ -n "$owner" ]; then
  sed -i "/^ExecStart=/a\\
# The computer that takes this server without a console (install.sh --owner, ESC-874).\\
Environment=ESCOUADE_OWNER=$owner" "$tmp/unit"
fi
if [ "$kept" = 1 ]; then
  say "Listening kept as the service there does: $listening (--socket or --port N to change it)."
else
  say "Listening: $listening."
fi
if ! cmp -s "$tmp/unit" "$unit" 2>/dev/null; then
  cp "$tmp/unit" "$unit"
  changed=1
  say "Service written: $unit"
fi

if [ "$system" = 0 ]; then
  # A service of the user runs while they are logged in, or always with linger: a server runs H24.
  if [ "$(loginctl show-user "$user" -p Linger --value 2>/dev/null || true)" != yes ]; then
    loginctl enable-linger "$user" 2>/dev/null ||
      say "WARNING: linger is not on, so the service stops when you log out: sudo loginctl enable-linger $user"
  fi
  [ -n "${XDG_RUNTIME_DIR:-}" ] || export XDG_RUNTIME_DIR=/run/user/$(id -u)
fi
ctl daemon-reload
if [ "$start" = 1 ]; then
  ctl enable "$SERVICE" >/dev/null 2>&1
  if [ "$changed" = 1 ] || ! ctl is-active --quiet "$SERVICE"; then
    ctl restart "$SERVICE"
  fi
  ok=0
  journal="journalctl $([ "$system" = 1 ] || printf -- '--user ')-u $SERVICE"
  for _ in $(seq 1 120); do
    if as_user "$dir/escouade-server" health --data-dir "$data" >/dev/null 2>&1; then
      ok=1
      break
    fi
    # Stopped for good (RestartPreventExitStatus): said at once, and why, rather than waited for.
    if [ "$(ctl show -p ActiveState --value "$SERVICE" 2>/dev/null)" = failed ]; then
      code=$(ctl show -p ExecMainStatus --value "$SERVICE" 2>/dev/null || true)
      case $code in
        2) die "the server refused its arguments or its configuration (exit code 2) and is not started again: $journal" ;;
        3) die "the data folder $data is held by another server (exit code 3): stop that one first, then $([ "$system" = 1 ] && printf 'systemctl' || printf 'systemctl --user') restart $SERVICE" ;;
        *) die "the service stopped (exit code $code): $journal" ;;
      esac
    fi
    sleep 1
  done
  [ "$ok" = 1 ] || die "the service did not come up in 120 s: $journal"
  say "The service $SERVICE runs ($(as_user "$dir/escouade-server" health --data-dir "$data"))."
else
  say "Not started (--no-start): $([ "$system" = 1 ] && printf 'systemctl' || printf 'systemctl --user') enable --now $SERVICE"
fi

# A beta installed (after the start: the new program answers `config`): the server's channel is the beta's, kept in its settings (ESC-702), until `config channel stable`.
case $version in
  *-*)
    as_user "$dir/escouade-server" config channel beta --data-dir "$data" >/dev/null ||
      die "the beta channel could not be kept in $data"
    say "Channel: beta (escouade-server config channel stable to go back)."
    ;;
esac

if [ "$system" = 0 ]; then
  case ":$PATH:" in
    *":$(dirname "$bin_link"):"*) ;;
    *) say "Add $(dirname "$bin_link") to your PATH to run escouade-server by its name." ;;
  esac
fi
cat <<EOF

Next:
  1. An https address: Escouade reaches a server in https alone. The API is on $listening, in http
     to this machine only: put a TLS proxy in front of it (Caddy, nginx), or have the server serve https by its own
     certificate. The steps: https://escouade.dev/docs/server/$proxy_hint
  2. In Escouade on your computer, Settings › Servers, « Ajouter un serveur » (Add a server), that address, then « Prendre
     le serveur » (Claim the server): with the line given to --owner, or the claim code of the log
     (journalctl $([ "$system" = 1 ] || printf -- "--user ")-u $SERVICE). A code for another device:   $pair_cmd
  3. Updates: automatic (the signature checked, the restart at rest); escouade-server config turns them off or
     changes the channel, escouade-server update runs one now.
EOF
if [ "$browser" = 1 ]; then
  cat <<EOF
  4. The browser's client is on: open http://127.0.0.1:$PAGE_PORT/ in a browser of your computer, through its own
     tunnel by hand ($page_tunnel), and pair it with a code of step 2. Behind a TLS proxy, its name alone, in
     https:// (ESCOUADE_SERVER_ALLOW_HOSTS). sh install.sh --no-browser turns it off.
     Keep that local port ($PAGE_PORT, or another uncommon one) to Escouade alone: the browser's key belongs to that
     address, and another program served on it, before or after (another tunnel, a development server), acts as that
     browser as long as one of its pages stays open or cached. After lending the port: « Oublier ce serveur » (Forget
     this server) in the page, then pair it again.
EOF
fi
cat <<EOF

The accounts the agents use (Claude Code and the others) are signed in on this server and their sign-ins live here,
in $home: the security of this server (its disk, its SSH access, its backups) becomes theirs.
Data: $data (back it up while the service is stopped).
EOF
