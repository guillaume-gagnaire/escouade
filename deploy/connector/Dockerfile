# syntax=docker/dockerfile:1
# The image of escouade-connector (RP-6, https://escouade.dev/docs/server/): the connector of a private network for
# escouade-server, for Docker or Kubernetes. Distroless: the static program (musl) alone on an empty base (`scratch`),
# no shell, no package, no other file but its folders; run as 65532:65532, never root.
#
# Built from the archives of a release (the Release workflow), or of `scripts/connector-package.sh` for a test, put in
# the build context with the names the release gives them:
#
#   dist/escouade-connector-<version>-linux-x64.tar.gz
#   dist/escouade-connector-<version>-linux-arm64.tar.gz
#   docker buildx build --platform linux/amd64,linux/arm64 -f deploy/connector/Dockerfile --build-arg VERSION=<version> dist/
#
# Run it read-only, without capability nor new privileges (deploy/connector/docker-compose.yml, kubernetes.yml):
# connector.toml mounted read-only at /etc/escouade-connector/connector.toml, its key and pairing in the volume
# /var/lib/escouade-connector. It listens on no port. An update is a new image: `update` and auto_update do nothing here.

# The base that unpacks the archive, pinned by its digest (the index of every architecture, SR1-12), as deploy/Dockerfile.
FROM docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS unpack
ARG TARGETARCH
ARG VERSION
RUN --mount=type=bind,target=/dist \
    set -eu; \
    case "${TARGETARCH:-amd64}" in amd64) arch=x64 ;; arm64) arch=arm64 ;; *) echo "no escouade-connector for ${TARGETARCH}" >&2; exit 1 ;; esac; \
    mkdir -p /out/usr/local/bin /out/etc/escouade-connector /out/var/lib/escouade-connector /out/tmp; \
    tar -xzf "/dist/escouade-connector-${VERSION}-linux-${arch}.tar.gz" -C /tmp --no-same-owner; \
    install -m 0755 /tmp/escouade-connector/escouade-connector /out/usr/local/bin/escouade-connector; \
    /out/usr/local/bin/escouade-connector version; \
    chmod 0700 /out/var/lib/escouade-connector; \
    chown 65532:65532 /out/var/lib/escouade-connector

FROM scratch
ARG VERSION
LABEL org.opencontainers.image.title="escouade-connector" \
      org.opencontainers.image.description="The connector of a private network for escouade-server: a channel out to the server, the agents' connections to the hosts of connector.toml alone" \
      org.opencontainers.image.source="https://github.com/guillaume-gagnaire/escouade" \
      org.opencontainers.image.url="https://escouade.dev/docs/server/" \
      org.opencontainers.image.licenses="GPL-3.0-or-later" \
      org.opencontainers.image.version="${VERSION}"
COPY --from=unpack /out/ /
ENV ESCOUADE_CONNECTOR_IMAGE=1 \
    ESCOUADE_CONNECTOR_CONFIG=/etc/escouade-connector/connector.toml \
    STATE_DIRECTORY=/var/lib/escouade-connector
USER 65532:65532
VOLUME /var/lib/escouade-connector
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/escouade-connector"]
CMD ["run"]
