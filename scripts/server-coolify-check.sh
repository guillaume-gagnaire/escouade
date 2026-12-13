#!/bin/sh
# The image of escouade-server run as Coolify runs it (EX-5, ESC-877, docs/TEAM-MULTI.md § 13, docs/REMOTE.md « Le
# serveur d'exécution dans un conteneur de Coolify »): the options of deploy/coolify/docker-compose.yml (a volume on
# /data, read-only, no capability, no-new-privileges, the sysctl of the low ports, the advised limits, the platform said
# « coolify »), and each line « exécution » of § 13 tried from the host, as Escouade does it, never by a console:
#
#   1. without a domain: the API published on 127.0.0.1 of the host, in https by the server's own certificate drawn at
#      the first start in /data, its fingerprint in the log; taken by ESCOUADE_OWNER (a fictitious key) after the
#      fingerprint compared; the devices, a pairing code, the overview and the log, an agent of the fake `claude` in a
#      worktree of a Git repository, the harnesses of the seed, the gate (its proxy in the agent's environment, the
#      lists' extra_hosts as `escouade-server gate-hosts` and the space's Réseau privé give them), a connector's code,
#      the phone, a backup, « Renouveler le certificat »; restarted: the same volume, the device still paired;
#   2. behind a proxy: the same image with ESCOUADE_SERVER_BEHIND_PROXY=1 on a network of its own, a Caddy in front in
#      TLS (`tls internal`, a domain's stand-in), the API reached through it alone, taken by ESCOUADE_OWNER.
#
#   sh scripts/server-coolify-check.sh <image> [<host port>]
#
# DOCKER: the program (podman by default). The port of the host (and the next one, for the proxy): the second argument,
# else ESCOUADE_PORT_BASE, else 46480. The keys are fictitious; everything made is removed at the end (the containers,
# the volumes, the network; the image is yours).
set -eu
image=${1:?usage: server-coolify-check.sh <image> [<host port>]}
port=${2:-${ESCOUADE_PORT_BASE:-46480}}
proxied=$((port + 1))
docker=${DOCKER:-podman}
here=$(cd "$(dirname "$0")" && pwd)
name=escouade-coolify-check-$$
volume=$name-data
net=$name-net
proxy=$name-proxy
behind=$name-behind
seed=1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f
js=$here/server-coolify-client.mjs
# Under Git Bash, with MSYS_NO_PATHCONV=1 (podman's paths): Node reads a Windows path.
if command -v cygpath >/dev/null 2>&1; then js=$(cygpath -m "$js"); fi
client() { NODE_NO_WARNINGS=1 node "$js" "$@"; }
owner=$(client owner "$seed")

