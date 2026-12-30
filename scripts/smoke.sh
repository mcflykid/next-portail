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
identity=
check_image() {
  details=$(docker image inspect "$image")
  actual=$(printf '%s' "$details" | node -e '
    try {
      const records = JSON.parse(require("node:fs").readFileSync(0));
      const [item] = records;
      const arch = item.Architecture;
      const platform = item.Descriptor?.platform;
      if (records.length !== 1 || item.Id !== process.argv[1] || item.Os !== "linux" ||
          !["amd64","arm64"].includes(arch) || Object.keys(item.Config.Volumes ?? {}).length ||
          (process.env.DOCKER_DEFAULT_PLATFORM && process.env.DOCKER_DEFAULT_PLATFORM !== "linux/"+arch) ||
          (item.Descriptor && item.Descriptor.digest !== item.Id) ||
          (platform && (platform.os !== "linux" || platform.architecture !== arch ||
            (platform.variant !== undefined && platform.variant !== (arch === "arm64" ? "v8" : "v1"))))) throw Error();
      process.stdout.write(JSON.stringify({arch,descriptor:Boolean(item.Descriptor)}));
    } catch { process.exitCode = 1; }
  ' "$candidate")
  test -z "$identity" || test "$actual" = "$identity"
  identity=$actual
}
check_container() {
  details=$(docker inspect --type container "$name")
  printf '%s' "$details" | node -e '
    try {
      const [id,expected,raw,name,owner] = process.argv.slice(1);
      const {arch,descriptor} = JSON.parse(raw);
      const records = JSON.parse(require("node:fs").readFileSync(0));
      const [item] = records;
      const manifest = item.ImageManifestDescriptor;
      const platform = manifest?.platform;
      if (records.length !== 1 || item.Id !== id || item.Image !== expected ||
          item.Name !== "/"+name || item.Config.Labels["next-portail.test"] !== owner ||
          (item.Platform !== undefined && item.Platform !== "linux") ||
          (descriptor ? manifest?.digest !== expected : Boolean(manifest)) ||
          (platform && (platform.os !== "linux" || platform.architecture !== arch ||
            (platform.variant !== undefined && platform.variant !== (arch === "arm64" ? "v8" : "v1"))))) {
        process.exitCode = 1;
      }
    } catch { process.exitCode = 1; }
  ' "$1" "$candidate" "$identity" "$name" "$owner"
}
check_image
owner=$(node -p 'require("node:crypto").randomBytes(12).toString("hex")')
label=next-portail.test=$owner
name=
cleanup() {
  status=$?
  # Le client peut échouer après avoir créé le conteneur, sans fournir son ID.
  if [ -n "$name" ]; then
    found=$(docker ps --all --quiet --no-trunc --filter "name=^/$name$" --filter "label=$label")
    if [ -n "$found" ]; then
      valid_id "$found"
      if [ "$kind" = probe ]; then docker rm -f "$found" >/dev/null
      else docker stop -t 10 "$found" >/dev/null
      fi
    fi
  fi
  exit "$status"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
# Un dossier dont les droits sont trop ouverts doit échouer avant la collecte.
# Ne pas prendre un plantage quelconque pour une preuve de ce refus.
for rights in 0755 0777; do
  kind=probe
  name=smoke-$owner-$rights
  created=$(docker run --pull=never -d --read-only --network none --cap-drop=ALL \
    --name "$name" --label "$label" \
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
  name=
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
  kind=profile
  name=smoke-$owner-$mode
  created=$(docker run --pull=never --rm -d --read-only --network none --cap-drop=ALL \
    --name "$name" --label "$label" \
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
  grep -iq '^Cache-Control: no-store[[:space:]]*$' /tmp/response
  grep -iq '^Content-Security-Policy:' /tmp/response
  grep -iq '^X-Content-Type-Options: nosniff[[:space:]]*$' /tmp/response
  if grep -iq '^Server:' /tmp/response; then exit 1; fi
}
probe GET "" 200
probe HEAD cadrans.json 200
for file in /out/current/portal/*.js /out/current/portal/*.css /out/current/portal/*.webp; do
  test -s "$file"
  probe HEAD "portal/${file##*/}" 200
done
for method in POST PUT PATCH DELETE OPTIONS TRACE; do
  probe "$method" cadrans.json 405
  grep -iq '^Allow: GET, HEAD[[:space:]]*$' /tmp/response
done
for file in .env .progress .next-portal-rust Caddyfile src/main.rs config.yaml portail.sqlite3 \
    .portal.lock manifest.json appdata/config.yaml appdata/portail.sqlite3 backup/manifest.json \
    .public-a/site/cadrans.json .public-b/site/cadrans.json current/cadrans.json \
    icons/Next.svg portal/modules.TXT portal/debug.js portal/components.js.bak modules/clock/Module.json \
    portal/boitier-perso.webp modules/tautulli/style.css modules/additions/style.css modules/freebox-delta/style.css catalogue; do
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
  if (logs.error || logs.signal || logs.status !== 0 ||
      (logs.stdout+logs.stderr).includes('private-sentinel-test')) throw Error();
} catch {
  console.error('Relevé ou journal non conforme pour le profil '+mode+'.');
  process.exitCode = 1;
}
CHECK
  check_container "$id"
  docker stop -t 10 "$id" >/dev/null
  name=
  check_image
  echo "$mode OK"
done
