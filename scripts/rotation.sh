#!/bin/sh
# DOCKER_CONTEXT=... sh scripts/rotation.sh IMAGE ID
# Le collecteur et le double Plex partagent uniquement la boucle locale du banc.
set -eu
[ "$#" = 2 ] || exit 2
case "$1" in ''|-*) exit 2 ;; esac
case "$2" in sha256:*) hex=${2#sha256:} ;; *) exit 2 ;; esac
case "$hex" in *[!0123456789abcdef]*) exit 2 ;; esac
[ "${#hex}" = 64 ] || exit 2
: "${DOCKER_CONTEXT:?Banc Docker isolé explicite requis}"
umask 077
exec node - "$1" "$2" <<'NODE'
const {execFile} = require('node:child_process');
const {randomBytes,createHash} = require('node:crypto');
const [image,candidate] = process.argv.slice(2);
const owner = randomBytes(12).toString('hex');
const name = 'rotation-'+owner;
const label = 'next-portail.test='+owner;
const env = {};
for (const key of ['PATH','HOME','DOCKER_CONFIG','DOCKER_CONTEXT','DOCKER_DEFAULT_PLATFORM','XDG_RUNTIME_DIR']) {
  if (process.env[key]) env[key] = process.env[key];
}
const tmpfs = Object.entries({'/appdata':32,'/out':1280,'/run/secrets':1,'/tmp':32}).map(([dir,size])=>
  [dir,'rw,noexec,nosuid,nodev,size='+size+'m,uid=1000,gid=1000,mode=0700']);
let phase = 'identité de l’image', pending = false, id, probeProcess, cleaning = false, interrupted;
for (const [signal,code] of [['SIGHUP',129],['SIGINT',130],['SIGTERM',143]]) {
  process.on(signal,()=>{
    interrupted ??= code;
    process.exitCode = interrupted;
    // Laisser finir une création en cours avant de chercher le conteneur.
    // Le scénario long, lui, peut être arrêté dès réception du signal.
    probeProcess?.kill();
  });
}
function check(condition) {
  if (!condition) throw Error();
}
function docker(args,input) {
  check(cleaning || !interrupted);
  return new Promise((resolve,reject)=>{
    const child = execFile('docker',args,{env,timeout:input ? 480000 : 30000,killSignal:'SIGKILL'},
      (error,stdout,stderr)=>{
        probeProcess = null;
        if (input) {
          const last = stdout.match(/^phase [0-9]+$/gm)?.at(-1);
          phase = scenarios[Number(last?.slice(6))]?.[0] ?? phase;
        }
        if (error || (!cleaning && interrupted) || (input && stderr)) reject(Error());
        else resolve(stdout.trim());
      });
    if (input) probeProcess = child;
    child.stdin.on('error',()=>{});
    child.stdin.end(input);
  });
}
async function inspect(args) {
  const items = JSON.parse(await docker(args));
  check(Array.isArray(items) && items.length === 1);
  return items[0];
}
function platform(item,descriptor,arch) {
  const variant = arch === 'arm64' ? 'v8' : 'v1';
  check(item.Variant === undefined || item.Variant === variant);
  const p = descriptor?.platform;
  if (p !== undefined) check(p.os === 'linux' && p.architecture === arch &&
    (p.variant === undefined || p.variant === variant));
}
// Docker 28.0 ne connaît pas encore cette option. Toujours comparer l’architecture lue.
let canSelectPlatform;
async function checkImage() {
  canSelectPlatform ??= (await docker(['image','inspect','--help'])).includes('--platform');
  const selection = canSelectPlatform && env.DOCKER_DEFAULT_PLATFORM ? ['--platform',env.DOCKER_DEFAULT_PLATFORM] : [];
  const item = await inspect(['image','inspect',...selection,image]);
  const arch = item.Architecture;
  check(item.Id === candidate && item.Os === 'linux' && ['arm64','amd64'].includes(arch) &&
    !Object.keys(item.Config.Volumes ?? {}).length);
  env.DOCKER_DEFAULT_PLATFORM ||= 'linux/'+arch;
  check(env.DOCKER_DEFAULT_PLATFORM === 'linux/'+arch);
  if (item.Descriptor) check(item.Descriptor.digest === candidate);
  platform(item,item.Descriptor,arch);
  return Boolean(item.Descriptor);
}
async function owned(target) {
  const item = await inspect(['inspect','--type','container',target]);
  check(/^[0-9a-f]{64}$/.test(item.Id) && item.Id === target && item.Name === '/'+name &&
    item.Config.Labels['next-portail.test'] === owner);
  return item;
}
async function checkContainer(descriptor,state) {
  const item = await owned(id);
  const host = item.HostConfig;
  check(item.Image === candidate && (item.Platform === undefined || item.Platform === 'linux') &&
    (descriptor ? item.ImageManifestDescriptor?.digest === candidate : !item.ImageManifestDescriptor));
  platform(item,item.ImageManifestDescriptor,env.DOCKER_DEFAULT_PLATFORM.split('/')[1]);
  check(item.State.Status === state && item.Config.User === '1000:1000' &&
    host.ReadonlyRootfs === true && host.NetworkMode === 'none' && host.Privileged === false &&
    host.PidsLimit === 64 && host.Memory === 128 * 1024 * 1024 &&
    host.CapDrop.join() === 'ALL' && !host.CapAdd?.length &&
    host.SecurityOpt.some(opt=>/^no-new-privileges([:=]true)?$/.test(opt)) &&
    !host.Binds?.length && !item.Mounts.length && Object.keys(host.Tmpfs).length === tmpfs.length &&
    tmpfs.every(([dir,options])=>host.Tmpfs[dir] === options));
}

