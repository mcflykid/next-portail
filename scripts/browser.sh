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
test -f scripts/browser-report.mjs && test ! -L scripts/browser-report.mjs && test -s scripts/browser-report.mjs || {
  echo 'Diagnostic navigateur absent ou invalide.' >&2
  exit 1
}
out=$(mktemp -d "${TMPDIR:-/tmp}/next-portal.XXXXXXXX")
trap 'rm -rf -- "$out"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
unset PORTAL_APPDATA
export TZ=Europe/Paris

# Chaque groupe possède son code. Un échec bloque ses consommateurs
# et la distribution, tout en laissant tourner les contrôles indépendants.
first_error=0
run_browser_step() {
  name=$1
  shift
  code=0
  "$@" || code=$?
  printf '%s\t%s\n' "$name" "$code" >> "$out/codes.tsv"
  if [ "$code" -ne 0 ]; then
    printf 'Échec du contrôle %s (%s)\n' "$name" "$code" >&2
    if [ "$first_error" -eq 0 ]; then first_error=$code; fi
  fi
}

run_browser_step generation cargo run --locked --quiet -- --demo site "$out/site" --once
if [ "$code" -ne 0 ]; then
  echo 'Contrôles dépendant de la démo simple bloqués.' >&2
else
  if [ "$suite" != animations ]; then
    run_browser_step browser node tests/browser.cjs "$out/site"
    run_browser_step interactions node tests/interaction-reliability.cjs "$out/site"
  fi
  if [ "$suite" != source ]; then
    run_browser_step early node tests/early-close.cjs "$out/site" "$out/fermeture"
    run_browser_step moving node tests/moving-close.cjs "$out/site" "$out/croix-rapide"
    run_browser_step updates node tests/measure-interactions.cjs "$out/site" "$out/variations" --suite updates
    run_browser_step dismiss node tests/measure-interactions.cjs "$out/site" "$out/animation" --suite dismiss
    run_browser_step personalization node tests/personalization.cjs "$out/site" "$out/personnalisation"
    run_browser_step galleries node tests/galleries.cjs "$out/site" "$out/galeries"
  fi
fi

check_projections() {
  PORTAL_APPDATA="$out/appdata" run_browser_step managed-generation cargo run --locked --quiet -- --demo site "$out/managed" --once
  if [ "$code" -ne 0 ]; then
    echo 'Projections et activation du bilan bloquées.' >&2
    return
  fi
  run_browser_step managed node tests/managed.cjs "$out/managed" "$out/public"
  projection=$code
  run_browser_step mutations node tests/managed-mutations.cjs "$out/managed"
  if [ "$projection" -eq 0 ]; then
    run_browser_step public-browser node tests/browser.cjs "$out/public"
    run_browser_step public-galleries node tests/galleries.cjs "$out/public" "$out/galeries-publiques" --public
    run_browser_step comparisons node tests/comparisons.cjs "$out/public" "$out/comparaisons"
  else
    echo 'Contrôles de la première projection publique bloqués.' >&2
  fi

  # Le second profil provient du paramétrage généré dans appdata.
  run_browser_step activate node tests/activate-alerts.cjs "$out"
  if [ "$code" -eq 0 ]; then
    run_browser_step check-config cargo run --locked --quiet -- --check-config "$out/appdata-alerts/config.yaml"
  fi
  if [ "$code" -eq 0 ]; then
    PORTAL_APPDATA="$out/appdata-alerts" run_browser_step alerts-generation cargo run --locked --quiet -- --demo site "$out/managed-alerts" --once
  fi
  if [ "$code" -ne 0 ]; then
    echo 'Projection avec bilan et contrôles associés bloqués.' >&2
    return
  fi
  run_browser_step managed-alerts node tests/managed.cjs "$out/managed-alerts" "$out/public-alerts" --alerts
  projection=$code
  run_browser_step mutations-alerts node tests/managed-mutations.cjs "$out/managed-alerts" --alerts
  if [ "$projection" -ne 0 ]; then
    echo 'Contrôles de la projection avec bilan bloqués.' >&2
    return
  fi
  run_browser_step alerts node tests/alerts.cjs "$out/public-alerts" "$out/alertes"
  run_browser_step honeycomb node tests/honeycomb.cjs "$out/public-alerts"
  run_browser_step windows node tests/windows.cjs "$out/public-alerts"
  run_browser_step moving-alerts node tests/moving-close.cjs "$out/public-alerts" "$out/croix-alertes"
  run_browser_step t8 node tests/measure.cjs "$out/public-alerts" "$out/mesures-alertes" --alerts
}
if [ "$suite" != source ]; then check_projections; fi

if [ "$first_error" -ne 0 ]; then
  # Garder le diagnostic filtré dans le journal avant le nettoyage.
  if ! node scripts/browser-report.mjs "$out"; then
    echo 'Rapport de diagnostic incomplet.' >&2
  fi
fi
exit "$first_error"
