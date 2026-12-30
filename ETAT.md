# Point de reprise · 2026-12-30

Branche locale `develop/portail-0.2`. Base applicative `v0.1.0` au commit `eacf1dbde60d508971a0ab2270fc5617b5a9c11b`. P3 en consolidation, préparation de P4. Dernier lot Rust vérifié sur copie locale `abde812` (397 tests Rust, format et Clippy strict, 216 fichiers de construction). Les fournisseurs et canaux privés sont raccordés à la transaction de publication. Les destinataires et réponses restent simulés pour toute la recette. Aucune publication ou bascule. [PLAN](PLAN.md) et [TESTS](TESTS.md) font foi pour les conditions de réception.

## Résultats effectivement obtenus

- P0-A, dépôt propre au départ, un worktree, origine et tag concordants, sauvegarde Git locale vérifiée. Les trois références publiques 0.1.0, sha-eacf1db… et latest correspondent à l’index amd64 et arm64 de [previous-release.json](scripts/previous-release.json). Outillage de référence Rust 1.101.0, Node 26.15.1, Playwright 1.65.1.
- Sur eacf1db, format, check verrouillé, Clippy strict, 124 tests Rust dont transport HTTP local, 9 tests Node du cache et syntaxe du lanceur réussis. Une première tentative sans écoute locale a échoué sur transport. Relance intégrale autorisée réussie. Démo sans erreur de source. WebKit et Chromium ont vérifié 30 icônes et 19 fenêtres aux largeurs 1440, 390 et 320.
- P0-B, inventaire de 31 manifestes relu par 10. Mesures animées sur adf541b, 160 captures privées et 320 interactions standard vérifiées. La sonde à froid reproduit 24 pertes de ciblage souris et 9 échecs tactiles émulés sur Plex, BookOrbit et Météo. AirVPN réussit ses 11 essais. Revue indépendante 10 confirmant les rapports, demandant de renforcer les critères et les contrôles du fond et d’Échap. Les derniers cadrans sont coupés sur mobile. Commandes Plex partiellement cachées en paysage.
- P0-C, 39 tests Node ciblés sur b1980f6 puis 45 avec la mesure sur adf541b. F11 reproduit aux quatre sorties puis corrigé. Les audits de l’historique et des fichiers avec Gitleaks 8.30.1 et l’audit npm sont propres. cargo-audit 0.23.0 indique trois dépendances non maintenues, chrono, chrono-tz et rustls-pemfile. Revue 10 de b1980f6 avec corrections en cours. Crochet pre-push activé localement.
- P0-D, exercice réussi sur copie sans distant de b1980f685fa83d59729e455e806af525eb129747. L’ajout de la règle interdite `!appdata/config.yaml` a été refusé par le contrôle du contexte. Le crochet a également refusé l’arbre divergent. Une session vierge a retrouvé les consignes, exclusions D18–D23 et D29–D43, la branche, le commit, les 39 tests réussis, les deux écarts locaux, la ligne 159 et l’action précise à reprendre. Empreintes des écarts et arbre indexé inchangés. Après retrait de la seule règle de test, 31 manifestes et 155 fichiers revalidés.
- Banc isolé disponible sur le Mac. La référence publique arm64 passe les trois modes Docker. Sous Rosetta, la version amd64 démarre et publie le relevé, mais sa sonde historique assimile l’interpréteur vu dans /proc à un processus étranger. Lever cette limite sur un banc adapté sans affaiblir la vérification d’identité. Aucune preuve iPhone physique à cette étape.

## Réservations et prochaine action

**Première action inachevée** — sur données de test, vérifier le refus des envois expirés et le mode ponctuel, puis la collecte des services aux dates décalées. Reprendre la recette et les preuves documentaires sur démo intégrée. Aucune livraison avant les contrôles T0 à T11, les revues indépendantes, une restauration prouvée et les protections du dépôt.

- 01 coordonne la mémoire et prend en charge les fichiers d’intégration Rust, la configuration, les journaux, les essais d’installation, Cargo, les listes de ressources, les scripts de vérification, Compose, le banc et `tests/managed*`.
- 02, 04, 05, 06, 07, 08 et 09 ont remis leurs lots. 04 et 06 préparent les données publiques de provenance Alpine et Go hors dépôt. 01 reprend `scripts/previews.cjs`, les images des guides et les tests documentaires. 10 assure les revues indépendantes des corrections de dates, des alertes de collecte et de la distribution.
- 02 et 03 ont libéré leurs fichiers. 01 prend les ajustements de la revue P3-B par 10. Les reprises et les preuves de chaque revue sont consignées en fin de journal.
- Les affectations plus anciennes ci-dessous constituent l’historique des reprises. Les réservations figurant dans la présente section priment sur les mentions anciennes.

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

