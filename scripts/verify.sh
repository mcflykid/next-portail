#!/bin/sh
set -eu
browser=0
security=0
release=0
for option in "$@"; do
  case "$option" in
    --browser) browser=1 ;;
    --security) security=1 ;;
    --release) browser=1; security=1; release=1 ;;
    *) echo "Option de vérification inconnue." >&2; exit 2 ;;
  esac
done

if [ "$release" = 1 ]; then
  test -z "$(git status --porcelain --untracked-files=normal)" || {
    echo "Livraison bloquée. L’arbre doit correspondre au commit à vérifier." >&2
    exit 1
  }
  revision=$(git rev-parse --verify HEAD)
  command -v docker >/dev/null || { echo "Banc Docker requis." >&2; exit 1; }
  # Le choix du banc est local. Aucune connexion par défaut à un hôte distant.
  : "${NEXT_TEST_DOCKER_CONTEXT:?Indiquer explicitement le contexte Docker de test isolé}"
  unset DOCKER_HOST
  export DOCKER_CONTEXT="$NEXT_TEST_DOCKER_CONTEXT"
  docker version >/dev/null
  docker compose --env-file .env.example config --quiet
fi

cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node --test scripts/test*.mjs tests/*.test.mjs tests/*.test.cjs
for file in portal-start scripts/*.sh .githooks/pre-push; do sh -n "$file"; done
node scripts/check-assets.mjs
if [ "$security" = 1 ]; then
  sh scripts/security.sh
fi
if [ "$browser" = 1 ]; then
  (
    umask 077
    out=$(mktemp -d "${TMPDIR:-/tmp}/next-portal.XXXXXXXX")
    trap 'rm -rf -- "$out"' EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    cargo run --locked --quiet -- --demo site "$out" --once
    node tests/browser.cjs "$out"
  )
fi
if [ "$release" = 1 ]; then
  for arch in amd64 arm64; do
    image="next-portail:verify-$revision-$arch"
    docker buildx build --platform "linux/$arch" --pull --load \
      --label "org.opencontainers.image.revision=$revision" -t "$image" .
    test "$(docker image inspect "$image" --format '{{.Os}}/{{.Architecture}}')" = "linux/$arch"
    sh scripts/smoke.sh "$image"
    sh scripts/rehearse.sh "$image"
  done
  test "$revision" = "$(git rev-parse --verify HEAD)"
  test -z "$(git status --porcelain --untracked-files=normal)"
fi
