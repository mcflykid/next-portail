import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFileSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {registry, localImage, pushDigest, verifyNative, promote} from '../scripts/promotion.mjs';

const image = 'ghcr.io/mcflykid/next-portail';
const hash = text => 'sha256:' + createHash('sha256').update(text).digest('hex');
test('La reprise par empreinte reste indépendante de la migration du prototype',()=>{
  const read=name=>JSON.parse(readFileSync(new URL('../scripts/'+name+'-release.json',import.meta.url)));
  const rollback=read('rollback'),legacy=read('previous');
  assert.equal(legacy.version,'0.1.0');
  assert.equal(rollback.version,'0.4.0');
  assert.equal(rollback.image,image);
  assert.equal(rollback.revision,'eb01ccaf12a3c95e8620e0ef518012fa40f1046c');
  assert.equal(rollback.digest,'sha256:baabd100d0a3e461fdbf79eca0531a66ad36008ef0993439ecc8fabf438aacf4');
  assert.deepEqual(Object.keys(rollback.platforms).sort(),['amd64','arm64']);
  for(const [arch,digest] of Object.entries(rollback.platforms)){
    assert.match(digest,/^sha256:[0-9a-f]{64}$/);
    assert.notEqual(digest,legacy.platforms[arch]);
  }
});
const mediaType = 'application/vnd.oci.image.manifest.v1+json';
const count = 11;
const nativeManifest = label => ({
  schemaVersion:2, mediaType,
  config:{mediaType:'application/vnd.oci.image.config.v1+json', size:3000, digest:hash(label)},
  layers:Array.from({length:count}, (_, i) => ({
    mediaType:'application/vnd.oci.image.layer.v1.tar+gzip', size:100+i, digest:hash(label + i)
  }))
});
const manifest = label => JSON.stringify(nativeManifest(label));
const platforms = label => ({
  amd64:hash(manifest(label + '-amd64')), arm64:hash(manifest(label + '-arm64'))
});
const index = (digests, os='linux') => JSON.stringify({
  schemaVersion:2, mediaType:'application/vnd.oci.image.index.v1+json',
  manifests:Object.entries(digests).map(([architecture,digest]) => ({
    platform:{os,architecture}, digest, mediaType, size:Buffer.byteLength(manifest('x'))
  }))
});
const previous = {
  image, version:'0.1.9', revision:'a'.repeat(40),
  platforms:platforms('old'), digest:hash(index(platforms('old')))
};
const next = {version:'0.1.10', revision:'b'.repeat(40), platforms:platforms('new')};
const candidate = 'candidate-123-1';
const revision = 'sha-' + next.revision;
const verified = async () => true;
const proof = (body=index(next.platforms)) => ({
  'image.name':image + ':' + candidate,
  'containerimage.descriptor':{digest:hash(body), size:Buffer.byteLength(body), mediaType:JSON.parse(body).mediaType}
});

const probeBody = arch => {
  const item=nativeManifest('sonde-'+arch);
  item.layers.length=4;
  return JSON.stringify(item);
};
const probePlatforms = {amd64:hash(probeBody('amd64')),arm64:hash(probeBody('arm64'))};
const probeIndex = JSON.parse(index(probePlatforms));
for (const item of probeIndex.manifests) item.size=Buffer.byteLength(probeBody(item.platform.architecture));
const probeText = JSON.stringify(probeIndex);
const probeTag = 'sonde-'+candidate;
next.probe={platforms:probePlatforms,metadata:{...proof(probeText),'image.name':image+':'+probeTag}};
const probeEnv = {
  SONDE_INDEX_METADATA:'sonde.index', SONDE_INDEX:JSON.stringify(next.probe.metadata),
  SONDE_AMD64:probePlatforms.amd64, SONDE_ARM64:probePlatforms.arm64
};

function localFixture() {
  const digest = next.platforms.arm64;
  const descriptor = {digest, mediaType, size:2461};
  const config = hash('new-arm64');
  const build = {
    'containerimage.digest':digest,
    'containerimage.descriptor':{...descriptor, platform:{os:'linux', architecture:'arm64'}}
  };
  const inspected = {
    Id:digest, Os:'linux', Architecture:'arm64',
    Descriptor:{...descriptor, annotations:{'config.digest':config}},
    Config:{Labels:{
      'org.opencontainers.image.revision':next.revision,
      'org.opencontainers.image.version':next.version
    }}
  };
  return {build, inspected, config};
}

test('accepte les métadonnées Docker 29 sans containerimage.config.digest', () => {
  const {build, inspected, config} = localFixture();
  assert.deepEqual(localImage(build, [inspected], 'arm64', next.revision, next.version),
    {id:inspected.Id, config});
});

test('accepte un ID de configuration classique et deux indications concordantes', () => {
  const {build, inspected, config} = localFixture();
  build['containerimage.config.digest'] = config;
  assert.equal(localImage(build, [inspected], 'arm64').config, config);
  delete inspected.Descriptor;
  inspected.Id = config;
  assert.deepEqual(localImage(build, [inspected], 'arm64'), {id:config, config});
});