P2-A, schéma et bibliothèque privée prêts à raccorder. Dix tests YAML et neuf tests SQLite réussis dont interruption en pleine transaction, base pleine, migration, version future, horodatage retardé, rétention, séparation des modes et contrôle des fiches. Audit des 129 dépendances verrouillées sans alerte avec la base disponible. Vérifications de l’inventaire et de l’arrêt sur erreur réussies (14 tests Node). Restait à prouver le raccordement réel au collecteur et aux fichiers servis.

P2-A2 sur 65fe5d2, réserves de structure et de permissions de 10 reproduites. La correction vérifie aussi l’intégrité des fiches, les dates et les modifications externes. Sur une copie avec le lot seul, 124 tests de bibliothèque et 16 d’intégration réussis. Une course lors de l’essai d’interruption brutale a nécessité une libération explicite du verrou après fermeture de la connexion. Les 30 répétitions des 16 intégrations suivantes ont réussi. L’activation de la projection publique et les essais de changements du YAML sont en cours sur la branche de travail.

Avis 10 favorable sur 01937d7. Le premier essai ouvrant un incident sur VPN indéterminé a échoué avant correction. Les sept contrôles d’incidents réussissent. Sur 5ae4720, cinq nouvelles reproductions SQLite, 131 tests de bibliothèque et 21 d’intégration réussis sur copie macOS, dont 30 répétitions des intégrations. Revue 10 favorable sauf pour l’actualisation d’une même source pendant un recul d’horloge. Contrôle Linux à faire au banc.

P2-C sur edf287f. Les 21 fichiers correspondent à la copie isolée examinée. Les 15 tests d’arrêt sur erreur passent, y compris le refus d’une erreur de personnalisation qui passait avant. 31 manifestes, 160 ressources et contrat de démonstration vérifiés. Avec WebKit et Chromium, quatre formats, 30 cadrans puis 31 et 51 sur des variantes simulées, 48 captures privées. Les 14 scénarios de fiabilité passent. Ces résultats ne prouvent ni le vrai rapport Alertes ni le nouveau collecteur.

Sur copie de edf287f, le cas d’une tentative et d’une mesure de la même grandeur après un recul de 60 secondes restait masqué. Après correction, 131 tests de bibliothèque et 22 d’intégration réussis, Clippy strict ciblé propre. Les autres grandeurs dont le relevé est temporairement dans le futur restent conservées en privé. Revue indépendante à suivre.

P2-B sur d3de51f. Formatage, compilation, Clippy strict, 225 tests Rust, 17 vérifications Node ciblées, 31 manifestes et 165 ressources vérifiés sur copie isolée. Dix essais d’installation et de reprise dont retrait à chaud, perte de l’espace temporaire et reprise sans API. Sur 1681008, dix tests Rust supplémentaires dont le refus des anciens caches BookOrbit même avec réutilisation d’un numéro. Total 235 réussis, contrôle de format, compilation et Clippy strict réussis. Les changements sur les anciens tests sont motivés par D16 et D51 et en revue indépendante. La nouvelle copie de démo ne valide pas les futures galeries.

05bf4ca. Sur edf287f, le double retardant le rendu jusqu’à la réouverture était accepté 44 fois à tort. Les 44 contre-épreuves sont maintenant refusées et les 44 changements réels visibles pendant l’appui passent. 11 tests ciblés Node réussis. Autre réserve de 09 sur la fermeture inverse. Les trajectoires passent successivement à 31/32, 32/32 et 32/32. Un retour final à l’opacité totale est reproduit 3 fois sur 20 sous WebKit paysage tactile. 07 réserve aussi cette correction. Aucune tolérance assouplie.

6934066, les 28 images JPEG de démonstration sont créées par tracé original hors ligne. Tests de présence et d’unicité en échec avant, puis réussis. 193 fichiers vérifiés, trois tests d’inventaire et le contrat Rust de démo passent. La collecte simulée renvoie zéro source en erreur.

Avis 10 favorable sur 72b0cce. Quatre réserves élevées en cours. 01 reprend `src/{appdata,files,state,publish,engine,public}.rs` pour la création exclusive du YAML, les interruptions en cours de publication, la cohérence index–fiches et le jeton de retrait d’une bibliothèque. 01 reprend aussi la vérification d’une révocation côté navigateur. 07 garde l’exclusivité du cœur visuel.

P2-B2. 01 réserve également `src/modules/export.rs` pour la version privée du périmètre des livres, `src/runtime.rs` pour les réussites des cadrans alimentés par une source commune et les tests associés.

