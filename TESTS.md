# Recettes et critères de blocage

Les résultats et limites datés sont dans [ETAT](ETAT.md). Ici les procédures décrivent ce qu’il faut prouver. Une étape sans résultat n’est pas acquise. Utiliser uniquement des fixtures synthétiques sur un banc local ou isolé. Aucune charge de test en production. Conserver références, échantillons et captures hors Git.

## Vérifications de la préparation 0.5.0

Le contrôle complet inclut les deux manifestes Rust et la [validation hors ligne de Next Sonde](docs/sonde.md). Toute modification du contrat partagé ou de la lecture des montages doit aussi passer le formatage, Clippy, les tests de sonde et la validation Compose. Cette dernière utilise des variables factices et une socket absente.

Sur la grille gérée, contrôler la tuile commune CPU et RAM et les trois cadrans Soleil, Lune et Ce soir, y compris après restauration d’une liste de positions libres réordonnée. Vérifier Date sur la troisième place libre de la grille gérée comme de la démo, y compris après un échange. En réseau interne de banc sans périphérique, vérifier le refus anonyme, la lecture signée, la révocation de session et la perte des valeurs de la sonde après coupure. Aucun de ces essais ne valide les droits ou les mesures du matériel réel.

## Commandes

Depuis la racine, utiliser Rust 1.101.0, rustfmt et Clippy, Node avec le lock npm, puis `npm ci --ignore-scripts --no-fund --no-audit`. Sur le banc, préparer les navigateurs de Playwright par `./node_modules/.bin/playwright install webkit chromium` si les binaires associés sont absents. Aucune installation sur le serveur de production.

```sh
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node --test scripts/test_portal_cache.mjs
sh -n portal-start
sh scripts/verify.sh --browser
```

Pour une vérification complète, ajouter les contrôles de sécurité et les étapes Docker décrits ci-dessous. Le statut de disponibilité des nouvelles commandes figure dans ETAT. Reproduire sur la révision examinée, conserver les codes de sortie, les versions et les comptes, ne jamais recopier un secret dans le rapport.

## Qualification isolée 0.5.0