test('recoupe l’annotation BuildKit même quand elle est la seule preuve de configuration', () => {
  const {build, inspected, config} = localFixture();
  build['containerimage.descriptor'].annotations = {'config.digest':config};
  delete inspected.Descriptor.annotations;
  assert.equal(localImage(build, [inspected], 'arm64').config, config);
});

for (const [reason, corrupt] of [
  ['variante locale incompatible', (build,img) => {
    build['containerimage.descriptor'].platform.variant = 'v8';
    img.Variant = 'v7';
  }],
  ['annotation absente', (_, img) => { delete img.Descriptor.annotations; }],
  ['annotation invalide', (_, img) => { img.Descriptor.annotations['config.digest'] = 'bad'; }],
  ['configuration contradictoire', build => { build['containerimage.config.digest'] = hash('other'); }],
  ['annotation BuildKit contradictoire', build => {
    build['containerimage.descriptor'].annotations = {'config.digest':hash('other')};
  }],
  ['annotation BuildKit invalide', build => {
    build['containerimage.descriptor'].annotations = {'config.digest':null};
  }],
  ['taille de manifeste nulle', (build, img) => {
    build['containerimage.descriptor'].size = img.Descriptor.size = 0;
  }],
  ['manifeste utilisé comme ID classique', (build, img) => {
    build['containerimage.config.digest'] = img.Descriptor.annotations['config.digest'];
    delete img.Descriptor;
  }],
  ['configuration utilisée comme ID containerd', (_, img) => {
    img.Id = img.Descriptor.annotations['config.digest'];
  }],
  ['configuration égale au manifeste', (build, img) => {
    build['containerimage.config.digest'] = img.Descriptor.annotations['config.digest'] = img.Id;
  }],
  ['configuration BuildKit invalide', build => { build['containerimage.config.digest'] = null; }],
  ['manifeste BuildKit absent', build => { delete build['containerimage.digest']; }],
  ['descripteur Docker différent', (_, img) => { img.Descriptor.digest = hash('other'); }],
  ['descripteur BuildKit différent', build => { build['containerimage.descriptor'].digest = hash('other'); }],
  ['taille de descripteur différente', (_, img) => { img.Descriptor.size++; }],
  ['identifiant local différent', (_, img) => { img.Id = hash('other'); }],
  ['architecture différente', (_, img) => { img.Architecture = 'amd64'; }],
  ['révision différente', (_, img) => { img.Config.Labels['org.opencontainers.image.revision'] = previous.revision; }],
  ['version différente', (_, img) => { img.Config.Labels['org.opencontainers.image.version'] = previous.version; }]
]) {
  test('refuse l’image locale si ' + reason, () => {
    const {build, inspected} = localFixture();
    corrupt(build, inspected);
    assert.throws(() => localImage(build, [inspected], 'arm64', next.revision, next.version));
  });
}

test('la garde conserve le code de sortie du producteur même avec une version correcte', () => {
  const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  const line = workflow.split('\n').find(line => line.includes('cargo metadata'));
  assert(line);
  const args = ['--noprofile', '--norc', '-e'];
  if (/^defaults:\n  run:\n    shell: bash$/m.test(workflow)) args.push('-o', 'pipefail');
  const result = spawnSync('/bin/bash', [...args, '-c', `
    cargo() { printf '%s\\n' "$VERSION"; return 66; }
    jq() { IFS= read -r version; printf '%s' "$version"; }
    ${line}
    printf 'suite'
  `], {encoding:'utf8', env:{PATH:'/nonexistent', VERSION:next.version}});
  assert.equal(result.status, 66);
  assert.equal(result.stdout, '');
});

// Seule cette fonction répond aux requêtes. Aucun démon Docker ni identifiant réel.
function fixture() {
  const writes = [];
  const tags = new Map([
    ['latest', index(previous.platforms)], [previous.version, index(previous.platforms)],
    ['sha-' + previous.revision, index(previous.platforms)], [previous.digest, index(previous.platforms)],
    [probeTag,probeText], [hash(probeText),probeText],
    [candidate, index(next.platforms)], [hash(index(next.platforms)), index(next.platforms)]
  ]);
  for (const arch of ['amd64','arm64']) {
    tags.set(probePlatforms[arch],probeBody(arch));
    tags.set(previous.platforms[arch], manifest('old-' + arch));
    tags.set(next.platforms[arch], manifest('new-' + arch));
  }
  const mock = {writes, tags, reads:[]};
  mock.client = registry('synthetic', transport(mock));
  return mock;
}

