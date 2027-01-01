#!/bin/sh
# Banc éphémère, sans accès aux volumes existants, sans réseau ni téléchargement.
set -eu
[ "$#" = 2 ] || exit 2
case "$1" in ''|-*) exit 2 ;; esac
case "$2" in sha256:*) hex=${2#sha256:} ;; *) exit 2 ;; esac
case "$hex" in *[!0123456789abcdef]*) exit 2 ;; esac
[ "${#hex}" = 64 ] || exit 2
: "${DOCKER_CONTEXT:?Banc Docker isolé explicite requis}"
umask 077
exec node - "$1" "$2" <<'NODE'
const fs = require('node:fs');
const {join,resolve} = require('node:path');
const {tmpdir} = require('node:os');
const {spawnSync} = require('node:child_process');
const {createHash,randomBytes} = require('node:crypto');
const {setImmediate:nextTurn,setTimeout:pause} = require('node:timers/promises');
const hash = data => createHash('sha256').update(data).digest('hex');
const digest = value => /^sha256:[0-9a-f]{64}$/.test(value);
const emptyMap = value => value == null ||
  (typeof value === 'object' && !Array.isArray(value) && Object.keys(value).length === 0);
const id = randomBytes(10).toString('hex');
const project = 'reprise-'+id;
const label = 'next-portail.test='+id;
const secret = 'private-sentinel-test';
const env = {};
for (const key of ['PATH','HOME','DOCKER_CONFIG','DOCKER_CONTEXT','DOCKER_DEFAULT_PLATFORM','XDG_RUNTIME_DIR']) {
  if (process.env[key]) env[key] = process.env[key];
}
const volumes = new Set();
const stackFiles = ['.env','compose.yaml'];
const tmp = 'rw,noexec,nosuid,nodev,size=16m,mode=1777';
const out = 'rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700';
let phase = 'référence', root, pending, candidate, previous, prior, platform, version;
let sequence = 0, interrupted = false, cleaning = false;
for (const signal of ['SIGHUP','SIGINT','SIGTERM']) {
  process.on(signal,()=>{ interrupted = true; process.exitCode = 1; });
}
function check(condition) {
  if (!condition) throw Error();
}
async function invoke(args,input) {
  check(cleaning || !interrupted);
  const result = spawnSync('docker',args,{input,env,encoding:'utf8',timeout:60000,cwd:root});
  // Laisser Node délivrer un signal reçu pendant l’appel bloquant avant la commande suivante.
  await nextTurn();
  await nextTurn();
  check((cleaning || !interrupted) && !result.error && !result.signal && Number.isInteger(result.status));
  return result;
}
async function docker(args,input) {
  const result = await invoke(args,input);
  check(result.status === 0);
  return result.stdout.trim();
}
function checkPlatform(descriptor,arch) {
  const p = descriptor?.platform;
  if (p !== undefined) check(p.os === 'linux' && p.architecture === arch &&
    (p.variant === undefined || p.variant === (arch === 'arm64' ? 'v8' : 'v1')));
}
// Docker 28.0 ne connaît pas encore cette option. Toujours comparer l’architecture lue.
let canSelectPlatform;
async function image(ref,expected) {
  canSelectPlatform ??= (await docker(['image','inspect','--help'])).includes('--platform');
  const selection = canSelectPlatform && env.DOCKER_DEFAULT_PLATFORM ? ['--platform',env.DOCKER_DEFAULT_PLATFORM] : [];
  const found = JSON.parse(await docker(['image','inspect',...selection,ref]));
  const [item] = found;
  check(found.length === 1 && item.Os === 'linux' && ['arm64','amd64'].includes(item.Architecture));
  const arch = item.Architecture;
  platform = env.DOCKER_DEFAULT_PLATFORM ||= 'linux/'+arch;
  check(platform === 'linux/'+arch && digest(item.Id) && emptyMap(item.Config.Volumes));
  const descriptor = item.Descriptor;
  if (descriptor) check(descriptor.digest === item.Id);
  checkPlatform(descriptor,arch);
  const labels = item.Config.Labels ?? {};
  if (expected) {
    check(item.RepoDigests.includes(ref) && labels['org.opencontainers.image.revision'] === expected.revision &&
      labels['org.opencontainers.image.version'] === expected.version && digest(expected.platforms[arch]));
    if (descriptor) check(descriptor.digest === expected.platforms[arch]);
  } else {
    check(labels['org.opencontainers.image.version'] === version);
  }
  const release = hash(JSON.stringify([labels['org.opencontainers.image.revision'], labels['org.opencontainers.image.version']]));
  return {ref,id:item.Id,manifest:descriptor?.digest ?? null,platform,release};
}
async function checkImages() {
  for (const [source,expected] of [[candidate,undefined],[previous,prior]]) {
    const actual = await image(source.ref,expected);
    check(actual.id === source.id && actual.manifest === source.manifest && actual.release === source.release);
  }
}
// Inscrire la ressource avant sa création, même si le client perd la réponse.
function reserve(role) {
  check(!pending);
  pending = {name:project+'-'+(++sequence)+'-'+role};
  return pending;
}
async function container() {
  const found = JSON.parse(await docker(['inspect','--type','container',pending.id ?? pending.name]));
  const [item] = found;
  check(found.length === 1 && /^[0-9a-f]{64}$/.test(item.Id) && item.Name === '/'+pending.name &&
    (!pending.id || item.Id === pending.id) && item.Config.Labels['next-portail.test'] === id);
  pending.id = item.Id;
  return item;
}
function checkContainer(item,source,mounts,helper) {
  const descriptor = item.ImageManifestDescriptor;
  const arch = platform.split('/')[1];
  checkPlatform(descriptor,arch);
  check(item.Platform === undefined || item.Platform === 'linux');
  // Quand Image désigne l’index, exiger l’enfant Linux même si l’ID local est aussi l’index.
  if (source === previous && item.Image === prior.digest) {
    check(descriptor?.digest === prior.platforms[arch]);
  } else {
    check(item.Image === source.id &&
      (source.manifest ? descriptor?.digest === source.manifest : !descriptor));
  }
  const host = item.HostConfig;
  check(item.Config.User === '1000:1000' && host.ReadonlyRootfs && host.NetworkMode === 'none' &&
    !host.Privileged && host.CapDrop.join() === 'ALL' &&
    (host.CapAdd == null || (Array.isArray(host.CapAdd) && host.CapAdd.length === 0)) &&
    host.SecurityOpt.some(opt=>/^no-new-privileges[:=]true$/.test(opt) || (helper && opt === 'no-new-privileges')));
  const output = !helper && source === candidate;
  check(Object.keys(host.Tmpfs).length === (output ? 2 : 1) && host.Tmpfs['/tmp'] === tmp &&
    (!output || host.Tmpfs['/out'] === out));
  check(item.Mounts.length === mounts.length && mounts.every(([name,destination,rw]) =>
    item.Mounts.some(m=>m.Type === 'volume' && m.Driver === 'local' && m.Name === name &&
      m.Destination === destination && m.RW === rw)));
}
async function checkVolume(name) {
  const found = JSON.parse(await docker(['volume','inspect',name]));
  const [item] = found;
  check(found.length === 1 && item.Name === name && item.Driver === 'local' &&
    emptyMap(item.Options) && item.Labels['next-portail.test'] === id);
}
async function volume() {
  const name = project+'-volume-'+volumes.size;
  volumes.add(name);
  check(await docker(['volume','create','--driver','local','--label',label,name]) === name);
  await checkVolume(name);
  return name;
}
// Les deux emplacements proviennent de l’image, appartiennent à 1000:1000 et
// ne sont montés que dans les auxiliaires courts du banc. La source est en lecture seule.
async function files(from,to,command) {
  check(volumes.has(from) && (!to || (volumes.has(to) && to !== from)));
  await checkVolume(from);
  if (to) await checkVolume(to);
  const target = to ? ['--mount','type=volume,source='+to+',target=/out'] : [];
  const mounts = [[from,'/appdata',false]];
  if (to) mounts.push([to,'/out',true]);
  const helper = reserve('helper');
  const created = await docker(['create','--name',helper.name,'--label',label,'--pull=never','--network','none',
    '--read-only','--cap-drop=ALL','--security-opt=no-new-privileges','--user','1000:1000',
    '--pids-limit=64','--memory=128m','--tmpfs','/tmp:'+tmp,
    '--mount','type=volume,source='+from+',target=/appdata,readonly',...target,
    '--entrypoint','sh',candidate.id,'-eu','-c','cd /appdata\n'+command]);
  const measured = await container();
  check(measured.Id === created);
  checkContainer(measured,candidate,mounts,true);
  const output = await docker(['start','--attach',helper.id]);
  const finished = await container();
  checkContainer(finished,candidate,mounts,true);
  check(finished.State.Status === 'exited' && finished.State.ExitCode === 0);
  await docker(['rm','-f','-v',helper.id]);
  pending = undefined;
  return output;
}
async function copy(from,selection='.') {
  const dest = await volume();
  await files(from,dest,'entries=$(ls -A /out)\ntest -z "$entries"\ncp -a '+selection+' /out/');
  return dest;
}
function inventory(data) {
  return files(data,null,[
    'find . ! -type d ! -type f -print > /tmp/other',
    'test ! -s /tmp/other',
    'find . -type f -print > /tmp/entries',
    'LC_ALL=C sort /tmp/entries > /tmp/sorted',
    'test -s /tmp/sorted',
    'while IFS= read -r file; do',
    '  if grep -Fq '+secret+' "$file"; then exit 1; else test "$?" -eq 1; fi',
    '  sha256sum "$file"',
    'done < /tmp/sorted'
  ].join('\n'));
}
function directory(name) {
  const dir = join(root,name);
  fs.mkdirSync(dir);
  return dir;
}
function stack(name,compose,settings) {
  const dir = directory(name);
  fs.writeFileSync(join(dir,'compose.yaml'),compose);
  fs.writeFileSync(join(dir,'.env'),settings);
  return dir;
}
function fingerprint(dir) {
  check(fs.readdirSync(dir).sort().join() === stackFiles.join());
  return Object.fromEntries(stackFiles.map(name => {
    const path = join(dir,name);
    check(fs.lstatSync(path).isFile());
    const bytes = fs.readFileSync(path);
    check(!bytes.includes(secret));
    return [name,hash(bytes)];
  }));
}
async function snapshot(source,data,dir) {
  const listing = await inventory(data);
  const modern = source === candidate;
  if (modern) {
    const expected = ['./.portal.lock','./config.yaml','./monitoring.sqlite3','./portail.sqlite3',
      ...Array.from({length:36},(_,i)=>'./themes/jardin/'+String(i+1).padStart(2,'0')+'.webp'),
      './themes/jardin/theme.yaml'];
    check(listing.split('\n').map(line=>line.slice(66)).join('\n') === expected.join('\n'));
    // En-tête SQLite, user_version (60) et application_id (68), en ordre réseau.
    const header = Buffer.from(await files(data,null,[
      'for dir in themes themes/jardin; do test "$(stat -c %u:%g:%a "$dir")" = 1000:1000:700; done',
      'for file in .portal.lock config.yaml portail.sqlite3 monitoring.sqlite3 themes/jardin/*; do',
      '  test "$(stat -c %u:%g:%a "$file")" = 1000:1000:600',
      'done',
      'head -c 100 portail.sqlite3 > /tmp/header',
      'head -c 100 monitoring.sqlite3 >> /tmp/header',
      'base64 /tmp/header'
    ].join('\n')),'base64');
    check(header.length === 200 && header.subarray(0,16).toString() === 'SQLite format 3\0' &&
      header.readUInt32BE(60) === 4 && header.readUInt32BE(68) === 0x4e50544c &&
      header.subarray(100,116).equals(header.subarray(0,16)) && header.readUInt32BE(168) === 0x4e504d31);
  } else {
    check(listing.includes('  ./.next-portal-rust\n') && listing.includes('  ./cadrans.json\n'));
  }
  return JSON.stringify({format:1,source,schema:modern ? 4 : 0,stack:fingerprint(dir),files:listing});
}
async function backup(name,source,data,dir) {
  const manifest = await snapshot(source,data,dir);
  const target = directory(name);
  const saved = join(target,'stack');
  fs.cpSync(dir,saved,{recursive:true});
  const archive = {source,data:await copy(data),dir:saved,path:join(target,'manifest.json'),seal:hash(manifest)};
  fs.writeFileSync(archive.path,manifest,{flag:'wx'});
  await inspect(archive);
  return archive;
}
async function inspect(archive) {
  check(fs.lstatSync(archive.path).isFile());
  const manifest = fs.readFileSync(archive.path,'utf8');
  check(hash(manifest) === archive.seal && manifest === await snapshot(archive.source,archive.data,archive.dir));
  return manifest;
}
async function restore(archive,name,legacyCaddy=false) {
  const manifest = await inspect(archive);
  const receiver = directory(name);
  const dir = join(receiver,'stack');
  // L’ancienne stack est préservée à part, avec ou sans son Caddyfile.
  fs.mkdirSync(dir);
  if (legacyCaddy) fs.writeFileSync(join(dir,'Caddyfile'),'ancienne configuration');
  fs.renameSync(dir,join(receiver,'previous'));
  fs.cpSync(archive.dir,dir,{recursive:true});
  const data = await copy(archive.data);
  check(await snapshot(archive.source,data,dir) === manifest);
  if (legacyCaddy) check(fs.readFileSync(join(receiver,'previous','Caddyfile'),'utf8') === 'ancienne configuration');
  return {data,dir};
}
async function requireRejection(action) {
  try { await action(); } catch { return; }
  throw Error();
}
async function render(dir) {
  const args = ['compose','--project-directory',dir,'--env-file',join(dir,'.env'),
    '-p',project,'-f',join(dir,'compose.yaml')];
  const cfg = JSON.parse(await docker([...args,'config','--format','json']));
  check(Object.keys(cfg.services).join() === 'next-portail');
  const service = cfg.services['next-portail'];
  check(service.user === '1000:1000' && service.read_only && !service.privileged &&
    service.cap_drop.join() === 'ALL' && !service.cap_add && !service.devices && !service.build &&
    service.security_opt.some(opt=>/^no-new-privileges[:=]true$/.test(opt)) &&
    service.volumes.length === 1 && service.command.join() === '--network');
  if (service.volumes[0].target === '/appdata') {
    const [mount] = service.volumes;
    check(service.image === 'ghcr.io/mcflykid/next-portail:latest' && mount.type === 'bind' &&
      ['ORIGIN','USER','PASSWORD'].every(key=>service.environment['PORTAL_SETTINGS_'+key] === '') &&
      mount.source === resolve(dir,'../appdata/next-portail') && !mount.bind?.create_host_path &&
      service.tmpfs.includes('/out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700') &&
      service.logging.driver === 'local' && service.logging.options['max-size'] === '5m' &&
      service.logging.options['max-file'] === '3' && service.ports.length === 1 &&
      service.ports[0].host_ip === '127.0.0.1' && service.ports[0].target === 8080);
    // Résoudre la même surcharge que dans le guide, avant toute création.
    const override = JSON.stringify({services:{'next-portail':{image:candidate.id}}});
    const resolved = await docker([...args,'-f','-','config','--images','next-portail'],override);
    check(resolved === candidate.id);
    service.image = resolved;
  } else {
    check(service.volumes[0].target === '/out' && service.image === previous.ref);
  }
  return service;
}
// Sur la copie moderne seulement, échanger Plex et Réglages, puis les deux
// premiers décors. Le manifeste échange en plus les images 02 et 03.
async function personalize(from,to) {
  await files(from,to,String.raw`umask 077
mkdir /out/themes /out/themes/jardin
cp /site/themes/espace/*.webp /out/themes/jardin/
sed 's/^name: Espace$/name: Jardin/;s/"02\.webp"/"XX.webp"/;s/"03\.webp"/"02.webp"/;s/"XX\.webp"/"03.webp"/' \
  /site/themes/espace/theme.yaml > /out/themes/jardin/theme.yaml
chmod 600 /out/themes/jardin/*
sed '/^\.\.\.$/d; /^apparence:$/a\
  theme_decor: jardin
' config.yaml > /out/config.next
cat >> /out/config.next <<'YAML'
positions: [cpu, ram, raid, plex, storage, dockhand, null, beszel, freebox-delta, null, homebridge, myelectricaldata, weather, freetv, null, dsm, tautulli, releases, clock, settings, seerr, bookorbit, agregarr, freshrss, posterizarr, radarr, sonarr, c411, null, prowlarr, deemix, github, null, cloudflare, airvpn, c411-site, alerts]
libres: [9, 6, 14, 28, 32]
...
YAML
next-portal --check-config /out/config.next
mv /out/config.next /out/config.yaml`);
}
async function grid(running,get,reference) {
  const positions = Array(37).fill(null);
  positions[0] = 'cpu';
  positions[1] = 'sun';
  positions[reference ? 9 : 6] = 'moon';
  positions[reference ? 6 : 9] = 'tonight';
  positions[4] = 'storage';
  positions[3] = reference ? 'plex' : 'settings';
  positions[12] = 'weather';
  positions[14] = 'date';
  positions[18] = 'clock';
  positions[19] = reference ? 'settings' : 'plex';
  positions[36] = 'alerts';
  check(JSON.stringify(JSON.parse(await get('api/positions'))) === JSON.stringify({positions}));
  const theme = reference ? 'jardin' : 'espace';
  check(JSON.parse(await get('modules/clock/module.json')).interface.apparence.theme_decor === theme);
  // Les WebP sont réencodées. Comparer les réponses de Caddy entre générations
  // aux trois premiers emplacements libres, après les réservations des absents.
  const output = await docker(['exec',running,'sh','-eu','-c',`umask 077
test -S /tmp/next-portail.sock
for rank in 03 06 10; do
  wget -q -T 2 -O /tmp/decor "http://127.0.0.1:8080/decors/${theme}/$rank.webp"
  test -s /tmp/decor
  sha256sum /tmp/decor
done`]);
  const hashes = output.split('\n').map(line=>line.match(/^([0-9a-f]{64})  \/tmp\/decor$/)[1]);
  check(hashes.length === 3 && new Set(hashes).size === 3);
  if (reference) check(hashes.join() === [reference[2],reference[0],reference[1]].join());
  return hashes;
}
async function start(source,data,dir,reference) {
  check(volumes.has(data) && !pending);
  await checkImages();
  await checkVolume(data);
  const modern = source === candidate;
  const service = await render(dir);
  const target = modern ? '/appdata' : '/out';
  check(service.volumes[0].target === target);
  // Même service que la stack contrôlée, sans port ni accès réseau. Remplacer
  // le bind par un volume externe du banc fonctionne aussi sur une VM sans partage.
  delete service.networks;
  delete service.ports;
  const {name} = reserve('app');
  Object.assign(service,{container_name:name,pull_policy:'never',network_mode:'none',
    restart:'no',volumes:['copy:'+target],labels:{'next-portail.test':id}});
  service.environment.PLEX_API = secret;
  if (modern && reference) service.environment.PORTAL_MODULES = 'clock';
  const compose = {services:{'next-portail':service},volumes:{copy:{external:true,name:data}}};
  await docker(['compose','--env-file',join(dir,'.env'),'-p',project,'-f','-',
    'up','--pull','never','--no-build','--detach'],JSON.stringify(compose));
  const app = await container();
  const running = app.Id;
  const mounts = [[data,target,true]];
  checkContainer(app,source,mounts,false);
  let tries = 0;
  while ((await invoke(['exec',running,'portal-start','--health'])).status !== 0) {
    check(++tries < 20);
    await pause(1000);
  }
  const get = path => docker(['exec',running,'wget','-q','-T','2','-O','-','http://127.0.0.1:8080/'+path]);
  const index = await get('cadrans.json');
  const plex = JSON.parse(await get('modules/plex/module.json'));
  check(plex.url === 'https://example.invalid/films/' && plex.refreshSeconds === 32 &&
    !index.includes(secret) && !index.includes('legacy-sentinel') &&
    !Object.keys(JSON.parse(index).failures).length);
  let hashes;
  if (modern) {
    check(JSON.parse(index).status.plex.state === 'unconfigured');
    hashes = await grid(running,get,reference);
    await docker(['exec',running,'next-portal','--check-config','/appdata/config.yaml']);
    await docker(['exec',running,'sh','-eu','-c',
      'test ! -e /out/current/nouveautes.json\nif grep -rFq legacy-sentinel /out/current/; then exit 1; else test "$?" -eq 1; fi']);
  }
  const logs = await invoke(['logs',running]);
  check(logs.status === 0 && !(logs.stdout+logs.stderr).includes(secret));
  checkContainer(await container(),source,mounts,false);
  await docker(['stop','-t','10',running]);
  await docker(['rm','-v',running]);
  pending = undefined;
  await checkImages();
  return hashes;
}
async function rehearse() {
  version = fs.readFileSync('Cargo.toml','utf8').match(/^\[package\]\r?\nname = "next-portal"\r?\nversion = "(\d+\.\d+\.\d+)"\r?$/m)?.[1];
  check(version);
  prior = JSON.parse(fs.readFileSync('scripts/previous-release.json','utf8'));
  check(prior.image === 'ghcr.io/mcflykid/next-portail' && prior.version === '0.1.0' &&
    digest(prior.digest) && /^[0-9a-f]{40}$/.test(prior.revision));
  candidate = await image(process.argv[2]);
  check(candidate.id === process.argv[3]);
  previous = await image(prior.image+'@'+prior.digest,prior);
  check(candidate.id !== previous.id);
  root = fs.realpathSync(fs.mkdtempSync(join(tmpdir(),'next-reprise-')));
  phase = 'Compose générique';
  const compose = fs.readFileSync('compose.yaml','utf8');
  const example = fs.readFileSync('.env.example','utf8');
  await render(stack('generic',compose,example));

  phase = 'installation 0.1.0';
  const settings = {TZ:'UTC',PORTAL_MODULES:'clock,plex',NEXT_LINK_PLEX:'https://example.invalid/films/',
    NEXT_REFRESH_PLEX:'32'};
  const before = Object.entries(settings).map(([k,v])=>k+'='+v).join('\n')+'\n';
  const oldCompose = JSON.stringify({services:{'next-portail':{image:previous.ref,command:['--network'],
    user:'1000:1000',read_only:true,cap_drop:['ALL'],security_opt:['no-new-privileges:true'],
    tmpfs:['/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777'],volumes:['state:/out'],
    environment:Object.fromEntries(Object.keys(settings).map(k=>[k,'$'+'{'+k+'}']))}},volumes:{state:{}}});
  const oldDir = stack('old',oldCompose,before);
  const oldData = await volume();
  await start(previous,oldData,oldDir);
  const old = await backup('backup-old',previous,oldData,oldDir);

  phase = 'migration de la copie';
  const legacy = await copy(old.data,'.next-portal-rust cadrans.json');
  await files(old.data,legacy,'echo \'{"Livres":[{"title":"legacy-sentinel"}]}\' > /out/nouveautes.json');
  const originals = (await inventory(legacy)).split('\n');
  let updated = example;
  for (const [k,v] of Object.entries(settings)) updated = updated.replace(new RegExp('^'+k+'=.*$','m'),k+'='+v);
  const dir = stack('modern',compose,updated);
  const reference = await start(candidate,legacy,dir);
  const latest = (await inventory(legacy)).split('\n');
  check(originals.every(line=>latest.includes(line)) &&
    latest.length === originals.length+4);
  const modernData = await copy(legacy,'config.yaml portail.sqlite3 monitoring.sqlite3 .portal.lock');
  phase = 'personnalisation sur la copie moderne';
  await personalize(legacy,modernData);
  const current = await backup('backup-modern',candidate,modernData,dir);

  phase = 'refus de sauvegarde sans manifeste ou altérée';
  const original = await inspect(current);
  fs.renameSync(current.path,current.path+'.saved');
  await requireRejection(()=>inspect(current));
  await requireRejection(()=>restore(current,'missing'));
  fs.writeFileSync(current.path,original+'\n',{flag:'wx'});
  await requireRejection(()=>restore(current,'corrupted'));
  fs.renameSync(current.path+'.saved',current.path);
  check(!fs.existsSync(join(root,'missing')) && !fs.existsSync(join(root,'corrupted')));

  for (const caddy of [false,true]) {
    phase = 'restauration moderne '+(caddy ? 'avec' : 'sans')+' ancien Caddyfile';
    const restored = await restore(current,'restored-'+Number(caddy),caddy);
    await start(candidate,restored.data,restored.dir,reference);
    const after = await snapshot(candidate,restored.data,restored.dir);
    // Les deux bases vérifiées peuvent évoluer à la collecte suivante.
    const stable = raw=>JSON.parse(raw).files.split('\n').filter(line=>!line.endsWith('  ./portail.sqlite3') && !line.endsWith('  ./monitoring.sqlite3')).join('\n');
    check(stable(after) === stable(original) && JSON.stringify(JSON.parse(after).stack) === JSON.stringify(JSON.parse(original).stack));
  }
  phase = 'intégrité des originaux et des sauvegardes';
  check(await snapshot(previous,oldData,oldDir) === await inspect(old));
  check(await snapshot(candidate,modernData,dir) === await inspect(current));
  await checkImages();
}
async function cleanup() {
  cleaning = true;
  let failed = false;
  if (pending) {
    try {
      // Ne se fier ni au seul nom ni à une sortie de création éventuellement tronquée.
      const found = await docker(['ps','--all','--quiet','--no-trunc',
        '--filter','name=^/'+pending.name+'$','--filter','label='+label]);
      if (found) {
        check(/^[0-9a-f]{64}$/.test(found) && (!pending.id || pending.id === found));
        await docker(['rm','-f','-v',found]);
      }
    } catch { failed = true; }
  }
  for (const name of volumes) {
    try { await checkVolume(name); await docker(['volume','rm',name]); } catch { failed = true; }
  }
  if (root) fs.rmSync(root,{recursive:true});
  check(!failed);
}
async function main() {
  try {
    await rehearse();
  } catch {
    console.error('Répétition interrompue, étape « '+phase+' ».');
    process.exitCode = 1;
  } finally {
    try { await cleanup(); } catch {
      console.error('Nettoyage incomplet des ressources de la répétition.');
      process.exitCode = 1;
    }
  }
  if (!process.exitCode) console.log(platform+' · Migration depuis '+prior.version+' vers '+version+' et deux restaurations de '+version+' vérifiées.');
}
main();
NODE