fail() {
  echo "::error::$1"
  for c in "$name" "$behind" "$proxy"; do
    echo "--- the log of $c"
    $docker logs "$c" 2>&1 | tail -40 || true
  done
  exit 1
}
cleanup() {
  $docker rm -f "$name" "$behind" "$proxy" >/dev/null 2>&1 || true
  $docker volume rm -f "$volume" "$volume-2" >/dev/null 2>&1 || true
  $docker network rm -f "$net" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM
ok() { echo "  ok  $1"; }
ex() { $docker exec "$name" "$@"; }

# The options of the Compose of Coolify, as `docker run` says them.
coolify() {
  echo --read-only --tmpfs /tmp:size=1g,mode=1777 --cap-drop ALL --security-opt no-new-privileges \
    --sysctl net.ipv4.ip_unprivileged_port_start=0 --memory 4g --pids-limit 2048 --stop-timeout 60 \
    -e ESCOUADE_SERVER_LISTEN=0.0.0.0 -e ESCOUADE_SERVER_PLATFORM=coolify
}

healthy() {
  for _ in $(seq 1 90); do
    if [ "$docker" = podman ]; then
      podman healthcheck run "$1" >/dev/null 2>&1 && return 0
    else
      [ "$($docker inspect -f '{{.State.Health.Status}}' "$1")" = healthy ] && return 0
    fi
    [ "$($docker inspect -f '{{.State.Running}}' "$1")" = true ] || fail "$1 stopped as it started"
    sleep 2
  done
  fail "$1 not healthy in 180 s"
}

echo "=== 1. without a domain: https by its own certificate, on 127.0.0.1:$port of the host"
$docker volume create "$volume" >/dev/null
# The fake `claude` as the volume's harness and its account (as the harness installed from Escouade, then signed in):
# no network, no real account.
$docker run --rm -i -v "$volume:/data" --entrypoint sh "$image" -c '
  mkdir -p /data/.local/bin /data/.escouade
  cat > /data/.local/bin/claude && chmod 755 /data/.local/bin/claude
  printf "%s" "{\"accountsVersion\":1,\"accounts\":[{\"id\":\"principal\",\"name\":\"Principal\",\"engine\":\"claude\"}]}" > /data/.escouade/settings.json
' <"$here/../tests/fixtures/fake-claude.mjs"
# shellcheck disable=SC2046
$docker run -d --name "$name" $(coolify) \
  -e "ESCOUADE_OWNER=$owner" -e ESCOUADE_TLS_NAMES=127.0.0.1,localhost -e ESCOUADE_SERVER_GATE=1 \
  -e ESCOUADE_SERVER_CONNECTOR_LISTEN=0.0.0.0:8443 \
  -p "127.0.0.1:$port:46480" -v "$volume:/data" "$image" >/dev/null
healthy "$name"
ok "healthy (HEALTHCHECK escouade-server health): « health, status » are no gesture"
version=$(ex escouade-server --version | sed 's/^escouade-server //')
origin=https://127.0.0.1:$port

# The certificate drawn at the first start, in /data, its key the owner's alone.
ex test -s /data/.escouade/tls/cert.pem || fail "no certificate in /data/.escouade/tls"
[ "$(ex stat -c %a /data/.escouade/tls/key.pem)" = 600 ] || fail "tls/key.pem is not its owner's alone"
said=$($docker logs "$name" 2>&1 | sed -n 's/.*\(empreinte\|fingerprint\) \([A-Z2-7-]\{60,\}\) .*/\2/p' | head -1)
[ -n "$said" ] || fail "the log does not say the fingerprint"
probe=$(client probe "$origin") || fail "no https on $origin"
echo "$probe" | grep -q "\"fingerprint\":\"$said\"" || fail "the certificate served is not the one of the log: $probe"
echo "$probe" | grep -q '"claimable":true' || fail "/.well-known/escouade does not say claimable: $probe"
echo "$probe" | grep -q "\"owner\":\"$owner\"" || fail "/.well-known/escouade does not name the owner"
ok "its own certificate drawn in /data/.escouade/tls (key 600), served in https; the log says its fingerprint $said"
$docker logs "$name" 2>&1 | grep -q 'ESCOUADE_OWNER' || fail "the log does not say it waits for its owner"

# The claim by ESCOUADE_OWNER: the fingerprint compared before anything leaves; no SSH account, no console.
token=$(client claim "$origin" "$version" "$seed" "$said") || fail "the claim by ESCOUADE_OWNER was refused"
$docker logs "$name" 2>&1 | grep -q "$token" && fail "the token is in the log"
client claim "$origin" "$version" "$seed" "$said" >/dev/null 2>&1 && fail "a server taken is taken again"
ok "taken by ESCOUADE_OWNER (signed challenge, fingerprint compared first); taken again: refused; no SSH account"

call() { client call "$origin" "$version" "$token" "$@"; }
call remote_devices | grep -q 'Coolify check' || fail "remote_devices does not list the device"
code=$(call remote_pair_code) || fail "no pairing code"
echo "$code" | grep -q "$(echo "$said" | cut -c1-19)" || fail "the pairing code does not carry the short fingerprint: $code"
ok "Réglages › Appareils: the devices (remote_devices), a code that carries the short fingerprint (remote_pair_code)"
call server_overview | grep -q '"platform":"coolify"' || fail "server_overview does not say Coolify: $(call server_overview)"
call server_logs '{"lines":50}' | grep -q 'ready' || fail "server_logs is empty"
call server_update_state >/dev/null || fail "server_update_state refused"
ok "Réglages › Général: the overview (platform coolify), the log, the update's state"
letters=$(echo "$code" | sed 's/.*"code":"\([^"]*\)".*/\1/')
second=$(client pair "$origin" "$letters" "Second poste") || fail "a second device by the code was refused"
id=$(echo "$second" | sed 's/.*"id":"\([^"]*\)".*/\1/')
call remote_device_revoke "{\"id\":\"$id\"}" | grep -q true || fail "remote_device_revoke refused"
client call "$origin" "$version" "$(echo "$second" | sed 's/.*"token":"\([^"]*\)".*/\1/')" remote_devices >/dev/null 2>&1 &&
  fail "a revoked device still connects"
ok "a second computer paired by that code, then revoked (remote_device_revoke): it no longer connects"
call server_team_overseer | grep -q '{' || fail "server_team_overseer refused"
ok "the team's Overseer of the machine (server_team_overseer) answers; a team server is needed for the rest"

# The harnesses: the seed's plugins, the volume's `claude` found.
call engines | grep -q '"claude"' || fail "engines does not list claude: $(call engines | cut -c1-400)"
ok "the harnesses of the seed (engines), the volume's claude found"

# An agent in a worktree of a Git repository, its harness through the gate.
ex sh -c 'git init -q -b main /data/projects/demo && cd /data/projects/demo && echo demo > README.md && git add . && git -c user.name=t -c user.email=t@example.org commit -qm init'
made=$(client agent "$origin" "$version" "$token" /data/projects/demo 'bonjour') || fail "no agent"
launch=
for _ in $(seq 1 60); do
  launch=$(ex sh -c 'cat /tmp/fake-claude-*.jsonl 2>/dev/null' | grep '"cwd":"/data/projects/demo' | head -1 || true)
  [ -n "$launch" ] && break
  sleep 1
done
[ -n "$launch" ] || fail "the agent's harness never started in the project: $(ex sh -c 'cat /tmp/fake-claude-*.jsonl' 2>&1 | head -3)"
echo "$launch" | grep -q '"cwd":"/data/projects/demo/.claude/worktrees/' || fail "the agent runs out of a worktree: $launch"
[ "$(ex git -C /data/projects/demo worktree list | wc -l)" -ge 2 ] || fail "no worktree in git: $(ex git -C /data/projects/demo worktree list)"
echo "$launch" | grep -q '"proxy":"http://' || fail "the agent's HTTPS_PROXY is not the gate's: $launch"
ok "an agent ($made) in /data/projects/demo, $(ex git -C /data/projects/demo worktree list | wc -l) worktree(s), its HTTPS_PROXY the gate's"

# The gate's lists and their extra_hosts, as `escouade-server gate-hosts` and Réglages › Réseau privé give them.
project=$(echo "$made" | sed 's/.*"project":"\([^"]*\)".*/\1/')
ex sh -c "printf '%s' '{\"projects\":{\"$project\":{\"hosts\":[{\"host\":\"nexus.acme.internal\",\"port\":443,\"connector\":\"c1\"}]}}}' > /data/.escouade/private-network.json"
lines=$(ex escouade-server gate-hosts)
echo "$lines" | grep -q "nexus.acme.internal:127.77." || fail "gate-hosts: $lines"
status=$(call private_network_status)
echo "$status" | grep -q '"gate":true' || fail "the gate does not run: $status"
host=$(echo "$lines" | grep -o "nexus.acme.internal:127.77.[0-9.]*")
echo "$status" | grep -q "\"extraHosts\":\[\"$host\"\]" || fail "Réseau privé does not show the extra_hosts of gate-hosts ($host): $status"
pair=$(call private_network_pair '{"name":"Acme"}') || fail "no connector's code"
echo "$pair" | grep -q '"code"' || fail "no connector's code: $pair"
ok "the gate runs; Réseau privé shows $host as gate-hosts does; a connector's code made (Ajouter un connecteur)"

# The phone and a backup.
call phone_status >/dev/null || fail "phone_status refused"
backup=$(call server_backup_start) || fail "no backup"
echo "$backup" | grep -q '"id"' || fail "no backup: $backup"
ok "Réglages › Téléphone (phone_status); Réglages › Général › Sauvegarder (server_backup_start)"

# « Renouveler le certificat »: a new key, the chain published, the old key erased.
rotated=$(client rotate "$origin" "$token") || fail "the rotation was refused"
after=$(client probe "$origin")
echo "$after" | grep -q "\"fingerprint\":\"$said\"" && fail "the certificate did not change"
echo "$after" | grep -q '"rotations":\[{' || fail "no rotation in /.well-known/escouade: $after"
said=$(echo "$after" | sed 's/.*"fingerprint":"\([^"]*\)".*/\1/')
ok "Renouveler le certificat: $rotated"

# Started again as Coolify does (a redeploy): the same volume, the same certificate, the device still paired.
$docker restart -t 60 "$name" >/dev/null
healthy "$name"
client probe "$origin" | grep -q "\"fingerprint\":\"$said\"" || fail "another certificate after a restart"
call remote_devices | grep -q 'Coolify check' || fail "the device is no longer paired after a restart"
$docker logs "$name" 2>&1 | grep -q 'SIGTERM: stopping' || fail "the stop is not in the log"
ok "restarted: the certificate kept, the device still paired, stopped cleanly"
ex escouade-server update --to 9.9.9 >/dev/null 2>&1 && fail "update ran in the image"
ok "update refused in the image (a new image is Coolify's « Pull Latest Images & Restart »)"
$docker rm -f "$name" >/dev/null

echo "=== 2. behind a proxy: http on the deployment's network, TLS by Caddy on 127.0.0.1:$proxied"
$docker network create "$net" >/dev/null
$docker volume create "$volume-2" >/dev/null
# shellcheck disable=SC2046
$docker run -d --name "$behind" --network "$net" --network-alias escouade $(coolify) \
  -e ESCOUADE_SERVER_BEHIND_PROXY=1 -e ESCOUADE_SERVER_ALLOW_HOSTS=localhost -e "ESCOUADE_OWNER=$owner" \
  -v "$volume-2:/data" "$image" >/dev/null
$docker run -d --name "$proxy" --network "$net" -p "127.0.0.1:$proxied:443" docker.io/library/caddy:2-alpine \
  caddy reverse-proxy --from https://localhost --to escouade:46480 --internal-certs >/dev/null
healthy "$behind"
$docker exec "$behind" test -e /data/.escouade/tls/key.pem && fail "a certificate of its own behind the proxy"
origin=https://localhost:$proxied
for _ in $(seq 1 30); do client probe "$origin" >/dev/null 2>&1 && break; sleep 1; done
probe=$(client probe "$origin") || fail "nothing through the proxy"
echo "$probe" | grep -q '"tls":"public"' || fail "/.well-known/escouade does not say public: $probe"
echo "$probe" | grep -q 'escouade-server' && fail "the server's own certificate through the proxy: $probe"
ok "through Caddy in TLS: no certificate of its own, /.well-known/escouade says « public »"
token=$(client claim "$origin" "$version" "$seed" public) || fail "the claim through the proxy was refused"
client call "$origin" "$version" "$token" server_overview | grep -q '"platform":"coolify"' || fail "no overview through the proxy"
ok "taken by ESCOUADE_OWNER through the proxy, then served"
echo "escouade-server as Coolify runs it: all checks passed"
