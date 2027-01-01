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
const light = 'docs/identite/next-portail.svg', dark = 'docs/identite/next-portail-sur-sombre.svg';
const signature = `<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/identite/next-portail-sur-sombre.svg">
    <img alt="Next Portail" width="424" src="./docs/identite/next-portail.svg">
  </picture>
</h1>`;
const read = file => fs.readFileSync(path.join(root, file));
function write(file, value) {
  const target = path.join(root, file);
  fs.mkdirSync(path.dirname(target), {recursive: true});
  fs.writeFileSync(target, value);
}

// Les manifestes et les PNG sont copiés à l’identique. Les guides réduits
// permettent d’isoler chaque écart sans Rust ni navigateur.
before(() => {
  const copy = file => write(file, fs.readFileSync(path.join(repo, file)));
  for (const file of [manifest, 'docs/dashboard.png', 'docs/weather.png', 'docs/sonde.md', '.env.example']) copy(file);
  for (const file of [light, dark]) copy(file);
  for (const entry of fs.readdirSync(path.join(repo, 'site/modules'), {withFileTypes: true})) {
    if (entry.isDirectory()) copy('site/modules/' + entry.name + '/module.json');
  }
  let index = '## Modules\n![Grille](docs/dashboard.png)\n![Météo](docs/weather.png)\n';
  for (const entry of fs.readdirSync(path.join(repo, 'docs/previews'), {withFileTypes: true})) {
    assert.ok(entry.isFile() && /^[a-z0-9-]+\.png$/.test(entry.name), 'Aperçu inattendu');
    const name = entry.name;
    const id = path.basename(name, '.png');
    copy('docs/previews/' + name);
    copy('docs/modules/' + id + '.md');
    index += '[' + id + '](docs/modules/' + id + '.md)\n';
  }
  for (const file of ['README.md', 'README.en.md']) write(file, signature + '\n\n' + index);
  write('README.fr.md', '[Accueil](README.md)\n');
  // Autre rédaction du raccourci pour éprouver les rubriques indépendamment de la prose publiée.
  write('docs/modules/github.md', [
    '# GitHub',
    '[Liste](../../README.md#modules) · [Guide](../guide.md)',
    'Retrouvez un dépôt depuis la grille.',
    '![Aperçu](../previews/github.png)',
    '## Raccourci',
    'Un appui sur le logo ouvre GitHub dans un onglet.',
    'Aucune fenêtre. Les tailles `S`, `M`, `L` et `XL` sont sans effet.',
    '## Accès et données',
    'Aucune permission requise. Le portail ne collecte aucun état.',
    'En cas d’échec, contrôlez votre adresse.',
    'Au démarrage, `NEXT_LINK_GITHUB` définit le champ `lien` public si `PORTAL_MODULES` contient `github`.',
    '<details>\n<summary>Exemple</summary>',
    '[Configurer](../guide.md#modifier-la-configuration)',
    '```yaml\nmodules:\n  - id: github\n```',
    '</details>'
  ].join('\n\n'));
  const sections = fs.readFileSync(path.join(repo, 'docs/guide.md'), 'utf8').match(/^## .+$/gm);
  write('docs/guide.md', '# Début\n\n```yaml\nmodules: []\n```\n' + sections.join('\n') + '\n');
  write('docs/benchmark.md', '[Guide](guide.md#début)\n');
  write('docs/composants.md', '[Guide](guide.md#début)\n');
  write('docs/alertes.md', '`[Exemple](absent.md)`\n\n```yaml\nmodules:\n  - id: alerts\n```\n');
  write('docs/restauration.md', '~~~sh\n![Exemple](absent.png)\n~~~\n');
});
after(() => fs.rmSync(root, {recursive: true, force: true}));

test('le français ouvre le dépôt et les deux langues restent accessibles', () => {
  const page = name => fs.readFileSync(path.join(repo, name), 'utf8');
  assert.match(page('README.md'), /^\*\*Français\*\* · \[English\]\(README\.en\.md\)$/m);
  assert.match(page('README.en.md'), /^\[Français\]\(README\.md\) · \*\*English\*\*$/m);
  for (const section of ['installation', 'modules', 'mise-à-jour']) {
    assert.ok(page('README.fr.md').includes('(README.md#' + section + ')'));
  }
});

test('le témoin accepte 33 aperçus et distingue le code des liens et titres', () => {
  const {count, examples, errors} = audit(root);
  assert.deepEqual(errors, []);
  assert.equal(count, 31);
  assert.equal(examples.length, 33);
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

reject('signature sombre absente', {[dark]: null}, /signature absente/);
reject('signature claire remplacée par la sombre', {[light]: () => read(dark)}, /signature non approuvée/);
reject('ajout dans le SVG sombre', {[dark]: data => data + '<script/>'}, /signature non approuvée/);
reject('autre fichier dans le dossier des signatures', {'docs/identite/tiers.svg': () => read(light)}, /fichier inattendu/);
reject('signature absente de la version anglaise', {
  'README.en.md': data => data.toString().replace(signature, '# Next Portail')
}, /signature attendue/);
reject('texte alternatif absent de la version française', {
  'README.md': data => data.toString().replace('alt="Next Portail"', 'alt=""')
}, /signature attendue/);
reject('variante sombre distante', {
  'README.md': data => data.toString().replace('./' + dark, 'https://example.invalid/logo.svg')
}, /signature attendue/);
reject('signature dupliquée', {'README.md': data => data + '\n' + signature}, /syntaxe Markdown/);
reject('signature hors des index', {'docs/guide.md': data => signature + '\n\n' + data}, /syntaxe Markdown/);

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
  ...Object.fromEntries(['README.md', 'README.en.md'].map(name =>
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
  'docs/modules/cpu.md': data => data.toString().replace(/^!\[/m, '    ![')
}, /syntaxe Markdown/);
reject('guide de sonde manquant dans la fiche de stockage', {'docs/sonde.md': null},
  /docs\/modules\/storage\.md — lien local absent/);
reject('comparatif absent', {'docs/benchmark.md': null}, /benchmark\.md — document absent/);
reject('guide des composants absent', {'docs/composants.md': null}, /composants\.md — document absent/);
reject('lien cassé dans le guide des composants', {
  'docs/composants.md': data => data + '\n[Composant](../site/portal/absent.js)\n'
}, /composants\.md — lien local absent/);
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

reject('Alertes exige son propre exemple YAML', {
  'docs/alertes.md': data => data.toString().replace(/```yaml[\s\S]+?```/, '')
}, /alertes\.md — exemple YAML absent/);
reject('le YAML du guide Alertes active réellement ce cadran', {
  'docs/alertes.md': data => data.toString().replace('id: alerts', 'id: weather')
}, /alertes\.md — aucun exemple n’active ce module/);

// Une modification à la fois sur un exemplaire isolé. Un motif périmé doit aussi échouer.
for (const [title, id, from, to, reason] of [
  ['accès absent', 'github', '## Accès et données', '', /Accès et données/],
  ['titre dans du code', 'github', '## Accès et données', '~~~\n## Accès et données\n~~~', /Accès et données/],
  ['variable erronée', 'github', 'NEXT_LINK_GITHUB', 'NEXT_LINK_FAUTE', /NEXT_LINK_GITHUB/],
  ['variable supplémentaire inconnue', 'github', 'NEXT_LINK_GITHUB', 'NEXT_LINK_GITHUB` et `NEXT_LINK_FAUTE', /variable inconnue/],
  ['autre variable hors rubrique', 'github', '## Raccourci', '`NEXT_LINK_FAUTE`\n\n## Raccourci', /variable inconnue/],
  ['variable masquée dans un bloc', 'github', '`NEXT_LINK_GITHUB`', '\n```dotenv\nNEXT_LINK_GITHUB=\n```\n', /NEXT_LINK_GITHUB/],
  ['variable d’un autre service', 'github', 'NEXT_LINK_GITHUB', 'NEXT_LINK_PLEX', /NEXT_LINK_GITHUB/],
  ['tiret dans l’identifiant', 'c411-site', 'NEXT_LINK_C411_SITE', 'NEXT_LINK_C411', /NEXT_LINK_C411_SITE/],
  ['nom du service', 'c411', '# Seedbox', '# C411', /nom du module/],
  ['nom du cadran', 'cpu', '# CPU', '# RAM', /nom du module/],
  ['usage absent', 'github', /\n\n[^!\[\n]+(?=\n\n!\[)/, '', /usage/],
  ['geste absent', 'github', /^## Raccourci\n\n[^\n]+/m, '## Raccourci', /interaction/],
  ['taille absente', 'cpu', '`XL`', '`L`', /tailles/],
  ['droits absents', 'github', /^(## Accès et données)\n\n[^\n]+/m, '$1', /droits/],
  ['mot rapide sans mention de l’API', 'github', 'Aucune permission requise.', 'Un lien rapide.', /droits/],
  ['incident absent', 'github', /^.*échec.*$/m, '', /incident/],
  ['guide absent', 'github', '[Guide](../guide.md)', '', /lien attendu/],
  ['champ de lien absent', 'github', '`lien`', '`adresse`', /champ lien/],
  ['perte du retour vers les modules', 'github', '../../README.md#modules', '../../README.md', /lien attendu/],
  ['variable d’accès', 'cpu', 'BESZEL_USERNAME', 'BESZEL_PASSWORD', /BESZEL_USERNAME/],
  ['période du cadran', 'cpu', 'NEXT_REFRESH_CPU', 'NEXT_REFRESH_RAM', /NEXT_REFRESH_CPU/],
  ['période partagée', 'deemix', 'NEXT_REFRESH_ADDITIONS', 'NEXT_REFRESH_PLEX', /NEXT_REFRESH_ADDITIONS/],
  ['source Plex partagée', 'radarr', 'PLEX_API', 'BOOKORBIT_API', /PLEX_API/],
  ['source de livres distincte', 'bookorbit', 'BOOKORBIT_API', 'PLEX_API', /BOOKORBIT_API/],
  ['variable de calendrier', 'releases', 'SONARR_API', 'RADARR_API', /SONARR_API/],
]) {
  reject('fiche ' + id + ', ' + title, {
    ['docs/modules/' + id + '.md']: data => {
      const changed = data.toString().replace(from, to);
      assert.notEqual(changed, data.toString());
      return changed;
    }
  }, reason);
}
reject('le modèle de variables fait foi, même si le nom sur la fiche paraît correct', {
  '.env.example': data => data.toString().replace(/^NEXT_LINK_GITHUB=.*$/m, '')
}, /github\.md — variable inconnue/);
reject('le fuseau figure également dans le modèle des variables', {
  '.env.example': data => data.toString().replace(/^TZ=.*$/m, '')
}, /clock\.md — variable inconnue/);
