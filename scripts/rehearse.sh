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
const hash = data => createHash('sha256').update(data).digest('hex');
const digest = value => /^sha256:[0-9a-f]{64}$/.test(value);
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
let phase = 'référence', root, running, pending, candidate, previous, prior, platform;
function check(condition) {
  if (!condition) throw Error();
}
function invoke(args,input) {
  return spawnSync('docker',args,{input,env,encoding:'utf8',timeout:60000,cwd:root});
}
function docker(args,input) {
  const result = invoke(args,input);
  check(result.status === 0);
  return result.stdout.trim();
}
function image(ref,expected) {
  const selection = env.DOCKER_DEFAULT_PLATFORM ? ['--platform',env.DOCKER_DEFAULT_PLATFORM] : [];
  const found = JSON.parse(docker(['image','inspect',...selection,ref]));
  const [item] = found;
  check(found.length === 1 && item.Os === 'linux' && ['arm64','amd64'].includes(item.Architecture));
  const arch = item.Architecture;
  platform = env.DOCKER_DEFAULT_PLATFORM ||= 'linux/'+arch;
  check(platform === 'linux/'+arch && digest(item.Id));
  const descriptor = item.Descriptor;
  if (descriptor) check(descriptor.digest === item.Id);
  if (descriptor?.platform) {
    check(descriptor.platform.architecture === arch && descriptor.platform.os === 'linux');
  }
  const labels = item.Config.Labels ?? {};
  if (expected) {
    check(item.RepoDigests.includes(ref) && labels['org.opencontainers.image.revision'] === expected.revision &&
      labels['org.opencontainers.image.version'] === expected.version && digest(expected.platforms[arch]));
    if (descriptor) check(descriptor.digest === expected.platforms[arch]);
  }
  const release = hash(JSON.stringify([labels['org.opencontainers.image.revision'], labels['org.opencontainers.image.version']]));
  return {ref,id:item.Id,manifest:descriptor?.digest ?? null,platform,release};
}
function checkImages() {
  for (const [source,expected] of [[candidate,undefined],[previous,prior]]) {
    const actual = image(source.ref,expected);
    check(actual.id === source.id && actual.manifest === source.manifest && actual.release === source.release);
  }
}
function container(ref) {
  const found = JSON.parse(docker(['inspect','--type','container',ref]));
  const [item] = found;
  check(found.length === 1 && /^[0-9a-f]{64}$/.test(item.Id) &&
    (ref === project+'-app' || item.Id === ref) && item.Config.Labels['next-portail.test'] === id);
  return item;
}
function checkIdentity(item,source) {
  // Docker 29 peut conserver l’index dans Image pour la référence tirée par
  // empreinte. Seul le descripteur enfant prouve alors la plateforme choisie.
  const manifest = item.ImageManifestDescriptor;
  if (manifest) check(manifest.digest === source.manifest);
  check(item.Image === source.id ||
    (source === previous && manifest && item.Image === prior.digest));
}
function checkVolume(name) {
  const found = JSON.parse(docker(['volume','inspect',name]));
  const [item] = found;
  check(found.length === 1 && item.Name === name && item.Driver === 'local' && item.Labels['next-portail.test'] === id);
}
function volume() {
  const name = docker(['volume','create','--driver','local','--label',label]);
  check(/^[0-9a-f]{64}$/.test(name) && !volumes.has(name));
  volumes.add(name);
  checkVolume(name);
  return name;
}
// Les deux emplacements proviennent de l’image, appartiennent à 1000:1000 et
// ne sont montés que dans les auxiliaires courts du banc. La source est en lecture seule.
function files(from,to,command) {
  check(volumes.has(from) && (!to || (volumes.has(to) && to !== from)));
  checkVolume(from);
  if (to) checkVolume(to);
  const target = to ? ['--mount','type=volume,source='+to+',target=/out'] : [];
  const result = invoke(['create','--label',label,'--pull=never','--network','none','--read-only','--cap-drop=ALL',
    '--security-opt=no-new-privileges','--user','1000:1000','--pids-limit=64','--memory=128m',
    '--tmpfs','/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777',
    '--mount','type=volume,source='+from+',target=/appdata,readonly',...target,
    '--entrypoint','sh',candidate.id,'-eu','-c','cd /appdata\n'+command]);
  const helper = result.stdout?.trim();
  check(/^[0-9a-f]{64}$/.test(helper));
  pending = helper;
  check(result.status === 0);
  const created = container(helper);
  pending = undefined;
  try {
    checkIdentity(created,candidate);
    check(created.Mounts.some(m=>m.Name === from && m.Destination === '/appdata' && m.RW === false) &&
      (!to || created.Mounts.some(m=>m.Name === to && m.Destination === '/out' && m.RW === true)) &&
      created.Mounts.every(m=>m.Type === 'tmpfs' || (m.Type === 'volume' && (m.Name === from || (to && m.Name === to)))));
    const output = docker(['start','--attach',helper]);
    const finished = container(helper);
    checkIdentity(finished,candidate);
    check(finished.State.Status === 'exited' && finished.State.ExitCode === 0);
    return output;
  } finally {
    docker(['rm','-f','-v',helper]);
  }
}
function copy(from,selection='.') {
  const dest = volume();
  files(from,dest,'entries=$(ls -A /out)\ntest -z "$entries"\ncp -a '+selection+' /out/');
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
function snapshot(source,data,dir) {
  const listing = inventory(data);
  const modern = source === candidate;
  if (modern) {
    check(listing.split('\n').map(line=>line.slice(66)).join() === './.portal.lock,./config.yaml,./portail.sqlite3');
    // En-tête SQLite, user_version (60) et application_id (68), en ordre réseau.
    const header = Buffer.from(files(data,null,[
      'mode=$(stat -c %a config.yaml)',
      'test "$mode" = 600',
      'mode=$(stat -c %a portail.sqlite3)',
      'test "$mode" = 600',
      'head -c 100 portail.sqlite3 > /tmp/header',
      'base64 /tmp/header'
    ].join('\n')),'base64');
    check(header.length === 100 && header.subarray(0,16).toString() === 'SQLite format 3\0' &&
      header.readUInt32BE(60) === 3 && header.readUInt32BE(68) === 0x4e50544c);
  } else {
    check(listing.includes('  ./.next-portal-rust\n') && listing.includes('  ./cadrans.json\n'));
  }
  return JSON.stringify({format:1,source,schema:modern ? 3 : 0,stack:fingerprint(dir),files:listing});
}
function backup(name,source,data,dir) {
  const manifest = snapshot(source,data,dir);
  const target = directory(name);
  const saved = join(target,'stack');
  fs.cpSync(dir,saved,{recursive:true});
  const archive = {source,data:copy(data),dir:saved,path:join(target,'manifest.json'),seal:hash(manifest)};
  fs.writeFileSync(archive.path,manifest,{flag:'wx'});
  inspect(archive);
  return archive;
}
function inspect(archive) {
  check(fs.lstatSync(archive.path).isFile());
  const manifest = fs.readFileSync(archive.path,'utf8');
  check(hash(manifest) === archive.seal && manifest === snapshot(archive.source,archive.data,archive.dir));
  return manifest;
}
function restore(archive,name,legacyCaddy=false) {
  const manifest = inspect(archive);
  const receiver = directory(name);
  const dir = join(receiver,'stack');
  // L’ancienne stack est préservée à part, avec ou sans son Caddyfile.
  fs.mkdirSync(dir);
  if (legacyCaddy) fs.writeFileSync(join(dir,'Caddyfile'),'ancienne configuration');
  fs.renameSync(dir,join(receiver,'previous'));
  fs.cpSync(archive.dir,dir,{recursive:true});
  const data = copy(archive.data);
  check(snapshot(archive.source,data,dir) === manifest);
  if (legacyCaddy) check(fs.readFileSync(join(receiver,'previous','Caddyfile'),'utf8') === 'ancienne configuration');
  return {data,dir};
}
function requireRejection(action) {
  try { action(); } catch { return; }
  throw Error();
}
function render(dir) {
  const cfg = JSON.parse(docker(['compose','--project-directory',dir,'--env-file',join(dir,'.env'),
    '-p',project,'-f',join(dir,'compose.yaml'),'config','--format','json']));
  check(Object.keys(cfg.services).join() === 'next-portail');
  const service = cfg.services['next-portail'];
  check(service.user === '1000:1000' && service.read_only && !service.privileged &&
    service.cap_drop.join() === 'ALL' && !service.cap_add && !service.devices && !service.build &&
    service.security_opt.some(opt=>/^no-new-privileges[:=]true$/.test(opt)) &&
    service.volumes.length === 1 && service.command.join() === '--network');
  if (service.volumes[0].target === '/appdata') {
    const [mount] = service.volumes;
    check(service.image === 'ghcr.io/mcflykid/next-portail:latest' && mount.type === 'bind' &&
      mount.source === resolve(dir,'../appdata/next-portail') && !mount.bind?.create_host_path &&
      service.tmpfs.includes('/out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700') &&
      service.logging.driver === 'local' && service.logging.options['max-size'] === '5m' &&
      service.logging.options['max-file'] === '3' && service.ports.length === 1 &&
      service.ports[0].host_ip === '127.0.0.1' && service.ports[0].target === 8080);
  } else {
    check(service.volumes[0].target === '/out' && service.image === previous.ref);
  }
  return service;
}
function stop() {
  if (!running) return;
  docker(['stop','-t','10',running]);
  docker(['rm','-v',running]);
  running = undefined;
}
function start(source,data,dir,restored=false) {
  check(volumes.has(data) && !running);
  checkImages();
  checkVolume(data);
  const modern = source === candidate;
  const service = render(dir);
  const target = modern ? '/appdata' : '/out';
  check(service.volumes[0].target === target);
  // Même service que la stack contrôlée, sans port ni accès réseau. Remplacer
  // le bind par un volume externe du banc fonctionne aussi sur une VM sans partage.
  delete service.networks;
  delete service.ports;
  const name = project+'-app';
  Object.assign(service,{container_name:name,image:modern ? candidate.id : previous.ref,pull_policy:'never',network_mode:'none',
    restart:'no',volumes:['copy:'+target],labels:{'next-portail.test':id}});
  service.environment.PLEX_API = secret;
  if (modern && restored) service.environment.PORTAL_MODULES = 'clock';
  const compose = {services:{'next-portail':service},volumes:{copy:{external:true,name:data}}};
  const created = invoke(['compose','--env-file',join(dir,'.env'),'-p',project,'-f','-',
    'up','--pull','never','--no-build','--detach'],JSON.stringify(compose));
  pending = name;
  const app = container(name);
  pending = undefined;
  running = app.Id;
  const host = app.HostConfig;
  check(created.status === 0 && app.Config.User === '1000:1000' && host.ReadonlyRootfs &&
    host.NetworkMode === 'none' && !host.Privileged && host.CapDrop.join() === 'ALL' &&
    host.SecurityOpt.some(opt=>/^no-new-privileges[:=]true$/.test(opt)) &&
    app.Mounts.some(m=>m.Destination === target && m.Name === data && m.RW) &&
    app.Mounts.every(m=>m.Name === data || m.Type === 'tmpfs'));
  checkIdentity(app,source);
  let tries = 0;
  while (invoke(['exec',running,'portal-start','--health']).status !== 0) {
    check(++tries < 20);
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,1000);
  }
  const get = path => docker(['exec',running,'wget','-q','-T','2','-O','-','http://127.0.0.1:8080/'+path]);
  const index = get('cadrans.json');
  const plex = JSON.parse(get('modules/plex/module.json'));
  check(plex.url === 'https://example.invalid/films/' && plex.refreshSeconds === 32 &&
    !index.includes(secret) && !index.includes('legacy-sentinel') &&
    !Object.keys(JSON.parse(index).failures).length);
  if (modern) {
    check(JSON.parse(index).status.plex.state === 'unconfigured');
    docker(['exec',running,'next-portal','--check-config','/appdata/config.yaml']);
    docker(['exec',running,'sh','-eu','-c',
      'test ! -e /out/current/nouveautes.json\nif grep -rFq legacy-sentinel /out/current/; then exit 1; else test "$?" -eq 1; fi']);
  }
  const logs = invoke(['logs',running]);
  check(logs.status === 0 && !(logs.stdout+logs.stderr).includes(secret));
  checkIdentity(container(running),source);
  stop();
  checkImages();
}
function rehearse() {
  prior = JSON.parse(fs.readFileSync('scripts/previous-release.json','utf8'));
  check(prior.image === 'ghcr.io/mcflykid/next-portail' && prior.version === '0.1.0' &&
    digest(prior.digest) && /^[0-9a-f]{40}$/.test(prior.revision));
  candidate = image(process.argv[2]);
  check(candidate.id === process.argv[3]);
  previous = image(prior.image+'@'+prior.digest,prior);
  check(candidate.id !== previous.id);
  root = fs.realpathSync(fs.mkdtempSync(join(tmpdir(),'next-reprise-')));
  phase = 'Compose générique';
  const compose = fs.readFileSync('compose.yaml','utf8');
  const example = fs.readFileSync('.env.example','utf8');
  render(stack('generic',compose,example));

  phase = 'installation 0.1.0';
  const settings = {TZ:'UTC',PORTAL_MODULES:'clock,plex',NEXT_LINK_PLEX:'https://example.invalid/films/',
    NEXT_REFRESH_PLEX:'32'};
  const before = Object.entries(settings).map(([k,v])=>k+'='+v).join('\n')+'\n';
  const oldCompose = JSON.stringify({services:{'next-portail':{image:previous.ref,command:['--network'],
    user:'1000:1000',read_only:true,cap_drop:['ALL'],security_opt:['no-new-privileges:true'],
    tmpfs:['/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777'],volumes:['state:/out'],
    environment:Object.fromEntries(Object.keys(settings).map(k=>[k,'$'+'{'+k+'}']))}},volumes:{state:{}}});
  const oldDir = stack('old',oldCompose,before);
  const oldData = volume();
  start(previous,oldData,oldDir);
  const old = backup('backup-old',previous,oldData,oldDir);

  phase = 'migration de la copie';
  const legacy = copy(old.data,'.next-portal-rust cadrans.json');
  files(old.data,legacy,'echo \'{"Livres":[{"title":"legacy-sentinel"}]}\' > /out/nouveautes.json');
  const originals = inventory(legacy).split('\n');
  let updated = example;
  for (const [k,v] of Object.entries(settings)) updated = updated.replace(new RegExp('^'+k+'=.*$','m'),k+'='+v);
  const dir = stack('modern',compose,updated);
  start(candidate,legacy,dir);
  const latest = inventory(legacy).split('\n');
  check(originals.every(line=>latest.includes(line)) &&
    latest.length === originals.length+3);
  const modernData = copy(legacy,'config.yaml portail.sqlite3 .portal.lock');
  const current = backup('backup-modern',candidate,modernData,dir);

  phase = 'refus de sauvegarde sans manifeste ou altérée';
  const original = inspect(current);
  fs.renameSync(current.path,current.path+'.saved');
  requireRejection(()=>inspect(current));
  requireRejection(()=>restore(current,'missing'));
  fs.writeFileSync(current.path,original+'\n',{flag:'wx'});
  requireRejection(()=>restore(current,'corrupted'));
  fs.renameSync(current.path+'.saved',current.path);
  check(!fs.existsSync(join(root,'missing')) && !fs.existsSync(join(root,'corrupted')));

  for (const caddy of [false,true]) {
    phase = 'restauration moderne '+(caddy ? 'avec' : 'sans')+' ancien Caddyfile';
    const restored = restore(current,'restored-'+Number(caddy),caddy);
    start(candidate,restored.data,restored.dir,true);
    const after = snapshot(candidate,restored.data,restored.dir);
    // Le redémarrage avance la date du relevé. Le YAML et la stack restent identiques.
    const config = raw=>JSON.parse(raw).files.split('\n').find(line=>line.endsWith('  ./config.yaml'));
    check(config(after) === config(original) && JSON.stringify(JSON.parse(after).stack) === JSON.stringify(JSON.parse(original).stack));
  }
  phase = 'retour arrière 0.1.0';
  const rollback = restore(old,'rollback');
  start(previous,rollback.data,rollback.dir);
  check(snapshot(previous,oldData,oldDir) === inspect(old));
  check(snapshot(candidate,modernData,dir) === inspect(current));
  checkImages();
}
function cleanup() {
  let failed = false;
  // Si la première inspection a échoué, ne retirer que le conteneur exact du banc.
  if (pending) {
    try {
      const byName = pending === project+'-app';
      const filter = byName ? 'name=^/'+pending+'$' : 'id='+pending;
      const found = docker(['ps','--all','--quiet','--no-trunc','--filter',filter,'--filter','label='+label]);
      if (found) {
        check(/^[0-9a-f]{64}$/.test(found) && (byName || found === pending));
        docker(['rm','-f','-v',found]);
      }
    } catch { failed = true; }
  }
  try { stop(); } catch { failed = true; }
  for (const name of volumes) {
    try { checkVolume(name); docker(['volume','rm',name]); } catch { failed = true; }
  }
  if (root) fs.rmSync(root,{recursive:true});
  check(!failed);
}
// Garder le bloc de nettoyage actif si le terminal interrompt le processus enfant.
for (const signal of ['SIGHUP','SIGINT','SIGTERM']) process.on(signal,()=>{ process.exitCode = 1; });
try {
  rehearse();
} catch {
  console.error('Répétition interrompue, étape « '+phase+' ».');
  process.exitCode = 1;
} finally {
  try { cleanup(); } catch {
    console.error('Nettoyage incomplet des ressources de la répétition.');
    process.exitCode = 1;
  }
}
if (!process.exitCode) console.log(platform+' : migration, deux restaurations et retour arrière vérifiés.');
NODE
