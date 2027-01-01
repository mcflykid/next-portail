#!/usr/bin/env node
// T10. Depuis la racine, après compilation du collecteur de la révision testée.
// Ni réseau ni réglages locaux. Chaque bloc est un fichier complet, tel que copié.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawnSync} = require('node:child_process');
const {createHash} = require('node:crypto');
const {inflateSync} = require('node:zlib');

// 33 captures relues sur la démo en alvéoles de 5ca0442. Une régénération du manifeste seule ne vaut pas revue.
const approved = '4682159e38945f8a7566bb7372d678d6b13a4c3bafb0cd3b8397c8b0fa659d04';
const readmes = ['README.md', 'README.en.md'];
const signatures = {
  'docs/identite/next-portail.svg': '7ece75da6df08081c3f329148fcd833136a23bf393ab709ab5f1eb5351c06f90',
  'docs/identite/next-portail-sur-sombre.svg': '8f785edef7a37b72ff010c0455663a44e0cce8d3995dd60476eeb533ebfff736'
};
const signature = `<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/identite/next-portail-sur-sombre.svg">
    <img alt="Next Portail" width="424" src="./docs/identite/next-portail.svg">
  </picture>
</h1>`.split('\n');
const dimensions = {
  'docs/dashboard.png': '1440x910', 'docs/weather.png': '390x844',
  agregarr: '300x334', airvpn: '638x688', alerts: '808x688', beszel: '300x334', bookorbit: '884x840',
  c411: '638x688', 'c411-site': '300x334', clock: '300x334', cloudflare: '300x334', cpu: '638x688',
  deemix: '638x688', dockhand: '638x688', dsm: '638x688', 'freebox-delta': '638x688', freetv: '300x334',
  freshrss: '300x334', github: '300x334', homebridge: '300x334', myelectricaldata: '638x688', plex: '638x524',
  posterizarr: '300x334', prowlarr: '300x334', radarr: '638x688', raid: '638x688', ram: '638x688',
  releases: '638x398', seerr: '638x688', sonarr: '638x688', storage: '638x688', tautulli: '638x688', weather: '638x616'
};
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

// Node 20 ne fournit pas encore zlib.crc32.
const crcTable = Uint32Array.from({length: 256}, (_, n) => {
  for (let bit = 0; bit < 8; bit++) n = (n >>> 1) ^ ((n & 1) ? 0xedb88320 : 0);
  return n;
});

function checkPng(bytes, file) {
  if (bytes.toString('hex', 0, 8) !== '89504e470d0a1a0a') throw Error('signature PNG invalide');
  let offset = 8;
  function chunk(type, length) {
    if (offset + 12 > bytes.length) throw Error('PNG tronqué');
    const size = bytes.readUInt32BE(offset);
    const end = offset + 8 + size;
    if (bytes.toString('latin1', offset + 4, offset + 8) !== type ||
        (length !== undefined && size !== length) || end + 4 > bytes.length)
      throw Error('bloc PNG inattendu ou tronqué, ' + type + ' attendu');
    let crc = 0xffffffff;
    for (let i = offset + 4; i < end; i++) crc = (crc >>> 8) ^ crcTable[(crc ^ bytes[i]) & 255];
    if (((~crc) >>> 0) !== bytes.readUInt32BE(end)) throw Error('CRC PNG invalide');
    const data = bytes.subarray(offset + 8, end);
    offset = end + 4;
    return data;
  }

  const header = chunk('IHDR', 13);
  const width = header.readUInt32BE(0), height = header.readUInt32BE(4);
  const key = file.startsWith('docs/previews/') ? path.basename(file, '.png') : file;
  if (width + 'x' + height !== dimensions[key] || header.toString('hex', 8) !== '0806000000')
    throw Error('dimensions ou format RGBA 8 bits invalides');
  // Seul profil présent dans les originaux. EXIF ne contient que sRGB, largeur et hauteur.
  const exif = '4d4d002a00000008000187690004000000010000001a000000000003a00100030000000100010000' +
    'a002000400000001' + header.toString('hex', 0, 4) + 'a003000400000001' + header.toString('hex', 4, 8) + '00000000';
  if (chunk('sRGB', 1)[0] !== 0 || chunk('eXIf', 68).toString('hex') !== exif)
    throw Error('métadonnées PNG non conformes');
  const data = [chunk('IDAT')];
  while (bytes.toString('latin1', offset + 4, offset + 8) === 'IDAT') data.push(chunk('IDAT'));
  chunk('IEND', 0);
  if (offset !== bytes.length) throw Error('données après IEND');
  const compressed = Buffer.concat(data);
  const stride = 1 + width * 4, size = height * stride;
  const {buffer, engine} = inflateSync(compressed, {info: true, maxOutputLength: size});
  if (engine.bytesWritten !== compressed.length || buffer.length !== size) throw Error('taille des pixels PNG incohérente');
  for (let i = 0; i < size; i += stride) if (buffer[i] > 4) throw Error('filtre PNG invalide');
}