function transport(mock) {
  const {writes, tags} = mock;
  return async (url, options) => {
    const ref = new URL(url).pathname.split('/').pop();
    if (options.method === 'PUT') {
      assert.equal(options.headers['Content-Type'], JSON.parse(options.body).mediaType);
      writes.push(ref);
      tags.set(ref, options.body);
      mock.afterWrite?.(ref);
      return new Response(null, {status:201, headers:{'docker-content-digest':hash(options.body)}});
    }
    mock.reads.push(ref);
    mock.onRead?.(ref);
    if (ref === mock.denied) return Response.json({errors:[{code:'DENIED'}]}, {status:403});
    const body = tags.get(ref);
    if (!body) return Response.json({errors:[{code:'MANIFEST_UNKNOWN'}]}, {status:404});
    return new Response(body, {headers:{
      'content-type':ref === mock.wrongType ? 'application/json' : JSON.parse(body).mediaType,
      'docker-content-digest':ref === mock.corrupt ? hash('other') : hash(body)
    }});
  };
}

test('promeut exactement les deux images contrôlées, latest en dernier', async () => {
  const {client, tags, writes} = fixture();
  for (const arch of ['amd64','arm64']) {
    const config = hash('new-' + arch);
    const localId = arch === 'amd64' ? config : next.platforms[arch];
    const digest = await verifyNative(client, next.platforms[arch], config, next.platforms[arch], localId, count);
    assert.equal(digest, next.platforms[arch]);
  }
  await promote(client, previous, next, candidate, proof(), verified);
  assert.equal(writes.at(-1), 'latest');
  for (const ref of ['sonde-'+next.version,'sonde-'+revision]) assert.equal(tags.get(ref),probeText);
  for (const arch of ['amd64','arm64']) assert.equal(tags.get('sonde-'+revision+'-'+arch),probeBody(arch));
  assert.equal(tags.has('sonde-latest'),false);
  for (const ref of [next.version, revision, 'latest']) {
    assert.equal(tags.get(ref), index(next.platforms));
  }
  for (const arch of ['amd64','arm64']) {
    assert.equal(tags.get(revision + '-' + arch), tags.get(next.platforms[arch]));
  }
  assert.equal(hash(tags.get(previous.version)), previous.digest);
});

test('refuse une autre configuration que celle de l’image testée', async () => {
  const {client, writes} = fixture();
  await assert.rejects(verifyNative(client, next.platforms.amd64, hash('unrelated'), next.platforms.amd64,
    hash('unrelated'), count), /configuration/);
  assert.deepEqual(writes, []);
});

test('refuse un identifiant local sans rapport avec la configuration et le manifeste poussés', async () => {
  const {client, writes} = fixture();
  await assert.rejects(verifyNative(client, next.platforms.amd64, hash('new-amd64'),
    next.platforms.amd64, hash('unknown'), count), /identifiant/);
  assert.deepEqual(writes, []);
});

test('exige une empreinte unique dans la sortie de docker push', () => {
  const line = 'build-123-1-amd64: digest: ' + next.platforms.amd64 + ' size: 2840\n';
  assert.equal(pushDigest('layer: Pushed\n' + line), next.platforms.amd64);
  assert.throws(() => pushDigest('registry unavailable'));
  assert.throws(() => pushDigest(line + line));
});

test('refuse un tag de préparation différent de l’empreinte du push', async () => {
  const {client, tags, writes} = fixture();
  tags.set('build-123-1-amd64', tags.get(next.platforms.amd64));
  await assert.rejects(verifyNative(client, 'build-123-1-amd64', hash('new-amd64'),
    hash('other'), hash('new-amd64'), count), /manifeste poussé/);
  assert.deepEqual(writes, []);
});

for (const [reason, mutate] of [
  ['couche et configuration confondues', m => { m.layers[0].digest = m.config.digest; }],
  ['deux tailles pour les mêmes octets', m => { m.layers[0].digest = m.layers[1].digest; }],
  ['contenu déclaré à la fois brut et compressé', m => {
    m.layers[1] = {...m.layers[0], mediaType:'application/vnd.oci.image.layer.v1.tar'};
  }],
  ['couches absentes', m => { m.layers = []; }],
  ['nombre différent du scan', m => { m.layers.pop(); }],
  ['type de configuration inconnu', m => { m.config.mediaType = 'application/json'; }],
  ['taille de configuration nulle', m => { m.config.size = 0; }],
  ['taille de couche non entière', m => { m.layers[0].size = 1.5; }],
  ['empreinte de couche invalide', m => { m.layers[1].digest = 'bad'; }],
  ['format de couche inconnu', m => { m.layers[2].mediaType = 'application/octet-stream'; }],
  ['source externe', m => { m.layers[3].urls = ['https://example.invalid/']; }],
  ['métadonnées supplémentaires', m => { m.annotations = {synthetic:'extra'}; }]
]) {
  test('manifeste natif refusé sur Docker classique, ' + reason, async () => {
    const f = fixture();
    const m = nativeManifest('new-amd64');
    mutate(m);
    const body = JSON.stringify(m);
    f.tags.set(hash(body), body);
    await assert.rejects(verifyNative(f.client, hash(body), m.config.digest, hash(body), m.config.digest, count));
    assert.deepEqual(f.writes, []);
  });
}