Revue 10 favorable sur 05bf4ca et 6934066. Les deux réserves D51 sur le cache de 1681008 ont trois reproductions sur 8e8440b et un correctif 43a30b7, 165 tests de bibliothèque réussis. Vérification navigateur et relecture à suivre. Trois réserves P2-B sur la reprise reproduites sur 43a30b7 avant correction, 243 essais Rust réussis sur la copie corrigée incluant un cas d’interruption de nettoyage.

08 réserve maintenant `Dockerfile`, `Caddyfile`, `portal-start`, `compose.yaml`, `.env.example`, `scripts/smoke.sh` et `scripts/rehearse.sh`. 01 conserve les listes de fichiers et scripts de vérification, les essais Docker, `src/appdata.rs`, `src/catalog.rs`, `src/runtime.rs`, `tests/appdata.rs`, `tests/transport.rs` et `src/sheets.rs` pour les réserves de 10 sur le contrôle des deux natifs, le dernier succès RAID, les grandes configurations compactes et les métadonnées des illustrations.

Réservation P3-A. 04 prend exclusivement `src/report.rs` et `src/report/`, tests compris, sur le contrat public de b410fa4. 01 intègre les exports Rust, la persistance, les nouveaux champs publics et le contexte Docker. Les revues restent indépendantes. Les modifications de suivi sont regroupées après les tests.

Revue 10 de D16, D45 et F02. États incohérents RAID et mémoire reproduits puis corrigés dans b410fa4, dates séparées des cadrans alimentés par la même source avec reprise SQLite. Installation sans Horloge et YAML compact non conservable acceptés à tort avant 17100ce. La correction vérifie aussi le retrait à chaud et le fichier de reprise. Sur c7a28b6, 243 tests Rust réussis, sur 17100ce, 245.

7637e5a intègre le lot visuel de 05 et les obligations d’inventaire et de recette. Échec attendu du test de sortie de galerie et de l’inventaire avant raccordement, 247 tests Rust et 19 tests Node ciblés passés après. 195 ressources. Recette des 30 cadrans et 19 fenêtres sur WebKit et Chromium à 1440, 390 et 320 réussie. Sur le gel de 05, 22 scénarios et 64 captures de galerie. F03 et les 13 autres scénarios de fiabilité vérifiés aussi sur les anciens relevés. Deux moteurs émulés. Aucun résultat matériel implicite. La version coordonnée du cœur visuel et les tests de retrait restent à vérifier.

01 réserve `tests/interaction-reliability.cjs`, `tests/managed.cjs`, les contrôles d’exécution, Cargo et `src/sheets.rs` pour les régressions restantes. 04 et 08 gardent leurs réservations.

78858a9 correspond aux empreintes des cinq fichiers de 07. 8/8 configurations dans les deux jeux, 96 captures contrôlées. Diagnostic WebKit paysage sur Plex, 34 doubles animations et 7 rebonds sur 34 avant, aucun après. 44 mises à jour pendant l’appui sans déplacement, 32/32 trajectoires réussies sur la copie du lot. Relecture indépendante à suivre.

2088ab0. Contrat des six fiches publiques simulées et recette des deux moteurs réussis sur la projection du collecteur de 7637e5a. La contre-épreuve d’arrêt en cas d’erreur de vérification du site géré a d’abord échoué. Les 17 tests du script passent ensuite. Les 16 parcours de fiabilité dont une révocation pendant une fenêtre ouverte passent sur les deux moteurs. Relecture et reprise avec 78858a9 à faire.

05 reprend les fichiers `site/modules/additions/widget.js`, `site/portal/core.js` et `tests/galleries.cjs` pour D48/D52 lors de la révocation d’une seule rubrique. 01 conserve `src/runtime.rs` pour la reprise D16 depuis une ancienne base et les fichiers de 08 pour le contrôle réel sur banc.

Le premier lien Linux musl sur le banc arm64 a échoué sur le symbole `renameat2`. 01 réserve `src/files.rs` pour corriger l’appel en conservant la garantie de non-écrasement. L’image n’a pas encore été produite sur cette révision. 10 confirme la levée des réserves D51 de confidentialité sur 43a30b7, de l’atomicité sur c7a28b6, des natifs et du contrôle YAML sur 17100ce. B410fa4 à compléter pour les dates héritées lorsque la première lecture échoue.

01 reprend `src/catalog.rs`, `src/config.rs`, `tests/appdata.rs` et les contrôles d’approvisionnement Docker dans `scripts/verify.sh`, `.github/workflows`, `tests/verify.test.mjs` et `scripts/reference.sh`. La tentative de construction de correction est en cours sur la même référence publique, avec deux programmes d’essai placés hors contexte Docker.

