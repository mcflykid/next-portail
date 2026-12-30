#!/bin/sh
set -eu
# Outils de développement, vérifiés avant extraction et absents de l’image.
umask 077
case "$#:${1:-}" in
  0:|1:--syft-only) ;;
  *) echo 'Usage security-tools.sh [--syft-only]' >&2; exit 2 ;;
esac
system=$(uname -s)
machine=$(uname -m)
case "$system-$machine" in
  Darwin-arm64)
    syft=darwin_arm64
    syft_hash=24818be31c9473ad791e80802412e0942da8a2747facb53432b0c3053a699053
    audit=aarch64-apple-darwin
    audit_hash=84101204e5b8013c9a8d7251766aebdef3e7fa1a3ef040cde44d65b48b8c4056
    leaks=darwin_arm64
    leaks_hash=b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5 ;;
  Darwin-x86_64)
    syft=darwin_amd64
    syft_hash=2c9a9b71cc4437e3cf32a4f1ff05867cb4afc8a8f7fa93ee1dc4dcd6de632cc4
    audit=x86_64-apple-darwin
    audit_hash=845ec02452dd233c292be887700ac99a38a697299423081ee0d8ea1a0c961464
    leaks=darwin_x64
    leaks_hash=dfe101a4db2255fc85120ac7f3d25e4342c3c20cf749f2c20a18081af1952709 ;;
  Linux-x86_64)
    syft=linux_amd64
    syft_hash=8bf6b1b9f1cd0b9eaca595f8f4b45f5d2815850a5b0f78d31fac0023772d24e8
    audit=x86_64-unknown-linux-gnu
    audit_hash=b77993532b253fcbf550996d7716465ec3d734d4e74e7f87bfb65a19add0fb59
    leaks=linux_x64
    leaks_hash=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb ;;
  Linux-aarch64)
    syft=linux_arm64
    syft_hash=3d9c44f7ce58599d3bd81461dfec1db79d0df5590485376831b079896448b1e2
    audit=aarch64-unknown-linux-gnu
    audit_hash=00eff3158429b9629abe8748e971f29f99ee53d4cff54a25072cbb15167bdda8
    leaks=linux_arm64
    leaks_hash=e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080 ;;
  *) echo "Plateforme sans outils d’audit épinglés." >&2; exit 1 ;;
esac
test ! -L target && test ! -L target/verify-bin || exit 1
mkdir -p target/verify-bin
work=$(mktemp -d "$PWD/target/verify-bin/.next-security.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
interrupted() {
  trap '' HUP INT TERM
  exit "$1"
}
trap 'interrupted 129' HUP
trap 'interrupted 130' INT
trap 'interrupted 143' TERM
fetch_tool() {
  curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location \
    --connect-timeout 10 --max-time 120 --retry 2 "$1" -o "$work/archive"
  printf '%s  %s\n' "$2" "$work/archive" | shasum -a 256 -c - >/dev/null
  tar -xOzf "$work/archive" "$3" >"$work/$4"
  test -s "$work/$4"
  if [ "$4" = syft ]; then
    chmod 700 "$work/syft"
    info=$(cd "$work" && HOME="$work" SYFT_CHECK_FOR_APP_UPDATE=false ./syft version -o json)
    printf '%s' "$info" | node -e '
      const info = JSON.parse(require("node:fs").readFileSync(0));
      if (info.application !== "syft" || info.version !== "1.58.0" ||
          info.platform !== process.argv[1].replace("_","/")) process.exit(1);
    ' "$syft"
  fi
  install -m 755 "$work/$4" "$work/ready"
  cmp -s "$work/$4" "$work/ready"
  test -x "$work/ready"
  test ! -L "target/verify-bin/$4"
  test ! -d "target/verify-bin/$4"
  mv -f "$work/ready" "target/verify-bin/$4"
}
if [ "$#" = 0 ]; then
  name="cargo-audit-$audit-v0.23.0"
  fetch_tool "https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.23.0/$name.tgz" \
    "$audit_hash" "$name/cargo-audit" cargo-audit
  fetch_tool "https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_$leaks.tar.gz" \
    "$leaks_hash" gitleaks gitleaks
  target/verify-bin/cargo-audit audit --version
  target/verify-bin/gitleaks version
fi
fetch_tool "https://github.com/anchore/syft/releases/download/v1.58.0/syft_1.58.0_$syft.tar.gz" \
  "$syft_hash" syft syft