test('accepte deux couches répétées avec des descripteurs cohérents', async () => {
  const f = fixture();
  const m = nativeManifest('new-amd64');
  m.layers[0] = {...m.layers[1]};
  const body = JSON.stringify(m);
  const digest = hash(body);
  f.tags.set(digest,body);
  assert.equal(await verifyNative(f.client,digest,m.config.digest,digest,m.config.digest,count),digest);
});

test('accepte les types Docker du registre et recoupe la lecture par empreinte', async () => {
  const f = fixture();
  const m = nativeManifest('new-arm64');
  m.mediaType = 'application/vnd.docker.distribution.manifest.v2+json';
  m.config.mediaType = 'application/vnd.docker.container.image.v1+json';
  for (const layer of m.layers) layer.mediaType = 'application/vnd.docker.image.rootfs.diff.tar.gzip';
  const body = JSON.stringify(m);
  const pushed = hash(body);
  f.tags.set('staging', body);
  f.tags.set(pushed, body);
  assert.equal(await verifyNative(f.client, 'staging', m.config.digest, pushed, pushed, count), pushed);
  assert(f.reads.includes(pushed));
  f.tags.delete(pushed);
  await assert.rejects(verifyNative(f.client, 'staging', m.config.digest, pushed, pushed, count));
});

for (const [reason, mutate] of [
  ['nom différent', (_, meta) => { meta['image.name'] = image + ':latest'; }],
  ['empreinte différente', (_, meta) => { meta['containerimage.descriptor'].digest = hash('other'); }],
  ['empreinte contradictoire', (_, meta) => { meta['containerimage.digest'] = hash('other'); }],
  ['type HTTP divergent', f => { f.wrongType = candidate; }],
  ['type différent', (_, meta) => { meta['containerimage.descriptor'].mediaType = mediaType; }],
  ['taille différente', (_, meta) => { meta['containerimage.descriptor'].size++; }],
  ['index absent par empreinte', f => { f.tags.delete(hash(f.tags.get(candidate))); }],
  ['index modifié après assemblage', f => {
    const body = JSON.parse(f.tags.get(candidate));
    body.annotations = {synthetic:'unexpected'};
    f.tags.set(candidate, JSON.stringify(body));
  }]
]) {
  test('aucune écriture si la preuve de l’index est invalide, ' + reason, async () => {
    const f = fixture();
    const meta = proof();
    mutate(f, meta);
    await assert.rejects(promote(f.client, previous, next, candidate, meta, verified));
    assert.deepEqual(f.writes, []);
  });
}

// Buildx 0.39.1 écrit le nom sans étiquette. Le lien avec le candidat
// doit dans ce cas aussi être prouvé par les octets reçus du registre.
test('recoupe le dépôt sans étiquette de imagetools create avec son candidat', async () => {
  const metadata=proof();
  metadata['image.name']=image;
  const f=fixture();
  assert.equal(await promote(f.client,previous,next,candidate,metadata,verified),hash(index(next.platforms)));
  assert.equal(f.writes.at(-1),'latest');
  const changed=fixture();
  changed.tags.set(candidate,index(previous.platforms));
  await assert.rejects(promote(changed.client,previous,next,candidate,metadata,verified));
  assert.deepEqual(changed.writes,[]);
});

test('la promotion vérifie la source avant les révisions, la version et latest', async () => {
  const f = fixture();
  const calls = [];
  await promote(f.client, previous, next, candidate, proof(), async () => {
    calls.push(f.writes.at(-1));
    return true;
  });
  assert.deepEqual(calls, [undefined, revision, next.version]);
});

for (const alias of ['sonde-'+revision,'sonde-'+next.version,probeTag,revision, revision+'-arm64', next.version]) {
  test('relit '+alias+' après le dernier contrôle de l’index avant latest', async () => {
    const f=fixture();
    f.onRead=ref=>{
      if(ref===candidate && f.writes.at(-1)===next.version) f.tags.set(alias,index(previous.platforms));
    };
    await assert.rejects(promote(f.client,previous,next,candidate,proof(),verified));
    assert(!f.writes.includes('latest'));
  });
}

for (const alias of [revision, revision+'-amd64', next.version, previous.version, candidate]) {
  test('divergence de '+alias+' pendant le PUT latest, arrêter sans rejouer', async () => {
    const f=fixture();
    f.afterWrite=ref=>{
      if(ref==='latest') f.tags.set(alias,index(alias===previous.version ? next.platforms : previous.platforms));
    };
    await assert.rejects(promote(f.client,previous,next,candidate,proof(),verified),/non vérifiée/);
    assert.equal(f.writes.at(-1),'latest');
    assert.equal(f.writes.filter(ref=>ref==='latest').length,1);
  });
}

test('aucune écriture en l’absence du vérificateur de la source', async () => {
  const f = fixture();
  await assert.rejects(promote(f.client, previous, next, candidate, proof()));
  assert.deepEqual(f.writes, []);
});

