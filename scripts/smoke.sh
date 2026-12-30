#!/bin/sh
set -eu
[ "$#" = 2 ] || exit 2
image=$1
case "$image" in ''|-*) exit 2 ;; esac
candidate=$2
case "$candidate" in sha256:*) hex=${candidate#sha256:} ;; *) exit 2 ;; esac
valid_id() {
  case "$1" in *[!0123456789abcdef]*) return 1 ;; esac
  test "${#1}" = 64
}
valid_id "$hex" || exit 2
: "${DOCKER_CONTEXT:?Banc Docker isolé explicite requis}"
unset DOCKER_HOST
check_image() {
  actual=$(docker image inspect --format '{{.Id}}' "$image")
  test "$actual" = "$candidate"
}
check_container() {
  details=$(docker inspect --type container "$1")
  printf '%s' "$details" | node -e '
    try {
      const [id,expected] = process.argv.slice(1);
      const records = JSON.parse(require("node:fs").readFileSync(0));
      const [item] = records;
      if (records.length !== 1 || item.Id !== id || item.Image !== expected ||
          (item.ImageManifestDescriptor && item.ImageManifestDescriptor.digest !== expected)) {
        process.exitCode = 1;
      }
    } catch { process.exitCode = 1; }
  ' "$1" "$candidate"
}
check_image
id=
probe_id=
cleanup() {
  if [ -n "$probe_id" ]; then docker rm -f "$probe_id" >/dev/null; fi
  if [ -n "$id" ]; then docker stop -t 10 "$id" >/dev/null; fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
# Un dossier dont les droits sont trop ouverts doit échouer avant la collecte.
# Ne pas prendre un plantage quelconque pour une preuve de ce refus.
for rights in 0755 0777; do
  created=$(docker run --pull=never -d --read-only --network none --cap-drop=ALL \
    --security-opt=no-new-privileges --pids-limit=64 --memory=128m \
    --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777 \
    --tmpfs /out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700 \
    --tmpfs "/appdata:rw,noexec,nosuid,nodev,size=32m,uid=1000,gid=1000,mode=$rights" \
    "$candidate" --network)
  valid_id "$created"
  probe_id=$created
  check_container "$probe_id"
  i=0
  while :; do
    probe_state=$(docker inspect --format '{{.State.Status}}' "$probe_id")
    [ "$probe_state" != exited ] || break
    i=$((i + 1))
    [ "$i" -lt 4 ] || { echo "Dossier non privé accepté ($rights)." >&2; exit 1; }
    sleep 1
  done
  probe_code=$(docker inspect --format '{{.State.ExitCode}}' "$probe_id")
  test "$probe_code" = 1
  probe_logs=$(docker logs "$probe_id" 2>&1)
  case "$probe_logs" in
    *'Vérifiez les montages privés'*) ;;
    *) exit 1 ;;
  esac
  check_container "$probe_id"
  docker rm "$probe_id" >/dev/null
  probe_id=
  check_image