// Les clés factices ont la même longueur. Le nombre et l'état des sessions
// distinguent les sources sans faire apparaître de titre dans la projection.
// Un HTTP 503 à clé constante conserve la fiche, après rotation il la retire.
const scenarios = [
  ['absence initiale','start','unconfigured'],
  ['apparition à chaud','key 1','fresh',1],
  ['panne temporaire','deny 1','stale',1],
  ['reprise sans rotation','allow 1','fresh',1],
  ['rotation refusée','key 2','unavailable'],
  ['redémarrage sans accès','stop; start','unavailable'],
  ['reprise après rotation','allow 2','fresh',2],
  ['rotation inverse','key 1','fresh',1],
  ['disparition à chaud','remove_key','unconfigured'],
  ['retour du fichier','key 2','fresh',2],
  ['rotation pendant l’arrêt','stop; deny 1; key 1; start','unavailable'],
  ['nouvel accès','allow 1','fresh',1],
  ['disparition pendant l’arrêt','stop; remove_key; start','unconfigured'],
  ['réactivation finale','key 1','fresh',1]
];
const probe = String.raw`
umask 077
test "$(id -u):$(id -g)" = 1000:1000
for dir in /appdata /out /run/secrets /tmp; do
  test "$(stat -c '%u:%g:%a' "$dir")" = 1000:1000:700
done
export HOME=/tmp XDG_DATA_HOME=/tmp XDG_CONFIG_HOME=/tmp PORTAL_APPDATA=/appdata
export PORTAL_MODULES=plex NEXT_LINK_PLEX=https://example.invalid/plex/
export NEXT_PLEX_URL=http://127.0.0.1:8887 PLEX_API_FILE=/run/secrets/lecteur
cat > /tmp/Essai <<'FAKE'
{
  admin off
  auto_https off
}
http://127.0.0.1:8887 {
  root * /tmp
  @first {
    header X-Plex-Token fictif-1
    file /allow-1
  }
  @second {
    header X-Plex-Token fictif-2
    file /allow-2
  }
  respond @first "<MediaContainer size='1'><Video type='movie' title='Film-Jonquille' duration='100000' viewOffset='2000'><User title='rotation-user-1'/><Session id='rotation-session-1'/><Player state='playing'/></Video></MediaContainer>"
  respond @second "<MediaContainer size='2'><Video type='movie' title='Film-Iris' duration='100000' viewOffset='3000'><User title='rotation-user-2'/><Player state='paused'/></Video><Video type='movie' title='Film-Iris' duration='60000' viewOffset='4000'><Session id='rotation-session-2'/><Player state='buffering'/></Video></MediaContainer>"
  respond "absent" 503
}
FAKE
app=
caddy run --config /tmp/Essai --adapter caddyfile </dev/null >/tmp/service 2>&1 &
fake=$!
trap 'kill "$fake" $app 2>/dev/null || true' EXIT
trap 'exit 1' HUP INT TERM
responds() {
  printf 'GET /status/sessions HTTP/1.1\r\nHost: 127.0.0.1:8887\r\nX-Plex-Token: fictif-%s\r\nConnection: close\r\n\r\n' "$1" |
    nc -w 2 127.0.0.1 8887 >/tmp/response 2>/dev/null || return 1
  grep -q "^HTTP/1.1 $2 " /tmp/response
}
: >/tmp/allow-1
i=0
until responds 1 200; do
  kill -0 "$fake"
  i=$((i+1)); test "$i" -lt 20; sleep 1
done
responds 2 503
deny() { rm "/tmp/allow-$1"; responds "$1" 503; }
allow() { : >"/tmp/allow-$1"; responds "$1" 200; }
key() {
  printf 'fictif-%s\n' "$1" >/run/secrets/changement
  mv /run/secrets/changement "$PLEX_API_FILE"
}
remove_key() { rm "$PLEX_API_FILE"; }
socket=/tmp/next-portail.sock
check_socket() {
  test -S "$socket"
  test ! -L "$socket"
  test "$(stat -c '%u:%g:%a' "$socket")" = 1000:1000:700
}
start() {
  test ! -e "$socket"
  test ! -L "$socket"
  read -r PORTAL_RUN </proc/sys/kernel/random/uuid
  export PORTAL_RUN
  next-portal --network /site /out </dev/null >>/tmp/journal 2>&1 &
  app=$!
}
stop() {
  # Contrairement à une recréation de conteneur, ces redémarrages gardent /tmp.
  kill "$app"
  wait "$app" 2>/dev/null || test "$?" = 143
  check_socket
  rm "$socket"
  app=
}
absent() {
  if grep -rE "$@" >/dev/null; then
    exit 1
  else
    test "$?" = 1
  fi
}
private_check() {
  # Interdire aussi les données de la source autorisée et les copies renommées.
  absent 'fictif-[12]|_origins|_sourceScope|origin-seed|/run/secrets|127\.0\.0\.1:8887|X-Plex-Token|Film-(Jonquille|Iris)|rotation-(user|session)-[12]' . /tmp/journal /appdata/config.yaml
  absent '"(position|playback|streamRef)"[[:space:]]*:' .
}
observe() {
  case "$2" in
    1) expected='[{"title":"Session Plex"}]' ;;
    2) expected='[{"title":"Session Plex"},{"title":"Session Plex"}]' ;;
    -) expected=- ;;
    *) exit 1 ;;
  esac
  i=0
  while :; do
    kill -0 "$fake" "$app"
    if grep -qs "^$app ready [0-9][0-9]* $PORTAL_RUN$" /out/.progress &&
       test -L /out/current && test -s /out/current/cadrans.json &&
       grep -Eq '"plex":\{[^}]*"state":"'"$1"'"' /out/current/cadrans.json &&
       { test "$2" = - || grep -Fqs "$expected" /out/current/details-plex.json; }; then
      break
    fi
    i=$((i+1)); test "$i" -lt 25; sleep 1
  done
  check_socket
  test -s /appdata/config.yaml
  test -s /appdata/portail.sqlite3
  if ! test -f /tmp/initial; then cp /appdata/config.yaml /tmp/initial; fi
  cmp /appdata/config.yaml /tmp/initial
  (
    cd /out/current
    private_check
    cat cadrans.json
    printf '\n'
    if test "$2" = -; then
      test ! -e details-plex.json && test ! -L details-plex.json || exit 1
      printf '%s\n' -
    else
      test -s details-plex.json
      cat details-plex.json
      printf '\n'
    fi
  )
}
` + scenarios.map(([,action,state,count],index)=>
  "echo 'phase "+index+"'\n"+action+"\nobserve "+state+" "+(count ?? '-')+"\n").join('') +
  'stop\ncd /out/current\nprivate_check\necho termine\n';

