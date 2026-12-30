import {lstatSync, readFileSync, readdirSync} from 'node:fs';
import {strict as assert} from 'node:assert';

const expected = new Set(['Caddyfile','Cargo.lock','Cargo.toml','Dockerfile','ICONS.md','LICENSE',
  'THIRD_PARTY.md','build.rs','config.example.yaml','licenses/cargo.txt','portal-start']);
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
      assert(/^(?:src\/[a-z_0-9/-]+\.(?:rs|sql)|site\/(?:index\.html|icons\/[a-z0-9_-]+\.svg|portal\/[a-z0-9_-]+\.(?:js|css|svg)|modules\/[a-z0-9-]+\/(?:module\.json|widget\.js|style\.css|[a-z0-9_-]+\.(?:png|svg))))$/.test(file),
        'Ressource hors contrat dans la construction');
      expected.add(file);
    }
  }
}

for (const dir of ['src','site']) {
  assert(lstatSync(dir).isDirectory());
  visit(dir);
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
console.log(components.size, 'manifestes et', rules.length, 'fichiers du contexte vérifiés');
