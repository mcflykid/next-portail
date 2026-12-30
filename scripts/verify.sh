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

verify_tree() {
  state=$(git status --porcelain --untracked-files=normal)
  test -z "$state" || {
    echo "Livraison bloquée. L’arbre doit correspondre au commit à vérifier." >&2
    exit 1
  }
}
if [ "$release" = 1 ]; then
  verify_tree
  revision=$(git rev-parse --verify HEAD)
  command -v docker >/dev/null || { echo "Banc Docker requis." >&2; exit 1; }
  # Le choix du banc est local. Aucune connexion par défaut à un hôte distant.
  : "${NEXT_TEST_DOCKER_CONTEXT:?Indiquer explicitement le contexte Docker de test isolé}"
  unset DOCKER_HOST BUILDX_BUILDER
  export DOCKER_CONTEXT="$NEXT_TEST_DOCKER_CONTEXT"
  docker version >/dev/null
  builder=$(docker buildx inspect "$DOCKER_CONTEXT")
  printf '%s\n' "$builder" | awk -v expected="$DOCKER_CONTEXT" '
    $1=="Driver:" && $2=="docker" { local_driver=1 }
    $1=="Endpoint:" { count++; if ($2==expected) matched=1 }
    END { exit !(local_driver && count==1 && matched) }
  '
  docker compose --env-file .env.example config --quiet
fi

for suite in scripts/test_portal_cache.mjs tests/verify.test.mjs tests/assets.test.mjs \
  tests/promotion.test.mjs tests/measure.test.cjs tests/browser.cjs tests/early-close.cjs \
  tests/safari.test.cjs tests/safari.cjs tests/interaction-reliability.cjs tests/widgets.test.cjs \
  tests/measure-interactions.cjs tests/personalization.cjs tests/galleries.cjs tests/managed.cjs tests/managed-mutations.cjs \
  tests/activate-alerts.cjs tests/alerts.cjs tests/smoke.test.mjs tests/comparisons.cjs tests/options.test.mjs \
  tests/backup.test.mjs tests/examples.cjs tests/examples.test.mjs tests/image-scan.test.mjs tests/release-source.test.mjs \
  tests/evidence.test.mjs tests/licenses.test.mjs tests/measure.cjs tests/moving-close.cjs tests/journal.rs \
  tests/media.test.mjs tests/sbom.test.mjs tests/inventory.test.mjs tests/ownership.rs tests/provenance.rs \
  tests/autonomy.rs tests/transport.rs tests/distribution.rs tests/recovery.rs tests/visibility.rs \
  tests/catalog_process.rs tests/integrations.rs tests/config.rs tests/state.rs tests/appdata.rs; do
  test -f "$suite" && test ! -L "$suite" && test -s "$suite" || {
    echo "Suite obligatoire absente ou invalide · $suite" >&2
    exit 1
  }
