#!/bin/sh
set -eu
# Sans argument, la recette locale exécute les deux groupes dans le même dossier.
suite=${1-full}
if [ "$#" -gt 1 ]; then exit 2; fi
case "$suite" in
  full|source|animations) ;;
  *) echo "Groupe de tests navigateur inconnu." >&2; exit 2 ;;
esac

umask 077
out=$(mktemp -d "${TMPDIR:-/tmp}/next-portal.XXXXXXXX")
trap 'rm -rf -- "$out"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
unset PORTAL_APPDATA
export TZ=Europe/Paris
cargo run --locked --quiet -- --demo site "$out/site" --once
if [ "$suite" != animations ]; then
  node tests/browser.cjs "$out/site"
  node tests/interaction-reliability.cjs "$out/site"
fi
if [ "$suite" = source ]; then exit 0; fi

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
node tests/honeycomb.cjs "$out/public-alerts"
node tests/windows.cjs "$out/public-alerts"
node tests/moving-close.cjs "$out/public-alerts" "$out/croix-alertes"
node tests/measure.cjs "$out/public-alerts" "$out/mesures-alertes" --alerts