for (const alias of [candidate, 'latest', previous.version, next.version]) {
  test('aucune écriture si le téléchargement des sources coïncide avec un changement de ' + alias, async () => {
    const f = fixture();
    await assert.rejects(promote(f.client, previous, next, candidate, proof(), async () => {
      f.tags.set(alias, index(alias===candidate || alias===next.version ? previous.platforms : next.platforms));
      return true;
    }));
    assert.deepEqual(f.writes, []);
  });
}

for (const attempt of [1, 2, 3]) {
  test('contrôle de source négatif au passage ' + attempt, async () => {
    const f = fixture();
    let calls = 0;
    await assert.rejects(promote(f.client, previous, next, candidate, proof(), async () => {
      if (++calls !== attempt) return true;
      if (attempt === 1) throw Error('indisponible');
      return false;
    }));
    assert.equal(calls, attempt);
    assert.equal(f.writes.includes(next.version), attempt === 3);
    assert.equal(f.writes.includes(revision), attempt >= 2);
    assert(!f.writes.includes('latest'));
  });
}

for (const target of [next.version, 'latest']) {
  test('un PUT sans réponse impose une relecture et un arrêt après ' + target, async () => {
    const f = fixture();
    let before;
    f.afterWrite = ref => {
      if (ref === target) {
        before = f.reads.length;
        throw Error('synthetic');
      }
    };
    await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified),
      /Publication non vérifiée/);
    assert.deepEqual(f.reads.slice(before), [target]);
    assert.equal(f.writes.at(-1), target);
    assert.equal(f.writes.filter(ref => ref === target).length, 1);
    if (target === 'latest') {
      await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified));
      assert.equal(f.writes.filter(ref => ref === 'latest').length, 1);
    } else {
      assert(!f.writes.includes('latest'));
    }
  });
}

for (const [reason, change] of [
  ['version antérieure', (_, release) => { release.version = '0.1.8'; }],
  ['même version', (_, release) => { release.version = previous.version; }],
  ['autre image de reprise', tags => tags.set('latest', index(next.platforms))],
  ['révision de reprise inventée', (tags, release, saved) => { saved.revision = 'c'.repeat(40); }],
  ['tag de reprise divergent', tags => tags.set('sha-' + previous.revision, index(next.platforms))],
  ['index de reprise absent par empreinte', tags => tags.delete(previous.digest)],
  ['image de reprise amd64 absente', tags => tags.delete(previous.platforms.amd64)],
  ['image de reprise arm64 absente', tags => tags.delete(previous.platforms.arm64)],
  ['descripteur de reprise incohérent', (tags, release, saved) => {
    const invalid = JSON.parse(tags.get('latest'));
    invalid.manifests[1].size++;
    const body = JSON.stringify(invalid);
    for (const key of [saved.version, 'latest', 'sha-' + saved.revision]) tags.set(key, body);
    saved.digest = hash(body);
    tags.set(saved.digest, body);
  }],
  ['version sonde déjà attribuée', tags=>tags.set('sonde-'+next.version,index(previous.platforms))],
  ['sonde sans index vérifié', (_,release)=>{delete release.probe;}],
  ['sonde avec métadonnées étrangères', (_,release)=>{release.probe.metadata=proof();}],
  ['sonde sans image amd64', tags=>tags.delete(probePlatforms.amd64)],
  ['sonde avec image arm64 du portail', (_,release)=>{release.probe.platforms.arm64=next.platforms.arm64;}],
  ['sonde avec une plateforme omise', (_,release)=>{delete release.probe.platforms.arm64;}],
  ['index sonde modifié', tags=>tags.set(probeTag,index(next.platforms))],
  ['version déjà attribuée', tags => tags.set(next.version, index(previous.platforms))],
  ['révision déjà attribuée', tags => tags.set(revision, index(previous.platforms))],
  ['architecture manquante', tags => tags.set(candidate, index({amd64:next.platforms.amd64}))],
  ['sortie de matrice manquante', (_, release) => { delete release.platforms.arm64; }],
  ['sorties de matrice identiques', (_, release) => { release.platforms.arm64 = release.platforms.amd64; }],
  ['système différent', tags => tags.set(candidate, index(next.platforms, 'windows'))],
  ['annotation inattendue dans l’index', tags => {
    const invalid = JSON.parse(tags.get(candidate));
    invalid.annotations = {synthetic:'unexpected'};
    tags.set(candidate, JSON.stringify(invalid));
  }],
  ['annotation inattendue sur un enfant', tags => {
    const invalid = JSON.parse(tags.get(candidate));
    invalid.manifests[0].annotations = {synthetic:'unexpected'};
    tags.set(candidate, JSON.stringify(invalid));
  }],
  ['plateforme inattendue', tags => {
    const invalid = JSON.parse(tags.get(candidate));
    invalid.manifests[0].platform.extra = 'unexpected';
    tags.set(candidate, JSON.stringify(invalid));
  }],
  ['taille de manifeste incorrecte', tags => {
    const invalid = JSON.parse(tags.get(candidate));
    invalid.manifests[0].size++;
    tags.set(candidate, JSON.stringify(invalid));
  }],
  ['mauvaise empreinte ARM', tags => tags.set(candidate,
    index({...next.platforms, arm64:previous.platforms.arm64}))],
  ['réemploi de l’image de reprise dans la matrice', (tags, release) => {
    release.platforms.arm64 = previous.platforms.arm64;
    tags.set(candidate, index(release.platforms));
  }],
  ['manifeste natif substitué', tags => tags.set(next.platforms.arm64, manifest('invalid'))]
]) {
  test('aucune promotion si ' + reason, async () => {
    const {client, tags, writes} = fixture();
    const release = structuredClone(next);
    const saved = structuredClone(previous);
    change(tags, release, saved);
    const body = tags.get(candidate);
    tags.set(hash(body), body);
    await assert.rejects(promote(client, saved, release, candidate, proof(body), verified));
    assert.deepEqual(writes, []);
  });
}

