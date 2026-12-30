import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {registry, localImage, pushDigest, verifyNative, promote} from '../scripts/promotion.mjs';

const image = 'ghcr.io/mcflykid/next-portail';
const hash = text => 'sha256:' + createHash('sha256').update(text).digest('hex');
const mediaType = 'application/vnd.oci.image.manifest.v1+json';
const manifest = label => JSON.stringify({
  schemaVersion:2, mediaType,
  config:{digest:hash(label)}, layers:[]
});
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

for (const [reason, corrupt] of [
  ['annotation absente', (_, img) => { delete img.Descriptor.annotations; }],
  ['annotation invalide', (_, img) => { img.Descriptor.annotations['config.digest'] = 'bad'; }],
  ['configuration contradictoire', build => { build['containerimage.config.digest'] = hash('other'); }],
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
    ['sha-' + previous.revision, index(previous.platforms)],
    [candidate, index(next.platforms)]
  ]);
  for (const arch of ['amd64','arm64']) {
    tags.set(previous.platforms[arch], manifest('old-' + arch));
    tags.set(next.platforms[arch], manifest('new-' + arch));
  }
  const mock = {writes, tags};
  mock.client = registry('synthetic', async (url, options) => {
    const ref = new URL(url).pathname.split('/').pop();
    if (options.method === 'PUT') {
      writes.push(ref);
      tags.set(ref, options.body);
      mock.afterWrite?.(ref);
      return new Response(null, {status:201, headers:{'docker-content-digest':hash(options.body)}});
    }
    if (ref === mock.denied) return Response.json({errors:[{code:'DENIED'}]}, {status:403});
    const body = tags.get(ref);
    if (!body) return Response.json({errors:[{code:'MANIFEST_UNKNOWN'}]}, {status:404});
    return new Response(body, {headers:{
      'content-type':JSON.parse(body).mediaType,
      'docker-content-digest':ref === mock.corrupt ? hash('other') : hash(body)
    }});
  });
  return mock;
}

test('promeut exactement les deux images contrôlées, latest en dernier', async () => {
  const {client, tags, writes} = fixture();
  for (const arch of ['amd64','arm64']) {
    const config = hash('new-' + arch);
    const localId = arch === 'amd64' ? config : next.platforms[arch];
    const digest = await verifyNative(client, next.platforms[arch], config, next.platforms[arch], localId);
    assert.equal(digest, next.platforms[arch]);
  }
  await promote(client, previous, next, candidate);
  assert.equal(writes.at(-1), 'latest');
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
    hash('unrelated')), /configuration/);
  assert.deepEqual(writes, []);
});

test('refuse un identifiant local sans rapport avec la configuration et le manifeste poussés', async () => {
  const {client, writes} = fixture();
  await assert.rejects(verifyNative(client, next.platforms.amd64, hash('new-amd64'),
    next.platforms.amd64, hash('unknown')), /identifiant/);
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
    hash('other'), hash('new-amd64')), /manifeste poussé/);
  assert.deepEqual(writes, []);
});

for (const [reason, change] of [
  ['version antérieure', (_, release) => { release.version = '0.1.8'; }],
  ['même version', (_, release) => { release.version = previous.version; }],
  ['autre image de reprise', tags => tags.set('latest', index(next.platforms))],
  ['révision de reprise inventée', (tags, release, saved) => { saved.revision = 'c'.repeat(40); }],
  ['tag de reprise divergent', tags => tags.set('sha-' + previous.revision, index(next.platforms))],
  ['image de reprise amd64 absente', tags => tags.delete(previous.platforms.amd64)],
  ['image de reprise arm64 absente', tags => tags.delete(previous.platforms.arm64)],
  ['descripteur de reprise incohérent', (tags, release, saved) => {
    const invalid = JSON.parse(tags.get('latest'));
    invalid.manifests[1].size++;
    const body = JSON.stringify(invalid);
    for (const key of [saved.version, 'latest', 'sha-' + saved.revision]) tags.set(key, body);
    saved.digest = hash(body);
  }],
  ['version déjà attribuée', tags => tags.set(next.version, index(previous.platforms))],
  ['révision déjà attribuée', tags => tags.set(revision, index(previous.platforms))],
  ['architecture manquante', tags => tags.set(candidate, index({amd64:next.platforms.amd64}))],
  ['sortie de matrice manquante', (_, release) => { delete release.platforms.arm64; }],
  ['sorties de matrice identiques', (_, release) => { release.platforms.arm64 = release.platforms.amd64; }],
  ['système différent', tags => tags.set(candidate, index(next.platforms, 'windows'))],
  ['taille de manifeste incorrecte', tags => {
    const invalid = JSON.parse(tags.get(candidate));
    invalid.manifests[0].size++;
    tags.set(candidate, JSON.stringify(invalid));
  }],
  ['mauvaise empreinte ARM', tags => tags.set(candidate,
    index({...next.platforms, arm64:previous.platforms.arm64}))],
  ['manifeste natif substitué', tags => tags.set(next.platforms.arm64, manifest('invalid'))]
]) {
  test('aucune promotion si ' + reason, async () => {
    const {client, tags, writes} = fixture();
    const release = structuredClone(next);
    const saved = structuredClone(previous);
    change(tags, release, saved);
    await assert.rejects(promote(client, saved, release, candidate));
    assert.deepEqual(writes, []);
  });
}

