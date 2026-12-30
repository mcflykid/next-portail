import {createHash} from 'node:crypto';
import {appendFileSync, readFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

const repository = 'mcflykid/next-portail';
const image = 'ghcr.io/' + repository;
const architectures = ['amd64', 'arm64'];
const images = ['application/vnd.oci.image.manifest.v1+json',
  'application/vnd.docker.distribution.manifest.v2+json'];
const indexes = ['application/vnd.oci.image.index.v1+json',
  'application/vnd.docker.distribution.manifest.list.v2+json'];
const digest = value => typeof value === 'string' && /^sha256:[0-9a-f]{64}$/.test(value);
const stable = value => /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(value);

class PromotionError extends Error {}

function requireValid(condition, message) {
  if (!condition) throw new PromotionError(message);
}

// Copier les octets du manifeste sans le resérialiser ni reconstruire l’image.
export function registry(token, request=fetch) {
  async function send(ref, method, data) {
    requireValid(digest(ref) || /^[a-z0-9][a-z0-9.-]{0,127}$/.test(ref), 'Référence invalide');
    const headers = {Authorization:'Bearer ' + token, Accept:[...indexes, ...images].join(', ')};
    if (data) headers['Content-Type'] = data.mediaType;
    return request('https://ghcr.io/v2/' + repository + '/manifests/' + ref, {
      method, headers, body:data?.body, redirect:'error', signal:AbortSignal.timeout(20000)
    });
  }
  async function read(ref, optional=false) {
    const response = await send(ref, 'GET');
    if (optional && response.status === 404) {
      const {errors} = await response.json();
      if (errors?.length === 1 && errors[0].code === 'MANIFEST_UNKNOWN') return null;
    }
    requireValid(response.status === 200, 'Lecture impossible pour ' + ref);
    const body = await response.text();
    const actual = 'sha256:' + createHash('sha256').update(body).digest('hex');
    requireValid(response.headers.get('docker-content-digest') === actual &&
      (!digest(ref) || ref === actual), 'Empreinte incohérente pour ' + ref);
    const data = JSON.parse(body);
    requireValid(data.schemaVersion === 2 && [...indexes, ...images].includes(data.mediaType),
      'Manifeste invalide pour ' + ref);
    return {body, digest:actual, mediaType:data.mediaType, data};
  }
  async function write(ref, manifest) {
    const response = await send(ref, 'PUT', manifest);
    requireValid(response.status === 201 &&
      response.headers.get('docker-content-digest') === manifest.digest &&
      (await read(ref)).digest === manifest.digest, 'Publication non vérifiée pour ' + ref);
  }
  return {read, write};
}

async function readChildren(client, index, platforms) {
  const entries = index.data.manifests;
  requireValid(indexes.includes(index.mediaType) && Array.isArray(entries) &&
    entries.length === 2 && platforms.amd64 !== platforms.arm64,
    'Index différent des deux images Linux vérifiées');
  const children = new Map();
  for (const arch of architectures) {
    const descriptor = entries.find(item => item.platform?.architecture === arch);
    requireValid(descriptor?.platform.os === 'linux' && digest(platforms[arch]) &&
      descriptor.digest === platforms[arch], 'Architecture ou empreinte incorrecte pour ' + arch);
    const child = await client.read(descriptor.digest);
    requireValid(images.includes(child.mediaType) && digest(child.data.config?.digest) &&
      descriptor.mediaType === child.mediaType &&
      descriptor.size === Buffer.byteLength(child.body), 'Descripteur natif invalide pour ' + arch);
    children.set(arch, child);
  }
  return children;
}

async function checkPrevious(client, previous, next) {
  requireValid(previous.image === image && digest(previous.digest) &&
    [next.revision, previous.revision].every(sha => /^[0-9a-f]{40}$/.test(sha)) &&
    next.revision !== previous.revision && stable(next.version) && stable(previous.version),
    'Révision ou version invalide');
  const parts = next.version.split('.').map(BigInt);
  const old = previous.version.split('.').map(BigInt);
  const difference = parts.findIndex((value, i) => value !== old[i]);
  requireValid(difference >= 0 && parts[difference] > old[difference], 'Version non croissante');
  const saved = await client.read(previous.version);
  requireValid(saved.digest === previous.digest &&
    (await client.read('sha-' + previous.revision)).digest === previous.digest,
    'La version ou la révision de reprise a changé');
  await readChildren(client, saved, previous.platforms);
  requireValid((await client.read('latest')).digest === previous.digest,
    'L’image courante ne correspond plus à la référence de reprise');
}

export function pushDigest(output) {
  const matches = [...output.matchAll(/\bdigest:\s+(sha256:[0-9a-f]{64})\b/g)];
  requireValid(matches.length === 1, 'Empreinte de publication absente ou ambiguë');
  return matches[0][1];
}

// Docker classique expose souvent la configuration comme ID, containerd le manifeste.
export function localImage(build, inspection, arch, revision, version) {
  requireValid(Array.isArray(inspection) && inspection.length === 1 &&
    architectures.includes(arch), 'Une seule image native est attendue');
  const [local] = inspection;
  requireValid(local.Os === 'linux' && local.Architecture === arch, 'Plateforme locale incorrecte');
  if (revision !== undefined || version !== undefined) {
    const labels = local.Config?.Labels;
    requireValid(/^[0-9a-f]{40}$/.test(revision) && stable(version) &&
      labels?.['org.opencontainers.image.revision'] === revision &&
      labels['org.opencontainers.image.version'] === version, 'Labels de publication incorrects');
  }
  const manifest = build['containerimage.digest'];
  const built = build['containerimage.descriptor'];
  for (const descriptor of [built, local.Descriptor]) {
    if (descriptor === undefined) continue;
    requireValid(digest(manifest) && descriptor.digest === manifest &&
      images.includes(descriptor.mediaType) && (!descriptor.platform ||
        (descriptor.platform.os === 'linux' && descriptor.platform.architecture === arch)),
      'Descripteur local différent du manifeste construit');
  }
  if (built && local.Descriptor) {
    requireValid(built.mediaType === local.Descriptor.mediaType &&
      built.size === local.Descriptor.size, 'Descripteurs locaux contradictoires');
  }
  const declared = build['containerimage.config.digest'];
  const annotation = local.Descriptor?.annotations?.['config.digest'];
  const config = declared === undefined ? annotation : declared;
  requireValid(digest(config) && (annotation === undefined || config === annotation) &&
    (declared !== undefined || config !== manifest), 'Configuration absente ou contradictoire');
  const id = local.Id;
  requireValid(digest(id) && (id === config || id === manifest), 'Identifiant local incohérent');
  return {id, config};
}

export async function verifyNative(client, ref, config, pushed, localId) {
  const manifest = await client.read(ref);
  requireValid(manifest.digest === pushed, 'Le registre ne renvoie pas le manifeste poussé');
  // Selon le magasin local, l’ID désigne la configuration ou le manifeste natif.
  requireValid(localId === config || localId === pushed, 'L’identifiant de l’image locale a changé');
  requireValid(images.includes(manifest.mediaType) && digest(config) &&
    manifest.data.config?.digest === config, 'La configuration de l’image testée a changé');
  return manifest.digest;
}

export async function promote(client, previous, next, candidate) {
  await checkPrevious(client, previous, next);
  const index = await client.read(candidate);
  const revision = 'sha-' + next.revision;
  const targets = new Map();
  for (const [arch, child] of await readChildren(client, index, next.platforms)) {
    targets.set(revision + '-' + arch, child);
  }
  targets.set(revision, index);

  // Refuser tout conflit avant la première écriture, puis revérifier à chaque étape.
  async function missing(ref, manifest) {
    const current = await client.read(ref, true);
    requireValid(!current || current.digest === manifest.digest, 'Tag déjà attribué ' + ref);
    return !current;
  }
  async function checkRelease() {
    for (const [ref, manifest] of targets) {
      requireValid((await client.read(ref)).digest === manifest.digest, 'Tag modifié ' + ref);
    }
    await readChildren(client, index, next.platforms);
    await checkPrevious(client, previous, next);
  }
  await missing(next.version, index);
  for (const [ref, manifest] of targets) await missing(ref, manifest);
  for (const [ref, manifest] of targets) {
    if (await missing(ref, manifest)) await client.write(ref, manifest);
  }
  await checkRelease();
  if (await missing(next.version, index)) await client.write(next.version, index);
  targets.set(next.version, index);
  await checkRelease();
  await client.write('latest', index);
  return index.digest;
}

async function main(mode, env, args) {
  if (mode === 'local') {
    requireValid(args.length === 3 || args.length === 5,
      'Usage local METADONNEES INSPECTION ARCH [REVISION VERSION]');
    const [build, inspect, arch, revision, version] = args;
    const {id, config} = localImage(JSON.parse(readFileSync(build)), JSON.parse(readFileSync(inspect)),
      arch, revision, version);
    process.stdout.write('id=' + id + '\nconfig=' + config + '\n');
    return;
  }
  requireValid(['guard', 'native', 'publish'].includes(mode), 'Mode inconnu');
  requireValid(env.IMAGE === image && env.GITHUB_ACTOR && env.TOKEN, 'Contexte de publication absent');
  const previous = JSON.parse(readFileSync(new URL('./previous-release.json', import.meta.url)));
  const credentials = Buffer.from(env.GITHUB_ACTOR + ':' + env.TOKEN).toString('base64');
  const access = mode === 'publish' ? 'pull,push' : 'pull';
  const auth = await fetch('https://ghcr.io/token?service=ghcr.io&scope=repository:' + repository + ':' + access,
    {headers:{Authorization:'Basic ' + credentials}, redirect:'error', signal:AbortSignal.timeout(20000)});
  requireValid(auth.status === 200, 'Accès au registre refusé');
  const {token} = await auth.json();
  requireValid(token, 'Accès au registre absent');
  const client = registry(token);
  const next = {version:env.VERSION, revision:env.GITHUB_SHA,
    platforms:{amd64:env.AMD64, arm64:env.ARM64}};
  if (mode === 'guard') {
    await checkPrevious(client, previous, next);
  } else if (mode === 'native') {
    requireValid(architectures.includes(env.ARCH), 'Architecture inconnue');
    const pushed = pushDigest(readFileSync(0, 'utf8'));
    const result = await verifyNative(client, env.STAGING, env.CONFIG_DIGEST, pushed, env.TESTED_ID);
    appendFileSync(env.GITHUB_OUTPUT, env.ARCH + '=' + result + '\n');
  } else {
    const result = await promote(client, previous, next, env.CANDIDATE);
    appendFileSync(env.GITHUB_STEP_SUMMARY, [
      'Image de reprise ' + previous.version + ' • ' + previous.digest,
      'Image publiée ' + next.version + ' • ' + result,
      'Révision ' + next.revision,
      ...architectures.map(arch => 'next-portail-' + arch + '.spdx.json • ' + next.platforms[arch])
    ].join('\n\n') + '\n');
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv[2], process.env, process.argv.slice(3)).catch(error => {
    console.error(error instanceof PromotionError ? error.message : 'Erreur de registre ou de métadonnées.');
    process.exitCode = 1;
  });
}
