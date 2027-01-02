import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {gzipSync} from 'node:zlib';
import {imageReason,scanImage} from '../scripts/image-scan.mjs';

const hash = data => 'sha256:' + createHash('sha256').update(data).digest('hex');
const json = data => Buffer.from(JSON.stringify(data));
const read = file => readFileSync(new URL('../' + file, import.meta.url));
const marker = 'private-sentinel-test';
const file = (name, data, mode=0o644, owner=0, type='0') => ({name, data, mode, owner, type});
const dir = name => file(name + '/', Buffer.alloc(0), 0o700, 1000, '5');

// USTAR minimal en mémoire. Aucun fichier ni lien de l’archive n’est créé sur disque.
function tar(entries) {
  const blocks = [];
  for (const {name, data, mode, owner, type} of entries) {
    const header = Buffer.alloc(512);
    const octal = (at, n, width=7) => header.write(n.toString(8).padStart(width,'0'), at);
    header.write(name);
    octal(100, mode);
    octal(108, owner);
    octal(116, owner);
    octal(124, data.length, 11);
    octal(136, 0, 11);
    header.fill(32, 148, 156);
    header.write(type, 156);
    header.write('ustar\x0000', 257);
    octal(148, header.reduce((sum,n) => sum + n, 0), 6);
    header[154] = 0;
    blocks.push(header, data, Buffer.alloc((512 - data.length % 512) % 512));
  }
  return Buffer.concat([...blocks, Buffer.alloc(1024)]);
}

const base = Array.from({length:5}, (_,i) => tar([file('etc/base-' + i, json(i))]));
const trusted = hash(json(base.map(hash)));
const site = read('.dockerignore').toString().split(/\r?\n/).filter(s => s.startsWith('!site/'))
  .map(s => file(s.slice(1), read(s.slice(1)), 0o644, 1000));
const licenses = ['LICENSE','ICONS.md','THIRD_PARTY.md','licenses/cargo.txt',
  'licenses/alpine-3.24.4-NOTICE.txt','licenses/caddy-go.txt','licenses/rust/rust-runtime.txt']
  .map(path => file('usr/share/licenses/next-portail/' + path.split('/').at(-1), read(path)));
const oci = 'application/vnd.oci.image.';
const media = 'application/vnd.docker.';
const blob = digest => 'blobs/sha256/' + digest.slice(7);
const descriptor = (mediaType, data) => ({mediaType, size:data.length, digest:hash(data)});

// Docker 28 avec overlay2 exporte un manifeste OCI et une fiche v1 par couche.
function docker28(files,config,compat,manifest,edit) {
  const blank = {Hostname:'',Domainname:'',User:'',AttachStdin:false,AttachStdout:false,AttachStderr:false,
    Tty:false,OpenStdin:false,StdinOnce:false,Env:null,Cmd:null,Image:'',Volumes:null,WorkingDir:'',
    Entrypoint:null,OnBuild:null,Labels:null};
  const ids = config.rootfs.diff_ids;
  compat.LayerSources = Object.fromEntries(ids.map((id,i)=>[id,manifest.layers[i]]));
  const refs = {'next-portail':{test:ids.at(-1).slice(7)}};
  edit.refs?.(refs);
  files.push(file('repositories',json(refs)));
  let chain, parent;
  for (const [i,diff] of ids.entries()) {
    chain = chain ? hash(chain+' '+diff) : diff;
    const last = i === ids.length-1;
    const legacy = {architecture:last ? config.architecture : undefined,
      config:last ? {...blank,...config.config} : undefined,container_config:{...blank},
      created:last ? config.created : '1970-01-01T00:00:00Z',layer_id:chain,
      os:last ? 'linux' : undefined,parent};
    const id = hash(json(legacy));
    const record = {...legacy,os:'linux',id:id.slice(7),parent:parent?.slice(7)};
    delete record.layer_id;
    edit.record?.(record,i);
    const bytes = json(record);
    files.push(file(blob(hash(bytes)),bytes));
    parent = id;
  }
}

