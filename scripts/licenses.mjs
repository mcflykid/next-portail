// Depuis la racine, sans téléchargement. Voir THIRD_PARTY.md pour la régénération.
import {createHash} from 'node:crypto';
import {existsSync, readFileSync, readdirSync, realpathSync, writeFileSync} from 'node:fs';
import {basename, dirname, join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {noticeDigests, probeNotice, probePackages, probeSource, releaseURL, source as archive} from './distribution.mjs';
import {gunzipSync} from 'node:zlib';

const registry = 'registry+https://github.com/rust-lang/crates.io-index';
const output = 'licenses/cargo.txt';
const read = file => readFileSync(file, 'utf8');
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const header = 'Cargo.lock — nom, version, SHA-256 de l’archive, licence déclarée\n' +
  'Sous chaque paquet figurent les SHA-256 et chemins des notices. Les textes identiques sont réunis.\n' +
  'SHA-256 de l’index ';
const separator = '\n=== ';
class Invalid extends Error {}
function requireThat(ok, message) {
  if (!ok) throw new Invalid(message);
}

// Sous-ensemble du TOML produit par Cargo pour ce projet, sans dépendance de lecture.
function locked(lock,root='next-portal',expectedVersion) {
  const [preamble, ...blocks] = lock.replaceAll('\r\n','\n').split(/^\[\[package\]\]\n/m);
  requireThat(/^version = 4$/m.test(preamble), 'Version de Cargo.lock inconnue');
  const crates = new Map();
  let roots = 0;
  for (const block of blocks) {
    const [, name, version] = block.match(/^name = "([-\w]+)"\nversion = "([-\w.+]+)"\n/) ?? [];
    if (name === root && !/^(?:source|checksum) = /m.test(block)) {
      requireThat(expectedVersion === undefined || version === expectedVersion, 'Version Rust incohérente');
      roots++;
      continue;
    }
    const key = name + ' ' + version;
    const [, source, checksum] = block.match(/^source = "(.+)"\nchecksum = "([a-f0-9]{64})"$/m) ?? [];
    requireThat(name && source === registry && !crates.has(key), 'Paquet non reconnu ou répété dans Cargo.lock');
    crates.set(key, checksum);
  }
  requireThat(roots === 1 && crates.size, 'Cargo.lock incomplet');
  return crates;
}

function notice(path) {
  return /(?:^|\/)(?:licen[cs]e|unlicense|copying|copyright|notice|authors?)(?:[-_.][^/]*)?$/i.test(path)
    || /(?:^|\/)\.licenses\/[^/]+$/.test(path);
}

// Lire les entrées tar des .crate authentifiées, en mémoire, sans extraire de chemin.
export function readNotices(archive, crate, checksum, license) {
  requireThat(sha(archive) === checksum, 'Somme de l’archive Cargo incorrecte');
  const tar = gunzipSync(archive);
  const files = new Map();
  let longName, declared;
  for (let i = 0; i < tar.length && tar[i];) {
    const field = (offset, length) => tar.toString('utf8', i + offset, i + offset + length).split('\0')[0];
    const kind = field(156, 1);
    const name = longName ?? field(0, 100);
    const size = parseInt(field(124, 12), 8);
    requireThat(!field(345, 155) && size >= 0 && i + 512 + size <= tar.length, 'Archive Cargo non reconnue');
    const data = tar.subarray(i + 512, i + 512 + size);
    i += 512 + Math.ceil(size / 512) * 512;
    if (kind === 'L') {
      longName = data.toString().split('\0')[0];
      continue;
    }
    longName = undefined;
    requireThat(kind === '0' && name.startsWith(crate + '/'), 'Entrée Cargo inattendue');
    const path = name.slice(crate.length + 1);
    if (path === 'Cargo.toml') declared = data.toString().match(/^license = "(.+)"$/m)?.[1];
    if (!notice(path)) continue;
    const text = data.toString();
    requireThat(!files.has(path) && data.equals(Buffer.from(text)), 'Notice répétée ou hors UTF-8');
    files.set(path, text);
  }
  requireThat(license === declared, 'Licence différente du manifeste Cargo archivé');
  return files;
}

function generate(lock, metadata) {
  const crates = locked(lock);
  const index = [], texts = new Map();
  for (const {source, name, version, license, manifest_path} of metadata.packages) {
    if (!source && name === 'next-portal') continue;
    const key = name + ' ' + version;
    const crate = name + '-' + version;
    const checksum = crates.get(key);
    const directory = dirname(manifest_path);
    const cache = dirname(directory);
    requireThat(checksum && source === registry && basename(directory) === crate &&
      basename(dirname(cache)) === 'src', 'Métadonnées incompatibles avec Cargo.lock');
    const archive = join(cache, '../../cache', basename(cache), crate + '.crate');
    const files = readNotices(readFileSync(archive), crate, checksum, license);
    index.push('@ ' + key + ' ' + checksum + ' ' + license + '\n' +
      [...files.keys()].sort().map(path => {
        const text = files.get(path);
        const hash = sha(text);
        texts.set(hash, text);
        return '  ' + hash + ' ' + path + '\n';
      }).join(''));
    crates.delete(key);
  }
  requireThat(!crates.size, 'Métadonnées Cargo incomplètes');
  const rows = index.sort().join('');
  return header + sha(rows) + '\n\n' + rows +
    [...texts.keys()].sort().map(hash => separator + hash + '\n' + texts.get(hash) + '\n').join('');
}

export function checkNotices(lock, text) {
  const crates = locked(lock);
  const [index, ...bodies] = text.split(separator);
  const needed = new Set();
  requireThat(index.startsWith(header), 'En-tête des notices absent');
  const records = index.slice(index.indexOf('\n\n') + 2);
  requireThat(index.startsWith(header + sha(records) + '\n\n'), 'Index des notices altéré');
  const rows = records.split(/^@ /m);
  requireThat(rows.shift() === '', 'Index des notices absent');
  for (const row of rows) {
    const [label, ...lines] = row.trimEnd().split('\n');
    const [,key,checksum] = label.match(/^([-\w]+ \S+) ([a-f0-9]{64}) [A-Za-z0-9().+ /-]+$/) ?? [];
    requireThat(key && crates.get(key) === checksum && lines.length, 'Entrée Cargo inconnue ou incomplète');
    crates.delete(key);
    const paths = new Set();
    for (const line of lines) {
      const [,hash,path] = line.match(/^  ([a-f0-9]{64}) ([-\w./]+)$/) ?? [];
      requireThat(path && notice(path) && !paths.has(path), 'Référence de notice invalide');
      paths.add(path);
      needed.add(hash);
    }
    requireThat([...paths].some(p => !/^AUTHORS$/i.test(p)) || key === 'r-efi 7.2.0',
      'Licence absente de l’archive, examen manuel requis');
  }
  requireThat(!crates.size, 'Paquet manquant dans les notices');
  for (const body of bodies) {
    const hash = body.slice(0, 64);
    const data = body.slice(65, -1);
    requireThat(body[64] === '\n' && body.endsWith('\n') && data.length &&
      needed.delete(hash) && sha(data) === hash, 'Texte de licence altéré ou sans référence');
  }
  requireThat(!needed.size, 'Texte de licence absent');
  return {packages: rows.length, texts: bodies.length};
}

export function checkIcons(icons) {
  const revision = 'a3b1928ca23eb004d33577c7473474aeb0d58bef';
  const base = 'https://github.com/homarr-labs/dashboard-icons/blob/' + revision + '/';
  const sources = new Set();
  for (const row of icons.split('\n').filter(line => line.startsWith('| ['))) {
    const [,id,url,format,digest] = row.match(/^\| \[([a-z0-9-]+)\]\(([^)]+)\) \| (SVG|PNG) \| `([a-f0-9]{64})` \|$/) ?? [];
    const ext = format?.toLowerCase();
    const file = id + '.' + ext;
    requireThat(id && !sources.has(id) && url === base + ext + '/' + file &&
      JSON.parse(read('site/modules/' + id + '/module.json')).icon === file &&
      sha(readFileSync('site/modules/' + id + '/' + file)) === digest, 'Origine ou contenu d’icône incorrect');
    sources.add(id);
  }
  requireThat(sources.size === 10 && icons.includes(base + 'LICENSE'), 'Inventaire Dashboard Icons incomplet');
  for (const id of readdirSync('site/modules')) {
    const spec = JSON.parse(read('site/modules/' + id + '/module.json'));
    if (spec.icon) requireThat(sources.has(id) || icons.includes('`' + id + '`'), 'Icône locale non attribuée');
  }
  const bell = JSON.parse(read('site/modules/alerts/module.json')).dial[3];
  const art = readdirSync('src/demo-art').sort();
  const covers = Buffer.concat(art.map(file => readFileSync('src/demo-art/' + file)));
  requireThat(art.length === 28 && icons.includes(sha(covers)) && icons.includes(sha(bell)),
    'Jaquettes ou cloche à revoir dans ICONS.md');
}

