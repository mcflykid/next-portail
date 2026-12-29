# Contribuer

Travaillez sur une branche ciblée avec des données synthétiques. Gardez les intégrations facultatives. Le retrait d’un module doit arrêter ses appels et préserver les autres consommateurs d’une source partagée. Les identifiants de code sont en anglais et les commentaires en français.

Utilisez Rust stable 1.101.0, rustfmt, Clippy, Node.js 22 ou supérieur et Compose v2. Exécutez `sh scripts/verify.sh`, `docker compose --env-file .env.example config --quiet` et `git diff --check`. Pour les contrôles d’interface, installez Playwright 1.65.1 avec WebKit et Chromium dans un environnement isolé accessible via NODE_PATH, puis lancez `sh scripts/verify.sh --browser`. Sous Linux, testez une image temporaire avec `sh scripts/smoke.sh NOM_IMAGE`.

Décrivez le cas reproduit, le résultat et les limites. Pour un ajout graphique, documentez sa provenance et sa licence. Vérifiez le contenu de chaque fichier et de chaque commit. Ne joignez aucun export d’une installation réelle.

Une livraison est lancée manuellement depuis main par le responsable après revue des tests. La version Cargo doit correspondre au tag vX.Y.Z qui pointe sur la révision choisie. Le workflow Image publie les images natives vérifiées puis leur index dans GHCR. Une release documente les empreintes et les plateformes réellement testées. Aucune mise à jour automatique d’un serveur n’est effectuée.