for (const [reason, change] of [
  ['source externe', child => { child.layers[0].urls = ['https://example.invalid/']; }],
  ['configuration identique pour les deux architectures', child => { child.config.digest = hash('new-amd64'); }]
]) {
  test('refuse un enfant invalide même si les empreintes concordent, ' + reason, async () => {
    const f = fixture();
    const invalid = nativeManifest('new-arm64');
    change(invalid);
    const child = JSON.stringify(invalid);
    const release = structuredClone(next);
    release.platforms.arm64 = hash(child);
    const data = JSON.parse(index(release.platforms));
    data.manifests[1].size = Buffer.byteLength(child);
    const body = JSON.stringify(data);
    f.tags.set(hash(child), child);
    f.tags.set(hash(body), body);
    f.tags.set(candidate, body);
    await assert.rejects(promote(f.client, previous, release, candidate, proof(body), verified));
    assert.deepEqual(f.writes, []);
  });
}

for (const [arch, other] of [['arm64','amd64'],['amd64','arm64']]) {
  for (const kind of ['config','layer']) {
    test('refuse un descripteur ' + kind + ' ' + arch + ' confondu avec le manifeste ' + other, async () => {
      const f = fixture();
      const invalid = nativeManifest('new-' + arch);
      const item = kind === 'config' ? invalid.config : invalid.layers[0];
      item.digest = next.platforms[other];
      const child = JSON.stringify(invalid);
      const release = structuredClone(next);
      release.platforms[arch] = hash(child);
      const data = JSON.parse(index(release.platforms));
      data.manifests.find(m => m.platform.architecture === arch).size = Buffer.byteLength(child);
      const body = JSON.stringify(data);
      f.tags.set(hash(child), child);
      f.tags.set(hash(body), body);
      f.tags.set(candidate, body);
      await assert.rejects(promote(f.client, previous, release, candidate, proof(body), verified),
        /Descripteurs contradictoires/);
      assert.deepEqual(f.writes, []);
    });
  }
}

for (const target of [next.platforms.arm64, revision + '-amd64', candidate, hash(index(next.platforms))]) {
  test('aucun tag stable si une image native change après le tag de révision ' + target.slice(0, 10), async () => {
    const f = fixture();
    f.afterWrite = ref => {
      if (ref === revision) f.tags.set(target, manifest('unexpected'));
    };
    await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified));
    assert(!f.writes.includes(next.version));
    assert(!f.writes.includes('latest'));
  });
}

test('ne réécrit pas les tags immuables déjà corrects lors d’une reprise', async () => {
  const {client, tags, writes} = fixture();
  tags.set(revision, index(next.platforms));
  tags.set(next.version, index(next.platforms));
  await promote(client, previous, next, candidate, proof(), verified);
  assert(!writes.includes(revision));
  assert(!writes.includes(next.version));
  assert.equal(writes.at(-1), 'latest');
});

for (const value of [undefined, null, 1, 'true', {}]) {
  test('une autorisation doit être explicite, rejet de ' + JSON.stringify(value),async () => {
    const f = fixture();
    await assert.rejects(promote(f.client,previous,next,candidate,proof(),async()=>value));
    assert.deepEqual(f.writes,[]);
  });
}

test('une réponse 404 ambiguë ne tient pas lieu de tag absent', async () => {
  const client=registry('synthetic',async () => Response.json({
    errors:{length:1,0:{code:'MANIFEST_UNKNOWN'}}
  },{status:404}));
  await assert.rejects(client.read('candidate',true));
});

test('une erreur de lecture n’est jamais assimilée à un tag libre', async () => {
  const f = fixture();
  f.denied = next.version;
  await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified), /Lecture impossible/);
  assert.deepEqual(f.writes, []);
});

test('vérifie l’empreinte des octets reçus du registre', async () => {
  const f = fixture();
  f.corrupt = candidate;
  await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified), /Empreinte incohérente/);
  assert.deepEqual(f.writes, []);
});

const cli = fileURLToPath(new URL('../scripts/promotion.mjs', import.meta.url));