Arm64 isolé. Après correction Linux de 07fb528, l’image d’essai du périmètre Docker (manifeste local d682e985…) passe les trois profils, la migration depuis l’index immuable de 0.1.0, les essais de sauvegarde sans manifeste et altérée, les deux restaurations et le retour 0.1.0. Aucun volume ni conteneur résiduel au terme de chaque série. La procédure utilise Compose sans port ni réseau avec un volume du banc. Le montage réel d’un dossier et le banc amd64 restent à vérifier. Les 66 contrôles Node de livraison réussissent. ShellCheck propre. 27d5618, 249 tests Rust sur copie après échec des deux régressions sur manifeste incomplet et date de succès héritée.

02 réserve `src/providers.rs` et `src/providers/`, tests compris, pour le volet fournisseurs et budgets de P3-B. 01 intègre l’API, les autorisations Docker, la persistance et la coordination avec les canaux. 05 détient aussi `site/portal/swipe.js` pour son dernier correctif de geste. 09 revoit 78858a9 et 2088ab0.

51529e1. Deux régressions initiales sur l’exposition des métadonnées des jaquettes. Nouvelle vérification des octets décompressés et réencodage des seuls pixels bornés, 251 tests Rust réussis, Clippy strict et audit des 141 dépendances propres sur le verrou. Les six révisions des fiches de démo correspondent à leur contenu.

bae5a94. 20 cas supplémentaires de synthèse locale (dont les dix premiers en échec avant développement). 271 tests Rust réussis sur copie, Clippy strict, 31 manifestes, 199 fichiers inventoriés. Ce lot ne publie encore aucun bilan. 09 a confirmé 44/44 changements avant relâchement, 32/32 trajectoires et les 16 cas de fiabilité sur le jeu public de 78858a9 et 2088ab0. Trois corrections en cours après revue. Sur un jeu brut, une ouverture ne progressait pas encore à la troisième trame. BD seule est annoncée partielle à tort. La sonde de publication laisse passer trois mutations interdites sur copie, une rubrique inconnue, un marqueur dans un manifeste encodé et un fichier imbriqué supplémentaire.

701ac6e. Six altérations du véritable site géré passaient avec un code nul. Après correction les six échouent avant copie, le site intact passe. Le contrôle F11 simulé a donné 0 au lieu de 34 puis les 22 tests ciblés ont réussi. Relecture à suivre. c85cfee, gel de 05 revérifié. Les douze réserves reproduites dont BD seule passent sur les deux moteurs, 34 scénarios de galeries, 16 de fiabilité, 8 configurations de personnalisation, 112 captures de démo sur le lot.

10 valide les correctifs 27d5618 et 51529e1. Réserve sur 07fb528, un dossier privé monté en 0755 ou 0777 restait accepté par le lanceur. 01 reprend `portal-start`, `scripts/smoke.sh`, le banc Bind et la reprise. 07 réserve `site/modules/alerts/{module.json,style.css,widget.js}` et `tests/alerts.cjs`. 01 reprend les fichiers Rust de 04 et leur raccordement.

07 prend aussi `site/portal/{core,details,modules}.js` si nécessaire pour invalider immédiatement un accès retiré. 01 réserve les corrections P3-A de `src/report*` et les mesures de `src/runtime.rs` avec leur historique.

03 réserve `src/notifications.rs` et `src/notifications/` pour les canaux, la temporisation et la reprise, exclusivement sur des simulations. 01 conserve Cargo, les variables et l’intégration. Les réglages de notification restent privés. Seul un signal de notification générique peut accompagner le bilan pour un navigateur ayant opté pour les avis.

20627b2. L’essai réel a d’abord échoué car le lanceur acceptait 0755. Le nouveau lot sur les sources Docker de 07fb528 a bien refusé les modes 0755 et 0777, réussi les trois profils, le passage de 0.1.0, les deux restaurations et le retour. Le montage Compose d’un dossier 0700 réel dans la VM a rendu les deux natifs et les fichiers privés en 0600. Seul le répertoire de test du banc (44 Kio) a été effacé, ainsi que l’étiquette, le réseau et le conteneur créés, sans aucun volume résiduel. Cette preuve ne vaut pas pour l’image de livraison.

478ae9f a reproduit et corrigé sept cas après les réserves de 10 dont six contre-épreuves indépendantes. Température non datée, incident dont la mesure devient absente, couverture réduite, interruption connue de collecte ou de saturation malgré le graphique et informations partielles de conteneurs. Progression RAID limitée aux opérations et pourcentages publics valides. 278 tests Rust, Clippy strict et les 26 essais indépendants rejoués sur la bibliothèque corrigée. Avis indépendant sur le correctif à obtenir.

