#!/bin/sh
# The client of the team server against the published escouade-team-server (ESC-856, docs/TEAM-SERVER.md §14.1): for
# each version of tests/compat/team-servers.json, its Linux x64 archive from the GitHub release, checked by its
# .sha256 and its .sig (minisign, the updater's key, as the Release signs it), then the client's tests of
# crates/escouade-team/tests/compat.rs against its program (ESCOUADE_TEAM_COMPAT_SERVER).
#
#   sh scripts/team-server-compat.sh [<version>...]     every version of the list by default
#
# COMPAT_LIST: the list, tests/compat/team-servers.json by default: the oldest version still allowed and the latest of
# each protocol, from the first one published in protocol 2 (2.3.0-beta.23) on. Its "$comment" says how to add one; an
# empty list is a failure. The servers of protocol 1 are refused by the client since MT-3: no list holds them.
#
# COMPAT_STEP: fetch (download and check), test (run the tests on what was fetched), all (the default). The CI's job
# does all; on Windows, fetch in Git Bash (Node checks the signature) and test in WSL (the program is Linux's):
#   COMPAT_DIR=/d/escouade-tmp/team-compat COMPAT_STEP=fetch sh scripts/team-server-compat.sh
#   wsl -e bash -lc 'cd /mnt/c/…/escouade && COMPAT_DIR=/mnt/d/escouade-tmp/team-compat COMPAT_STEP=test \
#     CARGO_TARGET_DIR=$HOME/targets/escouade sh scripts/team-server-compat.sh'
# COMPAT_DIR: the folder of the archives (a new temporary one by default). REPO: owner/name of the releases (the list's
# "repository" by default).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
list=$root/${COMPAT_LIST:-tests/compat/team-servers.json}
step=${COMPAT_STEP:-all}
work=${COMPAT_DIR:-$(mktemp -d)}
mkdir -p "$work"

if [ $# -gt 0 ]; then
  versions=$*
else
  versions=$(grep -o '"version": *"[^"]*"' "$list" | sed 's/.*"\([^"]*\)"$/\1/')
fi
if [ -z "$versions" ]; then
  echo "team-server-compat.sh: no version in $list: nothing would be proved" >&2
  exit 1
fi

fetch() {
  v=$1
  # The releases' repository: the list's (a fork's run fetches the same archives), or REPO.
  repo=${REPO:-$(grep -o '"repository": *"[^"]*"' "$list" | sed 's/.*"\([^"]*\)"$/\1/')}
  dir=$work/$v
  name=escouade-team-server-$v-linux-x64.tar.gz
  rm -rf "$dir"
  mkdir -p "$dir/bin"
  for f in "$name" "$name.sha256" "$name.sig"; do
    curl -fsSL --retry 3 -o "$dir/$f" "https://github.com/$repo/releases/download/v$v/$f"
  done
  # The digest names the archive alone: checked in its folder.
  (cd "$dir" && sha256sum -c "$name.sha256")
  node "$root/scripts/minisign-verify.mjs" "$dir/$name" "$dir/$name.sig"
  tar -xzf "$dir/$name" -C "$dir/bin"
  [ -f "$dir/bin/escouade-team-server/escouade-team-server" ] || {
    echo "team-server-compat.sh: no program in $name" >&2
    exit 1
  }
}

run() {
  v=$1
  program=$work/$v/bin/escouade-team-server/escouade-team-server
  [ -f "$program" ] || { echo "team-server-compat.sh: $v not fetched in $work (COMPAT_STEP=fetch)" >&2; exit 1; }
  said=$("$program" --version)
  [ "$said" = "escouade-team-server $v" ] || { echo "team-server-compat.sh: $program says « $said »" >&2; exit 1; }
  # What the list says it lacks (`"without": [...]`, on its version's line).
  without=$(grep -F "\"version\": \"$v\"" "$list" | sed -n 's/.*"without": *\[\([^]]*\)\].*/\1/p' | tr -d '",')
  echo "== the client against escouade-team-server $v${without:+ (without: $without)}"
  (cd "$root/src-tauri" && ESCOUADE_TEAM_COMPAT_SERVER="$program" ESCOUADE_TEAM_COMPAT_WITHOUT="$without" \
    cargo test --locked -p escouade-team --test compat -- --test-threads 2)
}

for v in $versions; do
  case $step in
    fetch) fetch "$v" ;;
    test) run "$v" ;;
    all) fetch "$v" && run "$v" ;;
    *) echo "COMPAT_STEP: fetch, test or all" >&2; exit 2 ;;
  esac
done
[ "$step" = fetch ] || echo "== the client goes with every server of the list: $(echo $versions)"
