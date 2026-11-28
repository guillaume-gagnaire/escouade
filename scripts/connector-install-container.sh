#!/bin/sh
# scripts/connector-install-test.sh in a container whose PID 1 is systemd (RP-6, ESC-602): a bare Debian with systemd,
# minisign, python3 and curl, where deploy/connector/install.sh installs the connector's service, systemd runs it under
# DynamicUser, and the update is tried, as on a machine. Nothing but 127.0.0.1 inside; nothing pushed.
#
#   sh scripts/connector-install-container.sh <escouade-connector, a build of development for Linux>
#
# DOCKER: docker (by default) or podman (--systemd=always); privileged both, as systemd's sandbox of the service makes
# namespaces of its own (the host's cgroups for docker).
set -eu
bin=${1:?usage: connector-install-container.sh <escouade-connector>}
root=$(cd "$(dirname "$0")/.." && pwd)
docker=${DOCKER:-docker}
image=escouade-connector-systemd-test
# The paths as the engine reads them (Git Bash under Windows: C:/…, and no conversion of the container's own).
host_path() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
export MSYS_NO_PATHCONV=1
name=escouade-connector-systemd-$$
work=$(mktemp -d)
trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT INT TERM
mkdir -p "$work/context"
cat >"$work/context/Dockerfile" <<'DOCKERFILE'
FROM docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update \
    && apt-get install -y --no-install-recommends systemd systemd-sysv dbus minisign python3 curl ca-certificates procps \
    && rm -rf /var/lib/apt/lists/* \
    && systemctl mask getty@tty1.service console-getty.service systemd-firstboot.service
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
DOCKERFILE
"$docker" build -q -t "$image" "$(host_path "$work/context")" >/dev/null
cp "$bin" "$work/escouade-connector"
chmod 755 "$work/escouade-connector"
if [ "$(basename "$docker")" = podman ]; then
  "$docker" run -d --name "$name" --systemd=always --privileged -v "$(host_path "$root"):/srv:ro" -v "$(host_path "$work"):/srv-bin:ro" "$image" >/dev/null
else
  "$docker" run -d --name "$name" --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw \
    --tmpfs /run --tmpfs /run/lock -v "$(host_path "$root"):/srv:ro" -v "$(host_path "$work"):/srv-bin:ro" "$image" >/dev/null
fi
for _ in $(seq 1 60); do
  state=$("$docker" exec "$name" systemctl is-system-running 2>/dev/null || true)
  case $state in running | degraded) break ;; esac
  sleep 1
done
echo "systemd in the container: ${state:-not up}"
case ${state:-} in running | degraded) ;; *) exit 1 ;; esac
"$docker" exec "$name" sh /srv/scripts/connector-install-test.sh /srv-bin/escouade-connector
