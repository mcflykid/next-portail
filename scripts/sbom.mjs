// Syft lit l’archive déjà vérifiée par evidence.mjs avec --source-name
// next-portail-ARCH et --source-version VERSION-REVISION-CONFIG_HEX.
// SBOM_BINARY_LAYER provient de la même vérification de l’archive.
import {createHash} from 'node:crypto';
import {closeSync,constants,existsSync,fstatSync,openSync,readSync,realpathSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {noticeDigests,probePackages,releaseURL} from './distribution.mjs';

const refusal = 'SBOM absent, illisible ou non conforme.';
const limit = 2 * 1024 * 1024;
const sha = data=>createHash('sha256').update(data).digest('hex');
const hex = (value,length)=>typeof value === 'string' && value.length === length &&
  /^[a-f0-9]+$/.test(value) && /[1-9a-f]/.test(value);
const digest = value=>typeof value === 'string' && value.startsWith('sha256:') && hex(value.slice(7),64);

function check(ok) {
  if (!ok) throw Error(refusal);
}

function read(file) {
  const fd = openSync(file,constants.O_RDONLY | constants.O_NONBLOCK | constants.O_NOFOLLOW);
  try {
    const before = fstatSync(fd,{bigint:true});
    check(before.isFile() && before.size > 0 && before.size <= limit);
    const bytes = Buffer.alloc(Number(before.size));
    for (let offset=0;offset<bytes.length;) {
      const count = readSync(fd,bytes,offset,bytes.length-offset);
      check(count);
      offset += count;
    }
    const after = fstatSync(fd,{bigint:true});
    check(after.size === before.size && after.ctimeNs === before.ctimeNs);
    return bytes;
  } finally {
    closeSync(fd);
  }
}

// Syft 1.58.0 sur les deux variantes Linux de Caddy 2.11.9. Ces SHA-256
// couvrent aussi les chemins, licences, descriptions, auteurs, CPE, PURL,
// sommes, identifiants, relations et attributs libres. Un changement de base
// ou de Syft exige une nouvelle revue des relevés des deux architectures.
const approved = Object.freeze({
  arm64:'58e2ff58934e8dcb76d152bfd494b7eb24c16bd4167de7d8309d0a9b5a9f6996',
  amd64:'52626ef5663170fe1f6f7ab14f14c33857b6dbb3fb67db4c2920a095031e47a1',
});

// Alpine et lecteur SMART de Next Sonde. Inventaire séparé du serveur web.
const probeProfiles = Object.freeze({
  amd64:'3322edf492733a2aa7f0e7ae0c940dcf619105019867a6ed7fad6152410b08e2',
  arm64:'1015f275be97f7bb273692c6eb71d3566bfa0798375cb4e8fecf0b7f538e1a09',
});

function notice(name) {
  const data = read(new URL('../'+name,import.meta.url));
  check(sha(data) === noticeDigests[name]);
  return data.toString('utf8');
}

function portalPackages(doc,apk) {
  const alpine = notice('licenses/alpine-3.24.4-NOTICE.txt');
  const go = notice('licenses/caddy-go.txt');
  const expected = new Map();
  const caddy = doc.files.find(file=>file.fileName === 'usr/bin/caddy');
  for (const [,name,version] of alpine.matchAll(/^([\w-]+)\t(\S+)\t[^\t\n]+\t\S+\t[0-9a-f]{40}$/gm)) {
    expected.set(name,{version,source:apk});
  }
  check(expected.size === 32);
  for (const [,name,version,sum] of go.matchAll(/^@ (\S+) (\S+) [0-9a-f]{64} h1:(\S+)$/gm)) {
    expected.set(name,{version,source:caddy,sum:Buffer.from(sum,'base64').toString('hex')});
  }
  check(expected.size === 32+147 && expected.get('github.com/caddyserver/caddy/v2').version === 'v2.11.9');
  expected.set('stdlib',{version:go.match(/^@ go (go[\d.]+) /m)[1],source:caddy});
  // Le module principal du binaire porte la pseudo-version Go de la construction.
  expected.set('caddy',{version:'v0.0.0-20261104230511-0d98caea58f7',source:caddy});
  return expected;
}

function sondePackages(apk) {
  const rows=read(new URL('../tools/sources/sonde/packages.tsv',import.meta.url));
  check(sha(rows)===probePackages);
  const expected=new Map();
  for(const row of rows.toString('utf8').trimEnd().split('\n')){
    const [name,version]=row.split('\t');
    expected.set(name,{version,source:apk});
  }
  check(expected.size===19 && expected.get('smartmontools').version==='7.5-r0');
  return expected;
}

function checkPackages(doc,root,probe) {
  const apk = doc.files.find(file=>file.fileName === 'lib/apk/db/installed');
  const expected = probe ? sondePackages(apk) : portalPackages(doc,apk);
  const contained = new Set(), origins = new Map();
  for (const edge of doc.relationships) {
    if (edge.relationshipType === 'CONTAINS' && edge.spdxElementId === root.SPDXID) {
      contained.add(edge.relatedSpdxElement);
    }
    if (edge.relationshipType === 'OTHER') origins.set(edge.spdxElementId,edge.relatedSpdxElement);
  }
  for (const pkg of doc.packages) {
    if (pkg === root) continue;
    const item = expected.get(pkg.name);
    check(item && pkg.versionInfo === item.version && contained.has(pkg.SPDXID) &&
      origins.get(pkg.SPDXID) === item.source.SPDXID);
    if (item.sum) check(pkg.checksums.length === 1 && pkg.checksums[0].algorithm === 'SHA256' &&
      pkg.checksums[0].checksumValue === item.sum);
    expected.delete(pkg.name);
  }
  check(expected.size === 0);
}

// Pour l’empreinte des éléments fixes, l’ordre des collections Syft est sans
// effet. Chaque occurrence reste présente, y compris les doublons.
function canonical(value) {
  if (Array.isArray(value)) return '['+value.map(canonical).sort().join(',')+']';
  if (!value || typeof value !== 'object') return JSON.stringify(value);
  return '{'+Object.keys(value).sort().map(key=>JSON.stringify(key)+':'+canonical(value[key])).join(',')+'}';
}

function inventoryDigest(doc,{arch,config,revision,version,layer,probe}) {
  const name = (probe?'next-sonde-':'next-portail-')+arch;
  check(doc.spdxVersion === 'SPDX-2.3' && doc.name === name);
  const namespace = 'https://anchore.com/syft/image/'+name+'-';
  check(typeof doc.documentNamespace === 'string' && doc.documentNamespace.startsWith(namespace) &&
    /^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(doc.documentNamespace.slice(namespace.length)));
  const {created} = doc.creationInfo;
  check(typeof created === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(created) &&
    new Date(created).toISOString() === created.slice(0,-1)+'.000Z');

  const root = doc.packages.find(pkg=>pkg.primaryPackagePurpose === 'CONTAINER');
  check(root.name === name && root.versionInfo === [version,revision,config.slice(7)].join('-'));
  // Le SHA-256 déclaré par Syft pour l’image est répété dans le PURL.
  // La version déclarée doit, elle, contenir la configuration mesurée.
  const checksum = root.checksums[0];
  const ref = root.externalRefs[0];
  check(checksum.algorithm === 'SHA256' && hex(checksum.checksumValue,64) &&
    ref.referenceType === 'purl' &&
    ref.referenceLocator === 'pkg:oci/'+name+'@sha256%3A'+checksum.checksumValue+'?arch='+arch);

  // Le SHA-1 de ce fichier est nul dans SPDX. Recouper le diff_id du binaire
  // avec celui de l’archive vérifiée et exiger le lien vers le vrai fichier.
  const program=probe?'next-sonde':'next-portal';
  const binary = doc.files.find(file=>file.fileName === 'usr/local/bin/'+program);
  check(binary.comment === 'layerID: '+layer && typeof binary.SPDXID === 'string' &&
    new RegExp('^SPDXRef-File-usr-local-bin-'+program+'-[0-9a-f]{16}$').test(binary.SPDXID));
  const edge = doc.relationships.find(r=>r.relatedSpdxElement === binary.SPDXID);
  check(edge.spdxElementId === root.SPDXID && edge.relationshipType === 'CONTAINS');
  checkPackages(doc,root,probe);

  // Seules ces huit valeurs vérifiées peuvent varier d’une génération à l’autre.
  delete doc.documentNamespace;
  delete doc.creationInfo.created;
  delete root.versionInfo;
  delete checksum.checksumValue;
  delete ref.referenceLocator;
  delete binary.comment;
  delete binary.SPDXID;
  delete edge.relatedSpdxElement;
  return sha(canonical(doc));
}

// La commande emploie toujours les empreintes approuvées. Les tests isolés
// passent uniquement les empreintes de leur jeu de données synthétique.
export function checkSBOM(bytes,proof,profiles=proof.probe?probeProfiles:approved) {
  const {arch,config,revision,version,layer} = proof;
  check(['amd64','arm64'].includes(arch) && digest(config) && digest(layer) && hex(revision,40));
  releaseURL(version);
  check(Buffer.isBuffer(bytes) && bytes.length <= limit);
  const doc = JSON.parse(new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(bytes));
  // La sortie spdx-json compacte et sa fin de ligne sont aussi le témoin
  // d’absence de clés dupliquées, de texte masqué ou d’encodage ambigu.
  check(bytes.equals(Buffer.from(JSON.stringify(doc)+'\n')));
  check(inventoryDigest(doc,proof) === profiles[arch]);
  return 'sbom=sha256:'+sha(bytes);
}

const entry = process.argv[1];
if (import.meta.main ?? (entry && existsSync(entry) && import.meta.url === pathToFileURL(realpathSync(entry)).href)) {
  try {
    check(process.argv.length === 7);
    const [file,arch,config,revision,version] = process.argv.slice(2);
    console.log(checkSBOM(read(file),{arch,config,revision,version,layer:process.env.SBOM_BINARY_LAYER}));
  } catch {
    console.error(refusal);
    process.exitCode = 1;
  }
}