09 reprend en priorité la revue de 701ac6e et c85cfee et la mesure sur `tests/measure-interactions.cjs` et `tests/measure.test.cjs`. 01 réserve `src/settings.rs` pour la cohérence du YAML avec ses exemples commentés, `src/providers*` après gel et `tests/activate-alerts.cjs`, `tests/managed.cjs`, `tests/verify.test.mjs` et `scripts/verify.sh` pour la seconde démonstration isolée.

Le raccordement P3-A en cours part de 478ae9f. Les trois essais du collecteur ont échoué sur la copie initiale puis réussi, dont perte du stockage temporaire et import limité du début de l’incident. Autres défauts reproduits sur le texte nominal et sur l’indentation des exemples YAML du fichier généré. Après correction, 283 tests Rust, Clippy strict et 32 manifestes sur la copie du lot. Deux nouvelles erreurs simulées d’activation et de recette ne bloquaient pas la vérification. La copie isolée corrigée passe les 24 contrôles Node, les deux démonstrations du collecteur et les six rejets de mutation. Sur l’arbre de travail intermédiaire, le contrôle d’inventaire refuse les fichiers des deux lots de fournisseurs et de notifications encore non intégrés, comme prévu. La recette intégrée et les revues restent à faire.

01 réserve `src/comparisons.rs` avec `src/lib.rs`, `src/state.rs` et les essais de comparaison pour D16. Le prochain lot de 05 portera sur le rendu des seuls écarts publiables dans les fiches concernées.

Suite à la revue de 09, 01 réserve aussi `tests/galleries.cjs` pour conserver les premiers parcours sur le jeu historique sans statut de serveur et contrôler également les scénarios de révocation avec le véritable site géré.

05 réserve le rendu des comparaisons dans `site/modules/{cpu,ram,storage,dsm,freebox-delta,myelectricaldata}`, `site/portal/media.js` et `tests/comparisons*`. 06 réserve `docs/modules/`, `docs/guide.md`, `tests/examples*` et le README. Les attributions de licences, le benchmark, les variables Compose et les modes de démarrage, restauration et promotion restent coordonnés par 01. Les étapes précédentes requièrent une révision indépendante.

01 réserve `tests/options.test.mjs`, `.env.example`, `compose.yaml`, `config.example.yaml` et `tests/config.rs` pour l’intégration des autorisations, des budgets et des canaux privés.

01 prend `docs/{dashboard,weather}.png`, `docs/previews/`, `docs/alertes.md`, `docs/restauration.md` et la génération à partir des démonstrations. Les deux variantes d’inventaire et de galerie demandent des contre-épreuves distinctes. Sur une copie privée sans la commande de galerie brute, 09 a encore obtenu le succès F11. 01 reprend ce contrôle. 06 détient aussi README.fr.md.

À partir de l’intégration du gel P3-A et P3-C, 05 prend aussi `site/portal/{panels.css,details.js}` pour partager les écarts dans les six fenêtres, après le commit de 01.

01 réserve `scripts/smoke.sh`, `tests/smoke.test.mjs` et le registre de vérification. La revue de 10 a reproduit avec le code 77 une lecture des journaux Docker défaillante interprétée à tort comme une preuve du refus des permissions.

Le gel 4ef2a10 reprend le lot Alertes de 07 avec les documents gérés de 01. 283 essais Rust, 26 contrôles Node, deux inventaires et 6 rejets de mutation. 68 parcours de galeries en deux séries de 34 (données brutes et projection), 18 d’Alertes sur le gel. Échec de la suppression de chacune des étapes distinguées F11 confirmé. 10 poursuit la revue. Réserve sur la confirmation lorsque le premier état CPU ou mémoire est déjà périmé. 01 conserve `src/report/{resources,tests}.rs`, `src/report.rs` et les réservations D16 pour dater les observations de température avec la même règle dans le bilan et la base.

Transfert à 06 de `docs/restauration.md` pour les procédures Docker d’installation, de migration et de retour arrière sur le périmètre générique. 01 conserve le guide des alertes et les captures de démonstration.

9a928e9 a fait passer les cinq essais sur l’historique puis la reprise avec retrait CPU et stockage. 289 tests Rust, même horodatage thermique pour comparaison et synthèse. 12cc2bc intègre les empreintes des deux fichiers de 09, 13 essais Node et deux séries de 32 actions de fermeture rapide sur copie. Le protocole dismiss/2 mesure le délai réel et requiert l’animation en cours. Les preuves de version restent à produire.

