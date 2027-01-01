# Contribuer

Travaillez sur une branche ciblée avec des données synthétiques. Gardez les intégrations facultatives. Le retrait d’un module doit arrêter ses appels et préserver les autres consommateurs d’une source partagée. Les identifiants de code sont en anglais et les commentaires en français.

Conservez les [règles de revue](docs/procedure-04.md) et suivez le [complément 0.5.0](TESTS.md#qualification-isolée-050). Ouvrez une petite PR par changement cohérent. Indiquez le risque, le test avant et après correction, la migration éventuelle et le retour arrière. Faites revoir le code, les tests et toute évolution de seuil ou de workflow par un tiers. Un changement impose de renouveler les preuves concernées.

## Vérifier sa branche

Utilisez Rust 1.101.0 avec rustfmt et Clippy, Node.js 26.15.1 comme en CI et Docker avec Compose v2 et Buildx. Depuis la racine du dépôt, sur un historique complet, préparez les dépendances verrouillées et les outils d’audit.

```sh
npm ci --ignore-scripts --no-audit --no-fund
./node_modules/.bin/playwright install chromium webkit
sh scripts/security-tools.sh
git diff --check
sh scripts/verify.sh --browser --security
```

Sous Linux, les [tâches de vérification](.github/workflows/check.yml) indiquent les prérequis système de Playwright. Réservez les essais Docker à un banc isolé autorisé. Sélectionnez son contexte explicitement, vérifiez l’adresse du moteur et préparez les deux architectures selon [TESTS.md](TESTS.md). Un second banc x86 peut être nécessaire pour vérifier les processus Linux sans traduction.

Avant chaque envoi, vérifiez que le [crochet](.githooks/pre-push) est actif et conservez les protections existantes. Sur un arbre propre, le crochet transmet à `sh scripts/verify.sh --push` les SHA distants annoncés par Git. Il cumule les contrôles des lots concernés et exécute les audits de sécurité. Consultez la [procédure du candidat](TESTS.md#procédure-du-candidat) pour les cas de refus et les essais complémentaires.

Pour qualifier le candidat final, exécutez explicitement `sh scripts/verify.sh --release` sur son SHA propre. Cette commande utilise `NEXT_TEST_DOCKER_CONTEXT` et, si nécessaire, `NEXT_TEST_DOCKER_AMD64_CONTEXT`. Elle lance la qualification fonctionnelle obligatoire des navigateurs, valide le Compose, construit les images et vérifie leur identité, leur inventaire, les trois profils, les rotations d’accès et la restauration. Mesurez séparément les sept séries sur le banc représentatif avec `sh scripts/browser.sh benchmark` et conservez les résultats par moteur.

Pour rejouer uniquement les profils d’une image locale déjà contrôlée, exportez `DOCKER_CONTEXT` avec le contexte du banc. Définissez `image` avec sa référence locale et `identite` avec la valeur complète du champ `id` renvoyé par [attest.sh](scripts/attest.sh). Ne remplacez pas cette preuve par une nouvelle lecture du tag.

```sh
sh scripts/smoke.sh "$image" "$identite"
```

Décrivez le cas reproduit, le résultat et les limites. Pour un ajout graphique, documentez sa provenance et sa licence. Vérifiez le contenu de chaque fichier et de chaque commit. Ne joignez aucun export d’une installation réelle.

## Publier une version

Appliquez le [classement des contrôles](docs/procedure-04.md#décision-de-livraison). Conservez le rapport de toute anomalie mineure qualifiée et indiquez son ticket et sa version corrective. Ne déclassez jamais une régression grave.

La cible est la 0.5.0. Après sa publication, documentez chaque correction dans un commit avec son cas reproductible et son résultat. Gardez les numéros de suivi internes hors des tags. Regroupez les corrections stabilisées dans une version de maintenance après validation explicite. Conservez les protections de branche et de tag. Exigez sur les SHA exacts proposé puis intégré les revues et contrôles obligatoires. Vérifiez la restauration, l’empreinte de retour et les paires BookOrbit en lecture seule avant de changer de version.

Obtenez l’accord explicite de publication. Après revue et validation de la révision intégrée à `main`, créez le tag `vX.Y.Z` sur cette révision et conservez-le immuable. La version doit correspondre à Cargo. Publiez d’abord une préversion GitHub associée au tag, avec les deux [archives de sources](THIRD_PARTY.md) du Portail et de la sonde dont le téléchargement anonyme et l’empreinte sont contrôlés. Laissez la précédente version stable en place.

Lancez manuellement le workflow [Image](.github/workflows/release.yml) sur `main` avec `X.Y.Z` sans préfixe. Il teste les deux images par architecture, les relit après envoi et assemble deux index dans GHCR. Conservez les quatre inventaires SPDX contrôlés et les empreintes des index `X.Y.Z` et `sonde-X.Y.Z`. Seul le Portail reçoit `latest`, en dernier. Vérifiez les empreintes des plateformes, de la version et du tag stable avant d’inscrire ces références dans la version GitHub et de la rendre stable. En cas d’incertitude, vérifiez les références réellement en ligne avant toute reprise. Le déploiement d’un serveur reste une opération distincte. Toute promotion utilise les artefacts vérifiés par empreinte, sans reconstruction. Aucune mise en production automatique.
