# Contribuer

Travaillez sur une branche ciblée avec des données synthétiques. Gardez les intégrations facultatives. Le retrait d’un module doit arrêter ses appels et préserver les autres consommateurs d’une source partagée. Les identifiants de code sont en anglais et les commentaires en français.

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

Avant tout envoi, contrôlez le [crochet](.githooks/pre-push), conservez les protections déjà en place et exécutez `sh scripts/verify.sh --release` sur un arbre propre. Cette commande utilise `NEXT_TEST_DOCKER_CONTEXT` et, si nécessaire, `NEXT_TEST_DOCKER_AMD64_CONTEXT`. Elle englobe la recette précédente, valide le Compose, construit les images et vérifie leur identité, leur inventaire, les trois profils, les rotations d’accès et la restauration.

Pour rejouer uniquement les profils d’une image locale déjà contrôlée, exportez `DOCKER_CONTEXT` avec le contexte du banc. Définissez `image` avec sa référence locale et `identite` avec la valeur complète du champ `id` renvoyé par [attest.sh](scripts/attest.sh). Ne remplacez pas cette preuve par une nouvelle lecture du tag.

```sh
sh scripts/smoke.sh "$image" "$identite"
```

Décrivez le cas reproduit, le résultat et les limites. Pour un ajout graphique, documentez sa provenance et sa licence. Vérifiez le contenu de chaque fichier et de chaque commit. Ne joignez aucun export d’une installation réelle.

## Publier une version

Après revue et validation de la révision intégrée à `main`, créez le tag `vX.Y.Z` sur cette révision. La version doit correspondre à Cargo. Publiez d’abord une préversion GitHub associée au tag, avec les [sources correspondantes](THIRD_PARTY.md) dont le téléchargement anonyme et l’empreinte sont contrôlés. Laissez la précédente version stable en place.

Lancez manuellement le workflow [Image](.github/workflows/release.yml) sur `main` avec `X.Y.Z` sans préfixe. Il teste les images natives, les relit après envoi, assemble leur index dans GHCR et promeut `latest` en dernier. Vérifiez les empreintes des plateformes, de la version et du tag stable avant d’inscrire ces références dans la version GitHub et de la rendre stable. En cas d’incertitude, vérifiez les références réellement en ligne avant toute reprise. Le déploiement d’un serveur reste une opération distincte.