function fixture(edit={}, format='containerd') {
  const classic = format === 'classic';
  const native = format === 'oci' || format === 'docker28';
  const binary = Buffer.alloc(64);
  binary.write('\x7fELF\x02\x01\x01');
  binary.writeUInt16LE(native ? 62 : 183, 18);
  const project = edit.probe ? [
    [file('usr/local/bin/next-sonde',binary,0o555),dir('run/next-probe')],
    ['LICENSE','licenses/cargo.txt','licenses/rust/rust-runtime.txt','licenses/alpine-3.24.4-NOTICE.txt',
      'licenses/alpine-3.24.4-sonde-NOTICE.txt'].map(path=>file(
        'usr/share/licenses/next-sonde/'+path.split('/').at(-1),read(path)))
  ] : [
    [file('usr/local/bin/next-portal', binary, 0o555)],
    [dir('appdata'), dir('out')],
    [file('usr/local/bin/portal-start', read('portal-start'), 0o555)],
    [file('etc/caddy/Caddyfile', read('Caddyfile'), 0o444)],
    structuredClone(site), structuredClone(licenses)
  ];
  edit.files?.(project);
  const layers = [...(edit.probe?base.slice(0,2):base),...project.map(tar)];
  edit.layers?.(layers);
  const config = {
    os:'linux', architecture:native ? 'amd64' : 'arm64',
    rootfs:{type:'layers', diff_ids:layers.map(hash)},
    history:layers.map(() => ({created_by:'COPY public'})),
    config:{
      User:'1000:1000', Entrypoint:['/usr/local/bin/portal-start'], Cmd:['--network'],
      // docker image save exprime les trois durées du HEALTHCHECK en nanosecondes.
      Healthcheck:{Test:['CMD','/usr/local/bin/portal-start','--health'],
        Interval:15_000_000_000, Timeout:6_000_000_000, StartPeriod:20_000_000_000, Retries:3},
      WorkingDir:'/srv',
      ExposedPorts:{'2019/tcp':{},'443/tcp':{},'443/udp':{},'80/tcp':{},'8080/tcp':{}},
      Env:['PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin',
        'CADDY_VERSION=v2.11.9','XDG_CONFIG_HOME=/config','XDG_DATA_HOME=/data','PORTAL_APPDATA=/appdata'],
      Labels:{'org.opencontainers.image.title':'Next Portail',
        'org.opencontainers.image.licenses':'Apache-2.0',
        'org.opencontainers.image.source':'https://github.com/mcflykid/next-portail'}
    }
  };
  if(edit.probe){
    const {User,Env,Labels}=config.config;
    Labels['org.opencontainers.image.title']='Next Sonde';
    config.config={User,Env:Env.slice(0,1),Labels,WorkingDir:'/',Entrypoint:['/usr/local/bin/next-sonde'],
      Healthcheck:{Test:['CMD','/usr/local/bin/next-sonde','--health'],
        Interval:15e9,Timeout:2e9,StartPeriod:20e9,Retries:3}};
  }
  if (format==='docker28') config.created='2027-01-01T00:00:00Z';
  edit.config?.(config);
  const bytes = edit.json?.(json(config)) ?? json(config);
  const saved = layers.map(layer => classic || native ? layer : gzipSync(layer));
  edit.saved?.(saved);
  const manifest = {
    schemaVersion:2, mediaType:native ? oci + 'manifest.v1+json' : media + 'distribution.manifest.v2+json',
    config:descriptor(native ? oci + 'config.v1+json' : media + 'container.image.v1+json', bytes),
    layers:saved.map(data => descriptor(native ? oci + 'layer.v1.tar' : media + 'image.rootfs.diff.tar.gzip', data))
  };
  const compat = {
    Config:classic ? hash(bytes).slice(7) + '.json' : blob(hash(bytes)), RepoTags:['next-portail:test'],
    Layers:saved.map((data,i) => classic ? hash('layer-' + i).slice(7) + '/layer.tar' : blob(hash(data)))
  };
  const files = [file(compat.Config, bytes), ...saved.map((data,i) => file(compat.Layers[i],data))];
  if (classic) {
    let parent;
    for (const path of compat.Layers) {
      const id = path.split('/')[0];
      files.push(file(id + '/json', json({id,parent})), file(id + '/VERSION', Buffer.from('1.0')));
      parent = id;
    }
    files.push(file('repositories', json({'next-portail':{test:parent}})));
  } else {
    edit.manifest?.(manifest);
    const ref = descriptor(manifest.mediaType,json(manifest));
    ref.annotations = {'config.digest':hash(bytes)};
    if (format==='docker28') {
      ref.annotations = {'org.opencontainers.image.ref.name':'test','io.containerd.image.name':'docker.io/library/next-portail:test'};
      docker28(files,config,compat,manifest,edit);
    }
    const index = {schemaVersion:2, mediaType:oci+'index.v1+json', manifests:[ref]};
    files.push(file(blob(ref.digest),json(manifest)));
    edit.index?.(index);
    files.push(file('index.json',json(index)), file('oci-layout',json({imageLayoutVersion:'1.0.0'})));
  }
  edit.compat?.(compat);
  if (format!=='oci') files.push(file('manifest.json',json([compat])));
  edit.outer?.(files);
  return tar(files);
}