// Les relevés des deux architectures sont réexaminés lors de toute mise à jour
// des images de base. Contrôler chaque octet, y compris les fins de ligne amont.
export function checkDistribution(bytes = readFileSync) {
  function verifyList(folder, file, digest) {
    const list = bytes(folder + '/' + file);
    requireThat(sha(list) === digest, 'Inventaire de sources modifié');
    for (const line of list.toString().trimEnd().split('\n')) {
      const [,sum,path] = line.match(/^([a-f0-9]{64})  ([a-zA-Z0-9./_-]+)$/) ?? [];
      requireThat(sum && sha(bytes(folder + '/' + path)) === sum, 'Fichier de provenance altéré');
    }
  }
  verifyList('tools/sources/sonde','SHA256SUMS','2fd471185357f7afad5b248e4f671355508449e5ff9cb9f1368cc162dbb411ee');
  verifyList('tools/sources','KIT-SHA256SUMS','4720bf180eb4285116b3d705b5c4355e5790b2de6eedcf574bfd1a5a8d84de25');
  verifyList('licenses/rust','SHA256SUMS','4e7e12f6c8ea1f11119065458af64f0e6e6ae9fe192764d526355a6f3a26f8ad');
  const runtime = JSON.parse(bytes('licenses/rust/runtime.lock.json'));
  const targets = JSON.parse(bytes('tools/sources/kit/targets.json'));
  const dockerfile = bytes('Dockerfile').toString().replaceAll('\r\n','\n');
  const from = dockerfile.split('\n').filter(line => /^ *FROM\s/i.test(line));
  requireThat(from.length === 2 && from[0] === 'FROM ' + runtime.official_rust_image + ' AS builder' &&
    from[1] === 'FROM caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0',
    'Revoir la provenance des images de base');
  function component(dir, name) {
    const [pkg] = bytes(dir+'Cargo.toml').toString().replaceAll('\r\n','\n').split('\n[');
    const version = pkg.match(/^version = "([^"]+)"$/m)?.[1];
    requireThat(pkg.startsWith('[package]\n') && pkg.match(/^name = "([^"]+)"$/m)?.[1] === name &&
      version, 'Manifeste Rust incohérent');
    return {version, crates:locked(bytes(dir+'Cargo.lock').toString(), name, version)};
  }
  const {version, crates:portal} = component('', 'next-portal');
  const {version:probeVersion, crates:probe} = component('sonde/', 'next-portail-smart');
  const doc = bytes('THIRD_PARTY.md').toString();
  requireThat([...probe].every(([key,sum])=>portal.get(key)===sum),
    'Dépendance de Next Sonde non couverte par les notices Rust');
  const build = bytes('sonde/Dockerfile').toString().replaceAll('\r\n','\n');
  const probeBases = build.split('\n').filter(line => /^ *FROM\s/i.test(line));
  requireThat(probeBases.length===4 && probeBases[0]===from[0] &&
    probeBases[1]==='FROM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf AS base' &&
    probeBases[2]==='FROM base AS tools' && probeBases[3]==='FROM base' &&
    /^RUN apk add --no-cache smartmontools=7\.5-r0 && test -x \/usr\/sbin\/smartctl$/m.test(build) &&
    sha(bytes('tools/sources/sonde/packages.tsv'))===probePackages &&
    sha(bytes(probeNotice.path))===probeNotice.sha256 && doc.includes(']('+probeNotice.path+')') &&
    doc.includes(']('+releaseURL(probeVersion,probeSource.name)+')') && doc.includes(probeSource.sha256) &&
    doc.includes(String(probeSource.bytes).replace(/\B(?=(\d{3})+(?!\d))/g,' ')+' octets'),
    'Revoir la construction, les sources et les notices de Next Sonde');
  const size = String(archive.bytes).replace(/\B(?=(\d{3})+(?!\d))/g,' ');
  const link = '[Sources Alpine ' + targets.alpine + ' pour Next Portail ' + version + '](' + releaseURL(version) + ')';
  requireThat(archive.name === 'alpine-' + targets.alpine + '-sources.tar' &&
    doc.includes(link + ' · ' + size + ' octets, pour Linux amd64 et arm64.') &&
    doc.includes('](tools/sources/kit/USAGE.md)') && doc.includes(archive.sha256) &&
    bytes('tools/sources/kit/test_sources.py').toString().includes('SOURCES = "' + archive.sha256 + '"'),
    'Référence des sources Alpine incohérente');
  const checks = [targets.alpine_notice_sha256,targets.go_notice_sha256,runtime.notices_sha256];
  for (const [path,digest] of Object.entries(noticeDigests)) {
    requireThat(checks.shift() === digest && sha(bytes(path)) === digest &&
      doc.includes('](' + path + ')'), 'Notice de distribution absente ou altérée');
  }
  requireThat(!checks.length, 'Liste de notices incomplète');
}

function main([mode, source, ...rest]) {
  requireThat(!mode || (['--check', '--write'].includes(mode) && source && !rest.length),
    'Commande attendue — node scripts/licenses.mjs [--check|--write metadata.json]');
  const lock = read('Cargo.lock');
  const generated = source && generate(lock, JSON.parse(read(source)));
  const text = mode === '--write' ? generated : read(output);
  const result = checkNotices(lock, text);
  requireThat(!source || generated === text, 'Les notices diffèrent du cache Cargo');
  if (mode === '--write') writeFileSync(output, text);
  else {
    checkIcons(read('ICONS.md'));
    checkDistribution();
  }
  console.log(result.packages, 'paquets Cargo et', result.texts, 'textes distincts vérifiés');
}

const mainScript = process.argv[1];
if (import.meta.main ?? (mainScript && existsSync(mainScript) &&
    import.meta.url === pathToFileURL(realpathSync(mainScript)).href)) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(error instanceof Invalid ? error.message : 'Lecture des fichiers ou du cache impossible');
    process.exitCode = 1;
  }
}
