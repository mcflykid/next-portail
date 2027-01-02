// Une seule image native produite par notre Dockerfile. Aucun membre du tar n’est extrait.
import {createHash} from 'node:crypto';
import {closeSync, constants, fstatSync, openSync, readFileSync, readSync, realpathSync} from 'node:fs';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {isDeepStrictEqual as same} from 'node:util';
import * as zlib from 'node:zlib';
import {artworkDigests, noticeDigests, probeNotice} from './distribution.mjs';

const MiB = 1024 * 1024;
const limit = 128 * MiB;
const hash = data => 'sha256:' + createHash('sha256').update(data).digest('hex');
// Caddy 2.11.9 Alpine, index 003a9780… du Dockerfile. Pour chaque enfant Linux,
// SHA-256 de JSON.stringify(rootfs.diff_ids), les cinq couches dans leur ordre.
const caddy = {
  amd64:'sha256:55ce535e4b0561718d38ad4bff42f46bd4b63e98c2b89c3bca44e69872954db0',
  arm64:'sha256:2d18e74b2c4f2226a3784586da90178844da5ceb538970c50374157bba8a9560'
};
// Next Sonde. Base Alpine et copie datée de manière fixe du lecteur SMART,
// de ses bibliothèques et de leurs métadonnées APK. Même calcul que Caddy.
const smart = {
  arm64:'sha256:23cf4b313e834f74aa75669f2323ab709b028095d342be86dfb77fb328e22562',
  amd64:'sha256:3cdbc6907a9a0ae3177bec3bb9f30fab38b73c9c418d22aeb58460dd3818037b'
};
const docker = 'application/vnd.docker.';
const oci = 'application/vnd.oci.image.';
const layers = new Map([
  [oci+'layer.v1.tar',false], [oci+'layer.v1.tar+gzip',true],
  [docker+'image.rootfs.diff.tar',false], [docker+'image.rootfs.diff.tar.gzip',true]
]);
const decoder = new TextDecoder('utf-8',{fatal:true});
class ImageError extends Error { name = 'ImageError'; }
function check(ok, reason='structure inattendue') {
  if (!ok) throw new ImageError(reason);
}

// Seuls les motifs constants du scanner peuvent sortir dans le journal de CI.
export function imageReason(error) {
  if (!(error instanceof ImageError)) return 'archive illisible ou incompatible';
  return (error.layer ? 'couche '+error.layer+' · ' : '') + error.message;
}

function only(object,keys) {
  return object && typeof object === 'object' && !Array.isArray(object) &&
    Object.keys(object).every(key => keys.includes(key));
}

