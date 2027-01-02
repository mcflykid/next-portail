// node scripts/selection.mjs site/portal/grille.js site/portal/placement.js
// Aide locale uniquement. Le crochet et la recette gardent leurs propres règles.
import {lstatSync, readFileSync, realpathSync} from 'node:fs';
import {pathToFileURL} from 'node:url';

const sources = 'sh scripts/verify.sh --security';
const large = motif => ({motif, commandes:[sources]});

// Liste fermée. Les arguments ne sont jamais interpolés dans les commandes.
// Les groupes sensibles donnent un premier diagnostic, puis toutes les sources.
const groupes = [
  {
    motif:'Grille et positions',
    fichiers:['site/portal/grille.js','site/portal/natifs.js','site/portal/placement.js'],
    requis:['tests/grid_contract.rs','tests/grid_migration.rs'],
    rust:['cargo test --locked --test grid_contract --test grid_migration'],
    tests:['tests/decor-cache.test.mjs','tests/catalogue-placement.test.mjs',
      'tests/ressources-grille.test.mjs','tests/monitoring.test.mjs','tests/reglages-https.test.mjs'],
  },
  {
    motif:'Composants et données des tuiles', large:true,
    fichiers:['site/portal/components.js','site/portal/complications.js','site/portal/synthese.js',
      'site/portal/cache.js','site/portal/cadrans.js','site/portal/media.js'],
    tests:['tests/components.test.mjs','tests/complications.test.mjs','tests/monitoring.test.mjs',
      'tests/media.test.mjs','tests/widgets.test.cjs','scripts/test_portal_cache.mjs'],
  },
  {
    motif:'Réglages et session', large:true,
    fichiers:['site/portal/reglages.js','src/appdata/reglages.rs','src/appdata/session.rs'],
    rust:['cargo test --locked --lib appdata::'],
    tests:['tests/reglages-https.test.mjs','tests/options.test.mjs','tests/catalogue-placement.test.mjs'],
  },
  {
    motif:'Identité et lumière',
    fichiers:['site/portal/identite.js','site/portal/lumiere.js'],
    tests:['tests/identite-lumiere.test.mjs','tests/ressources-grille.test.mjs'],
  },
  {
    motif:'Météo',
    fichiers:['src/modules/weather/connector.rs'],
    rust:['cargo test --locked --lib modules::weather'],
    tests:['tests/monitoring.test.mjs','tests/complications.test.mjs'],
  },
  {
    motif:'Monitoring privé', large:true,
    fichiers:['src/appdata/server/monitoring.rs','src/appdata/server/monitoring/app.js',
      'src/appdata/server/monitoring/app.css','src/appdata/server/monitoring/index.html'],
    rust:['cargo test --locked --lib appdata::server::monitoring'],
    tests:['tests/monitoring.test.mjs'],
  },
  {
    motif:'Contrat commun au Portail et à la Sonde', large:true,
    fichiers:['src/smart_wire.rs','src/smart_wire/storage.rs','src/smart_wire/containers.rs',
      'src/monitoring/physical.rs','src/journal/limite.rs','src/context/probe_key.rs','src/context/sonde.rs',
      'sonde/main.rs','sonde/tests.rs','sonde/containers.rs','sonde/disks.rs',
      'sonde/host.rs','sonde/storage.rs','sonde/system.rs','sonde/pairing.rs','sonde/diagnostic.rs'],
    rust:['cargo test --locked --lib sonde','cargo test --manifest-path sonde/Cargo.toml --locked'],
    tests:['sonde/stack.test.mjs','tests/monitoring.test.mjs'],
  },
  {
    motif:'Guides et exemples compilés', large:true,
    fichiers:['docs/guide.md','docs/sonde.md','README.md','README.fr.md'],
    tests:['tests/examples.test.mjs','tests/assets.test.mjs'],
  },
  {
    motif:'Vérification et pré-envoi', large:true,
    fichiers:['.githooks/pre-push','scripts/verify.sh','tests/verify.test.mjs'],
    tests:['tests/verify.test.mjs'],
  },
  {
    motif:'Aide à la sélection', large:true,
    fichiers:['scripts/selection.mjs','tests/selection.test.mjs'],
    tests:['tests/selection.test.mjs','tests/verify.test.mjs'],
  },
  {
    motif:'Preuves des images', large:true,
    fichiers:['scripts/attest.sh','scripts/inventory.mjs','scripts/image-scan.mjs',
      'scripts/evidence.mjs','scripts/sbom.mjs'],
    tests:['tests/verify.test.mjs','tests/inventory.test.mjs','tests/image-scan.test.mjs',
      'tests/evidence.test.mjs','tests/sbom.test.mjs','tests/promotion.test.mjs'],
  },
];

