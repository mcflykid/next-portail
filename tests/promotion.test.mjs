import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {registry, pushDigest, verifyNative, promote} from '../scripts/promotion.mjs';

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

// Seule cette fonction répond aux requêtes. Aucun démon Docker ni identifiant réel.
function fixture() {
  const writes = [];
  const tags = new Map([
    ['latest', index(previous.platforms)], [previous.version, index(previous.platforms)],
    [candidate, index(next.platforms)]
  ]);
  for (const arch of ['amd64','arm64']) {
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
    const digest = await verifyNative(client, next.platforms[arch], hash('new-' + arch), next.platforms[arch]);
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
  await assert.rejects(verifyNative(client, next.platforms.amd64, hash('unrelated'), next.platforms.amd64));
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
  await assert.rejects(verifyNative(client, 'build-123-1-amd64', hash('new-amd64'), hash('other')));
  assert.deepEqual(writes, []);
});

for (const [reason, change] of [
  ['version antérieure', (_, release) => { release.version = '0.1.8'; }],
  ['même version', (_, release) => { release.version = previous.version; }],
  ['autre image de reprise', tags => tags.set('latest', index(next.platforms))],
  ['version déjà attribuée', tags => tags.set(next.version, index(previous.platforms))],
  ['révision déjà attribuée', tags => tags.set(revision, index(previous.platforms))],
  ['architecture manquante', tags => tags.set(candidate, index({amd64:next.platforms.amd64}))],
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
    change(tags, release);
    await assert.rejects(promote(client, previous, release, candidate));
    assert.deepEqual(writes, []);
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

test('le processus de publication échoue sans écriture sur un registre inaccessible', () => {
  const mock = `globalThis.fetch = async (url, options) => {
    if (options.method === 'PUT') process.exit(44);
    if (url.startsWith('https://ghcr.io/token?')) return Response.json({token:'synthetic'});
    return new Response(null, {status:503});
  }`;
  const result = spawnSync(process.execPath, [
    '--import', 'data:text/javascript,' + encodeURIComponent(mock),
    fileURLToPath(new URL('../scripts/promotion.mjs', import.meta.url)), 'publish'
  ], {
    encoding:'utf8',
    env:{IMAGE:image, VERSION:'99999.0.0', GITHUB_SHA:next.revision,
      GITHUB_ACTOR:'synthetic', TOKEN:'synthetic'}
  });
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
