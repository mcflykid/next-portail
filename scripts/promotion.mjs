import {createHash} from 'node:crypto';
import {appendFileSync, existsSync, readFileSync, realpathSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

const repository = 'mcflykid/next-portail';
const image = 'ghcr.io/' + repository;
const architectures = ['amd64', 'arm64'];
const images = ['application/vnd.oci.image.manifest.v1+json',
  'application/vnd.docker.distribution.manifest.v2+json'];
const indexes = ['application/vnd.oci.image.index.v1+json',
  'application/vnd.docker.distribution.manifest.list.v2+json'];
const configs = ['application/vnd.oci.image.config.v1+json', 'application/vnd.docker.container.image.v1+json'];
const layers = ['application/vnd.oci.image.layer.v1.tar', 'application/vnd.oci.image.layer.v1.tar+gzip',
  'application/vnd.docker.image.rootfs.diff.tar', 'application/vnd.docker.image.rootfs.diff.tar.gzip'];
const digest = value => typeof value === 'string' && /^sha256:[0-9a-f]{64}$/.test(value);
const stable = value => typeof value === 'string' && /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(value);
const positive = value => Number.isSafeInteger(value) && value > 0;
const only = (item, keys) => item !== null && typeof item === 'object' && !Array.isArray(item) &&
  Object.keys(item).every(key => keys.includes(key));
const platform = (item, arch) => only(item, ['os', 'architecture', 'variant']) &&
  item.os === 'linux' && item.architecture === arch &&
  (item.variant === undefined || item.variant === (arch === 'arm64' ? 'v8' : 'v1'));
const descriptor = (item, types, extras=[]) => only(item, ['mediaType', 'digest', 'size', ...extras]) &&
  types.includes(item.mediaType) && digest(item.digest) && positive(item.size);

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
      if (Array.isArray(errors) && errors.length === 1 && errors[0]?.code === 'MANIFEST_UNKNOWN') return null;
    }
    requireValid(response.status === 200, 'Lecture impossible pour ' + ref);
    const bytes = new Uint8Array(await response.arrayBuffer());
    const actual = 'sha256:' + createHash('sha256').update(bytes).digest('hex');
    requireValid(response.headers.get('docker-content-digest') === actual &&
      (!digest(ref) || ref === actual), 'Empreinte incohérente pour ' + ref);
    const body = new TextDecoder('utf-8', {fatal:true, ignoreBOM:true}).decode(bytes);
    const data = JSON.parse(body);
    requireValid(data.schemaVersion === 2 && [...indexes, ...images].includes(data.mediaType) &&
      response.headers.get('content-type')?.split(';')[0].trim() === data.mediaType,
      'Manifeste invalide pour ' + ref);
    return {body, digest:actual, mediaType:data.mediaType, data};
  }
  async function write(ref, manifest) {
    // Même si la réponse du PUT a été perdue, relire une fois et ne jamais rejouer la bascule.
    let acknowledged = false, observed;
    try {
      const response = await send(ref, 'PUT', manifest);
      acknowledged = response.status === 201 && response.headers.get('docker-content-digest') === manifest.digest;
    } catch { /* Issue inconnue. */ }
    try {
      observed = (await read(ref)).digest;
    } catch { /* Relecture impossible. */ }
    requireValid(acknowledged && observed === manifest.digest, 'Publication non vérifiée pour ' + ref +
      '. Contrôler le registre avant toute reprise.');
  }
  return {read, write};
}

function checkNative(manifest, count, blobs=new Map()) {
  const data = manifest.data;
  requireValid(images.includes(manifest.mediaType) && only(data, ['schemaVersion', 'mediaType', 'config', 'layers']) &&
    descriptor(data.config, configs) && data.config.digest !== manifest.digest &&
    Array.isArray(data.layers) && data.layers.length > 0 && (count === undefined || data.layers.length === count) &&
    data.layers.every(layer => descriptor(layer, layers)), 'Configuration ou couches du manifeste natif invalides');
  // Une couche peut être commune aux deux plateformes. Elle doit conserver
  // sa taille et son encodage, même si elle ressort plusieurs fois.
  for (const item of [data.config,...data.layers]) {
    const prior = blobs.get(item.digest);
    requireValid(item.digest !== manifest.digest &&
      (!prior || (prior.size === item.size && prior.mediaType === item.mediaType)),
      'Descripteurs contradictoires pour une même empreinte');
    blobs.set(item.digest,item);
  }
}

