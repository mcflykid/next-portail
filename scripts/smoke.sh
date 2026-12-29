#!/bin/sh
set -eu
image=${1:?image}
id=
cleanup() {
  if [ -n "$id" ]; then docker stop -t 10 "$id" >/dev/null || true; fi
}
trap cleanup EXIT
for mode in minimal partial demo; do
  set -- --network
  modules=clock
  expected=1
  case "$mode" in
    partial) modules=clock,github,cpu; expected=2 ;;
    demo) set -- --demo; expected=31 ;;
  esac
  id=$(docker run --rm -d --read-only --network none --cap-drop=ALL \
    --security-opt=no-new-privileges --pids-limit=64 --memory=128m \
    --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777 \
    --tmpfs /out:rw,noexec,nosuid,nodev,size=32m,uid=1000,gid=1000 \
    -e PORTAL_MODULES="$modules" -e NEXT_LINK_GITHUB=https://example.org/ "$image" "$@")
  i=0
  until docker exec "$id" portal-start --health >/dev/null 2>&1; do
    i=$((i + 1))
    [ "$i" -lt 20 ] || exit 1
    sleep 1
  done
  docker exec "$id" sh -ec '
    test "$(id -u)" = 1000
    for cmd in cargo rustc python python3; do if command -v "$cmd"; then exit 1; fi; done
    test ! -e /var/run/docker.sock
    get() { wget -q -T 2 -O - "http://127.0.0.1:8080/$1"; }
    for file in .env .progress .next-portal-rust Caddyfile src/main.rs; do
      if get "$file" >/dev/null; then exit 1; fi
    done
    get icons/next.svg >/dev/null
    test "$(get portal/modules.txt | wc -l)" -eq "$(($1 + 1))"
  ' sh "$expected"
  docker exec "$id" wget -q -O - http://127.0.0.1:8080/cadrans.json | \
    node -e 'const d=JSON.parse(require("fs").readFileSync(0)); if(Object.keys(d.failures).length || Object.keys(d.observed).length!==Number(process.argv[1]))process.exit(1)' "$(if [ "$mode" = demo ]; then echo 25; else echo 0; fi)"
  docker stop -t 10 "$id" >/dev/null
  id=
  echo "$mode OK"
done