4a6d01c. Trois nouveaux cas échouaient avant correction. Un premier état de collecte inconnu laissait la courbe confirmer une situation à travers une lacune. Une dégradation RAID héritée datait à tort le début d’une opération suivante. Deux symptômes RAID différents de même niveau se confirmaient mutuellement. 292 essais Rust, format et Clippy strict sur le correctif. 14d83d3. 3 échecs de commande Docker masqués par le contrôle des montages, reproduits puis corrigés. 28 essais Node, ShellCheck, refus 0755 et 0777 puis 3 profils rejoués sur la précédente image d’essai arm64. Aucun volume ni conteneur résiduel. Revue à poursuivre.

Pour la procédure de 06, Compose 5.8.1 sur client macOS a extrait les données du volume nommé arrêté de la 0.1.0 de démonstration. Avec et sans option d’archive, 13 entrées dont le marqueur caché et le même index. La copie appartient au compte du client. Vérifier le propriétaire à destination. Le volume et le conteneur du banc ont été retirés. 01 reprend `src/runtime.rs`, `tests/appdata.rs` et les deux contrôles d’inventaire `tests/managed*.cjs` pour le recul d’horloge et les variantes du rapport.

Retours de revue en cours, 01 garde `src/report*` pour dissocier un état RAID provisoire de la confirmation de rétablissement puis `src/{state,comparisons}.rs` et `tests/state.rs` pour l’historique électrique. 09 a livré ses sondes, 10 a validé 12cc2bc. Le retour d’horloge f685276 reproduisait la perte de la date de tentative devant la nouvelle observation. 293 essais Rust réussis, à relire.

06 prend aussi `docs/benchmark.md` pour le comparatif de conception et ses références publiques, sans reprise de code tiers. 01 conserve la vérification des dépendances effectivement distribuées et des attributions.

512525a et 4fe467c étendent l’inventaire public. Après 11 nouvelles altérations acceptées à tort, 09 a pu passer encore 7 valeurs incompatibles sur des copies de test. Contrôle strict du périmètre, de la rubrique, des dates et du type de chaque entrée. Rejet de 13 altérations sur la démonstration historique gérée et 26 sur celle avec Alertes. Témoins intacts vérifiés.

738c957. À la suite d’un incident, une opération RAID transitoire supprimait le délai de confirmation du retour. Une vérification pouvait aussi donner son heure de début à une reconstruction différente. Ces deux cas ont échoué avant la correction. 295 essais Rust après correction. 10 confirme la levée des réserves sur 14d83d3, f685276 et 738c957 avec 5 essais de commandes factices, 4 sur le recul d’horloge et 52 sur le rapport dont une matrice de 20 transitions.

79f6ee8. Les 365 jours de comparaison électrique expiraient avant la dernière journée complète reçue. Deux tests échouaient, dont une série de 364 points au lieu des 366 attendus. Après correction, 297 essais réussis. 1487ee4. Échec de la suppression F11 en premier, puis 40 contrôles Node et la recette des six fiches refaits sur la démo régénérée, 48 ouvertures sur quatre formats et deux moteurs. Relecture de 09 en cours. Après 4ef2a10, il confirme également les deux séries de 34 galeries et les 18 scénarios Alertes. Nouvelles réserves sur rapport altéré et sur une révocation pendant une demande de permission. 07 reprendra `site/modules/alerts/widget.js` et `tests/alerts.cjs`.

01 intègre les fichiers P3-B de 02 et 03 et les tests complémentaires de 10. Les modèles et le booléen YAML ont été contrôlés sans fournisseur actif. Conserver les preuves d’échec avant corrections de la comptabilité et du lien entre un incident et les avis. Revoir séparément les étapes F11 de construction et les validations du navigateur. Les captures des fiches et les contrôles de documentation nécessitent encore la démo intégrée.

05 reprend `site/modules/myelectricaldata/widget.js`, `site/portal/media.js` et `tests/comparisons.cjs` pour les faibles écarts et pour refuser une journée électrique incomplète. 01 réserve le connecteur `src/modules/myelectricaldata/connector.rs` et les essais de rétention liés à la fenêtre réellement demandée. Les 14 cas en échec avant corrections des acteurs privés sont reproduits sur copie de 05d3b4b et des fichiers d’intégration de 01, sans utilisation d’aucun transport réel.

04 réserve `src/report/collection.rs` pour dater les pertes et retours de collecte sur preuves publiques, en particulier le groupe des trois nouveautés, sans les confondre avec une panne du service. 01 conserve le raccordement à `src/report.rs`, aux notifications et à la synthèse.