function checkPreviews(root, expected, errors) {
  const manifest = fs.readFileSync(path.join(root, 'docs/previews.sha256'));
  if (sha256(manifest) !== approved) errors.push('docs/previews.sha256 — manifeste non approuvé');
  const rows = manifest.toString('utf8').split('\n');
  if (rows.length !== expected.length + 1 || rows.at(-1) !== '') errors.push('inventaire PNG incomplet ou inattendu');
  const found = new Set(), hashes = new Set();
  function visit(dir) {
    for (const entry of fs.readdirSync(path.join(root, dir), {withFileTypes: true})) {
      const file = dir + '/' + entry.name;
      if (entry.isSymbolicLink() || (dir === 'docs/previews' && !expected.includes(file)) ||
          (dir === 'docs/identite' && !Object.hasOwn(signatures, file))) {
        errors.push('docs — lien symbolique ou fichier inattendu');
      } else if (entry.isDirectory()) visit(file);
      else if (/\.png$/i.test(file)) {
        if (!entry.isFile() || !expected.includes(file)) errors.push('docs — PNG inattendu');
        else found.add(file);
      }
    }
  }
  visit('docs');
  for (const [index, file] of expected.entries()) {
    if (!found.has(file)) {
      errors.push(file + ' — aperçu absent');
      continue;
    }
    const source = path.join(root, file);
    if (fs.statSync(source).size > 2 * 1024 * 1024) {
      errors.push(file + ' — PNG trop volumineux');
      continue;
    }
    const bytes = fs.readFileSync(source), hash = sha256(bytes);
    if (hashes.has(hash)) errors.push(file + ' — aperçu en double');
    hashes.add(hash);
    if (rows[index] !== hash + '  ' + file) errors.push(file + ' — SHA-256 ou identité incorrecte');
    try { checkPng(bytes, file); } catch (error) {
      errors.push(file + ' — ' + (error.code ? 'flux PNG invalide' : error.message));
    }
  }
}

