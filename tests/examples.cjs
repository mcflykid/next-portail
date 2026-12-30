#!/usr/bin/env node
// T10. Depuis la racine, après compilation du collecteur de la révision testée.
// Ni réseau ni réglages locaux. Chaque bloc est un fichier complet, tel que copié.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawnSync} = require('node:child_process');

if (process.argv.length > 3) throw Error('Usage : node tests/examples.cjs [binaire]');
const binary = path.resolve(process.argv[2] || path.join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'next-portal'));
const read = file => fs.readFileSync(file, 'utf8');
const errors = [];
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'next-examples-'));
let examples = 0;

function validate(label, yaml, expected = 0) {
  const file = path.join(folder, 'config.yaml');
  fs.writeFileSync(file, yaml, {mode: 0o600});
  const result = spawnSync(binary, ['--check-config', file], {env: {}, timeout: 10000});
  if (result.error || result.signal) throw Error('Validateur Rust absent ou interrompu');
  if (result.status !== expected) errors.push(label + ' — résultat inattendu de --check-config');
  if (!expected) examples++;
}

// Les extraits shell et dotenv ne constituent pas des liens Markdown.
function markdown(file) {
  const yaml = [], text = [];
  let fence;
  for (const [index, line] of read(file).split(/\r?\n/).entries()) {
    if (fence) {
      if (fence.end.test(line)) {
        if (fence.yaml) {
          const value = fence.lines.join('\n') + '\n';
          validate(file + ' ligne ' + fence.start, value);
          yaml.push(value);
        }
        fence = undefined;
      } else {
        fence.lines.push(line);
      }
      continue;
    }
    const match = line.match(/^\s*(`{3,}|~{3,})\s*(\S*)/);
    if (!match) text.push(line);
    else fence = {
      start: index + 1, lines: [], yaml: /^ya?ml$/i.test(match[2]),
      end: new RegExp('^\\s*' + match[1][0] + '{' + match[1].length + ',}\\s*$')
    };
  }
  if (fence) errors.push(file + ' — bloc de code non terminé');
  return {yaml, text: text.join('\n')};
}

function links(file, text) {
  const files = new Set(), images = new Set();
  for (const [, image, ref] of text.matchAll(/(!?)\[[^\]\n]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g)) {
    if (/^https?:\/\//.test(ref)) {
      if (image) errors.push(file + ' — visuel distant');
      continue;
    }
    const [target, anchor] = ref.split('#');
    const local = target ? path.join(path.dirname(file), decodeURIComponent(target)) : file;
    if (path.isAbsolute(target) || local.startsWith('../') || !fs.lstatSync(local, {throwIfNoEntry: false})?.isFile()) {
      errors.push(file + ' — lien local absent vers ' + local);
      continue;
    }
    files.add(local);
    if (image) {
      images.add(local);
      if (local.endsWith('.png')) {
        const png = fs.readFileSync(local);
        if (png.length < 45 || png.toString('hex', 0, 8) !== '89504e470d0a1a0a' ||
            !png.readUInt32BE(16) || !png.readUInt32BE(20)) errors.push(file + ' — aperçu PNG illisible');
      }
    }
    if (anchor && local.endsWith('.md')) {
      const headings = [...read(local).matchAll(/^#{1,6}\s+(.+)$/gm)].map(([, title]) =>
        title.trim().toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-'));
      if (!headings.includes(decodeURIComponent(anchor))) errors.push(file + ' — section absente dans ' + local);
    }
  }
  return {files, images};
}

try {
  const model = read('config.example.yaml');
  validate('config.example.yaml', model);
  validate('Document incomplet accepté', model.replace(/\n\.\.\.\s*$/, '\n'), 1);

  const ids = fs.readdirSync('site/modules', {withFileTypes: true}).filter(d => d.isDirectory())
    .map(d => d.name).filter(id => !JSON.parse(read('site/modules/' + id + '/module.json')).usedBy).sort();
  const expected = ids.map(id => 'docs/modules/' + id + '.md');
  const actual = fs.existsSync('docs/modules') ? fs.readdirSync('docs/modules')
    .filter(name => name.endsWith('.md')).map(name => 'docs/modules/' + name) : [];
  for (const extra of actual.filter(file => !expected.includes(file))) errors.push(extra + ' — fiche sans cadran');
  const readmes = ['README.md', 'README.fr.md'];
  for (const file of [...readmes, 'docs/guide.md', 'docs/alertes.md', 'docs/restauration.md', ...expected]) {
    if (!fs.lstatSync(file, {throwIfNoEntry: false})?.isFile()) {
      errors.push(file + ' — document absent');
      continue;
    }
    const {yaml, text} = markdown(file);
    const {files, images} = links(file, text);
    if (readmes.includes(file)) {
      const missing = expected.filter(page => !files.has(page));
      if (missing.length) errors.push(file + ' — ' + missing.length + ' fiches absentes de l’index');
      if (!images.has('docs/dashboard.png')) errors.push(file + ' — grille de démonstration absente');
    }
    if (file === 'docs/guide.md' && !yaml.length) errors.push(file + ' — exemple YAML absent');
    if (expected.includes(file)) {
      const id = path.basename(file, '.md');
      if (!images.has('docs/previews/' + id + '.png')) errors.push(file + ' — aperçu du module absent');
      const entry = new RegExp('^\\s*-\\s*\\{?\\s*id:\\s*' + id + '(?=\\s|,|\\}|$)', 'm');
      if (!yaml.some(value => entry.test(value.split(/^modules:\s*$/m)[1]?.split(/^\S/m)[0] || '')))
        errors.push(file + ' — aucun exemple n’active ce module');
    }
  }
  if (errors.length) {
    for (const error of new Set(errors)) console.error(error);
    process.exitCode = 1;
  } else console.log(ids.length + ' fiches, ' + examples + ' configurations Rust, liens et aperçus locaux vérifiés.');
} finally {
  fs.rmSync(folder, {recursive: true, force: true});
}
