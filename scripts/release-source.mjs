// Exiger les sources accessibles aux destinataires avant le premier envoi de
// l’image. Ne jamais transmettre de jeton au serveur de téléchargement.
import {createHash} from 'node:crypto';
import {existsSync,realpathSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {repository,releaseURL,source,probeSource} from './distribution.mjs';

const api = 'https://api.github.com/repos/' + repository;
const web = 'https://github.com/' + repository;
const cdn = new Set(['release-assets.githubusercontent.com','objects.githubusercontent.com']);
const revision = value => typeof value === 'string' && /^[a-f0-9]{40}$/.test(value);
const positive = value => Number.isSafeInteger(value) && value > 0;
const reject = () => Error('Source publique absente, modifiée ou indisponible.');
function check(value) {
  if (!value) throw reject();
}

async function body(response,limit,consume) {
  const size = response.headers.get('content-length');
  check(response.status === 200 && response.body && (!size || (/^\d+$/.test(size) && Number(size)<=limit)));
  let total = 0;
  for await (const bytes of response.body) {
    total += bytes.length;
    check(total <= limit);
    consume(bytes);
  }
  check(!size || Number(size) === total);
  return total;
}

async function verifyBytes(url,request,archive) {
  const options = {headers:{'accept-encoding':'identity','cache-control':'no-cache'},
    redirect:'manual',signal:AbortSignal.timeout(120000)};
  let response = await request(url,options);
  if ([301,302,303,307,308].includes(response.status)) {
    await response.body?.cancel();
    const target = new URL(response.headers.get('location'));
    check(target.protocol === 'https:' && !target.username && !target.password && !target.port &&
      cdn.has(target.hostname));
    response = await request(target.href,options);
  }
  const hash = createHash('sha256');
  const bytes = await body(response,archive.bytes,chunk=>hash.update(chunk));
  check(bytes === archive.bytes && hash.digest('hex') === archive.sha256);
}

// L’injection explicite du transport et du petit jeu d’essai est réservée
// aux tests en mémoire. La commande et la promotion utilisent le gel versionné.
export function createVerifier(env,request=fetch,archives=[source,probeSource]) {
  const {GITHUB_REPOSITORY,GITHUB_SHA,GITHUB_REF,VERSION,SOURCE_PIN,TOKEN} = env;
  check(GITHUB_REPOSITORY === repository && GITHUB_REF === 'refs/heads/main' && revision(GITHUB_SHA));
  const tag = 'v'+VERSION;
  const targets=archives.map(archive=>({archive,url:releaseURL(VERSION,archive.name)}));
  const headers = {accept:'application/vnd.github+json','accept-encoding':'identity',
    'x-github-api-version':'2026-03-10','cache-control':'no-cache'};
  if (TOKEN) headers.authorization='Bearer '+TOKEN;
  async function get(path) {
    const response = await request(api+path,{headers,redirect:'manual',signal:AbortSignal.timeout(20000)});
    const parts=[];
    await body(response,2*1024*1024,part=>parts.push(part));
    return JSON.parse(Buffer.concat(parts).toString('utf8'));
  }
  async function identify() {
    const reference = await get('/git/ref/tags/'+tag);
    check(reference.ref === 'refs/tags/'+tag);
    let {object} = reference;
    // Un tag léger ou un seul tag annoté créé pour ce commit.
    if (object.type === 'tag') {
      check(revision(object.sha));
      const annotated = await get('/git/tags/'+object.sha);
      check(annotated.tag === tag && annotated.sha === object.sha);
      object = annotated.object;
    }
    check(object.type === 'commit' && object.sha === GITHUB_SHA);
    const release = await get('/releases/tags/'+tag);
    const published = release.published_at;
    check(positive(release.id) && release.tag_name === tag && release.draft === false &&
      release.prerelease === true && release.html_url === web+'/releases/tag/'+tag &&
      typeof published === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(published) &&
      new Date(published).toISOString() === published.replace('Z','.000Z') && Array.isArray(release.assets));
    const ids=targets.map(({archive,url})=>{
      const matches=release.assets.filter(a=>a.name===archive.name);
      const [asset]=matches;
      check(matches.length === 1 && positive(asset.id) && asset.state === 'uploaded' &&
        asset.size === archive.bytes && asset.digest === 'sha256:'+archive.sha256 &&
        asset.browser_download_url === url);
      return asset.id;
    });
    check(new Set(ids).size===ids.length);
    return [release.id,...ids].join(':');
  }

  let verified;
  async function verify(pin) {
    try {
      if (!pin) check(typeof SOURCE_PIN === 'string' && SOURCE_PIN.split(':').length===targets.length+1 &&
        SOURCE_PIN.split(':').every(id=>/^[1-9]\d*$/.test(id)));
      const identity = await identify();
      if (!pin) check(identity === SOURCE_PIN);
      if (verified !== undefined) check(identity === verified);
      // La disponibilité anonyme peut changer sans modification du tag ni de l’API.
      for(const {archive,url} of targets)await verifyBytes(url,request,archive);
      check(await identify() === identity);
      verified = identity;
      return pin ? identity : true;
    } catch {
      // Ne pas reprendre de message de transport ou d’URL signée dans la sortie.
      throw reject();
    }
  }
  return {pin:()=>verify(true),check:()=>verify(false)};
}

let release;
export function verifyRelease() {
  release ??= createVerifier(process.env);
  return release.check();
}

const entry = process.argv[1];
if (import.meta.main ?? (entry && existsSync(entry) && import.meta.url === pathToFileURL(realpathSync(entry)).href)) {
  try {
    check(process.argv.length===3);
    if (process.argv[2]==='pin') console.log('source='+await createVerifier(process.env).pin());
    else {
      check(process.argv[2]==='check');
      check(await verifyRelease() === true);
      console.log('Source publique et révision vérifiées.');
    }
  } catch {
    console.error(reject().message);
    process.exitCode = 1;
  }
}
