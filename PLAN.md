# Plan de livraison

[Spécification](SPEC.md) · [État réel et réservations actives](ETAT.md) · [Preuves](TESTS.md) · [Arbitrages](DECISIONS.md)

Livrer le portail Rust et Caddy en une image multiarchitecture. Conserver le registre technique et la projection publique du collecteur. Garder la configuration et l’historique dans un stockage privé. Les étapes ci-dessous décrivent la séquence visée, sans présumer de leur réussite. Les codes T désignent les recettes de TESTS.

## Règles d’exécution

01 coordonne et intègre. Les rôles 02 collecteur, 03 persistance, 04 confidentialité, 05 modules, 06 documentation, 07 interface, 08 distribution et 09 recette ont des réservations temporaires. 10 assure la revue indépendante. Plusieurs titulaires d’un même rôle peuvent se succéder. Autoriser des lots parallèles si leurs écritures ne se croisent pas. Une réservation future ne donne aucun droit sur un fichier en cours.

Pour chaque ligne, reproduire l’écart par un test ciblé sur copie, constater l’échec, apporter la correction minimale, vérifier l’ensemble touché et le diff, consigner le commit local et demander la revue par une autre personne ou session. Refuser toute neutralisation d’un contrôle. En cas de retour, ouvrir un correctif traçable et refaire les vérifications concernées. Les preuves de version demeurent obligatoires même si un lot est terminé localement.

## Intégration 0.4.0