done
echo 'Dossiers 0755 et 0777 refusés.'
for mode in minimal partial demo; do
  set -- --network
  modules=clock
  expected=2
  case "$mode" in
    partial) modules=clock,github,cpu; expected=4 ;;
    demo) set -- --demo; expected=31 ;;
  esac
  created=$(docker run --pull=never --rm -d --read-only --network none --cap-drop=ALL \
    --security-opt=no-new-privileges --pids-limit=64 --memory=128m \
    --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777 \
    --tmpfs /out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700 \
    --tmpfs /appdata:rw,noexec,nosuid,nodev,size=32m,uid=1000,gid=1000,mode=0700 \
    -e PORTAL_APPDATA=/tmp/forbidden -e PLEX_API=private-sentinel-test \
    -e PORTAL_MODULES="$modules" -e NEXT_LINK_GITHUB=https://example.org/ "$candidate" "$@")
  valid_id "$created"
  id=$created
  check_container "$id"
  i=0
  until docker exec "$id" portal-start --health >/dev/null 2>&1; do
    i=$((i + 1))
    [ "$i" -lt 20 ] || exit 1
    sleep 1
  done
  docker exec -i "$id" sh -eu -s -- "$expected" "$mode" <<'PROBES'
uid=$(id -u)
gid=$(id -g)
test "$uid:$gid" = 1000:1000
for cmd in cargo rustc python python3 node; do if command -v "$cmd"; then exit 1; fi; done
test ! -e /var/run/docker.sock
test ! -e /tmp/forbidden
test -L /out/current
permissions=$(stat -c '%a' /out)
test "$permissions" = 700
for file in /appdata/config.yaml /appdata/portail.sqlite3 /appdata/.portal.lock; do
  test -f "$file"
  test -s "$file" || test "$file" = /appdata/.portal.lock
  permissions=$(stat -c '%u:%g:%a' "$file")
  test "$permissions" = 1000:1000:600
done
get() { wget -q -T 2 -O - "http://127.0.0.1:8080/$1"; }
probe() {
  printf '%s /%s HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n' "$1" "$2" |
    nc -w 3 127.0.0.1 8080 > /tmp/response
  awk -v status="$3" -v method="$1" '
    NR == 1 { ok = ($1 == "HTTP/1.1" && $2 == status) }
    /^\r$/ { end = NR }
    END { exit !(ok && end && (method != "HEAD" || end == NR)) }
  ' /tmp/response || { echo "Réponse HTTP inattendue ($1 /$2)." >&2; exit 1; }
}
probe GET "" 200
grep -iq '^Cache-Control: no-store[[:space:]]*$' /tmp/response
grep -iq '^Content-Security-Policy:' /tmp/response
probe HEAD cadrans.json 200
for method in POST PUT PATCH DELETE OPTIONS TRACE; do
  probe "$method" cadrans.json 405
  grep -iq '^Allow: GET, HEAD[[:space:]]*$' /tmp/response
done
for file in .env .progress .next-portal-rust Caddyfile src/main.rs config.yaml portail.sqlite3 \
    .portal.lock manifest.json appdata/config.yaml appdata/portail.sqlite3 backup/manifest.json \
    .public-a/site/cadrans.json .public-b/site/cadrans.json current/cadrans.json \
    icons/Next.svg portal/modules.TXT modules/clock/Module.json catalogue; do
  probe GET "$file" 404
  probe HEAD "$file" 404
done
get icons/next.svg >/dev/null
get portal/modules.txt >/tmp/registry
lines=$(wc -l </tmp/registry)
test "$lines" -eq "$(($1 + 1))"
cd /out/current || exit 1
find . -type f > /tmp/list
while IFS= read -r file; do
  get "${file#./}" > /tmp/served
  test -s /tmp/served
  # Les fiches et l’index peuvent tourner pendant la lecture des ressources.
  case "$file" in ./modules/*|./icons/*|./portal/*|./index.html) cmp "$file" /tmp/served ;; esac
done < /tmp/list
if grep -rFq private-sentinel-test . /appdata/config.yaml /appdata/portail.sqlite3; then
  exit 1
else
  test "$?" -eq 1
fi
if [ "$2" = minimal ]; then
  # Vérifier le refus même en présence du fichier dans la génération active.
  for file in .env details-secret.json modules/clock/config.json portal/private.js; do
    test ! -e "$file"
    printf 'private-sentinel-test' > "$file"
    probe GET "$file" 404
  done
  probe GET modules/github/github.svg 404
fi
PROBES
  node - "$id" "$mode" <<'CHECK'
const {execFileSync} = require('node:child_process');
const [id, mode] = process.argv.slice(2);
const run = (...args) => execFileSync('docker', args, {encoding:'utf8', stdio:['ignore','pipe','pipe']});
try {
  const local = JSON.parse(run('exec',id,'cat','/out/cadrans.json'));
  const page = JSON.parse(run('exec',id,'wget','-q','-O','-','http://127.0.0.1:8080/cadrans.json'));
  const visible = 'additions airvpn docker_updates downloads dsm freebox location maintenance myelectricaldata plex raid releases requests storage system tautulli uploads vpn weather';
  const hidden = 'bookorbit disks operation services volumes waiting';
  for (const [index, keys] of [[local, visible+' '+hidden], [page, visible]]) {
    const expected = mode === 'demo' ? keys.split(' ').sort().join() : '';
    if (Object.keys(index.failures).length || Object.keys(index.observed).sort().join() !== expected) throw Error();
  }
  if (mode !== 'demo' && page.status.weather.state !== 'unconfigured') throw Error();
  if (mode === 'partial' && page.status.cpu.state !== 'unconfigured') throw Error();
  if (mode === 'demo' && (!page.weatherRevision ||
      Object.keys(page.versions).sort().join() !== 'additions,downloads,plex,releases,requests')) throw Error();
  const logs = require('node:child_process').spawnSync('docker',['logs',id],{encoding:'utf8'});
  if (logs.status !== 0 || (logs.stdout+logs.stderr).includes('private-sentinel-test')) throw Error();
} catch {
  console.error('Relevé ou journal non conforme pour le profil '+mode+'.');
  process.exitCode = 1;
}
CHECK
  check_container "$id"
  docker stop -t 10 "$id" >/dev/null
  id=
  check_image
  echo "$mode OK"
done