async function readChildren(client, index, platforms, count) {
  const entries = index.data.manifests;
  requireValid(indexes.includes(index.mediaType) && only(index.data, ['schemaVersion', 'mediaType', 'manifests']) &&
    Array.isArray(entries) && only(platforms, architectures) &&
    entries.length === 2 && platforms.amd64 !== platforms.arm64,
    'Index différent des deux images Linux vérifiées');
  const children = new Map(), blobs = new Map();
  for (const arch of architectures) {
    const entry = entries.find(item => platform(item?.platform, arch));
    requireValid(descriptor(entry, images, ['platform']) && entry.digest === platforms[arch],
      'Architecture ou empreinte incorrecte pour ' + arch);
    blobs.set(entry.digest,entry);
  }
  // Réserver les deux manifestes avant toute couche, dans les deux sens.
  for (const arch of architectures) {
    const entry = blobs.get(platforms[arch]);
    const child = await client.read(entry.digest);
    requireValid(entry.mediaType === child.mediaType && entry.size === Buffer.byteLength(child.body),
      'Descripteur natif invalide pour ' + arch);
    checkNative(child,count,blobs);
    children.set(arch, child);
  }
  requireValid(children.get('amd64').data.config.digest !== children.get('arm64').data.config.digest,
    'Configuration identique pour les deux architectures');
  return children;
}

async function checkPrevious(client, previous, next, current=previous.digest) {
  requireValid(previous.image === image && digest(previous.digest) &&
    [next.revision, previous.revision].every(sha => /^[0-9a-f]{40}$/.test(sha)) &&
    next.revision !== previous.revision && stable(next.version) && stable(previous.version),
    'Révision ou version invalide');
  const parts = next.version.split('.').map(BigInt);
  const old = previous.version.split('.').map(BigInt);
  const difference = parts.findIndex((value, i) => value !== old[i]);
  requireValid(difference >= 0 && parts[difference] > old[difference], 'Version non croissante');
  const saved = await client.read(previous.digest);
  requireValid((await client.read(previous.version)).digest === previous.digest &&
    (await client.read('sha-' + previous.revision)).digest === previous.digest,
    'La version ou la révision de reprise a changé');
  await readChildren(client, saved, previous.platforms);
  requireValid((await client.read('latest')).digest === current,
    'L’image courante ne correspond plus à la référence attendue');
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
  requireValid(platform({os:local.Os, architecture:local.Architecture, variant:local.Variant},arch),
    'Plateforme locale incorrecte');
  if (revision !== undefined || version !== undefined) {
    const labels = local.Config?.Labels;
    requireValid(/^[0-9a-f]{40}$/.test(revision) && stable(version) &&
      labels?.['org.opencontainers.image.revision'] === revision &&
      labels['org.opencontainers.image.version'] === version, 'Labels de publication incorrects');
  }
  const manifest = build['containerimage.digest'];
  const built = build['containerimage.descriptor'];
  requireValid(manifest === undefined || digest(manifest), 'Empreinte de construction invalide');
  for (const item of [built, local.Descriptor]) {
    if (item === undefined) continue;
    requireValid(descriptor(item, images, ['platform', 'annotations']) && item.digest === manifest &&
      (item.platform === undefined || platform(item.platform, arch)),
      'Descripteur local différent du manifeste construit');
  }
  if (built && local.Descriptor) {
    requireValid(built.mediaType === local.Descriptor.mediaType &&
      built.size === local.Descriptor.size, 'Descripteurs locaux contradictoires');
  }
  const claims = [build['containerimage.config.digest'], built?.annotations?.['config.digest'],
    local.Descriptor?.annotations?.['config.digest']].filter(value => value !== undefined);
  const [config] = claims;
  requireValid(digest(config) && claims.every(value => value === config) &&
    ((!built && !local.Descriptor) || config !== manifest), 'Configuration absente ou contradictoire');
  const id = local.Id;
  requireValid(id === (local.Descriptor ? manifest : config), 'Identifiant local incohérent');
  return {id, config};
}