test('Sonde • profil explicite, quatre couches, droits et notices sur les trois exports',()=>{
  const two=hash(json(base.slice(0,2).map(hash)));
  const roots={amd64:two,arm64:two};
  for(const format of ['docker28','containerd','classic']){
    const image=fixture({probe:true},format);
    assert.equal(scanImage(image,roots,true).layers,4);
    assert.throws(()=>scanImage(image,roots));
    assert.throws(()=>scanImage(image,undefined,true));
    assert.throws(()=>scanImage(fixture({},format),{amd64:trusted,arm64:trusted},true));
  }
  for(const edit of [
    {config:c=>c.config.ExposedPorts={'9625/tcp':{}}},
    {config:c=>{delete c.config.Healthcheck;}},
    {config:c=>c.config.Healthcheck.Test=['CMD','true']},
    {config:c=>c.config.Healthcheck.Timeout=9e9},
    {files:rows=>rows[0].pop()},
    {files:rows=>rows[0][1].owner=0},
    {files:rows=>rows[0][1].mode=0o755},
    {files:rows=>rows[0].push(file('run/next-probe/key',Buffer.from(marker),0o600,1000))},
    {config:c=>c.config.Env.push('EXTRA=1')},
    {config:c=>c.config.User='root'},
    {config:c=>c.config.Entrypoint=['/bin/sh']},
    {config:c=>c.config.Labels['org.opencontainers.image.title']='Next Portail'},
    {layers:rows=>{rows[1]=tar([file('etc/alt',json(8))]);}},
    {files:rows=>rows[0].push(file('usr/sbin/smartd',json(1)))},
    {files:rows=>rows[1].pop()},
    {files:rows=>rows[1].unshift(file('usr/share/licenses/next-sonde/',Buffer.alloc(0),0o444,0,'5'))}
  ])assert.throws(()=>scanImage(fixture({probe:true,...edit}),roots,true));
});

test('Docker 28 · le site exige des répertoires traversables et signale la couche sans divulguer de chemin',()=>{
  const sample = mode => fixture({files:p=>{
    p[4].unshift(file('site/',Buffer.alloc(0),0o755,1000,'5'),
      file('site/modules/',Buffer.alloc(0),mode,1000,'5'));
  }},'docker28');
  assert.equal(scanImage(sample(0o755),{amd64:trusted}).layers,11);
  assert.throws(()=>scanImage(sample(0o644),{amd64:trusted}),error=>{
    assert.equal(imageReason(error),'couche 10 · propriétaire ou droits de répertoire inattendus');
    return true;
  });
  const fake = Object.assign(new Error(marker),{name:'ImageError',layer:10});
  assert.equal(imageReason(fake),'archive illisible ou incompatible');
});

