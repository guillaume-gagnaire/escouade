#!/bin/sh
# The image of escouade-connector (deploy/connector/Dockerfile, RP-6) tried as a company runs it: read-only, no
# capability, no new privileges, connector.toml mounted read-only, a new volume for its state. It says its version; it
# runs as 65532, not root; it has no shell; it waits for its pairing and says so in its journal (the logs); `update`
# refuses (a new image is the update); SIGTERM stops it cleanly; `pair` without a server fails without a word of a code.
# Nothing pushed, no network but the loopback's.
#
#   sh scripts/connector-image-test.sh <image, e.g. escouade-connector:0.0.0-ci>
#
# DOCKER: docker (by default) or podman.
set -eu
image=${1:?usage: connector-image-test.sh <image>}
docker=${DOCKER:-docker}
name=escouade-connector-test-$$
volume=escouade-connector-test-$$
host_path() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
export MSYS_NO_PATHCONV=1
work=$(mktemp -d)
fail() {
  echo "::error::$1"
  "$docker" logs "$name" 2>&1 | tail -20 || true
  exit 1
}
cleanup() {
  "$docker" rm -f "$name" >/dev/null 2>&1 || true
  "$docker" volume rm -f "$volume" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT INT TERM
printf 'allow = ["gitlab.example.internal:22"]\nauto_update = true\n' >"$work/connector.toml"
chmod 644 "$work/connector.toml"
run() {
  "$docker" run --rm --read-only --cap-drop ALL --security-opt no-new-privileges --network none \
    -v "$(host_path "$work/connector.toml"):/etc/escouade-connector/connector.toml:ro" \
    -v "$volume:/var/lib/escouade-connector" "$image" "$@"
}

run version | grep -q '^escouade-connector [0-9]' || fail "it does not say its version"
"$docker" run --rm --entrypoint /bin/sh "$image" -c true >/dev/null 2>&1 && fail "the image has a shell"
user=$("$docker" image inspect --format '{{.Config.User}}' "$image")
[ "$user" = 65532:65532 ] || fail "the image runs as $user"
run update >"$work/out" 2>&1 && fail "update ran in the image"
grep -q 'a new image is the update' "$work/out" || { cat "$work/out"; fail "update does not say a new image is the update"; }
run pair wss://127.0.0.1:9/connector ABCD-EFGH >"$work/out" 2>&1 && fail "pair without a server succeeded"
grep -qi 'abcd' "$work/out" && fail "pair said the code"
echo "version, no shell, 65532, update refused, pair without a server fails without the code"

"$docker" run -d --name "$name" --read-only --cap-drop ALL --security-opt no-new-privileges --network none \
  -v "$(host_path "$work/connector.toml"):/etc/escouade-connector/connector.toml:ro" \
  -v "$volume:/var/lib/escouade-connector" "$image" >/dev/null
for _ in $(seq 1 30); do "$docker" logs "$name" 2>&1 | grep -q '"event":"not-paired"' && break; sleep 0.5; done
"$docker" logs "$name" 2>&1 | grep -q '"event":"not-paired"' || fail "it does not say it waits for its pairing"
"$docker" logs "$name" 2>&1 | grep -q 'does not update itself here' || fail "auto_update is not said to do nothing in the image"
"$docker" stop -t 20 "$name" >/dev/null
"$docker" logs "$name" 2>&1 | grep -q '"event":"stopped"' || fail "no clean stop at SIGTERM"
code=$("$docker" inspect --format '{{.State.ExitCode}}' "$name")
[ "$code" = 0 ] || fail "it ended with $code"
echo "run read-only, no capability: waits for its pairing, says auto_update does nothing here, stops cleanly at SIGTERM"
echo "the image of escouade-connector: all checks passed"
