# Point de reprise · 2026-12-30

**Phase P0 en cours.** Référence validée pour les contrôles locaux historiques, `v0.1.0` au commit `eacf1dbde60d508971a0ab2270fc5617b5a9c11b`. La branche de travail est `develop/portail-0.2`. Recouper HEAD et les écarts avant de reprendre. Les commits de suivi sont distincts du dernier code vérifié.

- P0-A, dépôt initial propre, un seul worktree, origine et tag concordants, sauvegarde Git locale vérifiée. Registre public contrôlé pour les deux architectures dans [previous-release.json](scripts/previous-release.json). Aucun nouvel envoi, aucune mise en production.
- Preuves sur la référence avec Rust 1.101.0, Node 26.15.1 et Playwright 1.65.1. Format, check verrouillé, Clippy strict, 124 tests Rust dont transport HTTP local, 9 tests Node du cache et syntaxe du lanceur réussis. Un premier essai sans permission d’écoute locale a échoué sur transport. Relance intégrale autorisée réussie. Démo sans erreur de source. WebKit et Chromium ont vérifié 30 icônes et 19 fenêtres aux largeurs 1440, 390 et 320. Le profil de référence à mouvement réduit ne démontre pas les animations.
- Réservations P0-B et P0-C. 01 tient les documents, les contrôles, Safari et les preuves. 06 rédige la référence des icônes. 09 prépare le banc animé. 08 renforce workflows et promotion. 02, 05 et 08 ont examiné les risques initiaux. Aucun développement fonctionnel déclaré terminé.
- Blocages de livraison à cette étape. Banc Docker isolé autorisé à identifier, tests iPhone réel non prouvés, condition de protection de branche à vérifier avant tout envoi. Ne pas amorcer une publication depuis cette branche.

**Première action inachevée** — P0-B et P0-C. Terminer les mesures de référence, tester le refus de publication et le nettoyage F11, puis conduire P0-D avec une session vierge. Voir [PLAN](PLAN.md) et [TESTS](TESTS.md).
