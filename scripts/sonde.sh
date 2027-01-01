#!/bin/sh
# Une construction de la sonde, sur le moteur qui a validé le Portail.
set -eu
umask 077
[ "$#" = 6 ] || exit 2
image=$1 tested=$2 arch=$3 revision=$4 version=$5 out=$6
: "${DOCKER_CONTEXT:?Banc Docker isolé explicite requis}"
[ -z "${DOCKER_HOST:-}" ] && [ "$DOCKER_DEFAULT_PLATFORM" = "linux/$arch" ] || exit 2
case "$arch" in arm64|amd64) ;; *) exit 2 ;; esac
case "$(docker context inspect -f '{{.Endpoints.docker.Host}}' "$DOCKER_CONTEXT")" in
  unix:///*) ;; *) exit 2 ;;
esac
mkdir "$out"
docker buildx build --builder "$DOCKER_CONTEXT" --platform "$DOCKER_DEFAULT_PLATFORM" \
  --pull --load --provenance=false --metadata-file "$out/build.json" \
  --label "org.opencontainers.image.revision=$revision" \
  --label "org.opencontainers.image.version=$version" -f sonde/Dockerfile -t "$image" .
docker image inspect "$image" > "$out/inspect.json"
docker image save -o "$out/image.tar" "$image"
sh scripts/attest.sh --sonde "$out/image.tar" "$out/build.json" "$out/inspect.json" \
  "$arch" "$revision" "$version" "$out/next-sonde-$arch.spdx.json" > "$out/native.proof"
probe=$(sed -n 's/^id=//p' "$out/native.proof")
test -n "$probe"
current=$(docker image inspect "$image" --format '{{.Id}}')
test "$current" = "$probe"
# Le retour 0.4.0 complète la migration historique de scripts/rehearse.sh.
ref=$(node -e '
  const prior=require("./scripts/rollback-release.json");
  const child=prior.platforms[process.argv[1]];
  if (prior.image!=="ghcr.io/mcflykid/next-portail" ||
      !/^sha256:[0-9a-f]{64}$/.test(child)) process.exit(1);
  process.stdout.write(prior.image+"@"+child);
' "$arch")
docker image pull --quiet --platform "$DOCKER_DEFAULT_PLATFORM" "$ref"
python3 -B -I scripts/couple.py "$tested" "$probe" "$revision" "$version"