// Les noms seuls sont compilés dans Rust. Refuser les affectations du modèle
// public, sans consulter de fichier de réglages. PORTAL_APPDATA est fixe dans l’image.
const setting = /(?:_API|NEXT_[A-Z0-9_]{1,48}|PORTAL_(?:SETTINGS_(?:USER|PASSWORD|ORIGIN)|(?:AI|PROBE|SMART|SONDE)_[A-Z0-9_]{1,48}|APPDATA_DIR|VERSION|BIND|PORT|MODE|MODULES|MD)|BESZEL_[A-Z0-9_]{1,32}|GLUETUN_CONTAINER|METEO_URL|WEATHER_DAYS)["']?\s*(?:=(?!=)|:(?!:))/i;
const timezone = /\bTZ["']?\s*(?:=(?!=)|:(?!:))/;

// Complément aux contrôles Gitleaks du contexte et de l’historique Git.
// Dans ces deux flux VP8 précis, trois octets compressés épellent TZ=.
// Seule cette occurrence, sur le fichier et l’empreinte attendus, est binaire.
const vp8TZ=new Map([
  ['site/themes/nature/10.webp',29905],
  ['site/themes/nature/27.webp',8551]
]);
function publicBytes(value, name) {
  let text = Buffer.isBuffer(value) ? value.toString('latin1') : value;
  const offset=vp8TZ.get(name);
  if(offset!==undefined && text.startsWith('TZ=',offset) &&
     hash(value)==='sha256:'+artworkDigests[name]) {
    text=text.slice(0,offset)+'\0'+text.slice(offset+3);
  }
  check(!setting.test(text) && !timezone.test(text) &&
    !/private-sentinel|legacy-sentinel|marqueur-prive|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[opusr]_[a-z0-9]{36}|github_pat_[a-z0-9_]{40,}|(?:AKIA|ASIA)[A-Z0-9]{16}|sk-[a-z0-9_-]{20,}|Bearer [a-z0-9_.-]{12,}/i.test(text) &&
    !/(?:^|[^a-z0-9])\/(?:Users|home)\/[a-z0-9._-]+\/|https?:\/\/[^\s/:@]{1,80}:[^\s/@]{1,160}@|(?:api[_-]?key|password|token|secret|plex_api)\s*=\s*(?:['"][a-z0-9._-]{4,}|[a-z0-9_-]{4,}(?![a-z0-9_.-]))/i.test(text),
  'marqueur confidentiel');
}

function json(bytes) {
  check(bytes.length <= MiB, 'métadonnées trop grandes');
  const text = decoder.decode(bytes);
  const result = JSON.parse(text);
  // JSON.parse seul masque le premier membre en cas de clé répétée.
  const objects = [];
  for (const {0:token,index} of text.matchAll(/"(?:\\.|[^"\\])*"|[{}]/g)) {
    if (token === '{') objects.push(new Set());
    else if (token === '}') objects.pop();
    else {
      const value = JSON.parse(token);
      const key = /^\s*:/.test(text.slice(index + token.length));
      publicBytes(key ? value + ':' : value);
      if (key) {
        const keys = objects.at(-1);
        check(!keys.has(value), 'clé JSON répétée');
        check(!/(?:^|[_.-])(?:secret|token|password|api[_-]?key|authorization)$/i.test(value),
          'clé confidentielle dans les métadonnées');
        keys.add(value);
      }
    }
  }
  return result;
}

function octal(h, start, end) {
  const field = h.toString('latin1',start,end);
  check(/^ *[0-7]+[\0 ]*$/.test(field), 'champ tar invalide');
  return parseInt(field,8);
}

// Les membres d’export et du projet tiennent tous en USTAR court. Les extensions,
// liens, doublons et octets cachés après une fin ou dans le bourrage sont refusés.
function tar(bytes) {
  const entries = new Map();
  check(bytes.length % 512 === 0, 'archive tronquée');
  let at = 0;
  while (at + 512 <= bytes.length && bytes[at] !== 0) {
    const h = bytes.subarray(at,at+512);
    const sum = h.reduce((n,b,i) => n + (i>=148 && i<156 ? 32 : b),0);
    check(sum === octal(h,148,156) && h.toString('latin1',257,265) === 'ustar\0'+'00',
      'en-tête tar invalide');
    const directory = h[156] === 53;
    check(directory || h[156] === 48 || h[156] === 0, 'type tar interdit');
    check(!h.subarray(157,257).some(Boolean) && !h.subarray(345).some(Boolean) &&
      /^(?:root)?\0*$/.test(h.toString('latin1',265,297)) &&
      /^(?:root)?\0*$/.test(h.toString('latin1',297,329)) &&
      /^[0\0 ]*$/.test(h.toString('latin1',329,345)), 'métadonnées tar interdites');
    let name = h.toString('latin1',0,100).replace(/\0+$/,'').replace(/^\.\//,'');
    if (directory) name = name.replace(/\/$/,'');
    check(/^[A-Za-z0-9._/-]+$/.test(name) && name.split('/').every(s => s && s!=='.' && s!=='..') &&
      !entries.has(name) && entries.size < 1024, 'chemin tar interdit ou répété');
    const mode = octal(h,100,108), uid = octal(h,108,116), gid = octal(h,116,124);
    const size = octal(h,124,136);
    octal(h,136,148);
    at += 512;
    const end = at + Math.ceil(size/512)*512;
    check((!directory || !size) && end <= bytes.length &&
      !bytes.subarray(at+size,end).some(Boolean), 'taille ou bourrage tar incorrect');
    entries.set(name,{directory, mode, uid, gid, data:bytes.subarray(at,at+size)});
    at = end;
  }
  check(bytes.length - at >= 1024 && !bytes.subarray(at).some(Boolean), 'fin tar incorrecte');
  return entries;
}

function unpack(data, compressed, budget) {
  check(data.length && budget > 0, 'taille de couche invalide');
  if (!compressed) {
    check(data.length <= budget, 'couches trop grandes');
    return data;
  }
  check(data.length >= 18 && data.readUInt32BE(0) === 0x1f8b0800, 'compression inconnue');
  // gunzip seul accepte plusieurs flux, y compris un premier membre vide. Exiger
  // exactement un flux deflate, sa longueur et son CRC, même avant Node 20.15.
  const raw = data.subarray(10,-8);
  const {buffer,engine} = zlib.inflateRawSync(raw,{maxOutputLength:budget,info:true});
  check(engine.bytesWritten === raw.length && buffer.length === data.readUInt32LE(data.length-4),
    'flux gzip ambigu');
  if (zlib.crc32) check(zlib.crc32(buffer) === data.readUInt32LE(data.length-8), 'CRC gzip invalide');
  else zlib.gunzipSync(data,{maxOutputLength:budget});
  return buffer;
}

function descriptorPath(ref) {
  check(/^sha256:[a-f0-9]{64}$/.test(ref.digest) && Number.isSafeInteger(ref.size) &&
    only(ref,['mediaType','size','digest','platform','annotations']), 'descripteur OCI invalide');
  return 'blobs/sha256/' + ref.digest.slice(7);
}

function single(items) {
  check(Array.isArray(items) && items.length === 1, 'une seule image native attendue');
  return items[0];
}

function compatible(arch,variant) {
  return variant === undefined || variant === (arch === 'arm64' ? 'v8' : 'v1');
}

function configuration(config,count,probe) {
  const {architecture,os,rootfs,history,config:run} = config;
  check(only(config,['architecture','os','variant','config','created','rootfs','history']) &&
    os === 'linux' && ['arm64','amd64'].includes(architecture) && compatible(architecture,config.variant),
    'plateforme ou métadonnées inattendues');
  check(only(rootfs,['type','diff_ids']) && rootfs.type === 'layers' &&
    Array.isArray(rootfs.diff_ids) && rootfs.diff_ids.length === count &&
    Array.isArray(history) && history.every(h => only(h,['created','created_by','comment','empty_layer']) &&
      typeof h.created_by === 'string' && (h.empty_layer === undefined || typeof h.empty_layer === 'boolean')) &&
    history.filter(h => !h.empty_layer).length === count, 'historique ou inventaire incorrect');
  if (probe) {
    check(only(run,['User','Entrypoint','Env','Labels','WorkingDir','Healthcheck']) &&
      same(run.Healthcheck,{Test:['CMD','/usr/local/bin/next-sonde','--health'],
        Interval:15e9,Timeout:2e9,StartPeriod:20e9,Retries:3}) &&
      run.User==='1000:1000' && same(run.Entrypoint,['/usr/local/bin/next-sonde']) && run.WorkingDir==='/' &&
      same(run.Env,['PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin']),
      'configuration de lancement de la sonde inattendue');
  } else check(only(run,['User','Entrypoint','Cmd','Env','Labels','WorkingDir','Healthcheck','ExposedPorts','ArgsEscaped']) &&
    run.User === '1000:1000' && same(run.Entrypoint,['/usr/local/bin/portal-start']) &&
    same(run.Cmd,['--network']) && run.WorkingDir === '/srv' &&
    same(run.Healthcheck,{Test:['CMD','/usr/local/bin/portal-start','--health'],
      Interval:15e9, Timeout:6e9, StartPeriod:20e9, Retries:3}) &&
    same(run.ExposedPorts,{'2019/tcp':{},'443/tcp':{},'443/udp':{},'80/tcp':{},'8080/tcp':{}}) &&
    same(run.Env,['PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin',
      'CADDY_VERSION=v2.11.9','XDG_CONFIG_HOME=/config','XDG_DATA_HOME=/data','PORTAL_APPDATA=/appdata']),
  'configuration de lancement inattendue');
  const prefix = 'org.opencontainers.image.';
  const labels = {
    title:probe?'Next Sonde':'Next Portail', licenses:'Apache-2.0', source:'https://github.com/mcflykid/next-portail',
    description:'a powerful, enterprise-ready, open source web server with automatic HTTPS written in Go',
    documentation:'https://caddyserver.com/docs', url:'https://caddyserver.com', vendor:'Light Code Labs'
  };
  for (const [key,value] of Object.entries(run.Labels)) {
    const name = key.slice(prefix.length);
    check(key.startsWith(prefix) && typeof value === 'string' &&
      ((value === labels[name] && (!probe || ['title','licenses','source'].includes(name))) ||
        (name === 'revision' && /^[a-f0-9]{40}$/.test(value)) ||
        (name === 'version' && /^v?\d+\.\d+\.\d+$/.test(value))), 'label inattendu');
  }
  check(['title','licenses','source'].every(k => run.Labels[prefix+k] === labels[k]), 'label requis absent');
  return architecture;
}

// Les anciens exports Docker nomment les répertoires par un identifiant historique,
// distinct du hash décompressé. Le contrôle d’intégrité repose sur rootfs.diff_ids.
function classic(files, take, names) {
  check(/^[a-f0-9]{64}\.json$/.test(names.Config), 'nom de configuration Docker invalide');
  let parent;
  for (const name of names.Layers) {
    check(/^[a-f0-9]{64}\/layer\.tar$/.test(name), 'nom de couche Docker invalide');
    const id = name.split('/')[0];
    if (files.get(id)?.directory) files.delete(id);
    if (files.has(id+'/json') || files.has(id+'/VERSION')) {
      const meta = json(take(id+'/json'));
      check(meta.id === id && (meta.parent || undefined) === parent &&
        take(id+'/VERSION').equals(Buffer.from('1.0')), 'métadonnées Docker contradictoires');
    }
    parent = id;
  }
  if (files.has('repositories')) {
    const tags = [];
    for (const [repo,refs] of Object.entries(json(take('repositories')))) {
      for (const [tag,id] of Object.entries(refs)) {
        check(id === parent, 'référence Docker contradictoire');
        tags.push(repo+':'+tag);
      }
    }
    check(same(tags.sort(),[...names.RepoTags].sort()), 'étiquettes Docker contradictoires');
  }
}

// Moby 28 (image/tarexport/save.go) ajoute à l’export OCI les fiches v1
// destinées aux vieux clients. Chaque fiche doit décrire exactement sa couche.
function legacyRecords(files,take,names,config,manifest) {
  const ids = config.rootfs.diff_ids;
  const tag = single(names.RepoTags);
  const split = tag.lastIndexOf(':');
  check(split > 0 && split < tag.length-1 &&
    same(json(take('repositories')),{[tag.slice(0,split)]:{[tag.slice(split+1)]:ids.at(-1).slice(7)}}),
    'références historiques contradictoires');
  check(files.size === ids.length && same(Object.keys(names.LayerSources).sort(),[...ids].sort()) &&
    ids.every((id,i)=>manifest.layers[i].digest === id && same(names.LayerSources[id],manifest.layers[i])),
  'sources historiques incomplètes ou contradictoires');
  const records = new Map();
  for (const path of files.keys()) {
    const bytes = take(path);
    check(path === 'blobs/sha256/'+hash(bytes).slice(7), 'empreinte de fiche historique incorrecte');
    const record = json(bytes);
    check(!records.has(record.parent), 'filiation historique ambiguë');
    records.set(record.parent,record);
  }
  const empty = {Hostname:'',Domainname:'',User:'',AttachStdin:false,AttachStdout:false,AttachStderr:false,
    Tty:false,OpenStdin:false,StdinOnce:false,Env:null,Cmd:null,Image:'',Volumes:null,WorkingDir:'',
    Entrypoint:null,OnBuild:null,Labels:null};
  let parent, chain;
  for (const [i,diff] of ids.entries()) {
    const record = records.get(parent);
    records.delete(parent);
    const last = i === ids.length-1;
    check(record && record.os === 'linux' && same(record.container_config,empty) &&
      only(record,['id','parent','created','container_config','os',...(last ? ['config','architecture','variant'] : [])]),
    'fiche historique invalide');
    if (last) {
      check(record.created === config.created && record.architecture === config.architecture &&
        record.variant === config.variant && same(record.config,{...empty,...config.config}),
      'configuration historique contradictoire');
    } else {
      check(/^\d{4}-\d\d-\d\dT\d\d:\d\d:00(?:Z|[+-]\d\d:\d\d)$/.test(record.created) &&
        Date.parse(record.created) === 0, 'date historique inattendue');
    }
    // v1.CreateID sérialise les clés de tête triées. Le système est ajouté
    // après le calcul de l’identifiant des couches intermédiaires.
    chain = chain ? hash(chain+' '+diff) : diff;
    const key = {architecture:record.architecture,config:record.config,container_config:record.container_config,
      created:record.created,layer_id:chain,os:last ? record.os : undefined,
      parent:parent && 'sha256:'+parent,variant:record.variant};
    check(record.id === hash(JSON.stringify(key)).slice(7), 'identifiant historique incorrect');
    parent = record.id;
  }
  check(!records.size, 'fiche historique non reliée');
}

function inventory(files,probe) {
  const count = probe ? 4 : 11;
  function take(name,ref) {
    const entry = files.get(name);
    check(entry && !entry.directory, 'membre manquant ou référencé plusieurs fois');
    files.delete(name);
    const {data} = entry;
    if (ref) check(name === descriptorPath(ref) && data.length === ref.size &&
      hash(data) === ref.digest, 'taille ou empreinte OCI incorrecte');
    return data;
  }
  const names = files.has('manifest.json') ? single(json(take('manifest.json'))) : undefined;
  if (names !== undefined) {
    check(only(names,['RepoTags','Config','Layers','LayerSources']) && Array.isArray(names.Layers) &&
      names.Layers.length === count && (!names.RepoTags || Array.isArray(names.RepoTags)),
    'inventaire Docker invalide');
  }
  let ref, manifest;
  if (files.has('index.json')) {
    const index = json(take('index.json'));
    check(only(index,['schemaVersion','mediaType','manifests']) && index.schemaVersion === 2 &&
      (index.mediaType === undefined || index.mediaType === oci+'index.v1+json') &&
      same(json(take('oci-layout')),{imageLayoutVersion:'1.0.0'}), 'index OCI invalide');
    for (const dir of ['blobs','blobs/sha256']) if (files.get(dir)?.directory) files.delete(dir);
    ref = single(index.manifests);
    const annotations = ref.annotations ?? {};
    const tag = annotations['org.opencontainers.image.ref.name'];
    const repository = annotations['io.containerd.image.name'];
    check(only(annotations,['org.opencontainers.image.ref.name','config.digest','io.containerd.image.name']) &&
      (!names?.RepoTags?.length || names.RepoTags.some(t => (!tag || t.endsWith(':'+tag)) &&
        (!repository || repository === t || repository === 'docker.io/library/'+t))),
    'annotations OCI inattendues');
    manifest = json(take(descriptorPath(ref),ref));
    check([oci+'manifest.v1+json',docker+'distribution.manifest.v2+json'].includes(ref.mediaType) &&
      only(manifest,['schemaVersion','mediaType','config','layers']) &&
      manifest.schemaVersion === 2 && manifest.mediaType === ref.mediaType &&
      [oci+'config.v1+json',docker+'container.image.v1+json'].includes(manifest.config.mediaType) &&
      Array.isArray(manifest.layers) && manifest.layers.length === count &&
      [manifest.config,...manifest.layers].every(desc => only(desc,['mediaType','size','digest'])) &&
      manifest.layers.every(layer => layers.has(layer.mediaType)), 'manifeste OCI invalide');
    if (names) check(names.Config === descriptorPath(manifest.config) &&
      same(names.Layers,manifest.layers.map(descriptorPath)), 'inventaires Docker et OCI contradictoires');
  } else {
    check(names, 'manifeste manquant');
    classic(files,take,names);
  }
  const configBytes = take(names?.Config ?? descriptorPath(manifest.config),manifest?.config);
  const digest = hash(configBytes);
  if (!manifest) check(names.Config === digest.slice(7)+'.json', 'empreinte Docker incorrecte');
  const config = json(configBytes);
  const arch = configuration(config,count,probe);
  const annotation = ref?.annotations?.['config.digest'];
  check((annotation === undefined || digest === annotation) && (ref?.platform === undefined ||
    (only(ref.platform,['os','architecture','variant']) && ref.platform.os === 'linux' &&
      ref.platform.architecture === arch && compatible(arch,ref.platform.variant))), 'descripteur contradictoire');
  const ids = config.rootfs.diff_ids;
  const paths = names?.Layers ?? manifest.layers.map(descriptorPath);
  const saved = paths.map((path,i) => {
    const layer = manifest?.layers[i];
    const data = take(path,layer);
    return {data, compressed:layer ? layers.get(layer.mediaType) : false};
  });
  for (const [id,source] of Object.entries(names?.LayerSources ?? {})) {
    const i = ids.indexOf(id);
    check(i >= 0 && paths[i] === descriptorPath(source) && source.size === saved[i].data.length &&
      source.mediaType === manifest.layers[i].mediaType, 'source de couche incohérente');
  }
  const legacyExport = Boolean(manifest && files.has('repositories'));
  if (legacyExport) legacyRecords(files,take,names,config,manifest);
  check(files.size === 0, 'membre hors inventaire');
  return {arch,ids,digest,saved,ref,legacyExport,labels:config.config.Labels};
}

function source(path) {
  const file = fileURLToPath(new URL('../' + path, import.meta.url));
  check(realpathSync(file) === file, 'lien dans les sources');
  return readFileSync(file);
}

function project(probe) {
  const site = new Map(), licenses = new Map();
  if(probe){
    for(const path of ['LICENSE','licenses/cargo.txt','licenses/rust/rust-runtime.txt',
      'licenses/alpine-3.24.4-NOTICE.txt',probeNotice.path]){
      licenses.set('usr/share/licenses/next-sonde/'+path.split('/').at(-1),{path});
    }
    return [new Map([
      ['usr/local/bin/next-sonde',{mode:0o555}],
      ['run/next-probe',{directory:true,mode:0o700,owner:1000}]
    ]),licenses];
  }
  for (const rule of source('.dockerignore').toString().split(/\r?\n/)) {
    if (!rule.startsWith('!site/')) continue;
    const name = rule.slice(1);
    const artwork = Object.hasOwn(artworkDigests,name);
    check((artwork || /^site\/(?:(?:icons|portal|modules\/[a-z0-9-]+)\/)?[a-z0-9_-]+\.(?:js|css|html|json|svg|png)$/.test(name)) &&
      !site.has(name), 'règle du site invalide');
    if (artwork) check(hash(source(name)) === 'sha256:' + artworkDigests[name], 'illustration ou manifeste modifié');
    site.set(name,{path:name,owner:1000});
  }
  check(Object.keys(artworkDigests).every(path => site.has(path)), 'illustration ou manifeste absent');
  check(site.has('site/index.html'), 'inventaire du site absent');
  for (const path of ['LICENSE','ICONS.md','THIRD_PARTY.md','licenses/cargo.txt',...Object.keys(noticeDigests)]) {
    licenses.set('usr/share/licenses/next-portail/' + path.split('/').at(-1),{path});
  }
  const privateDir = {directory:true,mode:0o700,owner:1000};
  return [
    new Map([['usr/local/bin/next-portal',{mode:0o555}]]),
    new Map([['appdata',privateDir],['out',privateDir]]),
    new Map([['usr/local/bin/portal-start',{path:'portal-start',mode:0o555}]]),
    new Map([['etc/caddy/Caddyfile',{path:'Caddyfile',mode:0o444}]]),
    site, licenses
  ];
}

function projectLayer(bytes, expected, arch) {
  const paths = [...expected.keys()];
  for (const [name,{directory,mode,uid,gid,data}] of tar(bytes)) {
    check(!(mode & 0o7022), 'droits excessifs');
    if (directory && paths.some(path => path.startsWith(name+'/'))) {
      check(uid === (paths[0].startsWith('site/') ? 1000 : 0) && gid === uid && mode === 0o755,
        'propriétaire ou droits de répertoire inattendus');
      continue;
    }
    const rule = expected.get(name);
    check(rule && directory === Boolean(rule.directory), 'fichier interdit dans une couche');
    check(uid === (rule.owner ?? 0) && gid === uid && mode === (rule.mode ?? 0o644),
      'propriétaire ou droits inattendus');
    expected.delete(name);
    if (directory) continue;
    publicBytes(data,name);
    if (rule.path) check(data.equals(source(rule.path)), 'ressource différente de la révision');
    else check(data.length >= 64 && data.toString('latin1',0,7) === '\x7fELF\x02\x01\x01' &&
      data.readUInt16LE(18) === (arch === 'amd64' ? 62 : 183), 'binaire non natif');
  }
  check(!expected.size, 'inventaire de couche incomplet');
}

// Seuls les tests unitaires fournissent une base synthétique. La commande utilise
// toujours les deux empreintes Caddy indépendantes des métadonnées de l’archive.
export function scanImage(bytes, trusted, probe=false) {
  let layerNumber;
  try {
    check(bytes.length <= limit, 'archive trop grande');
    const {arch,ids,digest,saved,ref,legacyExport,labels} = inventory(tar(bytes),probe);
    const fixed = probe ? 2 : 5;
    const roots = trusted ?? (probe ? smart : caddy);
    check(hash(JSON.stringify(ids.slice(0,fixed))) === roots[arch],
      probe ? 'base de la sonde différente' : 'base Caddy différente');
    const expected = project(probe);
    let budget = limit;
    for (const [i,{data,compressed}] of saved.entries()) {
      layerNumber = i+1;
      const layer = unpack(data,compressed,budget);
      budget -= layer.length;
      check(hash(layer) === ids[i], 'empreinte de couche décompressée incorrecte');
      // Les premières couches sont intégralement épinglées, liens et attributs
      // compris. Vérifier chaque ajout séparément, sans appliquer les suppressions.
      if (i >= fixed) projectLayer(layer,expected[i-fixed],arch);
    }
    return {arch,layers:saved.length,ids,config:digest,manifest:ref,legacyExport,labels};
  } catch (error) {
    const failure = error instanceof ImageError ? error : new ImageError('archive illisible ou incompatible');
    failure.layer = layerNumber;
    throw failure;
  }
}

export function readArchive(path) {
  const fd = openSync(path,constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const stat = fstatSync(fd);
    check(stat.isFile() && stat.size <= limit, 'archive absente ou trop grande');
    const bytes = Buffer.alloc(stat.size);
    let offset = 0;
    while (offset < stat.size) {
      const count = readSync(fd,bytes,offset,stat.size-offset);
      check(count, 'archive tronquée');
      offset += count;
    }
    check(fstatSync(fd).size === stat.size, 'archive modifiée');
    return bytes;
  } finally {
    closeSync(fd);
  }
}

if (import.meta.main ?? (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href)) {
  try {
    check(process.argv.length === 3, 'une archive docker image save attendue');
    const image = scanImage(readArchive(process.argv[2]));
    console.log('Image linux/'+image.arch+' vérifiée,',image.layers,'couches, configuration',image.config);
  } catch (error) {
    console.error('Image refusée,',imageReason(error));
    process.exitCode = 1;
  }
}