1. Repartir du SHA publié de 0.4.0 sur une copie neuve. Conserver la liste complète des tests obligatoires, y compris les suites identité et Monitoring. Reprendre les procédures existantes sur la révision exacte.
2. Vérifier la première installation gérée puis le retrait de la déclaration RAID avec `cargo test --locked --offline --test appdata monitoring_`. Vérifier séparément les collectes, l’expiration, les plafonds et la session avec `cargo test --locked --offline --lib monitoring`. Compléter par les cas Réglages et Alertes sur fixtures, sans émetteur. Confirmer l’indépendance d’une panne SMART, les retours confirmés et la déduplication.
3. Vérifier la tuile CPU et RAM et les fenêtres distinctes Monitoring, RAID et Stockage avec `node --test tests/monitoring.test.mjs tests/complications.test.mjs tests/reglages-https.test.mjs`. Depuis la grille gérée, vérifier Entrée, Espace, toucher, fermeture et restitution du focus. Contrôler la position centrale, la rotation des seuls volumes configurés, les priorités, les quatre cadrans sans fenêtre et un jour manquant. **Voir le détail** ouvre `/monitoring` dans un nouvel onglet. Contrôler refus anonyme, rupture de session au cours d’une lecture et effacement des détails sur Chromium et WebKit, puis sur téléphone et Safari réels derrière le proxy autorisé. Vérifier la republication des choix de Réglages avant la relecture. Garder les détails privés hors des journaux, de la configuration et des exports publics.
4. Rejouer les [contrôles de Next Sonde](docs/sonde.md) sans matériel. Vérifier le bit 3, la veille, le délai dépassé, la rotation de clé et le cas sans grappe. Sur le banc hôte autorisé, vérifier les points de montage exacts, la portée du noyau et de l’interface, le disque et sa génération, les compteurs remis à zéro, les absences et la rétention. Comparer à Beszel à instants et périmètre identiques. Mesurer la mémoire, le coût CPU et le rattrapage SQLite sur N150.
5. Conserver le SHA, l’OS et l’architecture, les versions des moteurs et navigateurs, les pilotes de construction et stockage, les commandes, formats et empreintes d’export. Une image construite avec Docker 29 et rechargée sous Docker 28 ne valide pas la construction native du runner. Reproduire sa chaîne avant CI complète. À la première erreur, archiver le diagnostic expurgé et arrêter les essais identiques après deux échecs. Les doubles de rotation, de démarrage et de restauration ne certifient aucune image.
6. Pour `sh scripts/verify.sh --release`, prévoir Python 3 avec SQLite, un moteur de banc sur socket Unix et les outils épinglés par `sh scripts/security-tools.sh`. Définir `NEXT_TEST_DOCKER_CONTEXT` et au besoin `NEXT_TEST_DOCKER_AMD64_CONTEXT`. Séparer la construction et l’export par moteur. Le [contrôle de la sonde](scripts/sonde.sh) attend quatre couches, celui du Portail onze. La [recette conjointe](scripts/couple.py) consomme les identifiants attestés, sans port publié, sans appareil et sans notification. Vérifier la rétention, les droits du fichier, la coupure de la source, la sauvegarde, le passage de la [0.4.0](scripts/rollback-release.json) au candidat et le retour depuis une copie intacte. La migration depuis la 0.1.0 reste contrôlée séparément.
7. Sur un navigateur en HTTPS de banc, garder une session pendant sept jours uniquement sur choix explicite. Contrôler sa reprise, le délai absolu, la révocation dans les autres onglets et le masquage de la vue privée. Tester le masquage d’un incident, sa réapparition et les refus sans session ou avec une révision obsolète. Comparer les dimensions avant et après déverrouillage, la sauvegarde d’un éclairage sans navigation et le clic au bord d’Ouvrir.
8. En publication, exiger deux archives de sources vérifiables anonymement, quatre rapports SPDX et deux index distincts. Un enfant manquant, un conflit d’étiquette, un rapport remplacé ou un échec d’un seul service interdit la promotion. Voir [la procédure de version](CONTRIBUTING.md#publier-une-version).

## Recette intégrée 0.4.0

E16a désigne la base de développement `e1910e5aa7a90d61e99bc6b46346c251cd951d82`. Ses résultats servent de comparaison. Refaire les contrôles concernés sur le candidat exact et après intégration. Les points ci-dessous complètent T0 à T11.

Sur une copie fictive, commencer par `cargo test --locked --lib appdata::`, `cargo test --locked --lib collections::` et `node --test tests/options.test.mjs tests/ressources-grille.test.mjs tests/raccourcis.test.mjs`. Vérifier que chaque filtre a bien sélectionné les tests attendus. Poursuivre par `sh scripts/verify.sh`, la recette navigateur et sécurité puis la recette de livraison de T2.

| Périmètre | Résultat requis |
|---|---|
| Accès | Lecture anonyme et raccourcis préservés. Réglages privés fermés en démo, hors pile ou sans origine et paire valides. Refus des en-têtes ambigus, de l’origine étrangère, des corps supérieurs à 2 048 octets, du jeton CSRF absent et d’une session remplacée, expirée ou révoquée pendant la lecture. Cinq échecs en une minute déclenchent la limitation. Une lecture en échec ne renouvelle pas les 300 s d’inactivité. La limite absolue reste de 600 s. |
| Persistance | Comparer les valeurs avant et après première sauvegarde, y compris les modules masqués, les anciens raccourcis, Alertes en mode local et les réservations. Provoquer un conflit de révision ou de catalogue et attendre un refus 409 sans écrasement. Vérifier l’original, le précédent et la reprise en cas d’échange incertain. Recréer pour la rotation des accès et vérifier la perte de session. |
| Interface | Vérifier les 37 positions dans les deux orientations, le centre fixe, les cinq cadrans jaunes, les cinq places libres du YAML, les réservations et le menu historique sans liste vide. Tester clavier, tactile, clic droit, déplacement après connexion, annulation et persistance. Contrôler l’absence d’action, de halo et de cadre des décors en consultation. Vérifier l’onde, Circuit, les 20 s de lueur intérieure, les quatre couleurs et la réduction des animations. |
| Décors | Tester Espace, Nature et une collection synthétique réordonnée. Refuser les doublons, liens, dépassements et images invalides. Vérifier sélection, repli, retrait, réinstallation et absence du manifeste privé, des thèmes inactifs et des réservations nominatives en public. |
| Distribution | Sur chaque architecture, vérifier l’image exacte, l’installation neuve, la migration depuis le prototype 0.1.0, les protections de Caddy, l’accès HTTPS, le rechargement du YAML, le redémarrage ciblé et la restauration de la pile, des données et de l’image 0.4.0. |

### Placement et images

Lancer `node --test tests/decor-cache.test.mjs tests/measure-grid.test.cjs`. Contrôler les deux côtés de la limite d’un pixel physique avant division. Sur une installation fictive, échanger deux images et déplacer Météo sur une place libre. Vérifier les pixels affichés en édition, après annulation, puis après enregistrement et rechargement. Les rangs publics réaffectés doivent charger l’image courante, même avec les anciens pixels en mémoire. Vérifier aussi les refus, la suppression d’une image et une réponse arrivée après un autre déplacement.

Avec les quatre entrées natives seules, vérifier les 33 rangs de décor et les 32 images visibles, la troisième case libre accueillant Date. Vérifier les accès anonymes et authentifiés, les conflits de révision, le refus d’une autre origine ou d’une requête sans jeton, puis la révocation de la session. Distinguer une sélection à chaud du cas où un ancien catalogue est relu à la première actualisation ([nº 8](https://github.com/mcflykid/next-portail/issues/8)). Ne jamais utiliser un compte ou un mot de passe de service pour ces essais.

### Décision de livraison à partir de la 0.4.0

Exécuter tous les contrôles et conserver leurs résultats par SHA, moteur, architecture et banc. Les seuils restent utiles pour caractériser les écarts. La décision suit le tableau ci-dessous, y compris pour les scénarios historiques de ce document.

| Portée | Verdict |
| --- | --- |
| Contrôles de compilation, sécurité, usage essentiel et compatibilité fonctionnelle, intégrité des données et persistance, installation et distribution Docker, migration, restauration et retour arrière, régressions graves | Bloquant. Toute preuve requise manquante ou tout échec interdit la livraison. Exiger le succès des contrôles GitHub obligatoires sur le SHA final exact. |
| Mesures de fluidité, performance du banc, petits défauts visuels et autres anomalies mineures qualifiées | Non bloquant après analyse de l’impact. Conserver le rapport et le verdict, documenter la reproduction et ouvrir un ticket par anomalie avec une version corrective prévue, par exemple 0.4.1 ou 0.4.2. |

Une mesure de cadence basse isolée se consigne. Si un geste se perd, si une commande devient inaccessible ou si une sauvegarde se perd, le défaut fonctionnel bloque la livraison. Faire relire toute qualification ambiguë. Ne jamais masquer, déclasser ou retirer un défaut sérieux pour faire passer une vérification.

### E16 · Critères de la forge

La cible Ubuntu conserve les gestes et données obligatoires sur WebKit et Chromium. Le diagnostic provisoire de rendu et de cadence doit avoir un verdict séparé par moteur. Documenter les conditions de retour au contrôle obligatoire dans le [ticket de réactivation nº 7](https://github.com/mcflykid/next-portail/issues/7). Une mesure absente reste inconnue. Maintenir les seuils sur les bancs représentatifs Mac et Linux. Vérifier la répartition sur la révision examinée et conserver toutes les protections existantes. Voir la [procédure](docs/procedure-04.md).

### Contrôles de rendu et de cadence, ticket 7

- Le travail obligatoire `animations` lance `sh scripts/browser.sh compatibility`. En plus des gestes, du focus et de la fermeture effective, `honeycomb.cjs` examine les dimensions de la plaque, la surface unique Canvas, le repos en mode fixe et le mouvement réduit. Aucune exception de console liée à un pilote graphique.
- Le reflet suit un rayon de 52 px à 0,01 px près. Sur un tour de 2,8 s, chaque point doit être à moins de 0,5 px de la position attendue à son instant natif, avec au moins deux avancées dans le bon sens. Faire ce contrôle avant la simulation des dates du cadran.
- En démo, vérifier séparément CPU, BookOrbit, Météo et Deemix, au bureau, en portrait, en paysage et en format compact. `windowTravel` relève cinq poses calculées dans chaque sens sur le vrai panneau, y compris à 100 et 150 ms pendant l’aller. Vérifier la progression de l’échelle et du fondu, la liaison à la tuile, le seuil de 1 px et le retour clavier. Ces lectures à des temps imposés ne comptent jamais comme images produites en temps réel.
- Le travail `diagnostics` conserve le minimum de neuf positions du reflet et les observations chronométrées de `moving`, `moving-alerts`, `dismiss` et T8. Il garde ses codes de refus et ses traces. Sur Ubuntu, conserver les paramètres de rendu CPU WebKit de la tâche GitHub et documenter la disponibilité du réseau vue du navigateur. Une démo entièrement hors ligne déclenche légitimement l’état interrompu d’Alertes.
- Le profil strict local conserve les deux familles de vérifications. Aucune conclusion de fluidité ne découle du seul succès des gestes ou des poses contrôlées.

### Procédure du candidat

À chaque envoi, le crochet vérifie que toutes les références visent HEAD, y compris derrière un tag annoté. Il refuse les suppressions. Il passe les anciennes révisions distantes à `sh scripts/verify.sh --push`. Exiger un arbre propre et la même révision avant et après les contrôles. Une erreur de lecture Git bloque l’envoi.

- Vérifier chaque diff avec `git diff --check`, la présence des suites, le format Rust, la syntaxe shell, les exemples, les ressources et les audits de dépendances, de secrets et d’historique.
- Cumuler les suites des chemins modifiés, renommés ou supprimés. Pour Rust, ajouter compilation, Clippy, tests Rust, cache, composants, cadrans, licences et exemples compilés. Pour le crochet, tester la procédure avec ses refus. Pour l’inventaire, ajouter la chaîne de preuve, le contrôle des couches, le SBOM et la promotion simulée.
- Pour une nouvelle référence ou un chemin non classé, exécuter toutes les vérifications de sources. Compléter selon les consommateurs affectés et conserver les preuves inchangées. Le crochet ne lance ni navigateur ni construction Docker. La CI obligatoire reste requise sur chaque SHA proposé puis intégré.

1. Pour la qualification finale, exécuter `sh scripts/browser.sh benchmark` sur le banc de référence. Archiver les sept séries, leur code, les lignes `NP_TIMING` et, en cas de refus, `NP_TRACE`. La commande garde un code non nul si une mesure échoue. Comparer les temps du navigateur, du pilote et de la machine. Qualifier les écarts avant de décider de la livraison.
2. Sur le SHA propre du candidat final, exécuter explicitement `sh scripts/verify.sh --release`. Pour la partie navigateur, `sh scripts/browser.sh qualification` réunit sur la même démo les deux groupes de contrôles fonctionnels requis sur Ubuntu. Pour exécuter aussi la recette historique stricte en une commande, utiliser `sh scripts/verify.sh --browser --security`.
3. Sur GitHub, les jobs `source` et `animations` exécutent les parcours requis. Les profils `--actions` prouvent le geste réel, la cible et le résultat. Les profils `--compatibility` vérifient la présentation et la réception des données indépendamment du temps de pilotage. Contrôler chaque groupe dans les journaux liés au SHA et au moteur. L’échec d’une projection bloque ses consommateurs. Chaque groupe indépendant fournit son propre code et le premier échec est conservé.
4. Le diagnostic Ubuntu `sh scripts/browser.sh diagnostics` réunit quatre séries de trajectoires et le tour du reflet (`--reflection`). Le job `diagnostics` dispose de sa propre préparation. La distribution attend `source` et `animations`. Les deux moteurs doivent prouver dans ce dernier job que le reflet se déplace sur le seul contour, dans le bon sens et au bon rayon, sans déplacer la cellule. La précision de phase sur 2,8 s reste mesurée à part avec ses seuils d’origine. Conserver les lignes `NP_REFLET` par moteur avec le SHA du job et les traces du [ticket nº 7](https://github.com/mcflykid/next-portail/issues/7). Le résumé GitHub reprend le résultat avant traitement de l’étape. Une interruption conserve les groupes déjà achevés lorsque le processus peut encore traiter le signal. Une trace incomplète doit être signalée.
5. Contrôler la même image sur AMD64 et ARM64. Pour les deux architectures, la panne simulée du service privé doit produire une erreur 502 sans requête, cookie ou jeton dans le journal. Migrer les données du prototype 0.1.0 sur une copie. Sauvegarder la 0.4.0 et redémarrer deux restaurations isolées de cette même version, avec et sans ancien Caddyfile. Vérifier la santé, la reprise des données et l’intégrité des originaux. Refuser toute sauvegarde sans manifeste ou altérée. La 0.4.0 est le premier point de restauration applicatif. Reprendre la qualification après toute correction qui touche la preuve.

## T0 · Protections et reprise

Contrôler racine, origin, branche, HEAD, tag, worktrees, statut et historique avant modification. Protéger les écarts non suivis et vérifier le point local de reprise. Sur une copie sans destination de publication ni données réelles, introduire une régression volontaire, exiger un code non nul et l’absence de promotion. Interrompre ensuite un lot après une étape démontrée et une autre partielle. Demander à une session vierge de retrouver seule règles, exclusions, révision, preuves et tâche suivante. Comparer les empreintes des fichiers, l’index et le statut avant et après.

## T1 · Référence et mesures

Démo Rust isolée par `cargo run --locked -- --demo site "$OUT" --once` où OUT désigne un dossier vide réservé. Lancer `node tests/browser.cjs "$OUT"` puis `node tests/measure.cjs "$OUT" "$MESURES"` vers un dossier privé neuf. Comparer avec le même jeu, les mêmes tailles et moteurs. Tester 1440 × 910, 390 × 844, 844 × 390 et 320 × 568. Conserver la démo historique à 30 icônes dont 19 fenêtres avec Plex actif. Distinguer WebKit automatisé, Chromium de test, Safari macOS dédié et iPhone physique. Observer démarrage, requêtes, délai d’ouverture, fluidité, ressources, fermeture pendant et après transition, réouvertures, fond, Échap et retour du focus. Une mesure non disponible n’est pas un zéro.

Pour les deux séries de `tests/moving-close.cjs`, une ou deux images signifient une ou deux avancées de la chronologie du document après la visée. Sur Chromium, deux rappels consécutifs de `requestAnimationFrame` ont parfois le même horodatage. Compter une seule fois chaque instant, sans attendre une position particulière. Conserver les coordonnées initiales, un seul appui, la visée à partir de 100 ms et l’appui avant 240 ms. Vérifier séparément la progression réelle de la taille ou de l’animation, le clic, la fermeture et le retour du focus. Une chronologie figée ne suffit jamais à valider le parcours.

Les 48 visées initiales de chaque série sont complétées par huit visées de Deemix avec une première pose en retard. Le banc retarde de 140 ms le départ de l’effet, puis lève ce retard après avoir figé la cible. Les critères restent communs à tous les essais, y compris le déplacement réel, l’appui avant 240 ms, la fermeture et la restitution du focus. Pour comparer à données identiques, passer `--compare CHEMIN_DU_RAPPORT_INITIAL` à `tests/moving-close.cjs`. Le jeu d’essai du correctif a conservé les 48 réussites et résolu les huit pertes de cible.

Armer la mesure sur le bouton avant l’ouverture. Le clic ou le toucher réel déclenche la visée après le gestionnaire qui ouvre la fenêtre. La page transmet au pilote les coordonnées figées dès la dernière image demandée. L’ouverture et l’appui doivent tous deux aboutir. Le rapport enregistre chaque instant, la transformation du calque, la largeur, la variable CSS d’arrivée et le moment de l’événement. Exiger une croissance de la largeur ou de l’arrivée entre visée et appui. Si WebKit rend ces deux lectures valides mais identiques, vérifier la [croissance effective de l’échelle](#e11--mesure-et-dessin-du-trajet) du calque. Aucun geste synthétique, réessai ou report de la borne de 240 ms n’est admis.

Les essais `firstRender` de `tests/galleries.cjs` contrôlent dans les deux moteurs les couvertures visibles, la mise en attente des onglets masqués et la finition des teintes. Ils incluent la perte de la notification de fin d’animation. La première couverture doit apparaître sans attendre sa couleur. La lecture des pixels pour la teinte attend la fin de l’ouverture, même quand le mécanisme de secours prend le relais.

La scène `openingBudget` de `tests/galleries.cjs` simule deux coûts de construction du cadre. À 32 ms, la lecture doit commencer au clic. Tant que la fenêtre se déplace, aucune galerie ne doit forcer le calcul des légendes. Retirer ensuite le droit sur une bibliothèque pendant le trajet, laisser l’empreinte de la fiche inchangée et suspendre la réponse suivante. Après l’ouverture, aucune ancienne couverture ne doit apparaître. À 17 ms, la galerie en cache doit déjà être visible avant la notification de fin. Les deux valeurs encadrent les 25 ms de réexamen des intervalles d’image. Seule cette scène simule le coût du cadre et retient la notification. Les mesures de la croix utilisent les horloges et les gestes réels.

Pour le contrôle en charge, comparer à données égales sur la démo historique. Relever séparément le coût du clic, l’instant de la visée, la demande du geste et la réception de `pointerdown`. La chronologie du document indique une trame. Sa valeur ne mesure pas à elle seule le temps de transport de la commande. Rejouer les trois passes comparatives du protocole T1 sur Chromium portrait et WebKit bureau et examiner séparément les huit réouvertures de galeries par moteur et par passe.

Le test `cargo test --locked --test transport` vérifie aussi le refus d’inventaire suivi d’un diagnostic supérieur au tampon de lecture. En cas de refus HTTP 403, le client se déconnecte sans lire ce diagnostic. Une fin ordonnée et une réinitialisation constituent toutes deux une fermeture sur ce seul refus, après écriture complète. Toute donnée reçue ensuite, tout délai dépassé et toute réinitialisation sur un succès font échouer le contrôle. Le banc vérifie les cinq requêtes et l’absence du témoin privé dans le JSON et les deux sorties du processus.

## T2 · Sécurité et chaîne de livraison

Exécuter `sh scripts/security-tools.sh` puis `sh scripts/verify.sh --browser --security` et, sur banc Docker autorisé, `sh scripts/verify.sh --release`. Refuser toute option inconnue et toute étape absente. Auditer dépendances Rust et Node, historique Git et fichiers destinés à l’envoi, casse et présence des ressources, contexte Docker en liste positive. Inspecter les couches, artefacts, SBOM, journaux expurgés et réponses anonymes. Confirmer l’échec avec des marqueurs factices détectables en dehors de la production. Vérifier la révision exacte en revue indépendante. Toute modification d’un contrôle doit avoir une raison et une seconde lecture.

## T3 · Matrice de fiabilité

| ID | Procédure et résultat attendu |
|---|---|
| F01 | Minuit absent à São Paulo le 4 novembre 2018, saut de jour à Apia en décembre 2011, Paris 23 et 25 h. Jamais de panique, bonne date et première borne valide. |
| F02 | Manifeste moderne absent à l’inventaire et à la restauration. Refuser explicitement lorsqu’il est obligatoire. Distinguer retrait normal d’un module facultatif et dossier incomplet. |
| F03 | Retenir l’import partagé au-delà de 1,2 puis de 5 s, rétablir les quatre galeries, ouvrir chacune, conserver l’ancre et invalider les réponses des modules retirés. |
| F04 | Retirer puis restaurer Sorties, ses fournisseurs et son catalogue. Tester fenêtre ouverte, réponse en retard, redémarrage, date et données API utiles. |
| F05 | Deux scans successifs avec un module désactivé. Aucun répertoire, écriture ou tâche cyclique pour ce module. |
| F06 | Restaurer une sauvegarde moderne sur une copie sans Caddyfile historique puis avec un ancien fichier. La restauration reste indépendante de cet ancien fichier. |
| F07 | Configuration privée vide, tronquée ou sans droits. Diagnostic maîtrisé, aucune réécriture, maintien du dernier état sûr au redémarrage. |
| F08 | Système Beszel au rang 101 et disque SMART en page 2. Essayer aussi une seconde page inaccessible ou répétée. Aucun faux état sain. |
| F09 | Deux environnements Dockhand et un total Docker distinct. Numérateur et dénominateur de même origine ou absence de ratio. |
| F10 | Icône absente, casse du nom ou extension différente. Valider sur système sensible à la casse et via les chemins réellement servis par Caddy. |
| F11 | Succès, panne de génération, échec navigateur et signal. Restaurer le code de sortie et supprimer uniquement le temporaire de l’essai. |

Vérifier également la provenance de chaque volume sur montages distincts et communs. Distinguer le tunnel absent, inconnu, au démarrage ou défaillant de la simple session AirVPN. Pour Plex essayer repos, activité, pause, chargement, erreur de collecte, ancienneté, flux multiples réordonnés et fin. Compter uniquement les lectures attestées. Conserver les points jusqu’à dix sessions, le compteur ensuite et le rang consulté sans diffuser d’identifiant. Le focus et la grille restent stables. Ne jamais fabriquer une panne en l’absence de lecture.

## T4 · État durable et rechargement

Vérifier l’installation vierge sans tiers et la migration d’une copie existante. Modifier successivement tous les réglages de D45 sans redémarrage. Combiner une modification valide et une référence absente, tester doublons, champs inconnus, fichier partiel, vide puis corrigé, et nouveau démarrage quand le YAML est invalide. Zéro publication partielle, aucun secret dans les diagnostics, aucun écrasement. Interrompre une transaction, simuler espace insuffisant, version ancienne ou future et redémarrage sans source. Contrôler intégrité, bornes de rétention, dernier succès, retrait et réactivation. Vérifier qu’une source lente ne bloque pas ses voisines et que le cache partagé respecte le périmètre.

## T5 · Interactions

Vérifier le rendu sombre sous les deux préférences système, y compris avec les anciennes valeurs de thème. Comparer les vues à T1, de S à XL, avec des libellés longs et des valeurs extrêmes ou absentes. Aucune dérive de mise en page, commande inaccessible ou action uniquement au survol. Tester menu contextuel au clavier, clic droit et appui long, clic normal ou modifié, pagination dans les fenêtres et galeries, geste tactile, pavé tactile, zoom du navigateur, pincement natif, réduction des animations, visibilité, changement d’orientation et perte du réseau.

## T6 · Galeries

Sur chaque support de D50, aller au troisième élément, insérer une nouveauté pendant la lecture puis en pause. Conserver la sélection, la pause après interaction, puis ouvrir en tête après fermeture. Vérifier couleurs claires, sombres, grises, absentes, arrivée tardive, cache borné, proportions et reflets. BD et Comics peuvent partager un titre. Charger cinq bibliothèques et une inconnue. Vérifier que l’audio et l’inconnue ne changent aucune requête d’ouvrage, visuel, compteur, cache ou sortie directe. Tester renommage, reprise et ancienne projection. Sur mobile, balayer les deux zones en croisant leurs limites, changer d’onglet, annuler, pincer, pivoter et actualiser en plein geste. Retrouver la BD en pause sur le troisième ouvrage. Sur ordinateur, quatre panneaux indépendants en deux rangées.

## T7 · Distribution et restauration

1. Pour chaque architecture, noter le SHA extrait et son arbre, l’image du runner, le système, les versions du client et du serveur Docker, Buildx, BuildKit et les pilotes de construction et de stockage. Comparer les relevés effectifs du banc et du job natif. Signaler toute différence ou donnée manquante.
2. Reproduire sur une copie le chemin `docker buildx build --pull --load --provenance=false`, inspection, `docker image save` et `sh scripts/attest.sh`, avec les mêmes bases épinglées, plateforme et labels. Une réexportation après chargement ne couvre que le format. Réutiliser un binaire vérifié permet d’isoler la création des couches. Seule la recette complète de l’image exacte qualifie la distribution.
3. En cas de refus, conserver le premier motif expurgé, la couche si elle est connue et les seules métadonnées nécessaires au diagnostic. Pour le site, vérifier les répertoires en `0755`, les fichiers en `0644` et la lecture effective sous `1000:1000`. Sur les mêmes entrées, montrer le refus initial puis la réussite du correctif avec les mêmes critères avant de relancer la CI complète.

Sur réseau et volumes de test dédiés, vérifier deux architectures, Compose générique et image exacte, droits minimaux, aucun socket Docker ni montage général. Exécuter installations vierge, partielle, démonstration et migration depuis l’empreinte de `scripts/previous-release.json`. Vérifier santé, HTTP GET/HEAD, refus explicite des méthodes interdites et des accès privés non autorisés, secrets témoins absents y compris réponses directes, sauvegardes, états SQLite et fichiers historiques. Restaurer sur une seconde copie avec les bons schémas, configuration et image. Comparer aux empreintes initiales. Aucun nettoyage global.

## T8 · Rapport public

Deux visiteurs sans identité lisent immédiatement le même texte, horodaté. Avec une voix française disponible, vérifier l’absence de commande de lecture, d’accès aux voix ou d’action sur le lecteur du navigateur, y compris au changement de bilan, à la fermeture et en cas de coupure. Vérifier aussi les libellés accessibles, le focus et la pagination du texte intégral. Couvrir état normal, inconnu, périmé, critique valide avec source absente, trois galeries affectées par une cause, deux incidents distincts, reprise confirmée et redémarrage pendant un incident. Comparer pointe CPU et saturation, mémoire stable ou croissante, volume sans historique et tendance mesurable, RAID synchronisé sans SMART. Désactiver un module et contrôler cache, liens, erreurs, JSON et restauration. Aucun fait provenant d’un champ non visible ou d’une source retirée. Rejouer T1 avec et sans bilan configuré. Garder la tuile Alertes et le centre fixe.

## T9 · Canaux et fournisseurs simulés

Aucun appel réel. Injecter échecs, délais, retours tardifs, panne du principal et retour de celui-ci, chiffre inventé, lien et libellé piégé. Contrôler filtrage, limites par tâche, budget nul par défaut et frais indépendants des clics. Vérifier seuils, silence, regroupement, anti-doublon et reprise par canal. Distinguer quota, solde, estimation et coût. Aucun détail privé dans le navigateur ou chez le fournisseur.

## T10 et T11 · Documentation et mise en service

T10 exécute les exemples des fiches avec le validateur Rust de l’application, vérifie les liens, les visuels fictifs et les attributions. T11 recoupe version, digest, commit, protections de branche, revue, tests indépendants et autorisations. Conserver la version précédente et les données datées avant toute bascule. Vérifier après bascule uniquement par lecture légère le portail anonyme, les intégrations et le maintien des protections externes. Si la bascule est incertaine, établir d’abord l’état effectif. Un retour arrière ne remplace jamais des données plus récentes sans protection.

### Mesures T1 de la version 0.1.0

Avec Playwright 1.65.1 et le code applicatif eacf1db, la démo historique a donné les valeurs ci-dessous au protocole 1, rapport SHA-256 `0ca27faeafa04284ac0b6a3e9515e518579d491ef7a6a56dd22f4d3c171a36cd`. Les durées sont en millisecondes. Les colonnes indiquent le premier affichage de la grille, la médiane de stabilisation de la fenêtre, le 95e centile de fermeture et celui des intervalles entre images. Jeu JSON de référence de SHA-256 `105f46b5969cecba73ddcc5492647dca5e23f53b3f3041716693353471159744` conservé hors dépôt.

| Moteur | Dimensions | Grille | Ouverture | Fermeture | Images |
|---|---|---:|---:|---:|---:|
| WebKit | 1440 × 910 | 130 | 261 | 228 | 19 |
| WebKit | 390 × 844 | 81 | 265 | 225 | 18 |
| WebKit | 844 × 390 | 112 | 264 | 227 | 19 |
| WebKit | 320 × 568 | 81 | 265 | 225 | 17 |
| Chromium | 1440 × 910 | 130 | 270 | 218 | 17 |
| Chromium | 390 × 844 | 97 | 272 | 236 | 17 |
| Chromium | 844 × 390 | 98 | 272 | 237 | 17 |
| Chromium | 320 × 568 | 81 | 272 | 235 | 17 |

La référence compte 83 requêtes initiales par configuration et aucune nouvelle lecture de fiche sur 14 réouvertures. Sur Chromium, ces réouvertures utilisent 589 à 845 ms de thread principal. Après collecte mémoire, elles ajoutent environ 104 à 108 Kio au tas et six nœuds, sans écouteur supplémentaire. WebKit ne donne pas les compteurs CDP.

**Référence retenue pour les écarts.** Le protocole 2 conserve les mêmes JSON et atteste les 112 ressources de l’application historique par SHA-256 `2dfc44abf501ff2e819a73ca564742fef4067ad321429a57d4392277724acb4e`. Utiliser le rapport standard `508d1fbaf4294438bc12a485c0cf139765d39f382915e3324cdf11341dd6651e` et la sonde à froid `0856daaf3aa6b6f8da40e692c9eddbffef11240bca49445d869b8d95e40a486e`. Rejouer par `--compare`. Conserver les seuils précédents.

| Protocole 2 | Dimensions | Grille | Ouverture | Fermeture | Images |
|---|---|---:|---:|---:|---:|
| WebKit | 1440 × 910 | 161 | 264 | 231 | 18 |
| WebKit | 390 × 844 | 97 | 264 | 227 | 17 |
| WebKit | 844 × 390 | 112 | 267 | 226 | 19 |
| WebKit | 320 × 568 | 96 | 264 | 229 | 19 |
| Chromium | 1440 × 910 | 130 | 273 | 218 | 17 |
| Chromium | 390 × 844 | 82 | 271 | 236 | 17 |
| Chromium | 844 × 390 | 81 | 270 | 236 | 17 |
| Chromium | 320 × 568 | 82 | 273 | 236 | 17 |

**Seuils de réexamen avant changement.** Pour un même jeu, moteur, ordre et format, confirmer sur trois passes toute hausse de plus de 50 ms au démarrage, 6 ms sur la médiane du contenu à chaud, 17 ms sur le 95e centile du premier rendu, 25 ms sur la médiane d’ouverture ou le 95e centile de fermeture. Les écarts à chaud entre deux tours de référence atteignent respectivement 5, 13, 20 et 19 ms au 95e centile. Examiner tout 95e centile des intervalles d’image au-dessus de 25 ms, toute hausse de plus de 25 % de temps CPU et toute croissance de tas supérieure à 200 Kio en 14 cycles. Isoler les nouvelles ressources par fonctionnalité. Consigner, corriger ou justifier en revue toute régression confirmée. Aucune perte de focus, de cible ou redemande injustifiée n’est admise. Une donnée indisponible ne permet aucune conclusion de performance.

**Sonde à froid.** Lancer `node tests/early-close.cjs "$OUT" "$SONDE"`. Retenir chaque ressource jusqu’à l’appui sur la croix, puis l’envoyer avant relâchement sans bouger le pointeur. Viser une dérive maximale de 1 px après stabilisation et un clic effectif sur la commande. Rejouer sur le candidat avec `--compare` et le rapport privé de référence pour conserver exactement les mêmes données. Si un schéma change, vérifier aussi un jeu natif du candidat.

Pour les douze appuis tactiles de Chromium, le rapport distingue la fin du transfert (`responseAfterPressMs`) de la réception de l’événement par Node (`notificationAfterPressMs`). La première mesure utilise les [temps réseau Playwright](https://playwright.dev/docs/api/class-request#request-timing) avec la même origine temporelle que l’appui. Exiger une requête terminée une seule fois, une réponse HTTP 200 et le dernier octet au plus tard à 120 ms, avant le relâchement. Aucun délai supplémentaire pour attendre la réponse. Les essais à la souris conservent leur mesure par notification. Le champ `responseClock` indique la méthode. Les rapports précédents sans ce champ utilisaient la notification partout. Pour comparer ces rapports, retenir les mêmes données et distinguer ces deux délais.

**Avant tout envoi local**, inspecter le crochet existant et le résultat de `git config --get core.hooksPath`. En l’absence de crochet préexistant, activer `git config --local core.hooksPath .githooks` et vérifier `test -x .githooks/pre-push`. Conserver tout autre crochet et intégrer les contrôles sans le neutraliser. Vérifier sur copie le refus d’une suppression, d’un écart avec HEAD, d’un arbre modifié et d’une erreur de contrôle.

**Pour la qualification complète**, lancer `sh scripts/verify.sh --release` sur un arbre propre avec `NEXT_TEST_DOCKER_CONTEXT` désignant un banc isolé et explicitement autorisé. Le constructeur natif du contexte doit être disponible. Sur un Mac ARM, indiquer dans `NEXT_TEST_DOCKER_AMD64_CONTEXT` le second banc Linux x86 isolé autorisé. Le constructeur de ce moteur doit produire et exporter lui-même l’image amd64. Vérifier son identité avant les essais sur ce même moteur. Un essai en construction croisée sur un seul moteur reste une preuve locale distincte de celle du runner natif. Ne jamais utiliser un moteur de production. Les outils d’audit restent hors de l’image.

Pour Safari macOS, `node tests/safari.cjs --status` interroge le pilote. Puis `node tests/safari.cjs "$OUT" "$SAFARI"` crée sa propre session vierge sur la démo, sans toucher aux onglets personnels. Le statut prêt ne constitue pas un essai Safari. Une absence de session doit être signalée. Ne jamais activer une option système pour contourner un refus.

## Recettes de reprise T8 et T9

Sur arbre local propre avec les dépendances verrouillées, exécuter `cargo test --locked --lib providers::` puis `cargo test --locked --lib notifications::`. Les doubles de transport reçoivent uniquement des faits synthétiques. Ne pas renseigner de vraies clés, ni autoriser des destinataires réels. Vérifier la démo ponctuelle et les reprises avec `cargo test --locked --test appdata`. Conserver les tests de rétablissement du rapport, de sous-ensemble des sources, de coût perdu puis mesuré, de plafonds exacts et de retour d’horloge. Une tentative réservée de résultat inconnu n’est jamais rejouée.

Pour D16, l’essai `cargo test --locked --test state the_eleventh_meter_day` crée des processus à environnement isolé sur quatre fuseaux pour la limite de onze jours, le changement de jour local et les 366 observations. Compléter par `TZ=Pacific/Auckland cargo test --locked --lib myelectricaldata` pour vérifier que deux semaines complètes dans l’intervalle demandé restent nécessaires, même avec un décalage d’un jour civil par rapport à UTC.

Pour l’inventaire d’image, `node --test tests/image-scan.test.mjs` exerce les refus sur des archives synthétiques. `node scripts/image-scan.mjs "$ARCHIVE"` est lié à la révision courante et attend un export Docker d’une seule plateforme. Vérifier également l’architecture et l’empreinte de configuration par rapport à celle de la construction et de l’image chargée. La présence d’un ELF de la bonne architecture ne démontre pas à elle seule sa provenance.

### Contrôles de reprise des droits et des modules

- `cargo test --locked --test ownership --test provenance --test visibility` couvre les champs secondaires isolés, le changement de clé ou d’hôte, les refus et pannes, la reprise des affiches par fournisseur et les modules facultatifs. Un serveur HTTP local traite une demande Plex découpée en deux envois. Il doit attendre les en-têtes avant de valider la clé.
- `cargo test --locked --lib access_tests` contrôle les sélecteurs communs et particuliers à chaud et sur reprise, le maintien des dates et des caches des voisins. `cargo test --locked --lib modules::volumes::` distingue jeton refusé, panne temporaire et mesures locales.
- Pour D11 et D45, démarrer avec une entrée `afficher: false` et une autre utilisatrice du même service. Vérifier la liste de modules, les requêtes propres, les routes, les données, puis les deux sens de bascule et la compatibilité sans champ. Modifier un réglage de l’entrée masquée, sauvegarder et abîmer la copie de test du YAML. Au redémarrage, la configuration récupérée doit conserver ce réglage sans réactiver le module ni écraser le fichier invalide. Horloge et Météo ne peuvent pas être désactivées.

## Comparaison animée de la version 0.2.0

Trois passes au commit `549d8b4`, protocole 2, mêmes sept fichiers JSON, tailles et séquences que la référence. Chaque valeur est la médiane des trois mesures en millisecondes. La grille mesure le chargement initial, l’ouverture est la médiane de stabilisation, la fermeture et l’intervalle entre images sont les 95ᵉ centiles.

| Moteur | Dimensions | Grille | Ouverture | Fermeture | Images |
|---|---|---:|---:|---:|---:|
| WebKit | 1440 × 910 | 193 | 253 | 217 | 19 |
| WebKit | 390 × 844 | 97 | 252 | 215 | 19 |
| WebKit | 844 × 390 | 98 | 256 | 216 | 18 |
| WebKit | 320 × 568 | 97 | 253 | 217 | 19 |
| Chromium | 1440 × 910 | 130 | 265 | 222 | 18 |
| Chromium | 390 × 844 | 82 | 256 | 218 | 18 |
| Chromium | 844 × 390 | 82 | 255 | 217 | 18 |
| Chromium | 320 × 568 | 82 | 256 | 218 | 18 |

Les 960 interactions ont conservé la cible et le focus, sans relecture de fiche à la réouverture et sans déplacement après stabilisation. La fermeture sur Chromium de bureau passe de 247, 240 et 245 ms avant correction à 225, 221 et 222 ms. Les transitions conservent leurs durées de 240 et 200 ms. WebKit de bureau a affiché le premier contenu AirVPN en 99, 28 et 33 ms contre 34 ms sur la référence. Le retard de la première passe ne se répète pas.

Les 87 requêtes de départ incluent quatre nouveaux modules pour les préférences, le menu, les teintes et les gestes. Sur Chromium, après quatorze réouvertures, le tas supplémentaire reste sous 153 Kio et le nombre d’écouteurs ne croît pas. Le temps CPU mesuré sur ce parcours baisse de 13,5 à 36,5 % selon la taille de l’écran et la passe. Les compteurs CPU et mémoire du protocole Chrome restent indisponibles pour WebKit.

Les 44 essais à froid aboutissent à un clic direct sur la croix, avec 0 px de dérive maximale. Sur les fenêtres en mouvement, les deux séries de 48 essais réussissent. Les 32 fermetures par le fond ou Échap réussissent également. Avec Alertes, les 352 interactions natives sont vérifiées séparément. Le changement de jeu interdit une comparaison directe de ces délais avec ceux de la version 0.1.0.

Empreintes SHA-256 des fichiers de comparaison conservés hors dépôt

- Jeu de sept JSON `105f46b5969cecba73ddcc5492647dca5e23f53b3f3041716693353471159744`
- Application sans Alertes `a58d64beb82b582ace40303c3df85f3c96b472946a94f450cfb5c43c0847ab54`
- Rapport 1 `8a0318604a0a640e94ebb872389437a4891ffd89fbd59d1142ab124bf4b6fe8b`
- Rapport 2 `ef9bc0c22b12b8263869af30136bff5c2b3963c4761de82466622841ce6a1f96`
- Rapport 3 `8f239387622cd721753b8085e8da4cda0956b181970c178b2aeaa3802f907b81`

## Fermetures au repos et à froid sur la PR nº 5

Sur la démo isolée décrite plus haut, exécuter `node --test tests/measure.test.cjs` puis `node tests/measure-interactions.cjs "$OUT" "$SONDE" --suite dismiss` avec un **nouveau dossier de sortie**. La [décision sur le fondu de la grille](DECISIONS.md) décrit le protocole historique `dismiss/3`. La [mesure E10](#e10--fermetures-au-clavier-et-sur-le-fond) emploie désormais `dismiss/4`. Ne pas comparer des rapports de protocoles différents.

L’incident de `a783497` a été reproduit localement sans pause ajoutée. Sur WebKit de bureau, après Entrée, le focus était dans BookOrbit. La sonde a relevé deux trames identiques et le navigateur a espacé deux rendus de 1 914 ms. Échap n’a pas été envoyé. Cette trace locale explique comment le délai peut être atteint. La première trace Linux ne contenait pas le détail des trames.

Après correction, les 21 tests de mesure et les 32 scénarios WebKit et Chromium passent sur le même jeu local. Les 16 actions rapides interviennent dans les 88 premières millisecondes, pour une limite stricte de 240 ms. Les 16 fermetures au repos ont relevé au moins 12 trames par ouverture. Une interruption volontaire de 260 ms pendant l’ouverture de BookOrbit déclenche encore le refus, avec zéro trame observée. Le rapprochement avec un rapport `dismiss/2` est refusé. Empreinte SHA-256 du rapport ciblé `1a9b14252fbd7275f533cc8978aa891f17999e69d1d4372422f157293c7b88b9`.

### Notification de fin retenue

Avec la démo isolée, `node tests/interaction-reliability.cjs "$OUT"` vérifie aussi le cas `lostAnimationSignal` sur WebKit et Chromium. Le test retient les notifications des deux premières animations de BookOrbit. Les effets du navigateur s’exécutent réellement. Vérifier la libération de l’ouverture, la fermeture sous 900 ms, le contenu retiré, le focus rendu au cadran et la réouverture avant livraison des anciennes notifications.

Sur la base `1a4bcaf`, les deux moteurs ont expiré à 900 ms pendant la fermeture. En vérifiant aussi la fin de l’ouverture avant de cliquer, le même défaut apparaît dès cette étape. Après correction, les 32 contrôles d’interactions passent, dont les deux cas ajoutés, sans omission. Le journal de cette passe locale a pour SHA-256 `3935c06767b15a6ddeed4e2d757f47c7daf9bfe249fb1feb2fb9ea182fe42ba4`.

### Répartition historique des contrôles navigateur de la 0.3.0

Le tableau suivant conserve la répartition historique de la 0.3.0. Pour la cible, voir les [critères E16](#e16--critères-de-la-forge).

Sur la branche 0.3.0, les deux commandes de vérification incluaient toutes les mesures. Les commandes ci-dessous décrivent cette ancienne branche. La répartition actuelle est définie dans le [workflow de vérification](.github/workflows/check.yml).

| Environnement | Commandes | Résultat requis |
|---|---|---|
| Ubuntu 24.04 | `sh scripts/verify.sh --security` puis `sh scripts/browser.sh source` | Vérifications générales, démo historique et 32 contrôles d’interactions sur WebKit et Chromium. |
| macOS 26 | `sh scripts/browser.sh animations` | Appuis à froid et en mouvement, actualisations, clavier, personnalisation, galeries, projections publiques, comparaisons, Alertes et mesures animées sur les deux moteurs. |

`node --test tests/verify.test.mjs` compare les appels des deux groupes avec ceux de la commande complète, contrôle leur caractère obligatoire et provoque des échecs avant et après génération des démonstrations. Sur une copie isolée, retirer la dépendance de la distribution envers la tâche macOS, rendre cette tâche conditionnelle ou supprimer le second essai de fermeture en mouvement entraîne trois refus distincts.

### Historique 0.3.0 · Rotation avec BookOrbit ouvert

Sur la démo historique isolée, exécuter `node tests/personalization.cjs "$OUT" "$SONDE"` vers un dossier neuf extérieur au dépôt. Dans le parcours portrait, ouvrir une galerie, tourner l’écran, vérifier le sélecteur, fermer, vérifier le focus et revenir à la position initiale. Vérifier les 31 cadrans, leur ordre et les débordements sur les deux grilles.

Sur une copie instrumentée avant correction, Chromium a mesuré 594 px dans les 338 px du paysage, avec les neuf anciennes rangées encore présentes. Après leur remplacement, les cinq nouvelles rangées tiennent dans 338 px. Huit allers-retours après correction conservent le focus, les positions attendues et une hauteur de 338 px en paysage ou 792 px en portrait sans défilement vertical. En différant de 340 ms le rappel de changement de média dans une copie, le contrôle attend la reconstruction. En bloquant ce rappel, il échoue à 4 500 ms. En ajoutant 256 px de remplissage à la grille paysage, il rejette les 254 px de défilement réel même après reconstruction.

### Réouverture de la sortie avec un descripteur hérité

Lancer `cargo test --locked --lib files::output_lock_follows_the_owner_even_with_an_inherited_descriptor`, puis `cargo test --locked --test provenance -- --test-threads=14`. Le premier essai duplique le descripteur d’un dossier temporaire et conserve la copie pendant la fermeture du premier propriétaire. Avant correction, l’ouverture du deuxième échoue avec `busy`. Elle doit réussir immédiatement. Fermer la copie ne doit jamais lever le verrou du deuxième propriétaire. Une ouverture concurrente reste interdite tant que chaque propriétaire est présent. Une dernière ouverture après leur départ doit réussir.

## Réception de la grille 0.3.0

Sur la démo, vérifier les modes de fond, le motif continu en paysage et portrait, la réduction des animations, le zoom du navigateur, le focus, les gestes et l’absence de recouvrement des zones tactiles. Vérifier les valeurs connues, nulles, anciennes, partielles et absentes. Une activité n’est jamais déduite d’un lien. Une icône personnelle valide doit être prioritaire uniquement pour son module actif. Son retrait ou son invalidation rend la ressource intégrée disponible sans réinstallation. Vérifier l’absence du nom du fond privé et l’impossibilité de lire un autre fichier de configuration.

Comparer les résultats à données égales sur les deux moteurs et sur le banc Linux isolé. Distinguer WebKit automatisé, Safari macOS et appareils physiques. Vérifier, sans clé de production, le refus d’un accès sans session au point d’entrée de développement et la consultation autorisée de la même version. Conserver les preuves privées hors Git.

## 0.3.0 · Sessions Plex et reprise

Les nouveaux tests `plex_privacy` distinguent lecture, pause, chargement, cas inconnus, ambiguïtés et ancienne sortie à reprendre. Les deux premières reproductions ont échoué avant correction. Un troisième cas contrôle le rechargement. Les trois contrôles de publication interrompue, six de provenance et un de reprise attendaient encore un titre ou une position privée. Ils vérifient maintenant le contenu exact anonyme, les dates, les états et les effectifs. Les 51 cas ciblés de bibliothèque et 41 d’intégration passent avec `cargo test --locked --offline --lib -- publish::tests:: modules::plex:: modules::export:: public:: sheets::` puis `cargo test --locked --offline --test provenance --test recovery --test transport --test appdata --test personal_assets`. Formatage et Clippy strict sur toutes les cibles conformes.

`node --test tests/rotation.test.mjs tests/complications.test.mjs` vérifie 45 cas, dont le rejet d’une preuve de rotation divulguant des titres ou un profil. `sh -n scripts/rotation.sh` vérifie la syntaxe. Le test des quatorze transitions dans Docker reste distinct de la simulation Node.

## Contrôles de disposition et de fraîcheur

`node tests/honeycomb.cjs "$DEMO_ALERTES"` vérifie sept dimensions sur Chromium et WebKit. Il contrôle notamment les 31 tuiles, leur décalage, le rapport de forme 104/116, le point de clic, la bordure, le repos après survol, BookOrbit, les trois modes de fond et les replis. Utiliser une démonstration isolée générée par `scripts/browser.sh`. Les scénarios de personnalisation conservent les essais d’ordre, de fractionnement, de zoom, de bascule et de rotation. La vérification visuelle au repos s’effectue après contrôle distinct du focus visible.

Les interactions attendent le relevé CPU pour dater l’application d’un index, car AirVPN affiche désormais le logo seul. L’indicateur de fraîcheur est contrôlé avec une horloge déterministe. Une lecture Plex sans durée et âgée de 70 secondes à la cadence de cinq secondes doit disparaître de la grille et ne plus être indiquée en cours dans le détail. Les vues de la documentation utilisent uniquement les ressources redistribuables.

Le scénario de personnalisation conserve le contrôle sans débordement des libellés ordinaires, vérifie le nom complet du manuel en deux lignes et ajoute un raccourci de 120 caractères larges. Ce dernier doit occuper au maximum deux lignes, donner son nom complet au lecteur d’écran et dans le menu clavier, puis récupérer le focus. Les points de suspension ne sont nécessaires qu’en cas de dépassement réel. Le contrôle a échoué avant correction sur les huit essais de la matrice. Une mesure complémentaire compare les pixels des titres visibles avec les contours des tuiles dans les pages compactes et en paysage.

## Aperçus de la version 0.3.0

Sur le site de démonstration de `b0ed0e8`, reproduire avec `node scripts/previews.cjs "$DEMO_ALERTES" "$DOSSIER_NEUF"` hors du dépôt. Certains anciens cadrages montraient les lettres des tuiles voisines. Un nouveau contrôle l’a refusé sur Beszel avant le recadrage des onze tuiles sans fenêtre sur leur contour. Les 22 autres fichiers sont restés identiques entre les deux exécutions. Les nouvelles dimensions et l’empreinte du manifeste sont précises. Une copie non approuvée a été refusée avant la mise à jour des références. Le contrôle des métadonnées et du contenu PNG reste inchangé.

Les 33 aperçus de ce lot sont issus du thème intégré sans image personnelle. Le contrôle des notices s’appuie sur la référence Alpine 3.24.4 de la version 0.3.0. Vérifier séparément le téléchargement de l’archive correspondante lors de la publication.

## Retouches après le premier essai Safari

`node tests/honeycomb.cjs "$DEMO_ALERTES"` observe les trames dès le début du chargement. Les deux moteurs couvrent bureau et portrait, avec une première lecture suspendue ou en échec HTTP 503. La grille apparaît avant le retour de la lecture ou la deuxième tentative. Vérifier le cadran inconnu, la reprise sur l’index réel de la démo, la pause du fond avant apparition, sa première taille et celle des 31 cartes jusqu’à la reprise. Tolérance de déplacement ou redimensionnement de 1 px et plafond de 500 ms depuis l’insertion des tuiles, hors chargement du catalogue et des scripts. La hauteur du motif variait avant correction dans les huit scénarios.

`node --test tests/complications.test.mjs tests/media.test.mjs` couvre l’accord des nombres, les cas nuls, l’absence d’index et la mémoire libre avec total non entier ou indisponible. `node tests/browser.cjs "$DEMO"` contrôle les trois libellés, le texte de la RAM et son annonce vocale. Les contrôles de grille et d’aperçu vérifient le tracé de l’heure et le texte de date sur la ligne de titre. Une image d’horloge inutilisée ne doit apparaître ni au catalogue ni dans le répertoire servi. `cargo test --locked --test personal_assets` contrôle aussi la conservation du fichier d’origine.

La régression de galerie contrôlait encore l’affiche personnelle d’une séance publique. `tests/galleries.cjs` exige d’abord deux fiches strictement anonymes avant de simuler en mémoire deux films avec affiche. Il vérifie toujours le changement des couleurs du canevas et le délai maximal de 4 500 ms.

## Matières, images prioritaires et bilan

Vérifier `cargo test --locked --test personal_assets --test transport` et le test `material_previews_are_available_only_in_managed_demos`. Le contrôle des actifs n’accepte que les trois textures prévues avec leurs empreintes exactes. `node tests/honeycomb.cjs "$DEMO_ALERTES"` combine les quatre matières avec Pulse, Balayage, Balayage libre et le mode fixe, puis avec un fond personnel. Vérifier la priorité absolue de la photo, son retrait, l’échec HTTP 404, les réglages absents ou inconnus, la pause et la réduction des animations. La comparaison par fragment est réservée à la démo sans photo.

Sur la même grille de démonstration, à taille et heure constantes, synchroniser les animations des tuiles et comparer les quatre matières à la même phase. Les mesures de chaque carte et les pixels intérieurs de son contenu doivent rester stables. Avec la même matière, changer de phase et vérifier un mouvement dans les rainures et aucun sur les faces opaques. Tester aussi la lecture effective du YAML et son retour à l’état initial sur la seule pile de développement.

`node tests/alerts.cjs "$DEMO_ALERTES" "$DOSSIER_NEUF"` vérifie les noms complets dans les fenêtres ouvertes depuis le bilan. Pour le retrait de permission entre onglets, attendre le premier bilan dans le second onglet. Un appui de 100 ms pendant son arrivée reproduisait un déplacement du bouton de 23,2 px et un clic sur la section. Conserver les vérifications de révocation, d’absence de notification et de réactivation explicite. Le test d’arrivée tardive demeure séparé.

Le même banc remplace l’API système par un double avant toute ouverture. Le scénario `notifications` exige toujours un seul envoi pour un avis reçu simultanément dans deux onglets. Dans `delayedStorage`, le second onglet conserve une copie ancienne de la préférence. Chaque changement de bilan doit être visible avant de vérifier le nombre d’avis. Contrôler le doublon, le rétablissement et le retrait malgré un refus d’écriture locale. Dans `abortedReceipt`, interrompre séparément les transactions de réception, de retrait et de réactivation. Contrôler la reprise sans nouvelle demande de permission et vérifier que le bouton ne confirme jamais un changement interrompu.

### Contrôles supplémentaires des matières

Vérifier la lecture et la réécriture indépendante de `carbone` et `balayage_libre`, la sélection d’un unique fichier par matière en image et le refus d’une quatrième ressource PNG inconnue. Les trois fichiers de 352 × 352 pixels restent limités à 65 536 octets chacun. Sur une même configuration simulée, balayer un cycle de 72 secondes du mouvement libre, contrôler les deux axes en alternance, le raccord de début et de fin, les changements de sens, puis la pause et la reprise. Comparer les modes déjà validés avec la version antérieure, au même instant. Les données évolutives telles que le sens des transferts doivent être figées uniquement pour la comparaison des pixels.

### Signature et conservation du cadrage

Le parcours `tests/honeycomb.cjs` vérifie l’empreinte du favicon, le contraste de la signature sur la plaque claire et sombre, son retrait pendant la consultation et l’espace disponible après fermeture. Comparer les rectangles des cartes avant et après intégration sur les mêmes données. À largeur et hauteur variables, franchir un pas horizontal et une paire de rangées. Attendre la géométrie de la nouvelle taille puis vérifier que chaque face commune garde son échantillon. Tester aussi le zoom natif et la pagination. Les tests de documentation vérifient les deux signatures locales approuvées et leur sélection par les README.

Le contrôle D5 vérifie les quatre grains, douze reflets et au moins 24 paires différentes dans le champ testé. Les douze associations animées et les quatre fixes sont comparées à données et phase communes. Les bords anticrénelés sont examinés séparément des faces intérieures. Vérifier la lisibilité du rayon par-dessus une image personnelle, les positions de l’horloge et des titres et le retour du focus après une fenêtre.

### Gestes de navigation

Sur les huit combinaisons de `tests/personalization.cjs`, la molette, Ctrl ou Commande avec la molette, les événements de geste Safari et le pincement à deux doigts restent à la disposition du navigateur. Vérifier la stabilité des cartes, de la signature et de la page après ces événements et les touches `+`, `-`, `0` et Échap. Sur Chromium mobile, vérifier le changement effectif de `visualViewport.scale` par pincement et le retour à l’échelle initiale. Vérifier à part le balayage horizontal, le changement de page au clavier et le défilement dans une fenêtre.

Après un pincement sur mobile, parcourir la vue agrandie d’un doigt et vérifier le déplacement horizontal natif sans changement de page. Retrouver la pagination à l’échelle initiale. Vérifier également l’absence d’interception sur WebKit en lui présentant une échelle agrandie.

### Heure et signature

Dans `tests/honeycomb.cjs`, comparer sur la capture de la cellule les milieux des pixels du contour extérieur et des chiffres visibles à 15 h 47, 11 h 11, 0 h et 23 h 59. Tolérance d’un pixel physique. Vérifier l’absence de déplacement ou de contact de la date. La boîte CSS du texte ne constitue pas une preuve de centrage.

Pour la 0.5.0, lancer `node --test tests/identite-lumiere.test.mjs tests/ressources-grille.test.mjs` et `cargo test --locked --offline --jobs 1 --test personal_assets -- --test-threads=1`. Comparer la fiche de l’horloge et le catalogue transmis. Vérifier la priorité WebP, le retrait du PNG public, l’absence de métadonnées, les refus de liens et du marqueur invalide. Conserver les contrôles de distribution des thèmes.

Sur Chromium et WebKit, vérifier depuis l’accueil les 37 positions, les deux cadrans pointillés à un pixel physique du centre au plus et les quatre décors de la démo complète, l’absence de collision sur téléphone, la lisibilité et l’alignement sur le motif, y compris derrière une photo. Couvrir les variantes neutre, personnalisée, PNG introuvable et signature activée. Échantillonner les 90 secondes de vol dans la découpe. Vérifier que la petite abeille passe derrière l’emblème et les lettres. Contrôler les pauses, le retour du focus, le mouvement réduit et le réglage sans animation.

Comparer à réglages constants avant et après sauvegarde. Contrôler les appels de dessin Canvas 2D au repos en mode Fixe, au survol puis en mode animé. Vérifier qu’une seule surface reste alignée sur la grille et redevient statique en mouvement réduit ou sans texture valide. En cas de perte du contexte ou d’absence du module lumineux, vérifier le fond natif, la navigation et la signature. La cadence réelle et le matériel mobile relèvent du diagnostic sur banc.

## Survol, prévisions et historique

- Dans `tests/honeycomb.cjs`, comparer les rectangles des 31 cartes, des contours et des titres et vérifier l’épaisseur du trait au repos, au centre de BookOrbit et à proximité de la voisine. Vérifier que le tracé est unique, sans tirets ni transformation, que le dégradé reprend la couleur de sa catégorie et que seule la source de lumière tourne. Mesurer ses coordonnées sur un tour de 2,8 s au rayon 52, contrôler le mélange à 5 % sur noir et vérifier que le reflet s’arrête quand le menu contextuel prend le focus, même sans mouvement du pointeur. Vérifier la décroissance de l’effet sur le logo, son absence à distance, la neutralité de l’horloge, l’indication sans mouvement et le retour au repos. Conserver les contrôles du clavier, du tactile et du zoom du navigateur.
- Dans `tests/browser.cjs`, comparer les huit heures et températures affichées au relevé synthétique. Le premier point de ce jeu arrive une heure après le relevé. Sonder le trait entre les points et à son extrémité, à trois largeurs, avec et sans mouvement. Conserver le cas sans prévision disponible.
- Pour Tautulli, ouvrir la vraie fenêtre puis faire passer par le répartiteur un historique absent, un historique vide, un zéro mesuré et un changement d’année. Vérifier le calendrier, le nombre de jours, les libellés, les cibles au clavier et le repli du focus si le relevé disparaît.

Dans WebKit mobile, ouvrir CPU au toucher puis le fermer à la croix, vérifier le retour du focus et attendre la fin des transitions de la navigation. Comparer les largeurs du pictogramme avant et après. Le retour du focus ne doit pas produire de survol sur un appareil tactile. Le même essai reste actif sur Chromium.

## 0.3.0 · Dernier lot visuel et retraits

- Reprendre les [contrôles des fenêtres](tests/windows.cjs) sur la démonstration avec Alertes de [scripts/browser.sh](scripts/browser.sh). Vérifier les 17 fenêtres dans les deux moteurs, en bureau, portrait, paysage et format compact. Distinguer « Mémoire utilisée » de « Mémoire actuelle ». Contrôler que Stockage a gardé ses couleurs et le séparateur avant le relevé. Vérifier les heures métier et l’absence de date générique au pied. Mesurer l’alignement du texte d’ouverture, puis le retour du focus à la souris, au clavier et après changement de mode de saisie.
- Dans `tests/windows.cjs`, suivre les effectifs Plex 2 → 3 → 2 → 1 → 2 et vérifier le cadre à chaque passage entre film, série, album et session anonyme. Dans un essai complémentaire WebKit, conserver le même album et passer directement de trois lectures à une puis à trois, pour isoler le retrait et le retour des flèches. Mesurer position, largeur, hauteur et dépassement du contenu. Sur `0c20fd9`, les douze mesures complémentaires sur quatre écrans ne montrent ni saut ni défilement. Essayer l’adresse normale et `#plex`. Simuler une galerie invalide, sa reprise au prochain relevé et une fermeture pendant le chargement. Retarder le décodage, observer le fond précédent encore opaque à mi-fondu et enchaîner un autre changement au quart du fondu. Un retrait de l’aperçu doit supprimer immédiatement les images et empêcher leur retour tardif. Maintenir les essais d’anonymisation et les contrôles de révision avec les [galeries](tests/galleries.cjs).
- Dans `tests/galleries.cjs`, comparer les dimensions des fenêtres, des galeries et de chaque carte aux valeurs relevées avant le changement des habillages. Contrôler le chargement des quatre WebP, la superposition avec le papier, le sens de projection, les proportions d’origine, le disque circulaire et son reflet hors du noyau et de la pochette. Vérifier les quatre empreintes et le rejet d’un fichier ajouté ou altéré avec `node --test tests/assets.test.mjs`.
- Pour Seedbox, distinguer trois partages d’un seul envoi actif, mesurer une fin estimée depuis l’heure du relevé et conserver « Indisponible » quand le volume ne peut être confirmé. Le [connecteur](src/modules/c411/connector.rs) et la [projection](src/public.rs) couvrent les destinations multiples, les refus et les anciennes lignes. Vérifier la restauration sans fiche de téléchargements et le refus HTTP de son ancienne adresse. Pour Freebox, comparer octets/s et bits/s et perdre le compteur d’appels au premier relevé invalide. Un zéro exige une réponse valide.
- Les [essais du bilan](tests/alerts.cjs) installent une voix fictive. Exiger zéro accès à la synthèse, le rapport complet et la navigation au clavier. Vérifier les lignes de Seerr sans commande de détail et les cases neutres de Tautulli hors des deux semestres. Les [contrôles des exemples](tests/examples.cjs) exigent aussi le guide des composants.
- L’[inventaire des retraits](docs/audit-0.3.md) distingue les anciens rendus des replis et usages dynamiques. Pour reproduire la vérification Rust, utiliser `cargo rustc --locked --lib -- -D dead-code -D unused-imports -D unreachable-code -W unused-crate-dependencies`, puis remplacer `--lib` par `--bin next-portal`. Vérifier les usages générés par `build.rs` avant de conclure sur une dépendance.

- Recette de l’image sur `9d5407d`. Utiliser `node --test tests/image-scan.test.mjs tests/assets.test.mjs tests/release-source.test.mjs tests/licenses.test.mjs tests/sbom.test.mjs`. Les 232 cas ont réussi. Pour chaque WebP du contexte, altérer un octet, retirer le fichier et ajouter une copie sous un autre nom dans la couche avant le calcul des empreintes de l’archive. Exiger respectivement les refus de contenu, d’inventaire et de chemin. Les quatre noms et SHA-256 sont fermés dans `scripts/distribution.mjs`. Ne pas élargir le contrôle à une extension générale.

- Tautulli sur `3116009`. Dans `tests/browser.cjs`, reproduire l’arrivée du relevé avant le survol en 390 px. Vérifier les 1er janvier et 31 décembre 2026 dans la réponse, survoler le premier, quitter, puis parcourir au clavier les deux cellules renseignées. Les 363 cases vides et les cases de remplissage restent contrôlées. Vérifier les versions classique et publique, chacune en 1 440, 390 et 320 px avec WebKit et Chromium. Ces douze parcours ont réussi sans modifier les seuils, les délais ou les données du produit.
- Safari natif 27.3.1. Sur la démo locale de `5ca0442`, `node tests/safari.cjs` a exécuté 25 interactions sans erreur dans une session dédiée. Sur l’origine de développement isolée, comparer les pixels clairs du liseré, pointeur immobile et mouvements autorisés. Les 81 observations sur Prowlarr et les 76 sur Plex ont mesuré respectivement 2 810 et 2 801 ms par tour. Les deux sessions et les liaisons temporaires ont été fermées. Ces relevés distinguent le navigateur natif des simulations de formats mobiles.

## 0.3.0 · Migration, reprise et service réel

- Sur une configuration fictive, lancer `cargo test --locked --test config bookorbit`, `cargo test --locked --lib book` et `cargo test --locked --test appdata bookorbit`. Vérifier les paires exactes, le refus avant toute consultation de livre en cas d’ambiguïté, l’exclusion de l’audio et le changement des empreintes. Le test SQLite change uniquement la clé, conserve le numéro, provoque une indisponibilité simulée et reprend les données sans restaurer les ouvrages écartés. Les films restent visibles.
- Rejouer les galeries sur les deux sorties de démonstration de `scripts/browser.sh`. Les couvertures de la liste de demandes, des galeries et de Plex doivent encore s’afficher, y compris au remplacement d’une image. Vérifier séparément le fondu du décor Plex et son retrait à la fermeture.
- Avant installation, vérifier l’ancien état, les sauvegardes, les paires autorisées, les volumes, la sélection du seul service et le retour arrière sur copie. Relire le tag, l’index multiarchitecture, ses deux plateformes, la référence stable et les étiquettes de l’image.
- Après installation, comparer la révision réellement servie et les ressources au code livré. Vérifier chaque fiche active, les navigations, les états dégradés, la fraîcheur sur deux générations de relevés et le refus des chemins privés. Distinguer une valeur recoupée à sa source d’une valeur uniquement comparée à sa projection. Ne conserver ni contenu privé ni capture réelle. Vérifier que le bilan des alertes est commun aux visiteurs sans activer de fournisseur payant.
- Redémarrer uniquement le portail autorisé puis comparer à nouveau les montages, les droits, la configuration, les données persistantes, les ressources personnelles, les collectes et la santé. Consigner ce qui reste impossible à observer sans provoquer une panne. Tester chaque correction confirmée sur un banc isolé, faire relire le lot et publier un nouveau numéro de version si nécessaire.

## E8 · Réactivité des galeries

Les trois passes sur les mêmes données ont comparé le candidat à `c02fa64` dans Chromium en portrait et WebKit sur ordinateur. Les 480 interactions des deux révisions ont rendu le focus sans perte de cible ni nouvelle demande de fiche en cache. Temps en millisecondes, médianes de trois passes.

| Moteur et format | Grille stable | Premier contenu p95 | Réouverture médiane | Ouverture stable | Fermeture p95 | Intervalle d’image p95 |
|---|---:|---:|---:|---:|---:|---:|
| Chromium portrait | 369 → 418 | 30 → 33 | 8 → 9 | 256 → 255 | 219 → 220 | 17 → 18 |
| WebKit bureau | 403 → 403 | 59 → 59 | 18 → 17 | 253 → 254 | 229 → 231 | 19 → 19 |

Sur les 48 réouvertures de galerie du candidat, la plus longue attente du contenu atteint 12 ms dans Chromium et 24 ms dans WebKit. Pour Chromium, le démarrage varie entre 371 et 449 ms. L’écart médian de 49 ms approche le seuil de réexamen de 50 ms. Le temps processeur du fil principal sur les deux tours passe de 769 à 864 ms, soit 12,4 % de plus. Le tas augmente de 129 Ko sur le candidat. Conserver ces mesures pour les prochaines comparaisons.

## E9 · Contours et gestes en mouvement

La [vérification de 2c722f2](https://github.com/mcflykid/next-portail/actions/runs/52896418848) a accepté les 44 fermetures précoces. Six appuis tactiles Chromium sont arrivés entre 245 et 359 ms. Sur neuf visées WebKit, l’appui a eu lieu en 124 à 184 ms mais ni la largeur ni la variable d’arrivée n’avaient progressé. La fermeture et le focus étaient corrects dans les quinze cas. Le contrôle a refusé les quinze.

- Les deux contrôles du relais et des lectures intermédiaires ont échoué avant correction. `node --test tests/measure.test.cjs` a ensuite réussi 26 tests. La cible reste celle du premier instant à partir de 100 ms. Le pilote attend exactement une ou deux avancées de la chronologie. Chacune des deux séries doit fournir 48 résultats et huit départs retardés sans erreur. Aucune lecture intermédiaire ne choisit le moment d’envoi.
- Le contrôle de classe a échoué sur la copie précédente. `path.orbit-edge` garde la spécificité du sélecteur d’origine. La trace Chromium avec ralentissement ×6 passe de 1 017 à 331 invalidations de style. Le changement de focus ne sollicite plus les tracés décoratifs du fond.
- Le passage de l’onglet en arrière-plan peut interrompre le deuxième relevé de la démo. Avec 900 ms de retard sur ce relevé, WebKit l’a annulé puis a chargé le suivant au retour. Pour tester le reflet sans interrompre une lecture normale, `tests/honeycomb.cjs` impose une réponse 200 terminée avant masquage et une seconde à la reprise. La même simulation a réussi avec ces deux contrôles. Les erreurs réseau restent bloquantes.

| Essai du candidat | Parcours acceptés | Appui le plus tardif |
|---|---:|---:|
| Chromium, deux jeux de données | 56/56 | 171 ms |
| WebKit, deux jeux de données | 56/56 | 147 ms |
| WebKit, tâche de 22 ms par image | 28/28 | 197 ms |
| Chromium, processeur ralenti ×10 | 28/28 | 233 ms |
| Chromium, processeur ralenti ×12 | 26/28 | 529 ms |

Les trois dernières lignes sont des diagnostics locaux sur les mêmes données, en temps réel. À ×12, Deemix a reçu un premier appui à 529 ms sur ordinateur. Au petit format, l’animation était déjà terminée à 239 ms. Les deux appuis restent en échec. La sonde WebKit a montré une largeur croissante malgré une variable d’arrivée ponctuellement stable. La stagnation simultanée des deux valeurs observée sur la forge n’a pas été reproduite localement.

## E10 · Fermetures au clavier et sur le fond

Sur [9fea855](https://github.com/mcflykid/next-portail/actions/runs/52903936366), le Mac distant a validé 44 fermetures précoces, les 48 gestes en mouvement et leurs huit témoins, puis 44 actualisations. Dans la suite `dismiss`, 29 scénarios sur 32 passent. WebKit ne voit pas le retour CPU et compte seulement deux instants sur Météo. Le toucher Chromium sur le fond de Plex arrive après l’ouverture.

Rejouer les tests de `tests/measure.test.cjs` puis la suite `dismiss` sur une démo neuve selon la procédure ci-dessus. Comparer uniquement des rapports `dismiss/4` de même provenance. Vérifier les dates strictement croissantes de `openingTimes` et `closingTimes` ainsi que les largeurs positives correspondantes. Un rapport `dismiss/3` est refusé.

| Contrôle isolé sur données fictives | Observation |
| --- | --- |
| Confirmation du pilote décalée de 265 ms | Auparavant aucun second geste à temps malgré 14 et 15 poses. Après correction, Échap CPU à 40 ms et toucher Plex à 53 ms. |
| Même retard sur les commandes voisines | Le premier toucher de Plex dépassait 240 ms et le retour de personnalisation manquait l’animation. Sur Chromium et WebKit, visée à 133 et 101 ms et trois retours réussis par moteur. |
| Météo, occupation de 95 ms par image sur WebKit | Deux instants puis expiration avant correction. Trois instants distincts observés ensuite, avec croissance de 94 à 586 px. |
| CPU, occupation de 116 ms pendant le retour | L’ancienne lecture répétait la même largeur. La transformation calculée synchronise la mesure. La largeur diminue de 518 à 482 px. |
| Blocage volontaire de 260 ms à l’ouverture puis au retour, deux essais séparés | Deux refus attendus. Un seul instant pour chaque phase bloquée. |
| Ralentissement artificiel ×10, Chromium à froid | Un succès sur trois après correction. Météo ne fournit qu’un instant. Plex reçoit le clic à 270 ms. Les deux refus sont conservés. |

À vitesse normale, 28 tests de mesure et 32 scénarios sur 32 passent sur les deux moteurs réunis. Au second relevé comparé, le dernier des 16 gestes précoces arrive à 61 ms. Au moins 13 instants sont relevés à l’ouverture des fenêtres fermées au repos et 10 au retour sur l’ensemble des cas. Ces expériences isolent des causes possibles sans attribuer une durée de blocage au Mac distant. La recette complète reste obligatoire.

## E11 · Mesure et dessin du trajet

Le [premier essai de 479c9f2](https://github.com/mcflykid/next-portail/actions/runs/52910088230/attempts/1) a enregistré un appui Chromium à 269 ms sur BookOrbit, après une remise au pilote à 144 ms. Sur copie, seul le diagnostic du transport synchronise les deux horloges, en tenant compte de leur résolution à la milliseconde. L’appui arrive à 155 ms à vitesse normale et 179 ms avec un ralentissement ×8. Un retard du pilote puis une occupation de la page, imposés séparément pendant 125 ms, provoquent les refus attendus à 288 et 293 ms. La trace distante ne distingue pas ces causes.

Le [second essai sur le même commit](https://github.com/mcflykid/next-portail/actions/runs/52910088230/attempts/2) a refusé la première fermeture de Deemix en portrait sur Chromium. Une interruption de 100 ms entre deux instants du document repousse la remise à 245 ms et l’appui à 316 ms. Les sept refus WebKit affichent une largeur et une progression identiques malgré une échelle croissante dans la transformation calculée. Sur BookOrbit en paysage, le facteur uniforme passe de 0,985289 à 0,995241.

- Le test de la matrice a commencé par échouer, puis les 29 tests de `tests/measure.test.cjs` ont réussi. La relecture des neuf traces constate les sept croissances et refuse toujours les deux appuis Chromium. Les 21 contre-épreuves, avec échelle figée, autre moteur ou délai de 240 ms, restent refusées.
- Exécuter `node tests/moving-close.cjs "$DEMO" "$SORTIE_NEUVE" --compare "$REFERENCE/report.json"` sur chacun des deux jeux. Le contrôle complémentaire de la propriété `will-change` a rejeté le témoin. Les deux séries corrigées ont validé chacune 48 gestes et huit retards initiaux. La propriété indique `transform` pendant le trajet et reprend `auto` à la fermeture. Le navigateur décide de la durée de vie physique du calque. Les appuis les plus tardifs arrivent à 167 ms et 152 ms.
- Pour isoler le travail de dessin, relever les tâches Chromium `RasterTask` démarrées dans les 240 ms suivant chaque ouverture, en portrait 390 × 844, sur deux ouvertures successives de Deemix, Sonarr et BookOrbit. Les valeurs sont des sommes de durées de tâches potentiellement parallèles sur les six parcours. Le délai des gestes est mesuré séparément.

| Série | Temps cumulé initial | Temps cumulé corrigé | Dernier appui corrigé |
| --- | ---: | ---: | ---: |
| Classique | 677,1 ms | 134,3 ms | 150 ms |
| Classique, processeur ralenti ×8 | 548,5 ms | 67,3 ms | 191 ms |
| Alertes, processeur ralenti ×8 | 559,7 ms | 68,7 ms | 196 ms |

Sur le diagnostic ×10 avec traçage, la première ouverture avant correction arrive au repos à 234 ms et reste refusée. La variante sur copie passe avec un premier appui à 227 ms. Ne pas généraliser ces mesures locales à la machine de la forge.

Les 12 comparaisons de fenêtres stabilisées sur les deux moteurs, en portrait et sur ordinateur, retrouvent les mêmes dimensions, les mêmes pixels sources des couvertures et les mêmes teintes. La comparaison stricte des captures intérieures est identique pour neuf images sur douze. Sur 3 549 644 pixels, 112 diffèrent, dont deux de deux niveaux sur 255, les autres d’un seul niveau.

## E12 · Transmission des gestes tactiles

Sur [la vérification de 3fbbf32](https://github.com/mcflykid/next-portail/actions/runs/52917282002), Chromium a transmis les coordonnées de Deemix à 156 ms en portrait et de BookOrbit à 134 ms en format compact. Les deux appuis ont atteint la cible à 271 et 278 ms. La fermeture et le retour du focus ont réussi après la fin du mouvement. Ces deux retards restent des échecs. Le journal distant ne permet pas de localiser à lui seul les 115 et 144 ms entre le signal de la page et la réception du geste.

Dans `tests/moving-close.cjs`, garder les commandes Playwright. Demander à Chromium d’utiliser [sa file de gestes tactiles](https://chromium.googlesource.com/chromium/src/+/main/content/browser/devtools/protocol/input_handler.cc#1782) pour l’entrée déjà transmise par `Input.dispatchTouchEvent`. Le chemin classique demande une confirmation du compositeur avant de livrer le geste. Le rapport indique le mécanisme demandé. Les deux contacts doivent se traduire par deux triplets ordonnés `pointerdown`, `pointerup` et `click` avec `isTrusted` vrai, type tactile et identifiants distincts. Vérifier la commande d’ouverture, puis la croix. Ne pas modifier le trajet, les lectures de la chronologie ni les exigences de [visée en mouvement](tests/moving-close.cjs).

Pour isoler le transport sur copie, comparer les six appuis en portrait avec processeur Chromium ralenti ×8 et les six en format compact à ×10, sur les mêmes données. Relever le signal dans la page, la réception et l’appel tactile dans Node, l’horodatage de l’événement et l’entrée dans le gestionnaire. Étalonner les deux horloges avant et après. Les temps entre machines ne sont pas directement comparables.

| Mesure locale en ms sur les douze appuis | Chemin initial | File de gestes |
| --- | ---: | ---: |
| Médiane du signal à la commande du pilote | 1,23 | 1,34 |
| Médiane de la commande à l’événement | 32,25 | 22,90 |
| Médiane de la décision à la réception en page | 33,5 | 25 |
| Maximum de la décision à la réception en page | 46 | 31 |

Les deux jeux de 56 parcours ont réussi par `--compare` face aux jeux de 3fbbf32. Réception au plus tard à 167 ms. Les 40 parcours mobiles Chromium ont fourni 80 contacts distincts. La relecture refuse les deux retards de la forge et 960 modifications isolées des contacts. Avec un blocage volontaire de 125 ms côté pilote puis côté rendu, les deux derniers appuis ont été refusés à 300 et 258 ms. Les cinq témoins précédents de chaque groupe passent. Les deux nouveaux tests unitaires ont d’abord échoué, puis les 31 tests de mesure ont réussi.

Sur le navigateur de diagnostic isolé, relire la liste de démarrage avant et après avec `Browser.getBrowserCommandLine` et `--enable-automation`. Vérifier un seul argument `--enable-features` et uniquement l’ajout de `SyntheticPointerActions` avec les valeurs de Playwright 1.65.1. L’option de diagnostic reste limitée à cette vérification locale.

## E13 · Retour de la fenêtre

Sur [la vérification de fbc4880](https://github.com/mcflykid/next-portail/actions/runs/52922067029), le premier essai échoue sur le second appui compact BookOrbit de Chromium. Visée à 106 ms, remise à 149 ms et contact à 276 ms, après les 240 ms de l’aller. Lors du seul nouvel essai du travail en échec, les 56 fermetures à la croix et 44 mises à jour passent. La fermeture CPU par Échap sur WebKit échoue malgré le retour du focus. Les neuf largeurs de retour restent identiques pendant 196 ms. Cela ne suffit pas pour conclure que l’affichage était immobile.

Sur le Mac, le diagnostic Chromium à charge artificiellement multipliée par dix ne reproduit pas le retard de BookOrbit. Les deux navigateurs Chromium de diagnostic échouent sur la première ouverture Deemix, avec deux tâches de 179 et 189 ms concomitantes. Le contrôle reste bloquant pour un appui après 240 ms. Aucun ajustement du délai, du moteur ou de la visée sur la base de cette hypothèse.

Le scénario `frozenReturn` de `tests/interaction-reliability.cjs` fixe la variable d’arrivée au retour et conserve un véritable Échap. Les deux moteurs échouent sur l’ancienne application. Sur la révision corrigée, les 34 contrôles passent. En diagnostic séparé, figer aussi la variable à l’aller et vérifier les poses juste avant et après l’annulation, la réduction sans rebond et le retour du focus. Huit succès sur ordinateur et téléphone, au repos et en cours d’ouverture.

La sonde a reproduit une lecture constante de 581,43 px pendant 13 instants sur WebKit alors que l’échelle calculée descendait déjà de 0,985 à 0,849. En retenant délibérément le premier rectangle du retour pour le seul test, les quatre mesures anciennes échouent, malgré une diminution native de 246 à 496 px. Les quatre passent avec `dismiss/5`. Les neuf largeurs identiques de la forge sans preuve complémentaire, les matrices invalides, les poses immobiles, une échelle en rebond et une réduction inférieure au seuil sont toujours refusées.

Comparer avec `--suite dismiss` et une référence `--compare` de même version. Les 32 gestes sur chaque application passent directement par la diminution du rectangle, sans recourir à la matrice. La série d’origine `dismiss/4` avait aussi réussi les 32 trajets sur le Mac avec le nouveau retour.

Les deux séries à la croix, avec et sans Alertes, ont réussi face aux références E12. Les 112 parcours incluent 16 retards initiaux imposés et 40 paires de contacts tactiles distincts. Dernier appui reçu à 180 ms. La recette complète et la vérification distante sont requises pour cette révision.

## E14 · Lecture complète et charge à l’ouverture de Plex

Après le succès local de `b7d693b`, les [contrôles distants](https://github.com/mcflykid/next-portail/actions/runs/52930020305) relèvent deux défauts distincts.

- Sur Linux, `station_waits_for_a_split_http_request_on_a_nonblocking_listener` ne lisait que la ligne de statut. La station de test signalait une rupture de connexion en écrivant la suite. Sur une copie isolée de la station, séparer le statut, les en-têtes et le corps. Le client initial se déconnecte avant les en-têtes. Sur le Mac, cela suffit parfois malgré tout à faire passer le test. En espaçant aussi le dernier fragment, le serveur reçoit une erreur d’écriture sur macOS et Linux AMD64 et ARM64. Les trois essais corrigés acceptent la réponse normale et la réponse fragmentée, puis refusent le corps amputé d’un octet et le corps altéré de même longueur. `cargo test --locked --test provenance` réussit les 14 cas. La station reste locale au fichier de test.
- Sur le Mac de la forge, le clic tactile sur le fond de Plex arrive à 285 ms en format compact, hors des 240 ms. Les 31 autres trajets passent. La trace ne permet pas de dater la commande du pilote. Sur le Mac local, ralentir le processus de rendu de Chromium sur la copie fictive. À charge multipliée par dix, les deux clics arrivent à 248 et 266 ms. La file spécialisée de la croix retarde le relâchement du doigt et amène les clics à 294 et 349 ms. Elle est écartée pour ce parcours.
- Sur la même copie avec le montage conditionnel, le pilote standard livre ces deux clics à 179 et 196 ms. Sur la trace distincte à charge multipliée par dix, deux calculs de disposition de 10,1 et 11,5 ms entre 170 et 202 ms disparaissent durant l’aller. Ces mesures locales établissent un coût évitable sans attribuer tout le délai de la forge à cette seule cause.

Le scénario `plexBusyFrame` de `tests/interaction-reliability.cjs` précharge une fiche fictive et simule un calcul de 26 ms pendant l’appel synchrone d’ouverture. Les animations restent sur leur chronologie native. Vérifier la libération du cadre avant montage, la présence du lecteur ensuite et le retour du focus. La première version du témoin effaçait la fonction d’horloge installée par Playwright. Après rétablissement exact, l’ancien montage est refusé dans les deux moteurs, puis les 36 contrôles passent sur la nouvelle copie.

Avec `--suite dismiss` et une référence `--compare` au format `dismiss/6`, les 32 trajets passent sur les deux révisions. Chaque série comporte six parcours tactiles Chromium à deux contacts distincts. Sur le nouveau jeu, le clic rapide sur le fond intervient à 48, 51 et 51 ms selon le format. La répétition du diagnostic compact instrumenté sur la version intégrée réussit huit fois sur huit, de la vitesse native au ralentissement multiplié par dix, avec un maximum de 224 ms. Le contrôle refuse bien les deux gestes délibérément retardés à 281 et 285 ms, ainsi que l’absence, l’annulation ou la substitution d’un contact.

## E15 · Chronologie des gestes et repos effectif

Sur `7995cff`, le [premier passage](https://github.com/mcflykid/next-portail/actions/runs/52936827765/attempts/1) a validé le groupe source. En Chromium compact, Deemix a reçu un toucher à 250 ms pour une remise à 168 ms. Les 47 autres contrôles initiaux sont passés. La première trace ne suffit pas pour isoler ces 82 ms. Le [second passage](https://github.com/mcflykid/next-portail/actions/runs/52936827765/attempts/2) a refusé un déplacement de 1,244 px sur AirVPN WebKit compact avant ce groupe.

### Deux preuves du mouvement

Rejouer `node --test tests/measure.test.cjs` puis les commandes `early-close`, `moving-close` et `measure-interactions` de `scripts/browser.sh` sur démos isolées. Les rapports `motion/2` conservent 48 scénarios et les huit départs retardés de chaque jeu. `dismiss/7` conserve les 32 scénarios dont 16 avec action pendant le mouvement. Chacun de ces gestes rapides a deux preuves, en contextes distincts.

1. À vitesse réelle, conserver les gestes, la croissance, l’appui avant 240 ms, le retour et le focus. Relever les trames depuis le clic initial, la remise, la commande, la [création de l’événement](https://developer.mozilla.org/en-US/docs/Web/API/Event/timeStamp), sa réception, l’acquittement, la durée de l’effet et sa fin ou son annulation si observée. Le rapport donne aussi la charge sur une minute, l’activité de la boucle Node et les tâches longues disponibles. L’écart d’horloge est borné avant et après le parcours.
2. Pour la preuve fonctionnelle, la [vitesse de lecture](https://developer.mozilla.org/en-US/docs/Web/API/Animation/playbackRate) du seul effet d’ouverture passe à 0,5 après visée ou croissance constatée. Vérifier les deux horloges, la géométrie et les mêmes commandes. La visée à la croix commence à partir de 100 ms. Une ou deux avancées distinctes de la chronologie sont exigées. L’événement peut être reçu sur la trame d’envoi, après la croissance déjà mesurée. Pour le fond et Échap, exiger trois instants et la croissance réelle, y compris si l’envoi et l’action ont le même horodatage arrondi.

Un geste physique tardif est toujours refusé. Pour obtenir une preuve supplémentaire, exiger que seul l’acheminement soit en cause et que la preuve fonctionnelle ait réussi. L’incertitude d’horloge ne doit pas dépasser 5 ms. Même dans le cas le moins favorable, la commande doit partir avec plus de 25 ms de marge et au moins 50 ms doivent séparer sa transmission de la création du contact. Le contact et son traitement doivent tous deux atteindre ou dépasser 240 ms. Pour le fond, vérifier aussi ces critères dès le second `pointerdown`. Exclure les [tâches longues](https://developer.mozilla.org/en-US/docs/Web/API/PerformanceLongTaskTiming), les interruptions de 50 ms ou plus depuis l’ouverture et une attente de traitement au-delà de 25 ms. Une seule confirmation distincte à vitesse normale est possible sur le même scénario, avec les mêmes limites. Garder la première trace et son refus. Une donnée insuffisante ou une nouvelle tentative manquée bloque.

### Résultats sur copie

- Les 37 tests unitaires passent. La commande tardive à 299 ms et le blocage du rendu à 287 ms sont refusés. Une cible erronée et un effet figé échouent à 149 et 150 ms. À mi-vitesse, un appui à 283 ms échoue malgré l’effet encore actif. Le retard de transport imposé à 300 ms reste dans le rapport avec son refus et une observation réelle indépendante à 150 ms.
- Pour les 44 appuis à froid et les 44 actualisations, les trois poses de référence sont prises après retrait de la classe de mouvement, sans animation active ni transformation du panneau. Tous passent sans dérive. Sur WebKit compact, une fin de nettoyage retardée artificiellement reproduit un écart de 1,25 px avec l’ancien départ. Ce scénario explique une cause possible de la mesure de la forge, dont les trames initiales ne sont pas disponibles. Aux densités 1 et 2, le repos confirmé supprime cet écart et les déplacements réels de 1,244 et 2 px restent refusés. Les seuils de 1 px, 120 et 200 ms restent identiques.

- Sur le jeu Alertes, 56/56 fermetures à vitesse réelle et 56/56 preuves fonctionnelles, au plus tard à 181 et 182 ms. Sur la série `dismiss/7`, 32/32 gestes à vitesse réelle et 16/16 preuves fonctionnelles. Aucune confirmation nécessaire dans ces deux séries. L’animation de l’application et ses ressources sont inchangées.

### E15 suite · blocage et chronologies expurgées

- Sur `bde2130`, 877 des 878 tests Node passent. L’inventaire obligatoire omettait `tests/input-timing.cjs`. Le refus a arrêté le crochet avant les navigateurs et l’envoi. Reproduit avant correction. Les commandes de navigation, la durée de 240 ms, les limites de 1 px, 120 et 200 ms et les tâches de la forge sont inchangées.
- `node --test tests/verify.test.mjs tests/browser-report.test.mjs tests/measure.test.cjs` passe les 165 cas sans exclusion. Les doubles de commande provoquent trois échecs indépendants de codes 29, 30 et 90 sur 25 étapes. L’étape finale T8 s’exécute, la commande renvoie 29, la construction et l’envoi restent bloqués. Des défauts de génération, d’activation et de projection bloquent seulement les parcours dépendants. Les deux tâches séparées conservent les mêmes commandes que la recette complète.
- Lire les lignes `NP_TRACE` du journal de la tâche en échec. La révision testée, les parents d’une fusion, le système, l’architecture, le groupe et le code permettent de rattacher les mesures à l’exécution. Les chronologies identifiables donnent le moteur, le format et les instants disponibles. Les données manquantes ou ambiguës restent signalées sans déduction de cause. Aucun texte libre issu du rapport, chemin ou capture dans ces lignes. Contrôles sur fichiers absents, invalides, surdimensionnés, liens, marqueurs et tentatives multiples. Le répertoire temporaire est ensuite retiré.
- Revues indépendantes de la chaîne de refus et des champs autorisés sur les six fichiers d’empreinte collective `3e785ae87e81f03801c541f4a66b74aa3069a18a708e0404830de6a52df88db9`. Ce résultat ciblé précède la recette complète sur le commit enregistré.
