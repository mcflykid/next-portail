#!/bin/sh
set -eu
browser=0
security=0
release=0
push=0
if [ "${1-}" = --push ]; then
  shift
  test "$#" -gt 0 || exit 2
  for base in "$@"; do
    case "$base" in *[!0-9a-f]*) exit 2 ;; esac
    case ${#base} in 40|64) ;; *) exit 2 ;; esac
  done
  push=1
  security=1
else
  for option in "$@"; do
    case "$option" in
      --browser) browser=1 ;;
      --security) security=1 ;;
      --release) browser=1; security=1; release=1 ;;
      *) echo "Option de vérification inconnue." >&2; exit 2 ;;
    esac
  done
fi

verify_tree() {
  state=$(git status --porcelain --untracked-files=normal --ignore-submodules=none)
  test -z "$state" || {
    echo "Livraison bloquée. L’arbre doit correspondre au commit à vérifier." >&2
    exit 1
  }
}
if [ "$release" = 1 ] || [ "$push" = 1 ]; then
  verify_tree
  revision=$(git rev-parse --verify HEAD)
fi
if [ "$release" = 1 ]; then
  command -v docker >/dev/null || { echo "Banc Docker requis." >&2; exit 1; }
  # Le choix du banc est local. Aucune connexion par défaut à un hôte distant.
  : "${NEXT_TEST_DOCKER_CONTEXT:?Indiquer explicitement le contexte Docker de test isolé}"
  unset DOCKER_HOST BUILDX_BUILDER DOCKER_DEFAULT_PLATFORM
  check_builder() (
    export DOCKER_CONTEXT="$1"
    platform=$(docker version --format '{{.Server.Os}}/{{.Server.Arch}}')
    if [ "$#" = 2 ]; then test "$platform" = "$2"; fi
    builder=$(docker buildx inspect "$DOCKER_CONTEXT")
    printf '%s\n' "$builder" | awk -v expected="$DOCKER_CONTEXT" '
      $1=="Driver:" && $2=="docker" { local_driver=1 }
      $1=="Endpoint:" { count++; if ($2==expected) matched=1 }
      END { exit !(local_driver && count==1 && matched) }
    '
    echo "Moteur de test $platform"
    docker version --format 'Docker client={{.Client.Version}} serveur={{.Server.Version}}'
    docker info --format 'Stockage={{.Driver}}'
    docker buildx version
    printf '%s\n' "$builder" | awk '/^Driver:|^BuildKit version:/ {print $1, $NF}'
  )
  export DOCKER_CONTEXT="$NEXT_TEST_DOCKER_CONTEXT"
  check_builder "$DOCKER_CONTEXT"
  if [ -n "${NEXT_TEST_DOCKER_AMD64_CONTEXT:-}" ]; then
    check_builder "$NEXT_TEST_DOCKER_AMD64_CONTEXT" linux/amd64
  fi
  docker compose --env-file .env.example config --quiet
fi

for suite in tests/grid_contract.rs tests/grid_migration.rs tests/ressources-grille.test.mjs tests/raccourcis.test.mjs \
  tests/catalogue-placement.test.mjs tests/reglages-https.test.mjs tests/decor-cache.test.mjs tests/measure-grid.test.cjs tests/safari-grid.test.cjs \
  scripts/test_portal_cache.mjs tests/verify.test.mjs tests/selection.test.mjs tests/assets.test.mjs tests/browser-report.test.mjs \
  tests/promotion.test.mjs tests/measure.test.cjs tests/motion.test.cjs tests/press.test.cjs tests/browser.cjs tests/early-close.cjs \
  tests/actions-cross.test.cjs tests/actions-dismiss.test.cjs tests/actions-t8.test.cjs \
  tests/safari.test.cjs tests/safari.cjs tests/interaction-reliability.cjs tests/widgets.test.cjs \
  tests/measure-interactions.cjs tests/personalization.cjs tests/galleries.cjs tests/managed.cjs tests/managed-mutations.cjs \
  tests/activate-alerts.cjs tests/alerts.cjs tests/smoke.test.mjs tests/comparisons.cjs tests/options.test.mjs \
  tests/identite-lumiere.test.mjs tests/monitoring.test.mjs tests/backup.test.mjs tests/examples.cjs tests/examples.test.mjs tests/image-scan.test.mjs tests/release-source.test.mjs \
  tests/evidence.test.mjs tests/licenses.test.mjs tests/measure.cjs tests/input-timing.cjs tests/moving-close.cjs tests/journal.rs \
  tests/media.test.mjs tests/sbom.test.mjs tests/inventory.test.mjs tests/ownership.rs tests/provenance.rs \
  tests/autonomy.rs tests/transport.rs tests/distribution.rs tests/recovery.rs tests/visibility.rs \
  tests/personal_assets.rs tests/complications.test.mjs tests/honeycomb.cjs tests/windows.cjs tests/components.test.mjs tests/rotation.test.mjs \
  tests/catalog_process.rs tests/integrations.rs tests/config.rs tests/state.rs tests/appdata.rs sonde/tests.rs sonde/stack.test.mjs; do
  test -f "$suite" && test ! -L "$suite" && test -s "$suite" || {
    echo "Suite obligatoire absente ou invalide · $suite" >&2
    exit 1
  }
done

