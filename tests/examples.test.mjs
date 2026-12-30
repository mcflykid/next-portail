import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, {after, before} from 'node:test';
import {fileURLToPath} from 'node:url';
import {audit} from './examples.cjs';

const repo = fileURLToPath(new URL('../', import.meta.url));
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'next-docs-'));
const manifest = 'docs/previews.sha256', cpu = 'docs/previews/cpu.png';
const read = file => fs.readFileSync(path.join(root, file));
function write(file, value) {
  const target = path.join(root, file);
  fs.mkdirSync(path.dirname(target), {recursive: true});
  fs.writeFileSync(target, value);
}

// Les PNG sont copiés à l’identique. Le petit manuel d’essai n’exige ni Rust ni navigateur.
before(() => {
  const copy = file => write(file, fs.readFileSync(path.join(repo, file)));
  for (const file of [manifest, 'docs/dashboard.png', 'docs/weather.png']) copy(file);
  let index = '![Grille](docs/dashboard.png)\n![Météo](docs/weather.png)\n';
  for (const entry of fs.readdirSync(path.join(repo, 'docs/previews'), {withFileTypes: true})) {
    assert.ok(entry.isFile() && /^[a-z0-9-]+\.png$/.test(entry.name), 'Aperçu inattendu');
    const name = entry.name;
    const id = path.basename(name, '.png');
    copy('docs/previews/' + name);
    write('site/modules/' + id + '/module.json', '{}');
    write('docs/modules/' + id + '.md', '![Aperçu](../previews/' + name + ')\n\n' +
      '<details>\n<summary>Exemple</summary>\n\n```yaml\nmodules:\n  - id: ' + id + '\n```\n</details>\n');
    index += '[' + id + '](docs/modules/' + id + '.md)\n';
  }
  for (const file of ['README.md', 'README.fr.md']) write(file, index);
  write('docs/guide.md', '# Début\n\n```yaml\nmodules: []\n```\n');
  write('docs/benchmark.md', '[Guide](guide.md#début)\n');
  write('docs/alertes.md', '`[Exemple](absent.md)`\n');
  write('docs/restauration.md', '~~~sh\n![Exemple](absent.png)\n~~~\n');
});
after(() => fs.rmSync(root, {recursive: true, force: true}));

test('le témoin accepte 33 aperçus et distingue le code des liens et titres', () => {
  const {count, examples, errors} = audit(root);
  assert.deepEqual(errors, []);
  assert.equal(count, 31);
  assert.equal(examples.length, 32);
  assert.equal(read(manifest).toString().trim().split('\n').length, 33);
});

function reject(title, changes, ...reasons) {
  test(title, t => {
    for (const [file, mutate] of Object.entries(changes)) {
      const target = path.join(root, file);
      const original = fs.existsSync(target) ? read(file) : null;
      t.after(() => original ? write(file, original) : fs.rmSync(target, {force: true}));
      if (mutate === null) fs.unlinkSync(target);
      else write(file, mutate(original));
    }
    const messages = audit(root).errors.join('\n');
    for (const reason of reasons) assert.match(messages, reason);
  });
}

// Recalculer un CRC valide permet de tester les contrôles qui suivent sa vérification.
function block(type, data) {
  const bytes = Buffer.alloc(data.length + 12);
  bytes.writeUInt32BE(data.length);
  bytes.write(type, 4);
  data.copy(bytes, 8);
  let crc = 0xffffffff;
  for (const byte of bytes.subarray(4, -4)) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
  }
  bytes.writeUInt32BE(~crc >>> 0, bytes.length - 4);
  return bytes;
}

function changeBlock(type, replace) {
  return png => {
    const start = png.indexOf(type) - 4;
    const end = start + png.readUInt32BE(start) + 12;
    const data = Buffer.from(png.subarray(start + 8, end - 4));
    return Buffer.concat([png.subarray(0, start), replace(data), png.subarray(end)]);
  };
}