test('Docker 28 · les onze fiches v1 et les étiquettes recoupent les couches OCI',()=>{
  const scan = scanImage(fixture({},'docker28'),{amd64:trusted});
  assert.equal(scan.legacyExport,true);
  assert.equal(scan.layers,11);
  assert.notEqual(scan.manifest.digest,scan.config);
});
for (const [name,edit] of [
  ['mauvaise étiquette',{refs:r=>{r['next-portail'].other=r['next-portail'].test;}}],
  ['mauvaise couche terminale',{refs:r=>{r['next-portail'].test='0'.repeat(64);}}],
  ['autre source',{compat:c=>{delete c.LayerSources[Object.keys(c.LayerSources)[0]];}}],
  ['plateforme de source contradictoire',{compat:c=>{
    const [key]=Object.keys(c.LayerSources);
    c.LayerSources[key]={...c.LayerSources[key],platform:{os:'linux',architecture:'arm64'}};
  }}],
  ['annotation de source superflue',{compat:c=>{
    const [key]=Object.keys(c.LayerSources);
    c.LayerSources[key]={...c.LayerSources[key],annotations:{extra:'opaque'}};
  }}],
  ['filiation modifiée',{record:(r,i)=>{if(i===4)r.parent='b'.repeat(64);}}],
  ['empreinte v1 modifiée',{record:(r,i)=>{if(i===10)r.id='c'.repeat(64);}}],
  ['commande ajoutée',{record:(r,i)=>{if(i===1)r.container_config.Cmd=['other'];}}],
  ['identifiant privé',{record:(r,i)=>{if(i===2)r.container_config.Hostname=marker;}}],
  ['surcharge finale',{record:(r,i)=>{if(i===10)r.config.User='0';}}],
  ['fiche manquante',{outer:f=>{f.splice(f.findIndex(x=>x.name==='repositories')+2,1);}}],
  ['fiche hors inventaire',{outer:f=>{const b=json({id:'extra'});f.push(file(blob(hash(b)),b));}}],
  ['fiche renommée',{outer:f=>{f[f.findIndex(x=>x.name==='repositories')+2].name=blob(hash('autre'));}}],
]) {
  test('Docker 28 · refuse '+name,()=>{
    assert.throws(()=>scanImage(fixture(edit,'docker28'),{amd64:trusted}),
      error=>error.name==='ImageError' && !error.message.includes(marker));
  });
}

for (const format of ['classic','containerd','oci']) {
  test('inspecte les onze couches et les ressources du contexte, format ' + format, () => {
    const image = fixture({},format);
    const result = scanImage(image, {arm64:trusted, amd64:trusted});
    assert.equal(result.layers, 11);
    assert.equal(result.arch, format === 'oci' ? 'amd64' : 'arm64');
    assert.match(result.config,/^sha256:[0-9a-f]{64}$/);
    if (format === 'classic') assert.equal(result.manifest,undefined);
    else assert.match(result.manifest.digest,/^sha256:[0-9a-f]{64}$/);
    assert.equal(result.labels['org.opencontainers.image.title'],'Next Portail');
    assert.throws(() => scanImage(image), /Caddy/);
  });
}

// Figer les quatre noms indépendamment du scanner. La mutation précède le
// calcul des empreintes de l’archive pour atteindre le contrôle de la couche.
for (const kind of ['bluray','cd','dvd','livre']) {
  const path = 'site/portal/boitier-' + kind + '.webp';
  for (const [reason, message, change] of [
    ['altéré', 'ressource différente de la révision', (files,i) => { files[i].data[32] ^= 1; }],
    ['omis', 'inventaire de couche incomplet', (files,i) => files.splice(i,1)],
    ['hors inventaire', 'fichier interdit dans une couche', (files,i) => {
      files.push({...files[i], name:'site/portal/boitier-' + kind + '-copie.webp'});
    }]
  ]) {
    test('refuse le WebP ' + kind + ' ' + reason + ' dans la couche du site', () => {
      const image = fixture({files:project => {
        const files = project[4];
        const i = files.findIndex(entry => entry.name === path);
        assert.notEqual(i,-1,path);
        change(files,i);
      }});
      assert.throws(() => scanImage(image,{arm64:trusted}), {name:'ImageError',message});
    });
  }
}