# Additionner les lots des destinations. Une suppression ou un renommage
# concerne aussi l’ancien chemin. Un chemin inattendu élargit la recette.
all=1
rust=0
sonde=0
guides=0
process=0
images=0
if [ "$push" = 1 ]; then
  all=0
  for base in "$@"; do
    case "$base" in
      *[!0]*) ;;
      *) all=1; base=$(git hash-object -t tree /dev/null) ;;
    esac
    git diff --check "$base" "$revision" -- >/dev/null || {
      code=$?
      echo "Diff refusé. Vérifier la base distante et les espaces avec git diff --check." >&2
      exit "$code"
    }
    paths=$(git diff --name-only --no-renames "$base" "$revision" --)
    while IFS= read -r file; do
      case "$file" in
        ''|AGENTS.md|CONTRIBUTING.md|TESTS.md|ETAT.md|PLAN.md|DECISIONS.md|SPEC.md) ;;
        docs/*.md|README.md|README.fr.md) guides=1 ;;
        .githooks/pre-push|scripts/verify.sh|tests/verify.test.mjs) process=1 ;;
        scripts/attest.sh|scripts/inventory.mjs|scripts/image-scan.mjs|scripts/evidence.mjs|scripts/sbom.mjs|\
        tests/inventory.test.mjs|tests/image-scan.test.mjs|tests/evidence.test.mjs|tests/sbom.test.mjs) images=1 ;;
        src/smart_wire.rs|src/smart_wire/*|src/monitoring/physical.rs|src/context/probe_key.rs|src/journal/limite.rs) rust=1; sonde=1 ;;
        src/*.rs|tests/*.rs) rust=1 ;;
        *) all=1 ;;
      esac
    done <<EOF
$paths
EOF
  done
fi

cargo fmt --all -- --check
if [ "$all" = 1 ] || [ "$rust" = 1 ]; then
  cargo check --locked --all-targets
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
fi
# Le binaire séparé partage le protocole et la validation des montages.
if [ "$all" = 1 ] || [ "$sonde" = 1 ]; then
  cargo fmt --manifest-path sonde/Cargo.toml -- --check
  cargo clippy --manifest-path sonde/Cargo.toml --locked --all-targets -- -D warnings
  cargo test --manifest-path sonde/Cargo.toml --locked
fi
if [ "$all" = 1 ]; then
  node --test scripts/test*.mjs tests/*.test.mjs tests/*.test.cjs sonde/stack.test.mjs
else
  set -- tests/examples.test.mjs tests/assets.test.mjs
  if [ "$rust" = 1 ]; then
    set -- "$@" scripts/test_portal_cache.mjs tests/complications.test.mjs tests/components.test.mjs
  fi
  if [ "$sonde" = 1 ]; then set -- "$@" sonde/stack.test.mjs; fi
  if [ "$process" = 1 ] || [ "$images" = 1 ]; then set -- "$@" tests/verify.test.mjs; fi
  if [ "$images" = 1 ]; then
    set -- "$@" tests/inventory.test.mjs tests/image-scan.test.mjs tests/evidence.test.mjs \
      tests/sbom.test.mjs tests/promotion.test.mjs
  fi
  node --test "$@"
fi
for file in portal-start scripts/*.sh .githooks/pre-push; do sh -n "$file"; done
node scripts/check-assets.mjs

if [ "$all" = 1 ] || [ "$rust" = 1 ] || [ "$guides" = 1 ]; then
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
fi

if [ "$security" = 1 ]; then
  sh scripts/security.sh
fi
if [ "$release" = 1 ]; then
  # Les performances sont mesurées à part avec scripts/browser.sh benchmark.
  sh scripts/browser.sh qualification
elif [ "$browser" = 1 ]; then
  sh scripts/browser.sh
fi
if [ "$release" = 1 ]; then
  umask 077
  evidence=$(mktemp -d "${TMPDIR:-/tmp}/next-images.XXXXXXXX")
  trap 'rm -rf -- "$evidence"' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
  for arch in amd64 arm64; do
    # Construire, exporter et exécuter sur le même moteur, sans transfert.
    DOCKER_CONTEXT="$NEXT_TEST_DOCKER_CONTEXT"
    if [ "$arch" = amd64 ] && [ -n "${NEXT_TEST_DOCKER_AMD64_CONTEXT:-}" ]; then
      DOCKER_CONTEXT="$NEXT_TEST_DOCKER_AMD64_CONTEXT"
    fi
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
    (
      # Le sous-shell réinitialise les pièges, y compris pour un signal qui
      # ne touche que lui. Le parent garde le nettoyage des archives.
      trap 'exit 129' HUP
      trap 'exit 130' INT
      trap 'exit 143' TERM
      current=$(docker image inspect "$image" --format '{{.Id}}')
      test "$current" = "$tested"
      sh scripts/reference.sh
      sh scripts/smoke.sh "$image" "$tested"
      sh scripts/rotation.sh "$image" "$tested"
      sh scripts/rehearse.sh "$image" "$tested"
      sh scripts/sonde.sh "next-sonde:verify-$revision-$arch" "$tested" "$arch" "$revision" "$version" \
        "$evidence/sonde-$arch"
    )
  done
fi
if [ "$release" = 1 ] || [ "$push" = 1 ]; then
  current=$(git rev-parse --verify HEAD)
  test "$revision" = "$current"
  verify_tree
fi
