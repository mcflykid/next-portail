#!/bin/sh
set -eu
test "$(git rev-parse --is-shallow-repository)" = false || {
  echo "Historique Git complet nécessaire." >&2
  exit 1
}
bin=target/verify-bin
test -x "$bin/cargo-audit" && test -x "$bin/gitleaks" || {
  echo "Exécuter sh scripts/security-tools.sh avant l’audit." >&2
  exit 1
}
"$bin/cargo-audit" audit --file Cargo.lock
npm audit --audit-level=low --include=dev
# Ne pas afficher de texte sensible, y compris lors d’un refus.
"$bin/gitleaks" git --redact=100 --no-banner --log-opts="--all" .
work=$(mktemp -d "${TMPDIR:-/tmp}/next-scan.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
git ls-files -co --exclude-standard -z > "$work/files"
mkdir "$work/tree"
tar -cf "$work/source.tar" --null -T "$work/files"
tar -xf "$work/source.tar" -C "$work/tree"
"$bin/gitleaks" dir --redact=100 --no-banner "$work/tree"