for (const target of [next.platforms.arm64, revision + '-amd64']) {
  test('aucun tag stable si une image native change après le tag de révision ' + target.slice(0, 10), async () => {
    const f = fixture();
    f.afterWrite = ref => {
      if (ref === revision) f.tags.set(target, manifest('unexpected'));
    };
    await assert.rejects(promote(f.client, previous, next, candidate));
    assert(!f.writes.includes(next.version));
    assert(!f.writes.includes('latest'));
  });
}

test('ne réécrit pas un tag immuable déjà correct lors d’une reprise', async () => {
  const {client, tags, writes} = fixture();
  tags.set(revision, index(next.platforms));
  await promote(client, previous, next, candidate);
  assert(!writes.includes(revision));
  assert.equal(writes.at(-1), 'latest');
});

test('une erreur de lecture n’est jamais assimilée à un tag libre', async () => {
  const f = fixture();
  f.denied = next.version;
  await assert.rejects(promote(f.client, previous, next, candidate), /Lecture impossible/);
  assert.deepEqual(f.writes, []);
});

test('vérifie l’empreinte des octets reçus du registre', async () => {
  const f = fixture();
  f.corrupt = candidate;
  await assert.rejects(promote(f.client, previous, next, candidate), /Empreinte incohérente/);
  assert.deepEqual(f.writes, []);
});

function runCli(mode, env={}, input='', args=[]) {
  const mock = `
  import fs from 'node:fs';
  import {syncBuiltinESMExports} from 'node:module';
  const read = fs.readFileSync;
  fs.readFileSync = (file, ...args) => {
    if (file === 'synthetic.meta') return process.env.META;
    if (file === 'synthetic.inspect') return process.env.INSPECT;
    return read(file, ...args);
  };
  fs.appendFileSync = (file, value) => {
    if (file !== 'synthetic-output') process.exit(45);
    process.stdout.write(value);
  };
  syncBuiltinESMExports();
  globalThis.fetch = async (url, options) => {
    if (process.argv[2] === 'local' || options.method === 'PUT') process.exit(44);
    if (url.startsWith('https://ghcr.io/token?')) return Response.json({token:'synthetic'});
    if (process.env.STAGING && url.endsWith('/' + process.env.STAGING)) {
      return new Response(process.env.BODY, {headers:{'docker-content-digest':process.env.DIGEST}});
    }
    return new Response(null, {status:503});
  }`;
  return spawnSync(process.execPath, [
    '--import', 'data:text/javascript,' + encodeURIComponent(mock),
    fileURLToPath(new URL('../scripts/promotion.mjs', import.meta.url)), mode, ...args
  ], {
    encoding:'utf8', input,
    env:mode === 'local' ? env : {IMAGE:image, VERSION:'99999.0.0', GITHUB_SHA:next.revision,
      GITHUB_ACTOR:'synthetic', TOKEN:'synthetic', GITHUB_OUTPUT:'synthetic-output', ...env}
  });
}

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
      TESTED_ID:arch === 'amd64' ? config : digest
    }, ref + ': digest: ' + digest + ' size: 2840\n');
    assert.equal(run.status, 0, run.stderr);
    assert.equal(run.stdout, arch + '=' + digest + '\n');
    assert(workflow.includes(arch + ': ${{ steps.push.outputs.' + arch + ' }}'));
    assert(workflow.includes(arch.toUpperCase() + ': ${{ needs.native.outputs.' + arch + ' }}'));
  }
});

test('le processus de publication échoue sans écriture sur un registre inaccessible', () => {
  const result = runCli('publish');
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Lecture impossible/);
  assert.doesNotMatch(result.stderr, /synthetic/);
});

for (const target of [next.version, 'latest']) {
  test('arrête avant la bascule si le registre modifie ' + target, async () => {
    const f = fixture();
    f.afterWrite = ref => {
      if (ref === next.version) f.tags.set(target, index(platforms('other')));
    };
    await assert.rejects(promote(f.client, previous, next, candidate));
    assert(!f.writes.includes('latest'));
  });
}

test('signale un échec si la relecture finale de latest diverge', async () => {
  const f = fixture();
  f.afterWrite = ref => {
    if (ref === 'latest') f.tags.set(ref, index(previous.platforms));
  };
  await assert.rejects(promote(f.client, previous, next, candidate), /Publication non vérifiée/);
  assert.equal(f.writes.at(-1), 'latest');
});