function embedded(text) {
  return {files:p => {
    const binary = p[0][0];
    binary.data = Buffer.concat([binary.data, Buffer.from(text)]);
  }};
}

const settings = ['DSM_PASSWORD_API','FREEBOX_TOKEN_API','AIRVPN_DEVICE_API','BESZEL_USERNAME',
  'PORTAL_PROBE_KEY','PORTAL_PROBE_KEY_FILE','PORTAL_SMART_COUNT','PORTAL_SMART_DEVICES','PORTAL_SONDE_IMAGE',
  'PORTAL_AI_DEEPSEEK_KEY','PORTAL_AI_OPENAI_KEY','PORTAL_SETTINGS_USER','PORTAL_SETTINGS_PASSWORD','PORTAL_SETTINGS_ORIGIN','NEXT_NOTIFY_WEBHOOK_URL','NEXT_NOTIFY_SMTP_FROM',
  'NEXT_LINK_PLEX','NEXT_DOCKER_URL','TZ'];

test('accepte les noms de réglages présents dans le binaire sans valeur associée', () => {
  const image = fixture(embedded(settings.join('\0')));
  assert.equal(scanImage(image,{arm64:trusted}).layers,11);
});

test('distingue la chaîne tz: du binaire et le nom de variable TZ', () => {
  assert.equal(scanImage(fixture(embedded('tz:')),{arm64:trusted}).layers,11);
});

for (const name of settings) {
  const assignment = name + '=valeur-fictive';
  for (const [where,edit] of [
    ['l’historique', {config:c => { c.history[1].created_by='RUN export ' + assignment; }}],
    ['le binaire', embedded(assignment)]
  ]) {
    test('refuse une affectation de ' + name + ' dans ' + where, () => {
      assert.throws(() => scanImage(fixture(edit),{arm64:trusted}),
        {name:'ImageError',message:'marqueur confidentiel'});
    });
  }
}