export async function verifyNative(client, ref, config, pushed, localId, layerCount) {
  requireValid(positive(layerCount), 'Nombre de couches du scan invalide');
  requireValid(digest(pushed) && (await client.read(ref)).digest === pushed,
    'Le registre ne renvoie pas le manifeste poussé');
  const manifest = await client.read(pushed);
  checkNative(manifest, layerCount);
  // Selon le magasin local, l’ID désigne la configuration ou le manifeste natif.
  requireValid(localId === config || localId === pushed, 'L’identifiant de l’image locale a changé');
  requireValid(manifest.data.config.digest === config, 'La configuration de l’image testée a changé');
  return manifest.digest;
}

export async function promote(client, previous, next, candidate, indexMetadata, verifyRelease) {
  requireValid(typeof verifyRelease === 'function', 'Contrôle des sources absent');
  requireValid(/^candidate-[0-9]+-[0-9]+$/.test(candidate) && next.probe?.metadata,
    'Candidat ou métadonnées de l’index de la sonde absents');
  const revision = 'sha-' + next.revision;
  const targets = new Map(), versions = new Map();

  async function readIndex(tag, metadata, platforms, count) {
    const built = metadata?.['containerimage.descriptor'];
    requireValid([image,image + ':' + tag].includes(metadata?.['image.name']) &&
      descriptor(built, indexes, ['annotations']) &&
      (metadata['containerimage.digest'] === undefined || metadata['containerimage.digest'] === built.digest),
      'Métadonnées de l’index assemblé absentes ou contradictoires');
    requireValid((await client.read(tag)).digest === built.digest, 'Index candidat modifié');
    const index = await client.read(built.digest);
    requireValid(index.mediaType === built.mediaType && Buffer.byteLength(index.body) === built.size,
      'Descripteur de l’index assemblé incohérent');
    return {index, children:await readChildren(client, index, platforms, count)};
  }
  async function pair() {
    const portal = await readIndex(candidate, indexMetadata, next.platforms, 11);
    const probe = await readIndex('sonde-' + candidate, next.probe.metadata, next.probe.platforms, 4);
    return {portal,probe};
  }
  await checkPrevious(client, previous, next);
  const {portal,probe} = await pair();
  const index = portal.index;
  const used = new Set(Object.values(previous.platforms));
  for (const [prefix, product] of [['',portal], ['sonde-',probe]]) {
    for (const [arch, child] of product.children) {
      requireValid(!used.has(child.digest), 'Réemploi d’une image de reprise ou d’une autre cible');
      used.add(child.digest);
      targets.set(prefix + revision + '-' + arch, child);
    }
  }
  targets.set('sonde-' + revision, probe.index);
  targets.set(revision, index);
  versions.set('sonde-' + next.version, probe.index);
  versions.set(next.version, index);

  // Refuser tout conflit avant la première écriture, puis revérifier à chaque étape.
  async function missing(ref, manifest) {
    const current = await client.read(ref, true);
    requireValid(!current || current.digest === manifest.digest, 'Tag déjà attribué ' + ref);
    return !current;
  }
  async function aliases(initial) {
    if (initial) for (const [ref, manifest] of versions) await missing(ref, manifest);
    for (const [ref, manifest] of targets) {
      if (initial) await missing(ref, manifest);
      else requireValid((await client.read(ref)).digest === manifest.digest, 'Tag modifié ' + ref);
    }
  }
  async function checkRelease(initial = false) {
    requireValid(await verifyRelease() === true, 'Contrôle des sources refusé');
    // Un téléchargement complet a pu laisser le temps à une autre publication
    // de déplacer un tag. Relire les alias après les contrôles plus coûteux.
    await pair();
    await checkPrevious(client, previous, next);
    await aliases(initial);
    requireValid((await client.read('latest')).digest === previous.digest, 'Tag latest modifié');
  }
  await aliases(true);
  await checkRelease(true);
  for (const [ref, manifest] of targets) {
    if (await missing(ref, manifest)) await client.write(ref, manifest);
  }
  await checkRelease();
  for (const [ref, manifest] of versions) {
    if (await missing(ref, manifest)) await client.write(ref, manifest);
    targets.set(ref, manifest);
  }
  await checkRelease();
  await client.write('latest', index);
  // Le registre ne fournit pas de transaction entre étiquettes. En cas de
  // lecture contradictoire après la bascule, arrêter et identifier l’état réel.
  try {
    await pair();
    await checkPrevious(client, previous, next, index.digest);
    await aliases(false);
    requireValid((await client.read('latest')).digest === index.digest, 'Tag latest modifié');
  } catch {
    throw new PromotionError('Publication non vérifiée après latest. Contrôler le registre avant toute reprise.');
  }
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
  const previous = JSON.parse(readFileSync(new URL('./rollback-release.json', import.meta.url)));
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
    const probe = env.STAGING?.startsWith('sonde-');
    requireValid(/^(sonde-)?build-[0-9]+-[0-9]+-(amd64|arm64)$/.test(env.STAGING) &&
      env.STAGING.endsWith('-' + env.ARCH) && env.LAYERS === (probe ? '4' : '11'),
      'Cible ou nombre de couches du scan absent ou invalide');
    const pushed = pushDigest(readFileSync(0, 'utf8'));
    const result = await verifyNative(client, env.STAGING, env.CONFIG_DIGEST, pushed, env.TESTED_ID,
      Number(env.LAYERS));
    appendFileSync(env.GITHUB_OUTPUT, (probe ? 'sonde_' : '') + env.ARCH + '=' + result + '\n');
  } else {
    requireValid(env.INDEX_METADATA, 'Métadonnées de l’index absentes');
    const metadata = JSON.parse(readFileSync(env.INDEX_METADATA));
    requireValid(env.SONDE_INDEX_METADATA, 'Métadonnées de l’index de la sonde absentes');
    next.probe = {metadata:JSON.parse(readFileSync(env.SONDE_INDEX_METADATA)),
      platforms:{amd64:env.SONDE_AMD64,arm64:env.SONDE_ARM64}};
    const result = await promote(client, previous, next, env.CANDIDATE, metadata, async () => {
      const {verifyRelease} = await import('./release-source.mjs');
      return verifyRelease();
    });
    appendFileSync(env.GITHUB_STEP_SUMMARY, [
      'Image de reprise ' + previous.version + ' • ' + previous.digest,
      'Image publiée ' + next.version + ' • ' + result,
      'Sonde ' + next.version + ' • ' + next.probe.metadata['containerimage.descriptor'].digest,
      'Révision ' + next.revision,
      ...architectures.map(arch => 'next-sonde-' + arch + '.spdx.json • ' + next.probe.platforms[arch]),
      ...architectures.map(arch => 'next-portail-' + arch + '.spdx.json • ' + next.platforms[arch])
    ].join('\n\n') + '\n');
  }
}

const mainScript = process.argv[1];
if (import.meta.main ?? (mainScript && existsSync(mainScript) &&
    import.meta.url === pathToFileURL(realpathSync(mainScript)).href)) {
  main(process.argv[2], process.env, process.argv.slice(3)).catch(error => {
    console.error(error instanceof PromotionError ? error.message : 'Erreur de registre ou de métadonnées.');
    process.exitCode = 1;
  });
}