const privateMarker = /fictif-[12]|_origins|_sourceScope|origin-seed|\/run\/secrets|127\.0\.0\.1:8887|X-Plex-Token|Film-(Jonquille|Iris)|rotation-(user|session)-[12]|"(position|playback|streamRef)"\s*:/;
function publicJSON(line) {
  const value = JSON.parse(line);
  // Les noms de champs comme les valeurs peuvent contenir des échappements Unicode.
  const decoded = JSON.stringify(value);
  check(!privateMarker.test(decoded));
  return value;
}

function sessions(data,sheet,count) {
  const expected = count === 1 ? ['playing'] : ['paused','buffering'];
  const flags = ['buffering','paused','playing'];
  const rows = publicJSON(sheet);
  check(Array.isArray(rows) && rows.length === count &&
    rows.every(row=>Object.keys(row).length === 1 && row.title === 'Session Plex') &&
    data.versions.plex === createHash('sha256').update(sheet).digest('hex').slice(0,20) &&
    Array.isArray(data.plex) && data.plex.length === count && count === expected.length &&
    data.plex.every((row,i)=>Object.keys(row).sort().join() === flags.join() &&
      flags.every(flag=>row[flag] === (flag === expected[i]))));
}

// La sortie de docker exec est consommée en mémoire, jamais recopiée dans
// le terminal. Exiger une preuve complète et cohérente à chaque transition.
function verify(raw) {
  check(!privateMarker.test(raw));
  const lines = raw.split('\n');
  // Seul Plex peut fournir une fiche. Les trois cadrans natifs conservent
  // leur projection numérique fermée pendant la rotation.
  const keys = ['timestamp','status','observed','stale','failures','versions','catalogScopes','plex','system','storage'];
  let previous;
  for (const [index,[label,,state,count]] of scenarios.entries()) {
    phase = label;
    check(lines.shift() === 'phase '+index);
    const data = publicJSON(lines.shift());
    const sheet = lines.shift();
    const status = data.status.plex;
    check(Object.keys(data).every(key=>keys.includes(key)) && !Object.keys(data.failures).length &&
      Object.keys(data.status).every(key=>['plex','clock','weather','cpu','ram','storage'].includes(key)) &&
      [data.versions,data.catalogScopes ?? {}].every(group=>Object.keys(group).every(key=>key === 'plex')) &&
      [data.observed,data.stale].every(group=>Object.entries(group).every(([key,t])=>
        ['plex','system','storage'].includes(key) && Number.isSafeInteger(t))));
    for (const id of ['cpu','ram','storage']) {
      const row = data.status[id];
      check(Object.keys(row).sort().join() === 'attempt,lastSuccess,state' &&
        ['waiting','fresh','unavailable','partial','stale'].includes(row.state) &&
        [row.attempt,row.lastSuccess].every(t=>t===null || Number.isSafeInteger(t)));
    }
    const number = v=>v===null || Number.isFinite(v);
    const object = v=>v!==null && typeof v==='object' && !Array.isArray(v);
    const tone = (level,value)=>Number.isFinite(value)
      ? ['good','warning','critical','unknown'].includes(level) : level==='unknown';
    for(const key of ['system','storage']) if(key in data)check(object(data[key]));
    for(const [key,value] of Object.entries(data.system ?? {})){
      if (key === 'history' || key === 'temperatures') {
        check(Array.isArray(value) && value.every(row=>Array.isArray(row) &&
          row.length === (key==='history'?3:2) && row.every(number)));
      } else if (key === 'tones') {
        check(object(value) && Object.entries(value).every(([metric,level])=>
          ['cpu','ram','temp'].includes(metric) && Number.isFinite(data.system[metric]) &&
          tone(level,data.system[metric])));
      } else check(['cpu','ram','total','free','used','hours','temp'].includes(key) && number(value));
    }
    for(const [key,value] of Object.entries(data.storage ?? {})) {
      if (key==='shared') check(typeof value==='boolean');
      else check(['home','root'].includes(key) && object(value) && Object.entries(value).every(([field,n])=>
        field==='tone' ? tone(n,value.percent) : ['percent','free','used','total'].includes(field) && number(n)));
    }
    const scope = data.catalogScopes?.plex;
    check(count ? typeof scope === 'string' && /^[a-f0-9]{16}$/.test(scope) : scope === undefined);
    // L’action suit la publication précédente, y compris lors d’un redémarrage.
    // Les dates ont une précision d’une seconde et peuvent donc être égales.
    const earliest = previous?.timestamp ?? 1;
    check(Object.keys(status).sort().join() === 'attempt,lastSuccess,state' &&
      status.state === state && Number.isSafeInteger(data.timestamp) && data.timestamp >= earliest);
    if (state === 'unconfigured') check(status.attempt === null);
    else check(Number.isSafeInteger(status.attempt) && status.attempt >= earliest && status.attempt <= data.timestamp);
    if (!count) {
      check(sheet === '-' && status.lastSuccess === null && !('plex' in data) && !('playback' in data) &&
        !('plex' in data.versions) && !('plex' in data.observed) && !('plex' in data.stale));
    } else {
      sessions(data,sheet,count);
      check(Number.isSafeInteger(status.lastSuccess) && status.lastSuccess > 0 && status.lastSuccess <= status.attempt &&
        data.timestamp-status.lastSuccess < 3600);
      if (state === 'fresh') {
        check(status.lastSuccess >= earliest && data.observed.plex === status.lastSuccess && !('plex' in data.stale));
      } else {
        check(data.stale.plex === status.lastSuccess && !('plex' in data.observed) &&
          status.attempt > status.lastSuccess && previous.success === status.lastSuccess && previous.sheet === sheet);
      }
    }
    previous = {sheet,success:status.lastSuccess,timestamp:data.timestamp};
  }
  check(lines.length === 1 && lines[0] === 'termine');
}
async function run() {
  const descriptor = await checkImage();
  phase = 'création du banc';
  pending = true;
  const created = await docker(['create','--pull=never','--name',name,'--label',label,
    '--network','none','--read-only','--cap-drop=ALL','--security-opt=no-new-privileges',
    '--user','1000:1000','--no-healthcheck','--pids-limit=64','--memory=128m',
    ...tmpfs.flatMap(([dir,options])=>['--tmpfs',dir+':'+options]),
    '--entrypoint','sh',candidate,'-eu','-c','exec sleep 600']);
  check(/^[0-9a-f]{64}$/.test(created));
  id = created;
  await checkContainer(descriptor,'created');
  await docker(['start',id]);
  await checkContainer(descriptor,'running');
  phase = 'double Plex local';
  verify(await docker(['exec','-i',id,'sh','-eu','-s'],probe));
  phase = 'identité finale';
  await checkContainer(descriptor,'running');
  check(await checkImage() === descriptor);
}
async function cleanup() {
  if (!pending) return;
  cleaning = true;
  const find = ()=>docker(['ps','--all','--quiet','--no-trunc','--filter','name=^/'+name+'$','--filter','label='+label]);
  const found = await find();
  if (!found) { check(!id); return; }
  check(/^[0-9a-f]{64}$/.test(found) && (!id || id === found));
  await owned(found);
  await docker(['rm','-f',found]);
  check(!await find());
}
async function main() {
  try {
    await run();
  } catch {
    console.error('Contrôle de rotation interrompu à l’étape « '+phase+' ».');
    process.exitCode = interrupted ?? 1;
  } finally {
    try { await cleanup(); } catch {
      console.error('Nettoyage du banc de rotation non confirmé.');
      process.exitCode = interrupted ?? 1;
    }
  }
  if (!process.exitCode) console.log('Rotation Plex, panne temporaire et redémarrages vérifiés.');
}
main();
NODE
