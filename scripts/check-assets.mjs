import {createHash} from 'node:crypto';
import {lstatSync, readFileSync, readdirSync} from 'node:fs';
import {strict as assert} from 'node:assert';
import {artworkDigests, noticeDigests} from './distribution.mjs';

const expected = new Set(['Caddyfile','Cargo.lock','Cargo.toml','Dockerfile','ICONS.md','LICENSE',
  'THIRD_PARTY.md','build.rs','config.example.yaml','licenses/cargo.txt','portal-start',...Object.keys(noticeDigests)]);
const font = 'src/appdata/server/monitoring/inter.woff2';
const components = new Set();
const filename = /^[a-z0-9_-]+\.(?:png|svg)$/;
function visit(dir) {
  const entries = readdirSync(dir, {withFileTypes:true});
  for (const entry of entries) {
    const file = dir + '/' + entry.name;
    assert(!entry.isSymbolicLink(), 'Lien exclu de la construction');
    if (entry.isDirectory()) {
      if (dir === 'site/modules') {
        assert.match(entry.name, /^[a-z0-9][a-z0-9-]*$/);
        components.add(entry.name);
      }
      visit(file);
    } else {
      assert(entry.isFile(), 'Ressource spéciale interdite');
      assert(file===font || Object.hasOwn(artworkDigests,file) || /^(?:src\/[a-z_0-9/-]+\.(?:rs|sql)|src\/appdata\/server\/monitoring\/(?:index\.html|app\.css|app\.js)|src\/demo-art\/[1-7]0[1-4]\.jpg|site\/(?:index\.html|icons\/[a-z0-9_-]+\.svg|portal\/(?:[a-z0-9_-]+\.(?:js|css|svg)|(?:metal-(?:brosse|texture)|carbone)\.png)|modules\/[a-z0-9-]+\/(?:module\.json|widget\.js|style\.css|[a-z0-9_-]+\.(?:png|svg))))$/.test(file),
        'Ressource hors contrat dans la construction');
      expected.add(file);
    }
  }
}

for (const dir of ['src','site']) {
  assert(lstatSync(dir).isDirectory());
  visit(dir);
}
// Inter 4.0 est incorporée au serveur privé, hors de l’inventaire public.
assert(expected.has(font),'Police de Monitoring manquante');
assert.equal(createHash('sha256').update(readFileSync(font)).digest('hex'),
  '8af7bd5b545567adffb3dfceb5bedb353a522d7bf1b3a2b8af7b6064156babc0','Police de Monitoring modifiée');
// Les fichiers des deux thèmes suivent la même liste fermée que les boîtiers.
for(const [file,digest] of Object.entries(artworkDigests)) {
  assert(expected.has(file),'Illustration ou manifeste manquant');
  assert.equal(createHash('sha256').update(readFileSync(file)).digest('hex'),digest,'Illustration ou manifeste modifié');
}
// Seuls les trois fichiers opaques préparés avec la distribution sont servis.
for(const [name,digest] of [
  ['metal-brosse','d10063b2f95b6a2d5ff2464c38c98f809fa231c0c2ff6ba885aa41c9a4efdcac'],
  ['metal-texture','53eb3410abf75e6becfaeaf37a83ee7e0ca6f257153d367998806af47fb97772'],
  ['carbone','8eb62f0dbab634471c4b5dc8aa9af1b938f36616ab088ab12d310a800d4efbcd']
]) {
  const file='site/portal/'+name+'.png';
  assert(expected.has(file),'Matière native absente');
  assert.equal(createHash('sha256').update(readFileSync(file)).digest('hex'),digest,'Matière native différente');
}
for (let group=1;group<=7;group++) for (let edition=1;edition<=4;edition++) {
  const name='src/demo-art/'+group+'0'+edition+'.jpg';
  assert(expected.has(name),'Illustration de démonstration manquante');
  const bytes=readFileSync(name);
  assert(bytes.length<=65536 && bytes.subarray(0,3).toString('hex')==='ffd8ff' &&
    bytes.subarray(-2).toString('hex')==='ffd9','Vignette JPEG invalide');
}
for (const id of components) {
  const folder = 'site/modules/' + id + '/';
  assert(expected.has(folder + 'module.json'), 'Manifeste absent pour ' + id);
  const spec = JSON.parse(readFileSync(folder + 'module.json','utf8'));
  if (Object.hasOwn(spec, 'icon')) {
    assert(typeof spec.icon === 'string' && filename.test(spec.icon) &&
      expected.has(folder + spec.icon), 'Icône absente ou casse incompatible pour ' + id);
  }
}

assert(!readdirSync('.').some(s => s.toLowerCase() === 'dockerfile.dockerignore'),
  'Un fichier concurrent contournerait le contexte approuvé');
assert(lstatSync('.dockerignore').isFile());
const rules = readFileSync('.dockerignore','utf8').split(/\r?\n/).filter(s => s && !s.startsWith('#'));
assert.equal(rules.shift(),'**','Le contexte Docker doit être fermé par défaut');
for (const rule of rules) {
  assert(rule.startsWith('!') && expected.delete(rule.slice(1)),
    'Règle Docker en double, inconnue ou trop large');
  assert(lstatSync(rule.slice(1)).isFile(), 'Fichier Docker requis absent');
}
assert.equal(expected.size,0,'Fichiers absents du contexte Docker : ' + [...expected].join(', '));
// Une exécution émulée peut déposer son cache dans la couche livrée.
// La vérification des octets et des propriétaires reste dans image-scan.
const stages=readFileSync('Dockerfile','utf8').split(/^[ \t]*FROM[ \t]+/im);
assert(stages.length===3 && !/^[ \t]*RUN\b/im.test(stages.at(-1)),
  'Préparer les répertoires privés dans le constructeur uniquement');
console.log(components.size, 'manifestes et', rules.length, 'fichiers du contexte vérifiés');