for (const [reason, edit, format] of [
  ['base remplacée avec empreintes recalculées', {layers:l => { l[1] = tar([file('.env',json(marker))]); }}],
  ['clé privée retirée par la couche suivante', {files:p => {
    p[0].push(file('tmp/id_rsa',json(marker)));
    p[1].push(file('tmp/.wh.id_rsa',Buffer.alloc(0)));
  }}],
  ['lien symbolique', {files:p => { p[2][0].type='2'; p[2][0].data=Buffer.alloc(0); }}],
  ['lien dur', {files:p => { p[3][0].type='1'; p[3][0].data=Buffer.alloc(0); }}],
  ['chemin relatif sortant', {files:p => { p[4][0].name='../' + marker; }}],
  ['fichier répété', {files:p => p[4].push(p[4][0])}],
  ['archive cachée après la fin', {layers:l => { l[7]=Buffer.concat([l[7],l[8]]); }}],
  ['fin de couche tronquée', {layers:l => { l[6]=l[6].subarray(0,-512); }}],
  ['contrôle USTAR erroné', {layers:l => { l[5][42]^=1; }}],
  ['mauvais droits sur appdata', {files:p => { p[1][0].mode=0o755; }}],
  ['répertoire système cédé à l’application', {files:p => p[0].push(file('usr/',Buffer.alloc(0),0o755,1000,'5'))}],
  ['inventaire du site incomplet', {files:p => p[4].pop()}],
  ['ressource altérée sans secret', {files:p => { p[4][0].data=json('autre'); }}],
  ['licence manquante', {files:p => p[5].shift()}],
  ['notice Alpine manquante', {files:p => p[5].splice(4,1)}],
  ['mentions de Caddy à la place du recueil Rust', {files:p => { p[5][6].data=p[5][5].data; }}],
  ['mentions de Go tronquées', {files:p => { p[5][5].data=p[5][5].data.subarray(0,-1); }}],
  ['droits des notices hérités du poste local', {files:p => { p[5][4].mode=0o600; }}],
  ['dossier des notices sans droit de traversée', {files:p => {
    p[5].unshift(file('usr/share/licenses/next-portail/',Buffer.alloc(0),0o644,0,'5'));
  }}],
  ['script du site exécutable', {files:p => { p[4][0].mode=0o755; }}],
  ['témoin embarqué dans le binaire', {files:p => p[0][0].data.write(marker,32)}],
  ['jeton factice dans le binaire', {files:p => {
    const exe = p[0][0];
    exe.data=Buffer.concat([exe.data, Buffer.from('ghp_' + 'a'.repeat(36))]);
  }}],
  ['variable supplémentaire', {config:c => c.config.Env.push('PLEX_API=fiction')}],
  ['champ de lancement non autorisé', {config:c => { c.config.Shell=['sh','-c','autre']; }}],
  ['commande de santé remplacée', {config:c => { c.config.Healthcheck.Test=['CMD','true']; }}],
  ['intervalle de santé en secondes', {config:c => { c.config.Healthcheck.Interval=15; }}],
  ['délai de santé au format texte', {config:c => { c.config.Healthcheck.Timeout='6000000000'; }}],
  ['démarrage de la sonde sans délai', {config:c => { delete c.config.Healthcheck.StartPeriod; }}],
  ['nombre d’essais de santé réduit', {config:c => { c.config.Healthcheck.Retries=1; }}],
  ['cadence de démarrage supplémentaire', {config:c => { c.config.Healthcheck.StartInterval=1; }}],
  ['réglage dans un objet du binaire', embedded('{"PORTAL_AI_LOCAL_KEY":"valeur-fictive"}')],
  ['réglage dans les anciennes métadonnées Docker', {outer:f => {
    const file = f.find(e=>e.name.endsWith('/json'));
    file.data=json({...JSON.parse(file.data),FREEBOX_ID_API:'valeur-fictive'});
  }},'classic'],
  ['port supplémentaire', {config:c => { c.config.ExposedPorts['8081/tcp']={}; }}],
  ['auteur dans l’historique', {config:c => { c.history[1].author='autre'; }}],
  ['étiquette publique détournée', {config:c => { c.config.Labels['org.opencontainers.image.vendor']='autre'; }}],
  ['historique de construction', {config:c => { c.history[1].created_by='RUN echo ' + marker; }}],
  ['valeur JSON échappée', {json:b => Buffer.from(b.toString().replace('COPY public','private-\\u0073entinel-test'))}],
  ['champ JSON répété', {json:b => Buffer.from('{"os":"linux",' + b.toString().slice(1))}],
  ['ID décompressé falsifié', {config:c => { c.rootfs.diff_ids[7]=hash('faux'); }}],
  ['flux gzip concaténé', {saved:s => { s[7]=Buffer.concat([gzipSync(''),s[7]]); }}],
  ['CRC gzip corrompu', {saved:s => { s[7][s[7].length-8]^=1; }}],
  ['type de compression mensonger', {manifest:m => { m.layers[3].mediaType=oci+'layer.v1.tar'; }}],
  ['variante de configuration étrangère', {config:c => { c.variant='v1'; }}],
  ['variante de plateforme étrangère', {index:i => {
    i.manifests[0].platform={os:'linux',architecture:'arm64',variant:'v1'};
  }}],
  ['informations de plateforme supplémentaires', {index:i => {
    i.manifests[0].platform={os:'linux',architecture:'arm64',extra:'x'};
  }}],
  ['annotation OCI inconnue', {index:i => { i.manifests[0].annotations.chemin='interne'; }}],
  ['inventaire supplémentaire dans le manifeste OCI', {manifest:m => { m.subject=m.config; }}],
  ['annotation de couche inconnue', {manifest:m => { m.layers[5].annotations={habituel:'non'}; }}],
  ['étiquette Docker et OCI contradictoire', {index:i => {
    i.manifests[0].annotations['org.opencontainers.image.ref.name']='autre';
  }}],
  ['dépôt Docker et OCI contradictoire', {index:i => {
    i.manifests[0].annotations['io.containerd.image.name']='docker.io/library/autre:test';
  }}],
  ['plateforme différente', {index:i => { i.manifests[0].platform={os:'linux',architecture:'amd64'}; }}],
  ['annotation de configuration erronée', {index:i => { i.manifests[0].annotations['config.digest']=hash('faux'); }}],
  ['plusieurs images', {index:i => i.manifests.push(i.manifests[0])}],
  ['taille de couche fausse', {manifest:m => m.layers[3].size++}],
  ['empreinte de couche erronée', {manifest:m => { m.layers[2].digest=hash('faux'); }}],
  ['empreinte de configuration classique absente', {compat:c => { c.Config='absent.json'; }},'classic'],
  ['contenu altéré après calcul du digest', {outer:f => { f[0].data[11]^=1; }}],
  ['ordre Docker et OCI contradictoire', {compat:c => c.Layers.reverse()}],
  ['inventaire Docker masqué par un nul', {outer:f => {
    f.find(e=>e.name==='manifest.json').data=json([null]);
  }}],
  ['métadonnées classiques privées', {outer:f => { f.find(e=>e.name.endsWith('/json')).data=json({id:marker}); }},'classic'],
  ['blob orphelin', {outer:f => f.push(file(blob(hash('extra')),Buffer.from('extra')))}],
  ['fichier non référencé', {outer:f => f.push(file('.env',json(marker)))}],
  ['doublon dans l’archive', {outer:f => f.push(f[1])}]
]) {
  test('refuse sans divulgation, ' + reason, () => {
    assert.throws(() => scanImage(fixture(edit, format), {arm64:trusted}), error =>
      error.name === 'ImageError' && !error.message.includes(marker));
  });
}