function runCli(mode, env={}, input='', args=[], script=cli) {
  const mock = `
  import fs from 'node:fs';
  import assert from 'node:assert/strict';
  import {createHash} from 'node:crypto';
  import {syncBuiltinESMExports} from 'node:module';
  const hash = ${hash};
  let publish;
  if (process.env.TAGS) {
    const writes = [];
    publish = (${transport})({
      writes, reads:[], tags:new Map(JSON.parse(process.env.TAGS)),
      onRead(ref) {
        if (ref === process.env.CANDIDATE && (process.env.FAILURE === 'before' || writes.includes('latest'))) {
          fs.writeSync(3,'lecture interrompue\\n');
          throw Error('private-sentinel-test');
        }
      }
    });
  }
  const read = fs.readFileSync;
  fs.readFileSync = (file, ...args) => {
    if (file === 'synthetic.meta') return process.env.META;
    if (file === 'synthetic.inspect') return process.env.INSPECT;
    if (file === 'sonde.index') return process.env.SONDE_INDEX;
    if (file === 'synthetic.index') return process.env.INDEX;
    return read(file, ...args);
  };
  fs.appendFileSync = (file, value) => {
    if (file !== 'synthetic-output') process.exit(45);
    process.stdout.write(value);
  };
  syncBuiltinESMExports();
  globalThis.fetch = async (url, options) => {
    if (process.argv[2] === 'local' || (!publish && options.method === 'PUT')) process.exit(44);
    if (url.startsWith('https://ghcr.io/token?')) return Response.json({token:'synthetic'});
    if (publish) {
      // Tracer chaque tentative indépendamment des sorties de la commande.
      if (options.method === 'PUT') fs.writeSync(3,new URL(url).pathname.split('/').pop()+'\\n');
      return publish(url,options);
    }
    if (process.env.STAGING && [process.env.STAGING, process.env.DIGEST].some(ref => url.endsWith('/' + ref))) {
      return new Response(process.env.BODY, {headers:{'docker-content-digest':process.env.DIGEST,
        'content-type':JSON.parse(process.env.BODY).mediaType}});
    }
    return new Response(null, {status:503});
  }`;
  return spawnSync(process.execPath, [
    '--import', 'data:text/javascript,' + encodeURIComponent(mock),
    script, mode, ...args
  ], {
    encoding:'utf8', input, stdio:['pipe','pipe','pipe','pipe'],
    env:mode === 'local' ? env : {IMAGE:image, VERSION:'99999.0.0', GITHUB_SHA:next.revision,
      GITHUB_ACTOR:'synthetic', TOKEN:'synthetic', GITHUB_OUTPUT:'synthetic-output', ...env}
  });
}

test('la CLI refuse les arguments manquants même lancée par un lien symbolique', () => {
  const root = mkdtempSync(join(tmpdir(), 'promotion-test-'));
  try {
    const alias = join(root, 'promotion.mjs');
    symlinkSync(fileURLToPath(new URL('../scripts/promotion.mjs', import.meta.url)), alias);
    const result = spawnSync(process.execPath, [alias, 'local'], {encoding:'utf8', env:{}});
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Usage local/);
  } finally {
    rmSync(root, {recursive:true, force:true});
  }
});

test('la validation locale fonctionne sans jeton et sans accès au registre', () => {
  const {build, inspected, config} = localFixture();
  const args = ['synthetic.meta', 'synthetic.inspect', 'arm64', next.revision, next.version];
  const run = () => runCli('local', {META:JSON.stringify(build), INSPECT:JSON.stringify([inspected])}, '', args);
  const valid = run();
  assert.equal(valid.status, 0, valid.stderr);
  assert.equal(valid.stdout, 'id=' + inspected.Id + '\nconfig=' + config + '\n');
  build['containerimage.config.digest'] = hash('unexpected');
  const invalid = run();
  assert.equal(invalid.status, 1);
  assert.equal(invalid.stdout, '');
});

test('chaque job natif ne transmet que sa propre empreinte à la publication', () => {
  const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  for (const arch of ['amd64', 'arm64']) {
    const ref = 'build-123-1-' + arch;
    const digest = next.platforms[arch];
    const config = hash('new-' + arch);
    const run = runCli('native', {
      ARCH:arch, STAGING:ref, BODY:manifest('new-' + arch), DIGEST:digest, CONFIG_DIGEST:config,
      TESTED_ID:arch === 'amd64' ? config : digest, LAYERS:String(count)
    }, ref + ': digest: ' + digest + ' size: 2840\n');
    assert.equal(run.status, 0, run.stderr);
    assert.equal(run.stdout, arch + '=' + digest + '\n');
    assert(workflow.includes(arch + ': ${{ steps.push.outputs.' + arch + ' }}'));
    assert(workflow.includes(arch.toUpperCase() + ': ${{ needs.native.outputs.' + arch + ' }}'));
  }
});