done
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node --test scripts/test*.mjs tests/*.test.mjs tests/*.test.cjs
for file in portal-start scripts/*.sh .githooks/pre-push; do sh -n "$file"; done
node scripts/check-assets.mjs

# Les métadonnées peuvent contenir des chemins locaux. Ne jamais les imprimer.
proofs=$(mktemp -d "${TMPDIR:-/tmp}/next-build.XXXXXXXX")
trap 'rm -rf -- "$proofs"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
cargo metadata --format-version 1 --locked > "$proofs/metadata.json"
node scripts/licenses.mjs --check "$proofs/metadata.json"
cargo build --locked --bin next-portal --message-format=json > "$proofs/compiler.jsonl"
exe=$(node scripts/evidence.mjs binary "$proofs/metadata.json" "$proofs/compiler.jsonl")
node tests/examples.cjs "$exe"
version=$(node scripts/evidence.mjs version "$proofs/metadata.json")
rm -rf -- "$proofs"
trap - EXIT HUP INT TERM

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
    unset PORTAL_APPDATA
    export TZ=Europe/Paris
    cargo run --locked --quiet -- --demo site "$out/site" --once
    node tests/browser.cjs "$out/site"
    node tests/interaction-reliability.cjs "$out/site"
    node tests/early-close.cjs "$out/site" "$out/fermeture"
    node tests/moving-close.cjs "$out/site" "$out/croix-rapide"
    node tests/measure-interactions.cjs "$out/site" "$out/variations" --suite updates
    node tests/measure-interactions.cjs "$out/site" "$out/animation" --suite dismiss
    node tests/personalization.cjs "$out/site" "$out/personnalisation"
    node tests/galleries.cjs "$out/site" "$out/galeries"
    PORTAL_APPDATA="$out/appdata" cargo run --locked --quiet -- --demo site "$out/managed" --once
    node tests/managed.cjs "$out/managed" "$out/public"
    node tests/managed-mutations.cjs "$out/managed"
    node tests/browser.cjs "$out/public"
    node tests/galleries.cjs "$out/public" "$out/galeries-publiques" --public
    node tests/comparisons.cjs "$out/public" "$out/comparaisons"
    node tests/activate-alerts.cjs "$out"
    cargo run --locked --quiet -- --check-config "$out/appdata-alerts/config.yaml"
    PORTAL_APPDATA="$out/appdata-alerts" cargo run --locked --quiet -- --demo site "$out/managed-alerts" --once
    node tests/managed.cjs "$out/managed-alerts" "$out/public-alerts" --alerts
    node tests/managed-mutations.cjs "$out/managed-alerts" --alerts
    node tests/alerts.cjs "$out/public-alerts" "$out/alertes"
    node tests/moving-close.cjs "$out/public-alerts" "$out/croix-alertes"
    node tests/measure.cjs "$out/public-alerts" "$out/mesures-alertes" --alerts
  )
fi
if [ "$release" = 1 ]; then
  umask 077
  evidence=$(mktemp -d "${TMPDIR:-/tmp}/next-images.XXXXXXXX")
  trap 'rm -rf -- "$evidence"' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
  for arch in amd64 arm64; do
    image="next-portail:verify-$revision-$arch"
    export DOCKER_DEFAULT_PLATFORM="linux/$arch"
    build="$evidence/build-$arch.json"
    inspect="$evidence/inspect-$arch.json"
    archive="$evidence/$arch.tar"
    docker buildx build --builder "$DOCKER_CONTEXT" --platform "linux/$arch" --pull --load \
      --provenance=false --metadata-file "$build" \
      --label "org.opencontainers.image.revision=$revision" \
      --label "org.opencontainers.image.version=$version" -t "$image" .
    docker image inspect "$image" > "$inspect"
    platform=$(docker image inspect "$image" --format '{{.Os}}/{{.Architecture}}')
    test "$platform" = "linux/$arch"
    docker image save -o "$archive" "$image"
    sh scripts/attest.sh "$archive" "$build" "$inspect" "$arch" "$revision" "$version" \
      "$evidence/$arch.spdx.json" > "$evidence/$arch.proof"
    tested=$(sed -n 's/^id=//p' "$evidence/$arch.proof")
    test -n "$tested"
    # Un banc x86 distinct peut être requis pour tester /proc sans traduction de processus.
    (
      # Le sous-shell réinitialise les pièges, y compris pour un signal qui
      # ne touche que lui. Le parent garde le nettoyage des archives.
      trap 'exit 129' HUP
      trap 'exit 130' INT
      trap 'exit 143' TERM
      if [ "$arch" = amd64 ] && [ -n "${NEXT_TEST_DOCKER_AMD64_CONTEXT:-}" ]; then
        export DOCKER_CONTEXT="$NEXT_TEST_DOCKER_AMD64_CONTEXT"
        docker image load -i "$archive"
        docker image inspect "$image" > "$evidence/guest.json"
        tested=$(node scripts/evidence.mjs id "$archive" "$build" "$evidence/guest.json" \
          "$arch" "$revision" "$version")
      fi
      sh scripts/reference.sh
      sh scripts/smoke.sh "$image" "$tested"
      sh scripts/rotation.sh "$image" "$tested"
      sh scripts/rehearse.sh "$image" "$tested"
    )
  done
  current=$(git rev-parse --verify HEAD)
  test "$revision" = "$current"
  verify_tree
fi