test('la commande refuse une base factice et ne divulgue ni chemin ni contenu', t => {
  const temp = mkdtempSync(join(tmpdir(), 'next-image-'));
  t.after(() => rmSync(temp,{recursive:true,force:true}));
  const script = fileURLToPath(new URL('../scripts/image-scan.mjs', import.meta.url));
  const path = join(temp,marker);
  writeFileSync(path,fixture());
  const alias = join(temp,'scan.mjs');
  symlinkSync(script,alias);
  assert.equal(spawnSync(process.execPath,[alias,path]).status,1);
  for (const args of [[],[path],[path,'--ignore'],[path+'-absent']]) {
    const {status,stdout,stderr} = spawnSync(process.execPath,[script,...args],{encoding:'utf8'});
    assert.equal(status,1);
    assert.equal(stdout,'');
    assert.match(stderr,/Image refusée/);
    assert(!stderr.includes(marker) && !stderr.includes(temp));
  }
});

test('la couche refuse les images et manifestes de thème modifiés, absents ou supplémentaires',()=>{
  for(const path of ['site/themes/espace/theme.yaml','site/themes/nature/36.webp']) {
    for(const [reason,alter] of [
      ['ressource différente de la révision',(files,i)=>{files[i].data[0]^=1}],
      ['inventaire de couche incomplet',(files,i)=>files.splice(i,1)],
      ['fichier interdit dans une couche',(files,i)=>files.push({...files[i],name:'site/themes/personnel/01.webp'})]
    ]) {
      const image=fixture({files:project=>{
        const files=project[4];
        const i=files.findIndex(entry=>entry.name===path);
        assert.notEqual(i,-1,path);
        alter(files,i);
      }});
      assert.throws(()=>scanImage(image,{arm64:trusted}),{name:'ImageError',message:reason});
    }
  }
});

test('la collision TZ= dans deux flux VP8 reste liée aux seuls octets épinglés',()=>{
  assert.equal(scanImage(fixture(),{arm64:trusted}).layers,11);
  for(const [leaf,offset] of [['10',29905],['27',8551]]) {
    const name='site/themes/nature/'+leaf+'.webp';
    const original=read(name);
    assert.equal(original.toString('latin1',offset,offset+3),'TZ=');
    for(const tamper of [files=>{
      const entry=files.find(f=>f.name===name);
      entry.data[40]^=1;
    },files=>{
      files.find(f=>f.name==='site/themes/espace/01.webp').data=original;
    }]) {
      const image=fixture({files:project=>tamper(project[4])});
      assert.throws(()=>scanImage(image,{arm64:trusted}),{name:'ImageError',message:'marqueur confidentiel'});
    }
  }
});
