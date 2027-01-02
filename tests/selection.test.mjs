import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {dependancesConnues,selection} from '../scripts/selection.mjs';

const global = readFileSync(new URL('../scripts/verify.sh',import.meta.url), 'utf8');
const complete = 'sh scripts/verify.sh --security';
const lignes = chemins => selection(chemins).commandes.join('\n');

test('Grille et identité proposent les consommateurs locaux sans lancer la recette',()=>{
  const grille = selection(['site/portal/grille.js','site/portal/natifs.js']);
  assert.ok(!grille.commandes.includes(complete));
  assert.match(grille.commandes.join(' '),/tests\/decor-cache\.test\.mjs/);
  assert.match(grille.commandes.join(' '),/tests\/monitoring\.test\.mjs/);
  assert.deepEqual(grille,selection(['site/portal/natifs.js','site/portal/grille.js','site/portal/natifs.js']));
  assert.match(lignes(['site/portal/lumiere.js']),/tests\/identite-lumiere\.test\.mjs/);
});

test('Les suites conseillées correspondent à des groupes de la recette',()=>{
  const inventaire = new Set(global.match(/for suite in ([^;]+); do/)[1].split(/\s+/));
  for (const [chemin, attendus] of [
    ['src/modules/weather/connector.rs',['--lib modules::weather', 'tests/monitoring.test.mjs']],
    ['src/appdata/server/monitoring/app.js',['--lib appdata::server::monitoring','tests/monitoring.test.mjs']],
    ['docs/guide.md',['tests/examples.test.mjs', 'tests/assets.test.mjs']],
    ['scripts/inventory.mjs',['tests/inventory.test.mjs','tests/evidence.test.mjs','tests/promotion.test.mjs']],
    ['.githooks/pre-push',['tests/verify.test.mjs']],
    ['src/smart_wire/storage.rs',['cargo test --locked', 'sonde/Cargo.toml','sonde/stack.test.mjs']],
  ]) {
    const commands = lignes([chemin]);
    for (const cible of attendus) assert.ok(commands.includes(cible), chemin+' · '+cible);
    for (const file of commands.match(/\S+\.test\.[cm]js/g) || []) assert.ok(inventaire.has(file),file);
  }
  assert.ok(global.includes('src/smart_wire.rs') && global.includes('src/smart_wire/*'));
  assert.ok(global.includes('cargo test --manifest-path sonde/Cargo.toml --locked'));
  assert.ok(global.includes('tests/verify.test.mjs'));
});

test('Un nouvel import direct, différé ou réexporté invalide le périmètre connu',()=>{
  assert.match(lignes(['site/portal/placement.js']),/tests\/decor-cache\.test\.mjs/);
  for (const texte of ["import './nouveau.js'", "import(inconnu)", "export * from './source.js'",
    "export * as services from './source.js'", "export {a} from './nouveau.js'"]) {
    assert.equal(dependancesConnues('site/portal/placement.js',texte),false);
  }
  for (const texte of ['use crate::nouveau;', 'externe::appel();','externe :: appel();','include_str!("autre")']) {
    assert.equal(dependancesConnues('src/modules/weather/connector.rs',texte),false);
  }
});

test('Sonde, protocole, secrets, dépendances et changements transversaux élargissent les contrôles',()=>{
  for (const paths of [
    ['src/smart_wire.rs'], ['src/smart_wire/containers.rs'], ['src/monitoring/physical.rs'],
    ['src/journal/limite.rs'], ['src/context/probe_key.rs'], ['sonde/main.rs'], ['src/context.rs'], ['src/appdata/session.rs'],
    ['src/origins.rs'], ['Cargo.lock'], ['package.json'], ['.github/workflows/test.yml'],
    ['site/portal/grille.js','site/portal/lumiere.js'], ['site/portal/grille.js','inconnu'],
    ['site/portal/grille.js','D\tsite/portal/natifs.js'], ['R100\tancien\tnouveau'],
  ]) assert.ok(selection(paths).commandes.includes(complete), paths.join(' '));
});

test('Aucun chemin, suppression, incertitude et arguments non sûrs donnent une sélection large',()=>{
  for (const paths of [[],[''],['..'],['/tmp/demo'],['site/portal/../portal/grille.js'],
    ['site/portal/grille.js\n'],['--help'],['tests/absent.test.mjs'],['src/modules/nouveau/connector.rs']]) {
    assert.deepEqual(selection(paths).commandes,[complete]);
  }
  // Même un chemin connu est incertain s'il n'existe plus sur le disque.
  assert.deepEqual(selection(['site/portal/grille.js'],new URL('./',import.meta.url)).commandes,[complete]);
});

test('La CLI affiche des commandes fixes et la qualification obligatoire sans recopier les entrées',()=>{
  for (const arg of ['site/portal/lumiere.js', 'inconnu-PRIVE;echo NE_PAS_AFFICHER']) {
    const out = execFileSync(process.execPath,['scripts/selection.mjs',arg],{encoding:'utf8'});
    assert.match(out,/sh scripts\/verify\.sh --release/);
    assert.match(out,/obligatoire/);
    assert.doesNotMatch(out,/PRIVE|NE_PAS_AFFICHER/);
    assert.ok(out.includes(arg.startsWith('site/') ? 'tests/identite-lumiere.test.mjs' : complete));
  }
});
