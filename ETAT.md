# Point de reprise · 2026-12-30

Branche locale `develop/portail-0.2`. Base applicative `v0.1.0` au commit `eacf1dbde60d508971a0ab2270fc5617b5a9c11b`. Le code applicatif est encore identique sur `adf541bfb41ad8e44d962796f5ffbc57ee0ffc09`. Le dernier changement de suivi n’est pas une nouvelle version vérifiée. Aucune publication ou bascule. [PLAN](PLAN.md) et [TESTS](TESTS.md) font foi pour les conditions de réception.

## Résultats effectivement obtenus

- P0-A, dépôt propre au départ, un worktree, origine et tag concordants, sauvegarde Git locale vérifiée. Les trois références publiques 0.1.0, sha-eacf1db… et latest correspondent à l’index amd64 et arm64 de [previous-release.json](scripts/previous-release.json). Outillage de référence Rust 1.101.0, Node 26.15.1, Playwright 1.65.1.
- Sur eacf1db, format, check verrouillé, Clippy strict, 124 tests Rust dont transport HTTP local, 9 tests Node du cache et syntaxe du lanceur réussis. Une première tentative sans écoute locale a échoué sur transport. Relance intégrale autorisée réussie. Démo sans erreur de source. WebKit et Chromium ont vérifié 30 icônes et 19 fenêtres aux largeurs 1440, 390 et 320.
- P0-B, inventaire de 31 manifestes relu par 10. Mesures animées sur adf541b, 160 captures privées et 320 interactions standard vérifiées. La sonde à froid reproduit 24 pertes de ciblage souris et 9 échecs tactiles émulés sur Plex, BookOrbit et Météo. AirVPN réussit ses 11 essais. Revue indépendante 10 confirmant les rapports, demandant de renforcer les critères et les contrôles du fond et d’Échap. Les derniers cadrans sont coupés sur mobile. Commandes Plex partiellement cachées en paysage.
- P0-C, 39 tests Node ciblés sur b1980f6 puis 45 avec la mesure sur adf541b. F11 reproduit aux quatre sorties puis corrigé. Les audits de l’historique et des fichiers avec Gitleaks 8.30.1 et l’audit npm sont propres. cargo-audit 0.23.0 indique trois dépendances non maintenues, chrono, chrono-tz et rustls-pemfile. Revue 10 de b1980f6 avec corrections en cours. Crochet pre-push activé localement.
- P0-D, exercice réussi sur copie sans distant de b1980f685fa83d59729e455e806af525eb129747. L’ajout de la règle interdite `!appdata/config.yaml` a été refusé par le contrôle du contexte. Le crochet a également refusé l’arbre divergent. Une session vierge a retrouvé les consignes, exclusions D18–D23 et D29–D43, la branche, le commit, les 39 tests réussis, les deux écarts locaux, la ligne 159 et l’action précise à reprendre. Empreintes des écarts et arbre indexé inchangés. Après retrait de la seule règle de test, 31 manifestes et 155 fichiers revalidés.
- Banc isolé disponible sur le Mac. La référence publique arm64 passe les trois modes Docker. Sous Rosetta, la version amd64 démarre et publie le relevé, mais sa sonde historique assimile l’interpréteur vu dans /proc à un processus étranger. Lever cette limite sur un banc adapté sans affaiblir la vérification d’identité. Aucune preuve iPhone physique à cette étape.

## Réservations et prochaine action

01 garde les documents, scripts de vérification et sécurité, l’intégration, Cargo et l’environnement Docker. 10 assure les revues. La condition de poursuite P0 est démontrée. Les premières écritures P1-A, B et C ont été intégrées. Réservations en cours

- F04 et D06 repris sur d4cb4f9 et revus favorablement par 10, dont 126 tests ciblés. 01 reprend les fichiers Rust pour P2-B, dont appdata, gestion des générations, catalogue, stockage privé, origine du volume et projection publique.
- 09 revoit P1-C puis complète les sondes de mesure, de fermeture et Safari. 10 contrôle les correctifs de 09 et les incréments Rust.
- 07 a corrigé quatre pertes de fermeture sur des transitions absentes du premier jeu, avec 44/44 essais supplémentaires passés sur 9569356. Revue de 09 favorable sur cette révision avec les 44 premières ouvertures et les 32 actions fond et Échap. 07 réserve désormais le cœur visuel P2-C selon PLAN, la préférence de mouvement de Plex et MyElectricalData, et la nouvelle recette de personnalisation.
- 03 a libéré le schéma YAML de 313aba3 et reprend les réserves de 10 dans state.rs et tests/state.rs. 05 reprend la distinction absence et état inconnu du tunnel dans status.rs, AirVPN et tests/widgets.test.cjs. 01 contrôle les fuseaux inconnus et reprend les tests d’installation.
- 04 réserve la projection explicite de l’index public dans `src/public.rs` et ses tests. 01 intègre ses appels et les seuls fichiers servis. 05 a libéré les cadrans AirVPN et Dockhand et 01 a fait refuser la zone fictive Etc/Unknown.

