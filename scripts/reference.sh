#!/bin/sh
# Une référence publique immuable, contrôlée à nouveau lors de la restauration.
set -eu
: "${DOCKER_CONTEXT:?Banc Docker isolé explicite requis}"
unset DOCKER_HOST
platform=${DOCKER_DEFAULT_PLATFORM:-}
if [ -z "$platform" ]; then
  arch=$(docker version --format '{{.Server.Arch}}')
  platform="linux/$arch"
fi
case "$platform" in linux/arm64|linux/amd64) ;; *) exit 2 ;; esac
ref=$(node -e '
  const prior=require("./scripts/previous-release.json");
  if (prior.image!=="ghcr.io/mcflykid/next-portail" ||
      !/^sha256:[0-9a-f]{64}$/.test(prior.digest)) process.exit(1);
  process.stdout.write(prior.image+"@"+prior.digest);
')
docker image pull --quiet --platform "$platform" "$ref"