08 réserve `scripts/image-scan.mjs` et `tests/image-scan.test.mjs` pour vérifier l’inventaire et les contenus interdits dans les couches et métadonnées des images exportées. 01 conserve le raccordement des recettes et des workflows. 01 reprend `scripts/verify.sh` et `tests/verify.test.mjs` pour la distinction des deux navigateurs et des deux générations YAML. Les agents 05 et 07 conservent leurs seuls correctifs visuels.

05 étend la réservation à `site/modules/myelectricaldata/style.css` pour les petits écrans et 01 reprend `site/modules/alerts/widget.js` et `tests/alerts.cjs` après contrôle du gel de 07 pour distinguer la date de tentative et le dernier succès.

01 réserve `src/state.rs`, `src/comparisons.rs`, `tests/state.rs` et les dates de `src/modules/myelectricaldata/connector.rs` pour vérifier le décalage entre journée électrique et UTC. Pour le changement de périmètre BookOrbit, 01 réserve aussi `src/engine.rs` et les essais de migration concernés. Les dossiers de gel 05 et 07 sont repris par 01 pour l’intégration avant relecture.

06 réserve `licenses/cargo.txt`, `THIRD_PARTY.md`, `ICONS.md`, `scripts/licenses.mjs` et `tests/licenses.test.mjs` pour l’inventaire et les notices des ressources distribuées. 01 conserve Cargo, les workflows et la commande commune. Les icônes et les ressources visuelles demeurent gelées.

c0daeda a été revu par 09. 07 réserve `site/modules/alerts/widget.js`, `tests/alerts.cjs`, `site/modules/myelectricaldata/widget.js`, `tests/comparisons.cjs` pour arrêter la parole lors du changement de nature de la date et vérifier la dernière mesure de repli quand la courbe reste affichée. 01 conserve le reste des interventions sur les avis, leur comptabilité et leurs dates.

## Reprise des avis et de la distribution

- 00728fa. 14 contre-épreuves reproduites puis corrigées sur la copie des acteurs 02 et 03. La dernière vérification a passé 355 tests Rust, dont la conservation d’une réservation incertaine en démo. Le formatage, Clippy, le contrôle du contexte à 214 fichiers et l’audit hors ligne du verrou ont réussi. L’étape précédente à 55 sur 56 a été refusée, car elle gardait l'identifiant de la tentative après retrait du module.
- d8003cc. Les 14 jours consécutifs doivent se situer dans la fenêtre de 24 jours demandée. La date de deux essais de décembre, initialement placée en janvier, a été recentrée pour conserver les doublons et les longueurs 13 et 14. Avis favorable de 10 avec réserve sur l’horloge des tests, traitée en 4a83acf.
- 40697ed. Après échecs reproduits, une perte partielle ne provoque plus trois tentatives au lieu d’une, une rechute réelle peut être distinguée, un simple rétablissement n’occulte pas une information prioritaire. L’avis du navigateur n’accepte que la dernière révision datée. Relecture favorable de 10 sur ces corrections. Sa revue de 4c81c9d confirme aussi les 47 contrôles des modèles. Les réserves de coût et de temporisation restent ouvertes.
- c0daeda. La démo privée régénérée a passé 360 tests Rust, 40 contrôles Node ciblés, les 13 et 26 retraits ou altérations du jeu public, 22 groupes Alertes et 48 ouvertures des fiches. Relecture indépendante de 09 sur les deux moteurs, avec deux réserves sur le changement de nature de la date pendant une lecture et sur un ancien relevé électrique sans observation.
- 5925ece. 52 essais hors ligne et 11 couches du témoin historique arm64, recoupés par 10. Les sources courantes refusent cette ancienne image. Améliorer la reconnaissance des affectations dans l’historique, les durées de la sonde de santé et le rapprochement des empreintes. Cette vérification ne remplace pas l’essai sur les images de livraison.
- 4a83acf. La perte d’un jour à New York et deux échecs du connecteur à Auckland ont été reproduits. Les limites de jour de quatre fuseaux, les trois cas du connecteur à Auckland et la suite Rust passent après correction. Relecture à faire.

01 réserve `docs/alertes.md`, `scripts/previews.cjs`, `docs/dashboard.png`, `docs/weather.png`, `docs/previews` et les commandes de recette et workflows correspondants. Conserver le répertoire privé de reprise, sans transférer ses journaux ni ses images de contrôle dans Git.

dde32bf. Le coût exact de 123 millionièmes était compté 124, et deux avis étaient émis à tort à la suite d’une brève rechute ou d’un recul d’horloge. Les trois échecs ont été reproduits puis corrigés. 365 tests Rust et 214 ressources du contexte validés. Relecture de 10 en cours. Les contrôles de délai avant émission et le mode ponctuel restent à faire.