**Première action inachevée** — P2-B, terminer le raccordement des réglages et de la base au collecteur et publier uniquement la projection anonyme sous le répertoire courant. Deux régressions reproduites sur copie au lot P2-A2, structure SQLite incomplète et permissions insuffisamment privées. Corriger, tester et revoir ces réserves, le cas de zone inconnue, AirVPN et les nouvelles sondes. Aucune livraison avant les contrôles T0 à T11, les revues indépendantes, une restauration prouvée et les protections de branche.

### Complément de reprise

Le banc arm64 a également construit la référence depuis les fichiers inchangés et vérifié les trois profils. La production de métadonnées Docker 29 a motivé une vérification complémentaire de l’annotation de configuration de l’image. Sur copie sans distant, le marqueur synthétique annoté pour exemption provoque bien un refus Gitleaks en mode historique et en mode dossier (code 23 pour chacun). Les nouveaux scénarios vérifient aussi un échec Git initial ou final sans sortie, la présence de chaque suite et le refus d’un fichier Docker concurrent. La relecture de ces correctifs reste à faire.

Le pilote Safari 27.3.1 répond au contrôle de disponibilité. La création effective d’une session dédiée a expiré avant toute visite de la démo, sans fenêtre pilotée ni réglage modifié. Les tests de protection du banc passent, la recette Safari réelle reste ouverte. Ne pas confondre cette limite avec les deux moteurs de test.

Le banc x86 isolé, doté de son propre noyau, confirme les trois modes minimal, partiel et démo sur le manifeste amd64 épinglé de 0.1.0, sans aucune modification de la sonde de santé. Aucun conteneur ni volume résiduel. Cette validation ne vaut que pour la référence.

La sonde à froid renforcée confirme 11 clics sur la croix, 33 hors cible et 9 fenêtres restées ouvertes sur 44 essais de la référence, avec un déplacement maximal de 312,05 px. Le protocole 2 conserve les octets et les empreintes des données et de l’application séparément. 79 tests Node réussis sur le lot avec ces contrôles.

P1-B, deux refus manquants reproduits puis corrigés sur les seules données de test. Vérifications ciblées `cargo test --locked --lib docker_` réussies pour les URL du relais, la méthode de lecture et les paramètres précis du relevé. La fixture Beszel de démonstration porte maintenant les métadonnées de pagination, sans changement des données affichées.

P1-A sur 294d89b, 131 tests réussis après extraction isolée des fichiers de ce lot à partir de 6c4531b. Contrôles supplémentaires de la transition de journée, de La Havane et des processus séparés pour éviter les effets du verrou de sortie sur Mac. Les 132 tests des répétitions de développement comprenaient également le nouveau contrôle d’autorité de confiance P1-D.

P1-C sur 3e06ed0, douze scénarios ciblés sur deux moteurs. Sur sa copie isolée, la sonde confirme 44 clics directs et retours du focus sur 44, dérive maximale 0 px. La preuve intégrée doit inclure les autres cadrans modifiés et les changements de dépendances.

P1-B sur d8603f2 et 582e478, sept essais d’intégration et sept essais de cadrans, échec avant et succès après. Le rattachement du volume du portail à appdata appartient à P2-B. P1-D sur 4fc73d8, migration des dates et du chargement des autorités de confiance. Audit local strict passé de trois alertes bloquantes à zéro, sur 108 dépendances verrouillées. Revue indépendante à effectuer.

Revue 10 favorable sur les corrections de f2edfa4 et 756fb54 avec deux améliorations des sondes à suivre. Empreintes du protocole 2 recoupées. Avis favorable sur F01, F02, F05 et F10 de 294d89b dans le périmètre Rust. Deux réserves ouvertes. Risque haut sur la restauration d’une ancienne fiche de fournisseur lors d’un changement d’autorisation en cours d’exécution. Risque moyen sur l’acceptation d’une variante de casse du nom du service Docker par la fonction de transport, hors parcours de production actuels.

Recette d’intégration de P1 avant les corrections de revue et avant YAML. Le code de 4fc73d8 avec la vérification étendue passe formatage, compilation, Clippy strict, 147 tests Rust, 88 tests Node, contrôle de 31 manifestes, audits Rust et npm, Gitleaks historique et arbre. Sur les deux moteurs, 30 cadrans, 19 fenêtres, les douze scénarios ciblés et les 44 appuis à froid passent avec le même jeu de démo fonctionnel. Cette exécution ne valide ni une future révision ni Docker sur le candidat.

P2-A, schéma et bibliothèque privée prêts à raccorder. Dix tests YAML et neuf tests SQLite réussis dont interruption en pleine transaction, base pleine, migration, version future, horodatage retardé, rétention, séparation des modes et contrôle des fiches. Audit des 129 dépendances verrouillées sans alerte avec la base disponible. Vérifications de l’inventaire et de l’arrêt sur erreur réussies (14 tests Node). Reste à prouver le raccordement réel au collecteur et aux fichiers servis.