for (const [failure,diagnostic] of [
  ['before','Erreur de registre ou de métadonnées.'],
  ['after','Publication non vérifiée après latest. Contrôler le registre avant toute reprise.']
]) {
  const step = failure === 'before' ? 'avant toute écriture' : 'après latest';
  test('la CLI signale une erreur de lecture '+step+' sans divulgation ni nouvel envoi', t=>{
    const dir = mkdtempSync(join(tmpdir(),'promotion-test-'));
    t.after(()=>rmSync(dir,{recursive:true,force:true}));
    const script = join(dir,'promotion.mjs');
    copyFileSync(cli,script);
    writeFileSync(join(dir,'rollback-release.json'),JSON.stringify(previous));
    writeFileSync(join(dir,'release-source.mjs'),'export async function verifyRelease() { return true; }');
    const result = runCli('publish',{
      INDEX_METADATA:'synthetic.index', INDEX:JSON.stringify(proof()), CANDIDATE:candidate,
      VERSION:next.version, AMD64:next.platforms.amd64, ARM64:next.platforms.arm64,
      ...probeEnv, TAGS:JSON.stringify([...fixture().tags]), FAILURE:failure, GITHUB_STEP_SUMMARY:'synthetic-output'
    },'',[],script);
    assert.equal(result.status,1);
    assert.equal(result.stdout,'');
    const writes = failure === 'before' ? [] : [
      revision+'-amd64',revision+'-arm64','sonde-'+revision+'-amd64','sonde-'+revision+'-arm64',
      'sonde-'+revision,revision,'sonde-'+next.version,next.version,'latest'];
    assert.deepEqual(result.output[3].trim().split('\n'),[...writes,'lecture interrompue']);
    assert.equal(result.stderr,diagnostic+'\n');
  });
}

test('aucune écriture sans métadonnées de la sonde',()=>{
  const result=runCli('publish',{INDEX_METADATA:'synthetic.index',INDEX:JSON.stringify(proof()),CANDIDATE:candidate});
  assert.equal(result.status,1);
  assert.match(result.stderr,/index de la sonde/);
  assert.equal(result.stdout,'');
  assert.equal(result.output[3],'');
});

test('la sonde transmet son empreinte dédiée seulement après contrôle de ses quatre couches',()=>{
  const workflow=readFileSync(new URL('../.github/workflows/release.yml',import.meta.url),'utf8');
  for(const arch of ['amd64','arm64']){
    const ref='sonde-build-123-1-'+arch;
    const value=probePlatforms[arch];
    const env={ARCH:arch,STAGING:ref,BODY:probeBody(arch),DIGEST:value,TESTED_ID:value,
      CONFIG_DIGEST:hash('sonde-'+arch),LAYERS:'4'};
    const run=options=>runCli('native',{...env,...options},'digest: '+value+' size: 832\n');
    const ok=run({});
    assert.equal(ok.status,0,ok.stderr);
    assert.equal(ok.stdout,'sonde_'+arch+'='+value+'\n');
    assert.equal(run({STAGING:ref.slice(6)}).status,1);
    assert.equal(run({LAYERS:'11'}).status,1);
    assert(workflow.includes('sonde_'+arch+': '+'$'+'{{ steps.push.outputs.sonde_'+arch+' }}'));
    assert(workflow.includes('SONDE_'+arch.toUpperCase()+': '+'$'+'{{ needs.native.outputs.sonde_'+arch+' }}'));
  }
});

test('le processus de publication échoue sans écriture sur un registre inaccessible', () => {
  const result = runCli('publish', {...probeEnv,INDEX_METADATA:'synthetic.index', INDEX:JSON.stringify(proof()), CANDIDATE:candidate});
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Lecture impossible/);
  assert.doesNotMatch(result.stderr, /synthetic/);
});

test('le processus de publication refuse les métadonnées manquantes avant toute lecture de manifeste', () => {
  const result = runCli('publish', {CANDIDATE:candidate});
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Métadonnées de l’index absentes/);
  assert.equal(result.stdout, '');
});

test('le job natif refuse l’absence du nombre de couches du scan et les valeurs non canoniques', () => {
  for (const value of ['', '0', '11e0', '10']) {
    const run = runCli('native', {
      ARCH:'arm64', STAGING:'build-123-1-arm64', BODY:manifest('new-arm64'),
      DIGEST:next.platforms.arm64, CONFIG_DIGEST:hash('new-arm64'), TESTED_ID:next.platforms.arm64,
      LAYERS:value
    }, 'digest: ' + next.platforms.arm64 + ' size: 2840\n');
    assert.equal(run.status, 1, value);
    assert.equal(run.stdout, '');
  }
});

for (const target of [next.version, 'latest']) {
  test('arrête avant la bascule si le registre modifie ' + target, async () => {
    const f = fixture();
    f.afterWrite = ref => {
      if (ref === next.version) f.tags.set(target, index(platforms('other')));
    };
    await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified));
    assert(!f.writes.includes('latest'));
  });
}

test('signale un échec si la relecture finale de latest diverge', async () => {
  const f = fixture();
  f.afterWrite = ref => {
    if (ref === 'latest') f.tags.set(ref, index(previous.platforms));
  };
  await assert.rejects(promote(f.client, previous, next, candidate, proof(), verified), /Publication non vérifiée/);
  assert.equal(f.writes.at(-1), 'latest');
});