02 réserve `src/journal.rs`, `src/appdata.rs` et `src/catalog.rs` pour les diagnostics structurés. 01 conserve `src/lib.rs`, `src/main.rs`, `src/engine.rs` et les tests binaires pour le raccordement. 01 réserve également le changement de version de reprise électrique dans `src/state.rs`, `tests/state.rs` et `scripts/rehearse.sh`.

07 reprend de 01 le seul générateur `scripts/previews.cjs`. 01 conserve les captures distribuées issues du jeu synthétique vérifié, les deux README et les contrôles de documentation. 09 a confirmé que 5ff2c4b levait les deux réserves d’affichage et de voix, sur WebKit et Chromium. 10 a confirmé les 83 essais de 07749cb et l’inventaire du témoin historique.

09 reprend temporairement le seul `tests/verify.test.mjs` pour la preuve distincte des quatre exécutions du collecteur et des deux parcours de grille. 01 conserve `scripts/verify.sh` et reprendra les autres contrôles de livraison de ce test après gel. 02 a remis les trois fichiers des journaux, raccordement par 01.

- 5ff2c4b. 365 essais Rust, 40 contrôles Node ciblés, 22 scénarios Alertes et 48 ouvertures des fiches sur la démo régénérée. Les deux réserves de 09 sont levées.
- 07749cb. 83 essais de couches, métadonnées et santé, 11 couches recoupées sur le témoin arm64, revu par 10. Les images candidates restent à vérifier.
- 7996f46. Les faux coûts et une tentative tardive de consultation de solde sont refusés. Les nouveaux épisodes observés pendant un recul d’horloge ne passent qu’après réexamen. 368 essais Rust.
- fec5172. 152 paquets, 305 références, 123 notices distinctes comparées aux archives et six essais ciblés. 04 confirme la fidélité aux octets. Obligations de rapprochement à inclure dans les commandes de recette.
- f96df7d. Le changement de fuseau entre écritures et reprise, refusé avant correction, passe dans les deux sens testés avec un ancrage privé de la journée. 370 essais Rust dont la mise à niveau du schéma v3. Avis favorable de 10 avec un cas limite identifié sur une base v2 intermédiaire non diffusée, à reprendre. Rejouer aussi les migrations en conteneur.

01 reprend les fichiers de tests de 09 après gel pour les contrôles de licences, de notices et d’images. 01 conserve les ajustements aux rapports, aux avis et au déclenchement dans `src/{report,providers,notifications,runtime,engine,main}.rs` et sous-modules, le raccordement des fichiers de 02 et 04 et leurs tests. Deux contre-épreuves de recul d’horloge partiel ont échoué sur f96df7d. 04 vérifie les sources publiques des paquets Alpine hors dépôt.

## Reprise des diagnostics et des dates

- 6a644c9. 29 tests du lanceur sur copies indépendantes, sans moteur. 09 a vérifié 28 mutations individuelles, 10 a confirmé les sorties 41 à 44 et refusé ses huit mutations.
- 45065e5. Réservations en double et perte du retour après un recul partiel reproduites. 373 essais Rust, avis favorable de 10 pour le recul simple avec réserve sur deux corrections d’heure successives.
- 8eef858. Échec de reprise des deux v2 déjà converties au jour civil, reproduit puis corrigé. Les 366 journées mesurées restent disponibles au dernier relevé. À la date courante, 355 journées sur la fenêtre annuelle à J−11 et 365 à J−1. L’essai qui exigeait 366 à ces deux dates interrogeait la mauvaise fenêtre. Les deux bornes sont désormais vérifiées ainsi que la corruption d'une ancre malgré une empreinte conforme. 374 essais et relecture favorable de 10.
- f2b236f. 392 essais. La perte commune aux trois galeries et le changement de sélection des bibliothèques conservaient un état inexact, reproduit sur copie. Un seul avis privé par ouverture, un seul avis de retour confirmé et pas de critique artificielle. La revue de 10 a signalé un cas de sources décalées.
- 4ac8bc0. Sur deux reculs d’heure, la première simulation annonçait le retour à 1090 au lieu d’attendre au moins 1140 et la seconde notifiait la perte à 1030 et à 1045. Après correction, 393 essais.
- abde812. Deux erreurs de lecture des journaux sur binaire reproduites avec un faux serveur HTTP local et une mauvaise configuration. 397 essais Rust réussis, avec diagnostics JSON et contrôle des marqueurs privés.

01 réserve `src/dispatch.rs`, les deux familles de tests d’émission, `tests/journal.rs` et les contrôles de construction liés. Les dossiers de remise par les rôles sont privés. Ne jamais intégrer les journaux ou les relevés d’exploitation au projet.