reject('PNG de 45 octets', {[cpu]: png => png.subarray(0, 45)}, /tronqué/, /SHA-256/);
reject('copie de la grille à la place du CPU', {
  [cpu]: () => read('docs/dashboard.png')
}, /en double/, /SHA-256/, /dimensions/);
reject('échange de deux aperçus de mêmes dimensions', {
  'docs/previews/beszel.png': () => read('docs/previews/agregarr.png'),
  'docs/previews/agregarr.png': () => fs.readFileSync(path.join(repo, 'docs/previews/beszel.png'))
}, /beszel\.png — SHA-256/, /agregarr\.png — SHA-256/);
reject('autre PNG à l’écart du répertoire des fiches', {'docs/ajout.PNG': () => read(cpu)}, /PNG inattendu/);
reject('fichier supplémentaire dans les aperçus', {'docs/previews/ajout.txt': () => ''}, /fichier inattendu/);
reject('météo absente même sans lien depuis les index', {
  'docs/weather.png': null,
  ...Object.fromEntries(['README.md', 'README.fr.md'].map(name =>
    [name, data => data.toString().replace(/^!\[Météo\].+\n/m, '')]))
}, /docs\/weather\.png — aperçu absent/, /aperçu mobile/);
reject('ligne de manifeste dupliquée', {[manifest]: data => data + data.toString().split('\n')[0] + '\n'}, /manifeste non approuvé/);
reject('PNG visuellement identique réencodé et manifeste recalculé', {
  [cpu]: changeBlock('IDAT', data => Buffer.concat([block('IDAT', data.subarray(0, 4)), block('IDAT', data.subarray(4))])),
  [manifest]: data => data.toString().replace(/^\w{64}(?=  docs\/previews\/cpu\.png$)/m,
    createHash('sha256').update(read(cpu)).digest('hex'))
}, /manifeste non approuvé/);
reject('dimension nulle malgré un CRC valide', {
  [cpu]: changeBlock('IHDR', data => block('IHDR', data.fill(0, 0, 4)))
}, /dimensions/);
reject('EXIF modifié avec un CRC valide', {
  [cpu]: changeBlock('eXIf', data => block('eXIf', data.fill(1, 0, 1)))
}, /métadonnées/);
reject('bloc de texte ajouté', {
  [cpu]: changeBlock('IEND', () => Buffer.concat([block('tEXt', Buffer.from('Nom\0Essai')), block('IEND', Buffer.alloc(0))]))
}, /bloc PNG inattendu/);
reject('CRC incorrect', {[cpu]: png => Buffer.concat([png.subarray(0, -1), Buffer.from([0])])}, /CRC/);
reject('flux compressé corrompu malgré un CRC valide', {
  [cpu]: changeBlock('IDAT', data => block('IDAT', data.fill(0, 0, 2)))
}, /flux PNG invalide/);
reject('octets après le dernier bloc', {[cpu]: png => Buffer.concat([png, Buffer.alloc(1)])}, /après IEND/);

reject('mauvaise illustration sur la fiche', {
  'docs/modules/cpu.md': data => data.toString().replace('cpu.png', 'ram.png')
}, /aperçu du module absent ou incorrect/);
reject('deux fois la même illustration sur la fiche', {
  'docs/modules/cpu.md': data => data + '\n![Copie](../previews/cpu.png)\n'
}, /visuel en double/);
reject('illustration uniquement dans du code indenté', {
  'docs/modules/cpu.md': data => '    ' + data
}, /syntaxe Markdown/);
reject('comparatif absent', {'docs/benchmark.md': null}, /benchmark\.md — document absent/);
for (const [title, addition, reason] of [
  ['lien local cassé', '[Erreur](absent.md)', /lien local absent/],
  ['image distante', '![Image](https://example.invalid/a.png)', /visuel distant/],
  ['image réseau sans schéma', '![Image](//example.invalid/a.png)', /destination/],
  ['image par référence', '![Image][ref]\n\n[ref]: https://example.invalid/a.png', /syntaxe Markdown/],
  ['balise HTML sur deux lignes', '<IMG\n src="https://example.invalid/a.png">', /syntaxe Markdown/],
  ['lien par référence manquant', '[Texte][absent]', /syntaxe Markdown/],
  ['référence courte', '![Image]', /syntaxe Markdown/],
  ['titre dans un bloc de code', '[Titre](#fantôme)\n\n```text\n# Fantôme\n```', /section absente/],
  ['titre dans un bloc indenté', '[Titre](#fantôme)\n\n    # Fantôme', /section absente/]
]) reject('comparatif, ' + title, {'docs/benchmark.md': data => data + '\n' + addition + '\n'}, reason);
reject('titre de code dans une autre page', {
  'docs/guide.md': data => data.toString().replace('# Début', '~~~\n# Début\n~~~')
}, /benchmark\.md — section absente/);
