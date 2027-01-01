#!/bin/sh
set -eu
shallow=$(git rev-parse --is-shallow-repository)
test "$shallow" = false || {
  echo "Historique Git complet nécessaire." >&2
  exit 1
}
bin=target/verify-bin
test -x "$bin/cargo-audit" && test -x "$bin/gitleaks" || {
  echo "Exécuter sh scripts/security-tools.sh avant l’audit." >&2
  exit 1
}
"$bin/cargo-audit" audit --deny warnings --file Cargo.lock
"$bin/cargo-audit" audit --deny warnings --no-fetch --file sonde/Cargo.lock
npm audit --audit-level=low --include=dev
umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/next-scan.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
unset GITLEAKS_CONFIG GITLEAKS_CONFIG_TOML
printf '[extend]\nuseDefault = true\n' > "$work/policy.toml"
mkdir "$work/no-exclusions"
scan() {
  "$bin/gitleaks" "$@" --redact=100 --no-banner --ignore-gitleaks-allow \
    --config "$work/policy.toml" --gitleaks-ignore-path "$work/no-exclusions"
}
# Un marqueur factice avec annotation d’exemption doit être refusé avant le vrai scan.
suffix=$(printf 'marqueur-fictif-non-utilisable' | shasum -a 256 | cut -c1-36)
printf 'github_token = "%s%s" # gitleaks:allow\n' 'ghp_' "$suffix" > "$work/probe"
result=0
scan stdin --exit-code 23 < "$work/probe" >/dev/null 2>&1 || result=$?
test "$result" = 23 || { echo "Détection des secrets indisponible." >&2; exit 1; }
scan git --log-opts="--all" .
git ls-files -co --exclude-standard -z > "$work/files"
mkdir "$work/tree"
tar -cf "$work/source.tar" --null -T "$work/files"
tar -xf "$work/source.tar" -C "$work/tree"
scan dir "$work/tree"
