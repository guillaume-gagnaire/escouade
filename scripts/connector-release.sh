#!/bin/sh
# escouade-connector's part of a release, for one system (RP-6, docs/PRIVATE-NETWORK.md § 4.6). The Release runs it on
# each runner; it runs the same way « à blanc » (a dry run) on a machine of development, with a key of its own and
# nothing published.
#
#   sh scripts/connector-release.sh <program> <version> <linux|macos|windows> <x64|arm64> <out folder>
#
# 1. The file and its SHA-256 (scripts/connector-package.sh). Linux x64's run also writes escouade-connector.json (the
#    connector's latest.json: its version, read by `escouade-connector update` and its automatic update) and
#    install-connector.sh (deploy/connector/install.sh).
# 2. Its signature (`.sig`), by the Tauri CLI with TAURI_SIGNING_PRIVATE_KEY and its password, as the updater's files
#    are signed; then checked with the updater's public key (src-tauri/tauri.conf.json), or RELEASE_PUBKEY for a dry
#    run's own key: a signature that does not hold stops the release.
# 3. Linux: the image of this architecture on the archive (deploy/connector/Dockerfile, distroless): with IMAGE
#    (ghcr.io/<repository>/escouade-connector) and PUSH=1, pushed by its digest alone, written to
#    <out>/escouade-connector-<arch>.digest (the Release's last job tags the two digests together once the release is
#    published); without PUSH, built here and named escouade-connector:<version>; NO_IMAGE=1, none.
#
# DOCKER: docker (by default) or podman. The Tauri CLI that signs is the root's, installed from package-lock.json
# (`npm ci`, or `npm ci --ignore-scripts`): never one fetched by npx, which would read no lockfile (ESC-938).
set -eu
bin=${1:?usage: connector-release.sh <program> <version> <linux|macos|windows> <x64|arm64> <out>}
version=${2:?version}
os=${3:?linux, macos or windows}
arch=${4:?x64 or arm64}
out=${5:?out folder}
root=$(cd "$(dirname "$0")/.." && pwd)
docker=${DOCKER:-docker}
: "${TAURI_SIGNING_PRIVATE_KEY:?the signing key of the updater (TAURI_SIGNING_PRIVATE_KEY)}"
json() { node -p "JSON.parse(require('fs').readFileSync(process.argv[1], 'utf8'))$2" "$1"; }
tauri=$root/node_modules/.bin/tauri
[ -x "$tauri" ] || { echo "$(basename "$0"): no Tauri CLI in node_modules, run npm ci first" >&2; exit 1; }

mkdir -p "$out"
file=$(sh "$root/scripts/connector-package.sh" "$bin" "$version" "$os" "$arch" "$out" | head -1)
if [ "$os" = linux ] && [ "$arch" = x64 ]; then
  cp "$root/deploy/connector/install.sh" "$out/install-connector.sh"
  printf '{"version":"%s"}\n' "$version" >"$out/escouade-connector.json"
fi

"$tauri" signer sign "$file" >/dev/null
[ -s "$file.sig" ] || { echo "::error::no signature for $file" >&2; exit 1; }
node "$root/scripts/minisign-verify.mjs" "$file" "$file.sig" ${RELEASE_PUBKEY:+"$RELEASE_PUBKEY"}
# The trusted comment names the file: `escouade-connector update` refuses one signed under another name.
node -e '
  const [sig, name] = process.argv.slice(1);
  const text = Buffer.from(require("fs").readFileSync(sig, "utf8").trim(), "base64").toString("utf8");
  if (!text.split("\n")[2].split(/[\t ]/).includes("file:" + name)) { console.error("::error::the signature does not name " + name); process.exit(1); }
' "$file.sig" "$(basename "$file")"

if [ "$os" = linux ] && [ "${NO_IMAGE:-0}" != 1 ]; then
  platform=linux/amd64
  [ "$arch" = x64 ] || platform=linux/arm64
  context=$(mktemp -d)
  trap 'rm -rf "$context"' EXIT INT TERM
  cp "$file" "$context/"
  if [ "${PUSH:-0}" = 1 ]; then
    : "${IMAGE:?the name of the image in the registry}"
    "$docker" buildx build --platform "$platform" -f "$root/deploy/connector/Dockerfile" --build-arg "VERSION=$version" \
      --provenance=false --metadata-file "$context/metadata.json" \
      --output "type=image,name=$IMAGE,push-by-digest=true,name-canonical=true,push=true" "$context"
    json "$context/metadata.json" "['containerimage.digest']" >"$out/escouade-connector-$arch.digest"
    echo "image $IMAGE@$(cat "$out/escouade-connector-$arch.digest") pushed by its digest"
  else
    "$docker" build --platform "$platform" -f "$root/deploy/connector/Dockerfile" --build-arg "VERSION=$version" \
      -t "escouade-connector:$version" "$context"
    echo "image escouade-connector:$version built ($platform), not pushed"
  fi
fi
ls -l "$out"