// Les extraits shell et dotenv ne constituent pas des liens ni des titres Markdown.
function markdown(file, contents, errors) {
  const yaml = [], text = [];
  const lines = contents.split(/\r?\n/);
  // Seul le titre exact des deux index peut contenir ces balises HTML.
  if (readmes.includes(file)) {
    if (lines[signature.length] !== '' || !signature.every((line, i) => line === lines[i])) {
      errors.push(file + ' — signature attendue pour les deux thèmes');
    } else {
      lines.fill('', 0, signature.length);
      lines[0] = '# Next Portail';
    }
  }
  let fence;
  for (const [index, line] of lines.entries()) {
    if (fence) {
      if (fence.end.test(line)) {
        if (fence.yaml) yaml.push({label: file + ' ligne ' + fence.start, value: fence.lines.join('\n') + '\n'});
        fence = undefined;
      } else fence.lines.push(line);
      continue;
    }
    const match = line.match(/^ {0,3}(`{3,}|~{3,})[ \t]*([\w+-]*)[ \t]*$/);
    if (!match) text.push(line);
    else fence = {
      start: index + 1, lines: [], yaml: /^ya?ml$/i.test(match[2]),
      end: new RegExp('^ {0,3}' + match[1][0] + '{' + match[1].length + ',}[ \\t]*$')
    };
  }
  if (fence) errors.push(file + ' — bloc de code non terminé');
  const headings = text.flatMap(line => {
    const title = line.match(/^ {0,3}#{1,6}[ \t]+(.+)$/);
    return title ? [title[1].trim().toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-')] : [];
  });
  return {yaml, text: text.join('\n'), headings};
}

// Sous-ensemble volontairement strict : liens en ligne, code simple et volets des fiches.
// Une référence, du HTML libre ou une autre forme non contrôlée font échouer la recette.
function links(file, text, previews, isFile, page, errors) {
  const files = new Set(), images = new Set(), destinations = new Set();
  const unsupported = file + ' — syntaxe Markdown ou HTML non prise en charge';
  if (/\\[`!\[\]]|``|^ {0,3}~{3,}|^(?: {4}| {0,3}\t).*[\[\]<>]/m.test(text)) errors.push(unsupported);
  const prose = text.replace(/^<\/?details>$|^<summary>[^<>\[\]`]+<\/summary>$/gm, '').replace(/`[^`\n]+`/g, ' ');
  const inline = /(!?)\[[^\[\]<>\n]*\]\(([^<>\[\]()\\\s"']+)\)/g;
  if (/[\[\]<>`]/.test(prose.replace(inline, ''))) errors.push(unsupported);
  for (const [, image, ref] of prose.matchAll(inline)) {
    if (/^https?:\/\//i.test(ref)) {
      if (image) errors.push(file + ' — visuel distant');
      else if (!URL.canParse(ref)) errors.push(file + ' — URL incorrecte');
      continue;
    }
    const parts = ref.match(/^([A-Za-z0-9._/-]*)(?:#([\p{L}\p{N}_-]+))?$/u);
    if (!parts || path.isAbsolute(parts[1])) {
      errors.push(file + ' — destination non prise en charge');
      continue;
    }
    const [, target, anchor] = parts;
    const local = target ? path.join(path.dirname(file), target) : file;
    if (local === '..' || local.startsWith('../') || !isFile(local)) {
      errors.push(file + ' — lien local absent');
      continue;
    }
    files.add(local);
    if (image) {
      if (anchor || !previews.includes(local)) errors.push(file + ' — visuel non approuvé');
      else if (images.has(local)) errors.push(file + ' — visuel en double');
      else images.add(local);
    } else destinations.add(anchor ? local + '#' + anchor : local);
    if (anchor && (!local.endsWith('.md') || !page(local).headings.includes(anchor)))
      errors.push(file + ' — section absente');
  }
  return {files, images, destinations};
}

// Exiger le cadran dans la liste des modules, pas dans une catégorie ou un raccourci.
function activates(yaml, id) {
  const entry = new RegExp('^\\s*-\\s*\\{?\\s*id:\\s*' + id + '(?=\\s|,|\\}|$)', 'm');
  return yaml.some(({value}) => entry.test(value.split(/^modules:\s*$/m)[1]?.split(/^\S/m)[0] || ''));
}

// Les manifestes indiquent les accès nécessaires à chaque source, y compris les
// deux branches des ajouts partagés. Quelques options ne conditionnent pas la collecte.
function variables(id, spec, owner, source) {
  const suffix = name => name.toUpperCase().replaceAll('-', '_');
  const names = new Set(Object.values(spec.requires || {}).flat());
  if (owner !== id) {
    for (const key of source.requires[id] || source.requires[owner]) names.add(key);
  }
  if (spec.url) {
    names.add('PORTAL_MODULES');
    names.add('NEXT_LINK_' + suffix(id));
  }
  if (source.refreshSeconds && source.sources?.length) names.add('NEXT_REFRESH_' + suffix(owner));
  if (names.has('NEXT_BESZEL_URL')) names.add('BESZEL_SYSTEM_ID');
  const options = {
    airvpn: ['GLUETUN_CONTAINER'], clock: ['TZ'], raid: ['PORTAL_MD'],
    storage: ['BESZEL_VOLUME'], weather: ['TZ', 'WEATHER_DAYS']
  };
  for (const key of options[id] || []) names.add(key);
  for (const service of ['radarr', 'sonarr']) {
    if (id === 'releases' || id === service) {
      names.add('NEXT_' + suffix(service) + '_URL');
      names.add(suffix(service) + '_API');
    }
  }
  return names;
}

function checkCard(file, id, text, destinations, registry, model, errors) {
  const spec = registry.get(id);
  const [owner, source] = [...registry].find(([, item]) => item.usedBy?.includes(id)) || [id, spec];
  const shortcut = spec.url && !source.sources?.length;
  const report = message => errors.push(file + ' — ' + message);
  const body = text.split(/^<details>$/m)[0].replace(/^(?: {4}| {0,3}\t).*$/gm, '');
  const titles = [...body.matchAll(/^ {0,3}#[ \t]+(.+)$/gm)];
  if (titles.length !== 1 || titles[0][1].trim() !== (spec.name || spec.dial?.[1])) report('nom du module incorrect');
  const [intro, ...parts] = body.split(/^ {0,3}##[ \t]+(.+?)[ \t]*$/m);
  if (!/\p{L}/u.test(intro.replace(/^ {0,3}#.*$/gm, '').replace(/!?\[.*?\]\(.*?\)/g, ''))) report('usage absent');
  const sections = new Map();
  for (let i = 0; i < parts.length; i += 2) sections.set(parts[i], parts[i + 1]);
  const actions = sections.get(shortcut ? 'Raccourci' : 'Sur la grille') || '';
  const access = sections.get('Accès et données') || '';
  if (!access.trim()) report('rubrique Accès et données absente ou vide');

  // Ce contrôle signale une rubrique vidée. La justesse des explications reste à relire.
  if (!/clic|cliqu|touch|entrée|appu/i.test(actions)) report('interaction absente');
  if (!/fenêtre/i.test(actions) || !['S', 'M', 'L', 'XL'].every(size => actions.includes('`' + size + '`')))
    report('fenêtre ou tailles absentes');
  const rights = shortcut ? /autorisation|permission|jeton|clé|\bAPI\b/i : /autoris|accord|droit|compte|lecture|lire|accès|clé/i;
  if (!rights.test(access)) report('droits non précisés');
  if (!/échec|erreur|refus|manqu|expir|ancien|retard|inconnu|indisponible|incomplet|absen|vérifi|partiel/i.test(access))
    report('incident ou indisponibilité non précisé');
  if (!access.includes('`lien`')) report('champ lien non documenté');
  const targets = ['README.md#modules', 'docs/guide.md', 'docs/guide.md#modifier-la-configuration'];
  if (!shortcut && id !== 'clock') targets.push('docs/guide.md#fenêtres-et-gestes', 'docs/guide.md#fraîcheur-des-relevés');
  if (id === 'alerts') targets.push('docs/alertes.md');
  for (const target of targets) if (!destinations.has(target)) report('lien attendu vers ' + target);

  const required = variables(id, spec, owner, source);
  const names = section => new Set([...section.matchAll(/`([A-Z][A-Z_0-9]*)(?:=[^`\n]*)?`/g)].map(match => match[1]));
  const mentioned = names(access);
  for (const name of required) if (!mentioned.has(name)) report('variable attendue ' + name);
  for (const name of names(text)) {
    if ((name.includes('_') || required.has(name)) && !model.has(name)) report('variable inconnue dans .env.example');
    else if (/^NEXT_(LINK|REFRESH)_/.test(name) && !required.has(name)) report('variable d’un autre module');
  }
}

function audit(directory) {
  const root = fs.realpathSync(directory);
  const errors = [], examples = [], pages = new Map();
  function isFile(file) {
    const source = path.join(root, file);
    return fs.lstatSync(source, {throwIfNoEntry: false})?.isFile() && fs.realpathSync.native(source) === source;
  }
  const read = file => fs.readFileSync(path.join(root, file), 'utf8');
  function page(file) {
    if (!pages.has(file)) pages.set(file, markdown(file, read(file), errors));
    return pages.get(file);
  }

  const registry = new Map();
  for (const entry of fs.readdirSync(path.join(root, 'site/modules'), {withFileTypes: true})) {
    if (entry.isDirectory()) registry.set(entry.name, JSON.parse(read('site/modules/' + entry.name + '/module.json')));
  }
  const ids = [...registry.keys()].filter(id => !registry.get(id).usedBy).sort();
  const model = new Set();
  if (!isFile('.env.example')) errors.push('.env.example — modèle absent');
  else for (const [, name] of read('.env.example').matchAll(/^([A-Z][A-Z_0-9]*)=/gm)) model.add(name);
  const previews = ['docs/dashboard.png', 'docs/weather.png', ...ids.map(id => 'docs/previews/' + id + '.png')].sort();
  if (!isFile('docs/previews.sha256')) errors.push('docs/previews.sha256 — manifeste absent');
  else checkPreviews(root, previews, errors);
  for (const [file, hash] of Object.entries(signatures)) {
    const source = path.join(root, file);
    if (!isFile(file)) errors.push(file + ' — signature absente');
    else if (fs.statSync(source).size > 8192 || sha256(fs.readFileSync(source)) !== hash)
      errors.push(file + ' — signature non approuvée');
  }

  const expected = ids.map(id => 'docs/modules/' + id + '.md');
  const modules = path.join(root, 'docs/modules');
  const actual = fs.existsSync(modules) ? fs.readdirSync(modules)
    .filter(name => name.endsWith('.md')).map(name => 'docs/modules/' + name) : [];
  if (actual.some(file => !expected.includes(file))) errors.push('docs/modules — fiche sans cadran');
  for (const file of [...readmes, 'README.fr.md', 'docs/guide.md', 'docs/alertes.md', 'docs/restauration.md',
    'docs/benchmark.md', 'docs/composants.md', ...expected]) {
    if (!isFile(file)) {
      errors.push(file + ' — document absent');
      continue;
    }
    const {yaml, text} = page(file);
    examples.push(...yaml);
    const {files, images, destinations} = links(file, text, previews, isFile, page, errors);
    if (readmes.includes(file)) {
      const missing = expected.filter(page => !files.has(page));
      if (missing.length) errors.push(file + ' — ' + missing.length + ' fiches absentes de l’index');
      if (!images.has('docs/dashboard.png')) errors.push(file + ' — grille de démonstration absente');
      if (!images.has('docs/weather.png')) errors.push(file + ' — aperçu mobile de la météo absent');
    }
    if ((file === 'docs/guide.md' || file === 'docs/alertes.md') && !yaml.length)
      errors.push(file + ' — exemple YAML absent');
    if (file === 'docs/alertes.md' && yaml.length && !activates(yaml, 'alerts'))
      errors.push(file + ' — aucun exemple n’active ce module');
    if (expected.includes(file)) {
      const id = path.basename(file, '.md');
      checkCard(file, id, text, destinations, registry, model, errors);
      if (images.size !== 1 || !images.has('docs/previews/' + id + '.png'))
        errors.push(file + ' — aperçu du module absent ou incorrect');
      if (!activates(yaml, id)) errors.push(file + ' — aucun exemple n’active ce module');
    }
  }
  return {errors, examples, count: ids.length};
}

function main() {
  if (process.argv.length > 3) throw Error('Usage : node tests/examples.cjs [binaire]');
  const binary = path.resolve(process.argv[2] || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'next-portal'));
  const {errors, examples, count} = audit('.');
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'next-examples-'));
  function validate(label, yaml, expected = 0) {
    const file = path.join(folder, 'config.yaml');
    fs.writeFileSync(file, yaml, {mode: 0o600});
    const result = spawnSync(binary, ['--check-config', file], {env: {}, timeout: 10000});
    if (result.error || result.signal) throw Error('Validateur Rust absent ou interrompu');
    if (result.status !== expected) errors.push(label + ' — résultat inattendu de --check-config');
  }

  try {
    const model = fs.readFileSync('config.example.yaml', 'utf8');
    validate('config.example.yaml', model);
    validate('Document incomplet accepté', model.replace(/\n\.\.\.\s*$/, '\n'), 1);
    for (const {label, value} of examples) validate(label, value);
    if (errors.length) {
      for (const error of new Set(errors)) console.error(error);
      process.exitCode = 1;
    } else console.log(count + ' fiches, ' + (examples.length + 1) + ' configurations Rust, liens et aperçus locaux vérifiés.');
  } finally {
    fs.rmSync(folder, {recursive: true, force: true});
  }
}

if (require.main === module) main();
module.exports = {audit};