function present(racine, chemin) {
  let url = racine;
  const morceaux = chemin.split('/');
  const nom = morceaux.pop();
  for (const partie of morceaux) {
    url = new URL(partie+'/',url);
    if (!lstatSync(url).isDirectory()) return false;
  }
  const fichier = new URL(nom,url);
  const etat = lstatSync(fichier);
  return etat.isFile() && etat.size > 0;
}

// Les petits modules sélectionnés seuls n'ont pas d'autre import connu.
// En cas de doute, élargir sans interpréter ni importer la source.
export function dependancesConnues(chemin, texte) {
  if (chemin.endsWith('.js')) {
    if (chemin === 'site/portal/placement.js') {
      texte = texte.replace("import {reference,appliquerPositions} from './grille.js';",'');
    }
    return !/\b(?:import|require)\b|\bexport\b(?!\s+(?:const|function)\b)/.test(texte);
  }
  if (chemin === 'src/modules/weather/connector.rs') {
    texte = texte.replace('use crate::{Context, Result};','')
      .replace('use serde_json::{Value, json};','').replace('use crate::{date, int, rows};','');
    const noms = new Set(['serde_json','Map','str','Vec','Context','jiff']);
    return !/\b(?:use|mod|extern|include(?:_str|_bytes)?)\b/.test(texte)
      && [...texte.matchAll(/\b(\w+)\s*::\s*(?=\w)/g)].every(([,nom]) => noms.has(nom));
  }
  return false;
}

export function selection(chemins, racine = new URL('../',import.meta.url)) {
  if (!chemins.length) return large('Aucun chemin fourni');
  let groupe;
  try {
    for (const chemin of new Set(chemins)) {
      const choix = groupes.find(g => g.fichiers.includes(chemin));
      if (!choix) return large('Chemin inconnu ou ambigu');
      if (groupe && groupe !== choix) return large('Changement transversal');
      if (!present(racine,chemin)) return large('Fichier supprimé ou incertain');
      if (!choix.large) {
        const url = new URL(chemin,racine);
        if (lstatSync(url).size > 128*1024 || !dependancesConnues(chemin,readFileSync(url,'utf8'))) {
          return large('Dépendance à vérifier');
        }
      }
      groupe = choix;
    }
    const requis = [...groupe.tests,...(groupe.requis ?? [])];
    if (!requis.every(chemin => present(racine,chemin))) return large('Suite indisponible');
  } catch {
    return large('Fichier ou suite inaccessible');
  }
  const commandes = [...(groupe.rust ?? []), 'node --test '+groupe.tests.join(' ')];
  if (groupe.large) commandes.push(sources);
  return {motif:groupe.motif, commandes};
}

const entree = process.argv[1];
if (import.meta.main ?? (entree && import.meta.url === pathToFileURL(realpathSync(entree)).href)) {
  const {motif,commandes} = selection(process.argv.slice(2));
  console.log('Suggestions locales · '+motif+'. Aucune commande exécutée.');
  console.log(commandes.join('\n'));
  console.log('Le crochet avant envoi reste obligatoire. Sur le SHA final propre, la recette complète reste obligatoire sur banc isolé.');
  console.log('sh scripts/verify.sh --release');
}