Préserver les données du prototype 0.1.0. Migrer sur copie et vérifier la première restauration applicative sur la 0.4.0. Rapprocher chaque lot du SHA exact retenu. E16a désigne la base d’intégration de développement. Les anciens lots de publication ci-dessous sont historiques. Suivre la [procédure de revue et de version](docs/procedure-04.md) et les [critères de recette](TESTS.md#recette-intégrée-040).

| Lot | Contrôle indépendant attendu |
|---|---|
| Configuration et migration | Ancien document complet, réservations, alertes locales, liens, conflits, restauration du YAML et reprise SQLite. |
| Accès et données | Origine, session, révocation, écriture atomique et refus de tout accès aux données privées depuis la vue publique. |
| Grille et thèmes | Géométrie, gestes réels, raccourcis, décors, retrait des ressources et persistance après redémarrage. |
| Livraison | CI protégée, recette sur les deux architectures, retour éprouvé et autorisation explicite. Seul 01 publie et pilote la bascule. |

## Itération 0.3.0 · grille en alvéoles

La base est la branche 0.2 sauvegardée. Sa livraison est annulée. La branche de travail 0.3 conserve la chaîne de contrôle et les fonctions transversales. Aucun envoi intermédiaire.

| Lot | Dépendance | Travail | Condition de sortie |
|---|---|---|---|
| A | Sauvegarde 0.2 | Ressources personnelles et configuration | Sélection sûre, retrait et réapparition des originaux, refus des entrées dangereuses et des modules inactifs |
| B | Modèles publics | État, texte, géométrie, fond animé | Vérification des états sans données inventées, pavage sur écrans variés et animation limitée aux rainures |
| C | A et B | Intégration de la grille, des gestes et des fenêtres | Essais sur les deux moteurs, horloge, météo, liens et détails, clavier, focus, rotation, contours et variantes de données |
| D | C | Banc Linux amd64 isolé et protégé | Construction bornée, limites stables à l’exécution, comparaison sur données fictives, refus anonyme et validation par le destinataire |
| D2 | D | Retouches demandées après l’essai Safari | Départ synchronisé du motif, titres alignés, accords et mémoire, vérification des logos personnels hors distribution, second essai du destinataire |
| D3 | D2 | Matières intégrées et derniers ajustements visuels | Six rendus animés et trois fixes, fond personnel prioritaire, comparaison sur la même grille, vérification de la pile isolée et avis du destinataire |
| D4 | D3 | Grain, reflets, carbone, Balayage libre, quatre icônes et identité b2 validée | Douze rendus animés et quatre fixes, priorité des fonds personnels, conservation des animations validées, signature sans déplacement et nouvel avis sur dev |
| D5 | D4 | Variations des quatre matières, heure et rayon de cire | Mouvements, libellés, cartes et dessin de la marque conservés. Accord sur les aperçus corrigés |
| D6 | D5 | Retrait du zoom interne, animation du rayon et centrage de l’heure | Zoom natif, navigation, cartouche visible, date et grille préservés. Avis sur la démo corrigée |
| D7 | D6 | Survol de grille, courbe de météo, calendrier vide et maquettes comparatives | Interactions stables, relevés fidèles et accord sur l’apparence des fenêtres |
| D8 | Maquettes D7 arbitrées | Grille, bibliothèque, fenêtres, projection Freebox et Seedbox, audit des retraits | Horloge et couleurs des seuils validées. Périmètre gelé. Vérifier les parcours, le reflet, les boîtiers, le cadre Plex et la confidentialité. Joindre les preuves du dernier lot à la décision visuelle |
| E | D8 validé | Contrôles de livraison de la version intégrée | Recette complète, revue indépendante et vérification de restauration. Publier puis installer après accord et réussite des contrôles. Conserver la pile de démonstration, la compilation et le tunnel |
| E1 | Préparation de la migration | Vérification des noms BookOrbit | Déclarer la paire exacte, refuser une paire concurrente et invalider les données anciennes à chaud et au redémarrage. Vérifier la disponibilité des autres galeries |
| E2 | Revue des références | Dernier retrait de code inutilisé | Contrôler les appels de couverture et les décors indépendants sur les deux modes de démonstration |
| E3 | E1 et E2 intégrés et relus | [PR de livraison](https://github.com/mcflykid/next-portail/pull/6) et [publication](CONTRIBUTING.md#publier-une-version) | Rapprocher les preuves de la révision, du tag, des sources et des deux images. Conserver les références de retour et vérifier la restauration |
| E4 | Version publiée et installation autorisée | Exploitation et stabilisation | Comparer chaque collecte, la projection publique et les interactions avant et après redémarrage du portail. Reproduire sur copie les défauts confirmés et publier un correctif distinct si nécessaire. Conserver les preuves privées et la pile de développement |

## Historique des lots 0.2.0

| Lot | Décisions | Dépend de | Auteur → revue | Fichiers réservables | Résultat et preuve attendus |
|---|---|---|---|---|---|
| P0-A | D01–D04 | départ | 01 → 10 | six documents racine, `scripts/previous-release.json` | T0, identité, sauvegarde du point de départ, outils et révisions rapprochés |
| P0-B | D08–D14, D46 | A | 06, 09 → 10 | `docs/reference-icones.md`, `tests/measure*`, `tests/safari*` (01) | T1, parcours de toutes les icônes avant changement, captures synthétiques privées et mesures |
| P0-C | D01–D07 | A | 01, 08 → 10 | `scripts/verify*`, `scripts/security*`, `scripts/promotion*`, `.githooks`, `.github/workflows`, `package*.json`, `tests/*test.mjs` | T0 et T2, F11, refus d’un contrôle invalide et d’une publication simulée |
| P0-D | D01, D03 | B, C | 01 → 09 vierge | `ETAT.md`, copie de reprise isolée | T0, exercice interrompu et reprise autonome sans écriture |
| P1-A | D05, D11, D16 | P0 | 02 → 10 | `src/catalog.rs`, `src/lib.rs`, `src/modules/additions`, `src/modules/export.rs`, `tests/{autonomy,recovery}.rs` | T3, F01, F02, F04, F05, F10, horodatage et cycle de vie |
| P1-B | D06, D09, D16 | P0 | 05 → 10 | `src/modules/{metrics,volumes,status,services}.rs`, `src/modules/dockhand`, `site/modules/{airvpn,dockhand,storage}` | T3, F08, F09, relais, origines des volumes et données absentes |
| P1-C | D11, D14, D46 | P0 | 07 → 09 | `site/portal/{core,grid,cache,modules}.js`, `site/modules/plex`, `tests/browser*.cjs` | T1 et T3, F03, F04, F10, Plex, AirVPN, réveil et fermeture rapide |
| P1-D | D02, D05, D16 | P1-A, P1-B | 01 → 10 | Cargo, `src` et tests de dates transférés après A et B | T2 et T3, remplacer les dépendances signalées sans changer les dates, les sessions ou les autorités de confiance |
| P2-A | D02, D05, D07, D16, D45 | P1-A | 03 → 10 | `src/state*`, `src/config*`, `config.example.yaml`, `tests/config*`, `tests/state*`, Cargo par 01 | T4, F07, schémas validés, migrations, reprise après incident |
| P2-B | D05–D11, D16, D45 | P1, P2-A | 01 → 10 | `src/{engine,files,context,main,catalog,cache}.rs`, `src/modules/export.rs`, `src/demo.rs`, `tests/distribution.rs` | T4, rechargement atomique, projection publique limitée, sources partagées et cache privé |
| P2-C | D08–D15, D46 | P1-C, contrat P2-A | 07 → 09 | `site/{index.html,portal}` hors fichiers de D, `tests/interaction*.cjs` | T5, grille, pages manuelles, menu, tailles, thème, gestes et focus |
| P2-D | D47–D53 | P1-A, P1-C, contrat P2-A | 05, 07 → 10 | `src/modules/additions`, `site/modules/{additions,bookorbit,radarr,sonarr,deemix,plex}`, `site/portal/{artwork,swipe}.*`, `tests/galleries*` | T6, sept galeries, échantillonnage, supports physiques, BD distincte, audio absent |
| P2-E | D02, D04–D07, D45 | P2-A, P2-B | 08 → 10 | `Dockerfile`, `.dockerignore`, `Caddyfile`, `portal-start`, `compose.yaml`, `.env.example`, `scripts/{smoke,rehearse}.sh` | T7, F02, F06, migration et restauration isolées |
| P3-A | D09, D16, D17, D55 | P2-B, P2-D | 04 → 10 | `src/modules/incidents.rs`, `src/report*`, `tests/report*` | T8, faits strictement publics, résumé local actuel et partagé, reprise datée |
| P3-B | D17, D24–D28, D55 | P3-A | 02 → 10 | `src/{providers,notifications}*`, `tests/providers*` | T9, fournisseurs simulés, validation des faits, budgets, silence, agrégation et reprise |
| P3-C | D14, D17, D55 | P2-C, P3-A | 07 → 09 | `site/modules/alerts`, `tests/alerts*` | T8, cadran, fenêtre, deux visiteurs, lecture locale, état inconnu priorisé correctement |
| P3-D | D05, D11, D44–D46, D54 | P2, P3-A | 06 → 10 | `README*.md`, `docs/modules`, `docs/guide.md`, `tests/examples*` | T10, fiches, illustrations de démonstration et exemples validés |
| P4-A | D01–D07, D09, D18–D43, D54 | P3 | 01 → 10 | `CHANGELOG.md`, `THIRD_PARTY.md`, `ICONS.md`, `licenses`, versions et suivi | T0–T10, revue de branche, exclusions et confidentialité, preuves par commit |
| P4-B | D02, D04, D05, D07 | P4-A | 01 → 10 | dépôt distant et registre dans la limite des autorisations | T11, PR contrôlée, CI, étiquettes, version, SHA et index vérifiés, promotion en dernier |
| P4-C | D04–D07, D09, D55 | P4-B | 01 → 10 | exploitation privée uniquement | T11, restauration éprouvée, bascule contrôlée et vérifications anonymes légères |

## Points de revue transversaux

- D18 à D23 et D29 à D43 sont des exclusions, vérifiées en P4-A. D24 à D28 ne concernent que les usages autorisés du portail.
- Une réponse tardive après retrait ne doit jamais recréer une fiche ou recolorer un autre visuel, y compris au retour d’un onglet masqué.
- Une erreur en cours de lecture du fichier ou de migration ne doit ni écraser un choix ni mêler deux générations de données.
- Une galerie dont le fournisseur n’est plus actif ne doit divulguer ni couvertures ni compteurs d’un groupe retiré.
- Quand la fenêtre est ouverte, réordonner les icônes ou les flux ne doit ni déplacer le focus ni modifier la sélection.
- Une version correctement assemblée mais jamais testée sur copie reste bloquée, même si la CI du commit précédent est verte.
