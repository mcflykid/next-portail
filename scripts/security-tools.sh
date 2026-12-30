#!/bin/sh
set -eu
# Outils de développement, vérifiés avant extraction et absents de l’image.
umask 077
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    audit=aarch64-apple-darwin
    audit_hash=84101204e5b8013c9a8d7251766aebdef3e7fa1a3ef040cde44d65b48b8c4056
    leaks=darwin_arm64
    leaks_hash=b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5 ;;
  Darwin-x86_64)
    audit=x86_64-apple-darwin
    audit_hash=845ec02452dd233c292be887700ac99a38a697299423081ee0d8ea1a0c961464
    leaks=darwin_x64
    leaks_hash=dfe101a4db2255fc85120ac7f3d25e4342c3c20cf749f2c20a18081af1952709 ;;
  Linux-x86_64)
    audit=x86_64-unknown-linux-gnu
    audit_hash=b77993532b253fcbf550996d7716465ec3d734d4e74e7f87bfb65a19add0fb59
    leaks=linux_x64
    leaks_hash=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb ;;
  Linux-aarch64)
    audit=aarch64-unknown-linux-gnu
    audit_hash=00eff3158429b9629abe8748e971f29f99ee53d4cff54a25072cbb15167bdda8
    leaks=linux_arm64
    leaks_hash=e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080 ;;
  *) echo "Plateforme sans outils d’audit épinglés." >&2; exit 1 ;;
esac
work=$(mktemp -d "${TMPDIR:-/tmp}/next-security.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p target/verify-bin
fetch_tool() {
  curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location \
    --connect-timeout 10 --max-time 120 --retry 2 "$1" -o "$work/archive"
  printf '%s  %s\n' "$2" "$work/archive" | shasum -a 256 -c -
  tar -xOzf "$work/archive" "$3" >"$work/$4"
  test -s "$work/$4"
  install -m 755 "$work/$4" "target/verify-bin/$4"
}
name="cargo-audit-$audit-v0.23.0"
fetch_tool "https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.23.0/$name.tgz" \
  "$audit_hash" "$name/cargo-audit" cargo-audit
fetch_tool "https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_$leaks.tar.gz" \
  "$leaks_hash" gitleaks gitleaks
target/verify-bin/cargo-audit audit --version
target/verify-bin/gitleaks version
