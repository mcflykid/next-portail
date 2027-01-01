# Arbitrages techniques

Les exigences fonctionnelles restent dans [SPEC](SPEC.md). Ce journal explique les choix d’implémentation, leurs coûts et leurs limites.

## 2027-01-01 · Vérifier les droits du site dès la construction

Après le [premier refus d’inventaire](https://github.com/mcflykid/next-portail/actions/runs/53081925432), recharger une image construite sous Docker 29 puis la réexporter sous Docker 28 a vérifié la lecture des fiches historiques. Les deux architectures ont ensuite [refusé l’archive de `801c62b`](https://github.com/mcflykid/next-portail/actions/runs/53131412852) avant Syft. Les journaux du runner identifient cette étape. La cause a été reproduite sur banc.

Sous Ubuntu 24.04, Docker 28.0.4, Buildx 0.39.1, BuildKit 0.20.2, pilote `docker` et stockage `overlay2`, reconstruire l’étage final avec le binaire vérifié a révélé le défaut sur AMD64 et ARM64. Dans la couche 10, `COPY --chmod=u=rwX,go=rX` laissait les 38 sous-répertoires du site en `0644`. Le compte applicatif ne pouvait pas les traverser. Le constructeur fixe désormais les modes par type avant la copie finale. Les deux exports corrigés passent le même inventaire avec 39 répertoires en `0755` et 204 fichiers en `0644`. La lecture sous `1000:1000` réussit.

Pour les versions suivantes, appliquer [T7](TESTS.md#t7--distribution-et-restauration). Les anciennes décisions sur le job macOS sont historiques. Les contrôles fonctionnels obligatoires `source` et `animations` tournent sur Ubuntu, avec un diagnostic de trajectoire séparé.

## 2027-01-01 · Synchroniser les données et séparer les mesures du reflet

L’exécution [53074272510](https://github.com/mcflykid/next-portail/actions/runs/53074272510) n’identifiait pas la ressource annulée. Sur les deux moteurs, le retour d’onglet synthétique pendant une lecture périodique interrompt `cadrans.json` et la nouvelle lecture prend le relais. Dans le test des fenêtres, déclencher ce retour après consommation du JSON. Conserver tout échec réseau, même si les données réapparaissent. Journaliser uniquement le moteur, le format et une route de test connue ou le type de ressource.

Le mouvement et les interactions du reflet sont obligatoires. La précision chronométrée dépend du rendu logiciel. Le diagnostic a été interrompu au terme des sept minutes sur ce même banc. Lui réserver une tâche Ubuntu indépendante et quinze minutes de mesure pour les cinq séries. Les seuils de chaque mesure et les critères de distribution restent inchangés.

## 2026-12-31 · Passage direct à la 0.4.0

Les arbitrages suivants remplacent les points incompatibles des étapes 0.2.0 et 0.3.0 conservées ci-dessous.

**1er janvier 2027 · premier point de restauration.** Le prototype 0.1.0 fournit les données de départ de la migration. On conserve ses fichiers, ses sauvegardes et ses références d’image. Le premier retour en service à éprouver repose sur l’image immuable, la pile et les données de la 0.4.0. Le contrôle porte sur le démarrage effectif des copies restaurées et l’intégrité des originaux. Aucun redémarrage du prototype ne conditionne la livraison.

- Garder une grille de 37 positions indépendante du nombre de modules activés. Les réservations privées évitent de déplacer les services lors d’un retrait. Le menu contextuel de Réglages conserve les raccourcis déjà publics et leurs protections.
- Servir les lectures publiques et le panneau privé via Caddy et le collecteur Rust sur un socket local. Aucun port de gestion supplémentaire. L’origine HTTPS et la paire de connexion proviennent de `.env` à la création du conteneur. Le service géré en mode réseau reste seul autorisé à accepter les modifications.
- Garder un document YAML complet, y compris les modules masqués. La lecture prépare la migration en mémoire. L’écriture vérifie révision et autorisation puis échange les fichiers. Conserver l’original et le prédécesseur. En cas d’incertitude, relire et protéger les copies avant toute reprise.
- Séparer l’apparence publique du catalogue privé des décors. Une collection retirée garde sa préférence et perd ses droits de diffusion. Les dossiers d’origine et les manifestes personnels restent privés.
- Maintenir les gestes et les données comme contrôles obligatoires. La [procédure 0.4.0](docs/procedure-04.md) distingue le diagnostic temporaire de rendu sur la forge des mesures de recette sur banc représentatif.

## 2026-12-30 · Point de départ

- Conserver le dépôt existant et utiliser une branche locale dédiée. Le tag v0.1.0, le commit eacf1db et les manifestes Linux amd64 et arm64 sont les références de comparaison. L’index public est consigné dans [previous-release.json](scripts/previous-release.json). Une empreinte identifiée ne suffit pas à démontrer une restauration.
- Garder le collecteur Rust et Caddy avec export de fichiers. Le navigateur a uniquement besoin de lectures. Ajouter une pile HTTP dynamique axum/Tokio pour servir les mêmes fichiers doublerait le routage, la surface à vérifier et les états de cache. Réévaluer si un besoin de flux ou d’action serveur apparaît. Isoler les opérations bloquantes, borner collecte, délais et écritures.
- Reprendre le mode de démonstration, l’inventaire technique et les tests existants. Épingler Playwright dans le lock npm de développement pour que les mêmes moteurs soient sélectionnés sur les postes et en CI. Ne pas embarquer Node, outils d’audit ou fixtures dans l’image finale.
- Réserver les données de référence hors Git et de l’image. Une copie synthétique autorise les scénarios intrusifs et la comparaison de la même charge. Le relevé du portail réel reste passif, sans capture ni navigation externe.
- Ne pas attribuer aux anciens cas F02 et F06 un mécanisme inexistant dans le dépôt initial. Le seul manifeste du module est `module.json`. Tester aussi le manifeste des sauvegardes modernes, sa présence à l’inventaire et la restauration indépendante du Caddyfile antérieur.
- Travailler avec un banc Docker préexistant autorisé, distinct de la production. La disponibilité d’une image publique, d’une vérification statique ou d’un ancien succès CI ne valide pas le nouveau candidat. Ne pas installer implicitement Docker, lancer les premières vérifications dans GitHub ou publier si ce banc manque.

## 2026-12-30 · Contrôles de P0

- L’autorisation complémentaire d’un banc Docker local gratuit permet de lever la contrainte d’absence de moteur de test. Utiliser Colima sur la virtualisation Apple, deux cœurs et 3 Gio, sans transfert d’agent SSH, avec un unique répertoire de données fictives partagé. Le contexte de test est explicitement sélectionné. Ne pas modifier le moteur par défaut ni composer sur la production. La VM fait tourner un moteur Docker standard et les greffons Compose et Buildx. Voir la [configuration de Colima](https://colima.run/docs/configuration/) et la [documentation multiarchitecture de Docker](https://docs.docker.com/build/building/multi-platform/).
- F11, le répertoire généré survivait aux essais. Capturer les signaux et la sortie dans une portée réservée. Les tests injectent des erreurs de génération et de navigation, puis vérifient la sentinelle. Un nom d’option mal saisi doit échouer.
- Les workflows conservent le contrôle du commit, les deux constructions natives et le SBOM. La publication réutilise la recette source, construit les images une seule fois chacune pour la version et lance sur ces images les contrôles de distribution. Assembler par empreinte, vérifier l’ancienne version, les enfants et les tags avant promotion, relire les tags puis déplacer latest en dernier. Les contrôles de PR obsolètes peuvent être annulés. Aucune annulation au milieu d’une publication.
- La première revue a montré que certaines substitutions de commande masquaient le statut du producteur, qu’un fichier Docker concurrent pouvait supplanter la liste positive et qu’une exemption en commentaire pouvait neutraliser une détection. Vérifier les statuts séparément, rejeter le remplacement et éprouver la politique par un marqueur fictif généré à la volée. L’absence de vulnérabilité connue ne dispense pas de traiter les avis de maintenance.
- La traduction Rosetta modifie l’identité observée sous /proc. Garder la sonde inchangée et rejouer les essais amd64 dans une VM QEMU x86 temporaire de deux cœurs et 2 Gio, sans partage de fichiers. Le contexte supplémentaire se choisit explicitement. Les deux VM peuvent être arrêtées hors essai.
- Le premier compteur de fermeture pouvait compter comme réussite la fermeture par le fond lors d’un clic qui avait manqué la croix. Le protocole 2 impose appui, relâchement et clic directs, dérive mesurée au plus égale à 1 px et retour du focus. Les compteurs sans observation restent absents. Seule une nouvelle passe peut attester les empreintes manquantes d’une ancienne référence.

## 2026-12-30 · Fiabilité P1

- Utiliser la base de fuseaux IANA embarquée de Jiff, y compris dans l’image sans données de fuseaux du système. Retenir la première occurrence d’une heure doublée et l’instant de transition lors d’un saut. Garder les mêmes jours témoins. Lire les certificats avec le lecteur PEM fourni par rustls. Trois alertes de maintenance reproduites lors de la recette stricte ont motivé ces remplacements et le refus des avertissements de l’audit.
- Distinguer les compteurs d’environnements Dockhand et ceux du seul moteur interrogé par le relais. Conserver les quantités vérifiées sans fabriquer un pourcentage. Un inventaire incomplet ou des métadonnées de pagination contradictoires invalident la lecture de la source concernée.
- La croix doit rester à la même position pendant la réception d’une fiche. Réserver la hauteur utile à l’ouverture pour Plex, Météo et BookOrbit et mesurer les cas d’erreur. Les nouveaux parcours de fiabilité et de fermeture rejoignent la recette navigateur obligatoire. Le test F11 reproduit un arrêt à chacune des nouvelles étapes.

## 2026-12-30 · Stockage privé P2

- Utiliser un unique document YAML de version 1. Le marqueur final `...` fait partie du format pour reconnaître une écriture incomplète même si son préfixe est un YAML valable. Un diagnostic ne recopie jamais le message brut du parseur. Seul le modèle fictif `config.example.yaml` entre dans la construction et dans le binaire.
- Embarquer SQLite avec rusqlite sans outil ni installation sur l’hôte. Vérifier la signature d’application, le mode, la version, l’intégrité et le verrou avant d’écrire. Le schéma 1 contient la configuration, le relevé privé et les fiches liées à leurs empreintes. Le schéma 2 conserve aussi la dernière tentative, le dernier succès et un point par jour UTC sur 366 jours par grandeur. Cela permet les comparaisons longues sans recopier les séries brutes de Beszel. Garder les courbes courtes existantes.
- Une transaction immédiate et synchrone avec journal de retour arrière regroupe les données d’une publication. Le fichier YAML de l’utilisateur reste indépendant. N’insérer en base que sa version typée validée, sans commentaires. Ne pas réécrire les fiches inchangées. Écarter les dates futures et les valeurs physiquement impossibles. Ne jamais remplacer une base étrangère, illisible ou plus récente.

## Renommage exclusif et illustrations

Le premier lien Linux musl a démontré que le symbole de bibliothèque pour le [renommage sans remplacement](https://man7.org/linux/man-pages/man2/rename.2.html) manquait sur le banc. Utiliser l’[appel système Linux](https://man7.org/linux/man-pages/man2/syscall.2.html) via les constantes de la cible. Refuser toute erreur, y compris si le noyau ne fournit pas cette garantie. Sous macOS, garder la primitive exclusive native.

Les contrôles de signature de fichier ne suffisent pas à filtrer les métadonnées d’une image. Lire l’orientation puis republier uniquement les pixels d’une illustration décodable. Le [lecteur image](https://docs.rs/image/0.25.10/image/struct.ImageReader.html) avec trois formats et des [limites explicites](https://docs.rs/image/0.25.10/image/struct.Limits.html) ajoute des dépendances Rust, du calcul lors des changements et une allocation bornée par illustration. Ce coût évite de publier les commentaires, données de localisation, noms ou octets annexes. Une erreur laisse le titre disponible sans jaquette. Le cache ne doit jamais mélanger deux sélections de bibliothèques.

## 2026-12-30 · Séries et bilan partagé

La projection active fournit dix grandeurs au maximum. Une ligne SQLite par jour et par grandeur, 366 jours au plus, sans recopier la série fine de Beszel. Pour l’électricité, les 24 jours demandés et les 14 jours consécutifs requis permettent jusqu’à 11 jours de retard du compteur. Ancrer les 366 jours sur le dernier reçu et laisser expirer la série si la collecte est arrêtée. Seule la date du dernier jour complet est comparée. Pour une mesure récente, comparer au point le plus proche à 7, 30 ou 365 jours, à douze heures près. Aucune interpolation. Le navigateur reçoit les deux dates et la variation signée. Le serveur lit l’historique à la rotation de jour. Le résumé utilise les seules évolutions vérifiables des modules actifs.

La température a sa propre horloge. La collecte et le bilan exigent un point correspondant à la valeur affichée, à 0,55 °C près et vieux de 180 secondes au plus. Une mesure inconnue, y compris au premier cycle, interrompt toute confirmation fondée sur une courbe. Pour le RAID, distinguer les opérations connues et exiger aussi une nouvelle observation pour valider un retour à la normale. Un changement provisoire ne clôt pas un incident confirmé.

La démo d’origine conserve ses 30 cadrans. Une seconde démo applique l’exemple commenté de configuration et ouvre le rapport sur le 31e cadran. Les deux inventaires publics exigent les rubriques, identifiants, dates et types attendus avant extraction. Chaque étape de recette possède une contre-épreuve. La sonde de fermeture `dismiss/2` maintient l’exigence d’une action pendant la croissance dans les 240 ms après un clic réel. Elle attend un premier mouvement mesurable plutôt que de présumer que trois trames impliquent une croissance visible. Elle refuse les anciens rapports incompatibles.

## 2026-12-30 · Tentatives, frais et jours civils

Les canaux et le classement facultatif enregistrent leurs réservations dans le même point de reprise que les événements. L’envoi vient après la transaction et la publication. Une interruption à cet instant peut perdre un avis. Le rejouer transformerait une incertitude en risque de doublon ou de frais répétés. Distinguer une tentative de la remise effective. Chaque symptôme est dédoublonné indépendamment des autres. Une réponse de classement doit couvrir la priorité du bilan, même si les éléments provisoires restent locaux. Les phrases restent produites en Rust, y compris après un choix de priorités du modèle.

Un montant explicitement renvoyé est lu sur ses chiffres JSON avec `serde_json::value::RawValue`. Arrondir par excès la fraction du millionième de dollar lors de chaque règlement. Un nombre flottant intermédiaire faisait franchir de faux seuils. Les mesures de consommation arrivent par journée civile complète. Pour ces seules valeurs, SQLite utilise la date et l’heure du calendrier local sur une échelle régulière. Les dates restituées retrouvent le fuseau du compteur. Cette distinction préserve les changements d’heure et la limite de conservation.

Les deux images de base Caddy ont cinq couches épinglées chacune. Un changement de leur empreinte, du nombre de couches du portail ou de la liste des ressources impose une revue de l’inventaire. Contrôler l’intégralité des couches y compris les fichiers ensuite remplacés. Vérifier séparément la construction, le manifeste de plateforme et les métadonnées de l’index.

## 2026-12-30 · Présenter les choix et les installations

Le [comparatif de conception](docs/benchmark.md) distingue les acquis de la version 0.1.0 des adaptations retenues pour les fenêtres, les relevés, les alertes et la documentation. Les fiches s’ouvrent depuis le dépôt. La grille se limite aux cadrans actifs. Elle reste consultable anonymement, y compris pour le bilan public. Le port de l’installation neuve écoute par défaut sur la machine hôte.

Les captures proviennent de WebKit sur une projection de démonstration isolée dont les ressources, rubriques et données synthétiques ont été vérifiées. Des titres identiques dans des galeries différentes montrent qu’un ouvrage ne change pas de rubrique par son titre. Les heures et dates proviennent du jeu produit. Deux captures du même jeu sur la même installation ont fourni les mêmes 33 fichiers. Un nouveau relevé aura ses propres dates.

## 2026-12-30 · Provenance et reprise des accès

- Le schéma SQLite 4 rattache relevés, jours et tentatives aux accès effectivement utilisés. Le moteur compare des HMAC privés calculés avec une graine propre à l’installation. Ni les clés d’accès, ni ces repères, ni la graine ne sont envoyés au navigateur. Les anciennes mesures dépourvues de preuve restent privées. La conservation des données du compte précédent ne vaut pas autorisation de les réutiliser.
- Les tâches d’une génération utilisent la même lecture des paramètres. Confirmer les fichiers une seconde fois avant le départ des appels. Le remplacement de deux fichiers n’est pas atomique, d’où l’arrêt préalable indiqué dans le [guide](docs/guide.md#changer-un-accès) pour une nouvelle paire adresse et clé. Un sélecteur de volume ou de tunnel propre à un cadran ne retire pas les relevés d’un autre titulaire de la même source.
- Un refus explicite doit retirer les données concernées, y compris les anciennes fiches en cours de chargement. Une indisponibilité conserve la dernière observation autorisée, datée et bornée. Distinguer pour les affiches les deux fournisseurs et le texte de la demande. Une réussite ne lève que le refus du fournisseur qui a répondu. L’absence de réponse ne permet aucune conclusion sur les autorisations.
- La précision de D11 et D45 s’applique sans nouvelle version du YAML. Valider et sauvegarder le document entier, y compris les réglages des entrées masquées, puis filtrer la liste effective une seule fois. L’absence du booléen équivaut à vrai. Aucune suppression dans appdata, aucune intégration dupliquée et aucune lecture propre au cadran désactivé.

## 2026-12-30 · Livraison vérifiable

- La référence précédente reste épinglée à son index et à ses deux manifestes. Le banc isole chaque installation et rétablit deux copies des données. Le retour arrière réutilise la version compatible avec sa propre base. Les images de test restent désignées par leur identifiant exact même si leur tag local est déplacé.
- Fournir les [sources correspondantes](THIRD_PARTY.md) avec la version GitHub avant de publier une image. Rapprocher archive, inventaire SPDX, couches, notices, architecture, révision et version. À la promotion, vérifier à nouveau les manifestes réellement distribués, y compris la version précédente, avant de déplacer le tag stable. Si la dernière écriture n’est pas confirmée, arrêter et lire les références réellement présentes avant de décider de la suite.

## 2026-12-30 · Fermetures au repos sur WebKit

Le journal de la PR nº 5 a signalé un délai avant l’envoi d’Échap à BookOrbit. Sur la démo locale, le même délai s’est produit quand le fondu de la grille a chevauché l’ouverture. Seules deux trames identiques ont été observées. Une attente plus longue après l’ouverture ne permettrait pas de retrouver les trames manquantes.

Le protocole `dismiss/3` attend la fin effective des animations de la grille avant de déclencher les **ouvertures destinées à une fermeture au repos**. Les ouvertures rapides restent à froid. Chaque cas exige toujours trois trames au minimum, une croissance visible, une action fiable dans la phase prévue, un retour animé, la fermeture et la restitution du focus. Les délais et les 32 scénarios restent inchangés. Les rapports `dismiss/2` ne sont plus comparables. Un échec avant la fermeture indique désormais l’état du dialogue et le nombre de trames observées.

## 2026-12-30 · Fenêtre bloquée après la dernière image

Sur WebKit 27.2 sous Ubuntu 24.04, un clic direct sur la croix a laissé BookOrbit ouverte. La classe `closing` était encore présente alors que l’animation de 200 ms indiquait `finished` à 904 ms. Le rendu continuait. Une interruption du minuteur du pilote ne suffit donc pas à expliquer ce cas.

La fenêtre attend toujours la promesse de fin de son animation. Après deux fois la durée prévue, elle termine elle-même le nettoyage si cette promesse n’a pas abouti. La minuterie de secours est supprimée quand l’animation se termine normalement. Une ancienne ouverture ne peut nettoyer que sa propre animation. Les durées de 240 ms à l’aller et 200 ms au retour, la réduction des animations et les critères de mesure restent inchangés.

## 2026-12-30 · Mesurer les animations sur macOS en intégration continue

Le contrôle Linux a permis de déceler le problème de fin d’animation traité dans `fe95174`. Il reste obligatoire pour la démo historique à 30 cadrans et les essais de fiabilité, y compris le cas où WebKit perd une notification. Les contrôles de Rust, de JavaScript, des dépendances, de Compose et des deux images natives restent sur Linux.

Pour mesurer une fermeture pendant les 240 ms du mouvement, il faut pouvoir observer plusieurs trames dans ce délai. Sur Ubuntu 24.04 sans accélération graphique, une interruption de 306 ms a été mesurée pendant un appui piloté de 120 ms. Attendre la fin du fondu, utiliser un écran virtuel ou changer de moteur de rendu logiciel n’a pas donné de cadence fiable. Ces essais de diagnostic n’ont modifié aucun seuil.

La seconde tâche obligatoire utilise le [banc macOS standard de GitHub](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) et les deux moteurs de Playwright. [Playwright recommande macOS](https://playwright.dev/docs/browsers#webkit) pour approcher le comportement de Safari. Le même script conserve les 19 appels aux recettes navigateur dans leur ordre local, sans réessai ni changement des chronométrages. Les démonstrations sont générées sur place. Aucun dossier de données ne transite entre les machines. Les deux tâches doivent réussir avant la distribution des images et lors de la publication.

## 2026-12-30 · Rotation de la grille pendant la lecture de BookOrbit

En passant de 390 × 844 à 844 × 390, Chromium peut appliquer les dimensions de la nouvelle fenêtre avant que le changement de média ait remplacé les rangées. Le contrôle précédent pouvait lire la cinquième rangée de la grille portrait. Une mesure à 13 ms sur cette grille a reproduit les 256 px de défilement annoncés par le crochet, avant la reconstruction.

Le test de personnalisation exige désormais cinq rangées en paysage, neuf en portrait et la visibilité de la dernière dans les deux cas. Il mesure ensuite l’encombrement indépendamment de cette attente. La limite reste de 1 px, sans délai fixe ni réessai. Après la rotation, le cadran du processeur doit être troisième en paysage et premier en portrait. Le focus doit rester sur BookOrbit au retour. Aucune modification du rendu du portail.

## 2026-12-30 · Durée de vie du verrou de sortie

Deux tests d’affiches de `tests/provenance.rs` ont reçu `busy` à la réouverture de leur propre dossier temporaire. Cette erreur commune aux deux verrous ne permet pas à elle seule d’identifier le descripteur en cause. Une reproduction isolée confirme qu’une copie du descripteur de sortie suffit à maintenir le dossier occupé après la disparition du propriétaire. Un processus lancé en parallèle peut temporairement détenir une telle copie.

Le verrou du stockage privé était déjà libéré explicitement. Dans `src/files.rs`, une garde libère désormais aussi le verrou de sortie dès la destruction de son propriétaire, y compris si la préparation des sous-dossiers échoue. L’acquisition reste immédiate et exclusive. Aucun délai supplémentaire, aucune nouvelle tentative et aucun changement des fichiers écrits.

## 2026-12-30 · Passage direct aux alvéoles en 0.3.0

La 0.2.0 reste une référence de comparaison. La PR nº 5 est fermée sans fusion, les correctifs locaux postérieurs sont repris à partir de `9a808ae`. L’interface de développement comporte une seule grille en alvéoles. Aucun second moteur d’affichage ou de collecte. Les gestes, le retour du focus, la chronologie des relevés, les fenêtres et les liens gardent leurs garanties. La recette de l’interface évolue quand elle vérifiait une propriété propre à la forme ronde. Toute modification d’un contrôle est expliquée et relue.

Le banc de développement est indépendant. Utiliser uniquement des données fictives, un réseau dédié et des ressources limitées. Contrôler l’accès individuel avant de créer une route. Conserver intactes la production et les références stables. La prochaine publication requiert la validation de la grille et les contrôles de la version intégrée.

## 2026-12-30 · Images en cours de remplacement et données des tuiles

Une image personnelle peut changer pendant la première lecture. Sur `ef46bb2`, cette situation renvoyait une erreur et pouvait exclure un cadran natif. Le lecteur prépare les images en mémoire, vérifie à nouveau leurs attributs puis publie les originales si la lecture a été instable. Une nouvelle lecture est possible dès le passage suivant. Les tests de ressources personnelles et des indications de la grille sont obligatoires dans la vérification locale.

Une tuile ne peut déduire la santé d’un service d’un simple lien. On emploie les dates du relevé et du fait observé, les informations de disponibilité et les décomptes effectivement fournis. Les ajouts en bibliothèque ne prouvent pas la santé du logiciel qui les a envoyés. La consommation est datée en jours civils dans le fuseau configuré.

## 2026-12-30 · Une session Plex ne divulgue pas son contenu

Le lecteur doit attester explicitement la lecture. Auparavant le chargement était rangé uniquement dans la fiche et l’index exposait une position accompagnée d’un seul indicateur de pause. Une session en chargement était comptée à tort. Désormais chaque session de l’index ne contient que trois booléens, `playing`, `paused` et `buffering`. Aucune valeur vraie en l’absence d’un état fiable. La fiche donne un nom générique constant. Les titres, images, caractéristiques, identifiants, durées et positions des médias ne sortent plus du collecteur. L’ancienne fiche est contrôlée par empreinte puis remplacée à la reprise. La fenêtre distingue les états, la navigation utilise le rang dans la liste et un retour au repos redonne le lien direct. Les ajouts en bibliothèque constituent une source indépendante.

Les témoins de publication atomique et de rotation des accès reposent désormais sur deux nombres de sessions et sur les états connus. Deux contenus différents ayant le même effectif donnent volontairement la même fiche anonyme. Vérifier expressément l’absence des anciens titres et des champs privés, y compris après décodage. La recette de l’ancien lecteur injecte elle-même ses données fictives de lecture et ne dépend plus de médias divulgués par la démonstration.

## 2026-12-30 · Grille commune et fond

La forme visible et la zone de clic suivent le même pavage. Les rectangles englobants des alvéoles en quinconce se recouvrent dans les angles. Comparer les contours, les zones interactives et le texte au lieu de déclarer ces angles transparents occupés. Le clavier utilise le contour de la tuile. Les tuiles restent fixes au survol. Une seule page ne réclame aucun bandeau.

Le fond répète un profil SVG opaque, commun à la grille, au-dessus d’une lumière animée. Une seule source se déplace ou change de rayon. Le système peut réduire les animations. La préférence explicite du portail est également respectée. Les titres conservent leur position quand la valeur disparaît. Les indicateurs issus d’une galerie nomment les ajouts disponibles, sans en déduire une file de téléchargement ou la santé d’un autre service.

Un ancien relevé de session sans durée ne permet pas de confirmer une lecture. Le calcul du délai de validité repose sur la cadence publique du module et sa marge de reprise, indépendamment de la présence d’une barre de progression.

## 2026-12-30 · Retour sur la première grille Safari

La disposition, l’espacement, les contours et le mouvement Pulse sont validés. La première grille et le fond emploient désormais les mêmes mesures avant leur apparition. Le motif sans dimensions provisoires évite le changement d’échelle reproduit pendant les imports. La première lecture de l’index, le décodage des images et les styles partagent un plafond de 320 ms après création des cartes. Les lectures continuent si ce plafond est atteint. Le chargement préalable du catalogue et des composants est distinct. Aucune nouvelle attente minimale.

La date réutilise la zone commune des titres. Seule l’heure reste dans le cadran vectoriel. La disponibilité mémoire et le total viennent du même échantillon, sans bascule entre deux mesures. La règle commune des compteurs donne le singulier à un et le pluriel au-delà. Une absence de données n’atteste aucun état sain.

Les icônes de l’installation sont séparées des fichiers distribués. L’horloge ne consomme aucun logo, y compris si un tel fichier est présent dans les données privées. La démo neutralise toutes les destinations personnelles. Pour la future installation stable, vérifier d’abord que `latest` et la version publiée désignent la même image. Garder la version et l’empreinte immuable avec la sauvegarde. Aucun déploiement sans accord distinct.

## 2026-12-30 · Matières des hexagones de fond

Le choix de matière reste indépendant du mouvement. Le plastique conserve le dégradé vectoriel initial. Deux textures originales opaques de 192 × 192 pixels sont préparées hors ligne et intégrées à la distribution. Seule la matière retenue est chargée. La géométrie, le contour et la lumière derrière la plaque sont communs. Un fond personnel valide remplace toute la plaque et ses effets.

Le paramètre `apercu_matieres` est produit uniquement en démonstration gérée. Un fragment local au navigateur permet alors de comparer les matières sur une même grille, sans modifier la configuration. Les installations connectées et les fonds personnels ignorent ces fragments. Un choix absent ou inconnu conserve le réglage du fichier. Les textures entrent dans le même délai de présentation que les autres images.

## 2026-12-30 · Affiner le relief en démonstration

Le retour visuel conserve les dimensions des cartes et les trajectoires de Pulse et du Balayage. Le brossé doit varier selon la face. Le métal texturé garde un relief fin, moins contrasté. Le carbone et le Balayage libre restent à valider. Chaque matière en image réunit quatre échantillons opaques dans un seul PNG de 352 × 352 pixels. Le portail sélectionne ces échantillons au moyen de motifs SVG, sans bruit calculé à l’ouverture. Le plastique conserve son dégradé et une lumière rasante discrète. Un réglage inconnu revient au défaut de ce seul champ.

Le Balayage libre réutilise la lumière sous les faces. Ses deux déplacements durent 24 et 18 secondes aller-retour, avec des changements de sens décalés. La trajectoire complète se répète au bout de 72 secondes. Les icônes personnalisées appartiennent à chaque installation et ne font pas partie des ressources du projet.

## 2026-12-30 · Signature b2

Le portail embarque la signature dans le document initial. Les identifiants des dégradés sont préfixés pour éviter les collisions avec les icônes. La plaque claire utilise le texte noir. Les matières sombres gardent le texte blanc et le liseré extérieur. Le cadrage montre le symbole seul si le nom empiéterait sur une carte ou la pagination. Si le symbole lui-même manque de place ou pendant un agrandissement, la priorité revient aux commandes. La signature ne reçoit ni geste ni focus. Les autres projets reçoivent leurs propres fichiers dans une livraison séparée.

## 2026-12-30 · Essai du fragment de ruche

Après essai dans Safari, agrandir de 40 % la seule abeille du portail. Son nouveau support graphite reste sombre sous les deux thèmes. Le nom blanc et le liseré extérieur gardent ainsi leur contraste sur la plaque claire et sur les fonds personnels. Le bord remonte sous le nom pour dégager la grille sur téléphone. Le filet de miel est statique sur le bord gauche. Le maître b2, le favicon et les fichiers des dépôts conservent leurs deux déclinaisons initiales lorsque le support le demande.

## 2026-12-30 · Rayon de cire et reflets fixes

Le propriétaire a écarté le support de graphite. Un seul rayon original réunit les cavités de cire et le miel dans le SVG de la signature. Il est indépendant des fichiers de fond, du choix de matière et de l’animation. Aucun dessin de la référence photographique ou de sa composition n’est incorporé. Les fichiers d’identité pour les autres usages restent identiques.

Les quatre grains du brossé, du texturé et du carbone sont conservés avec leur orientation. Douze reflets fixes avec des centres et une diffusion différents s’appliquent aux faces intérieures. La table de placement préparée sur 23 colonnes et 14 rangées dissocie reflets et grains. Le plastique utilise les douze reflets avec son dégradé. Ce choix évite une nouvelle image, un tirage aléatoire et un traitement de pixels dans le navigateur.

## 2026-12-30 · Zoom de la grille

Après essai dans Safari, le propriétaire a retiré le zoom interne de D08. La molette déplaçait les alvéoles et faisait disparaître le cartouche. La grille adapte la taille des alvéoles aux dimensions de la fenêtre. Le pincement et les raccourcis d’agrandissement restent disponibles dans le navigateur. Les flèches et les gestes horizontaux conservent leur rôle de pagination. La référence historique des icônes décrit toujours la version initiale.

Le premier changement rétablissait le pincement. Une fois la page agrandie, un glissement à un doigt pouvait encore changer de page. De plus, la limitation du défilement dans la grille empêchait de parcourir la vue agrandie. Lorsque l’échelle de la zone visible dépasse un, le navigateur reprend les déplacements dans les deux axes. À l’échelle normale, la pagination retrouve son geste horizontal.

## 2026-12-30 · Heure et animation du rayon

Le calcul fondé sur la pointe haute de l’hexagone donnait trop de place à l’heure. Les chiffres s’étendent aussi sous les deux côtés inclinés. Pour la vérification, relever le bord intérieur sur la largeur du texte et comparer la hauteur libre moyenne au-dessus des chiffres à celle qui précède la date. La ligne de base du SVG est fixe. La date reste sur la ligne de titre des autres cartes.

La coulée conserve son point d’attache. Seule sa perle se déplace, avec ses reflets. Une copie réduite du symbole passe en arrière du nom, à l’intérieur du même SVG, pendant 1,6 seconde toutes les 64 secondes. Le premier passage commence après huit secondes de visibilité. Le dessin principal reste immobile. Les deux mouvements sont indépendants du fond et s’arrêtent quand la signature est masquée, quand l’onglet est caché ou quand les animations sont désactivées.

## 2026-12-30 · Survol et fenêtres

Les mouvements de la goutte et de la petite abeille ont été validés. L’effet de proximité se limite à l’intérieur des alvéoles afin de conserver la correspondance avec le fond. Le texte reste fixe. L’horloge ne suggère aucune action. Le clavier dispose d’un contour blanc et d’un titre souligné. Avec la réduction des animations, un changement de fond indique le survol sans mouvement.

L’animation de la courbe Météo dépendait d’une longueur de trait normalisée sur un dessin redimensionné avec une épaisseur fixe. Sur un tracé large, elle interrompait la ligne malgré la présence des huit points. Découvrir progressivement le dessin complet sur sa largeur conserve le dernier segment. Le calendrier Tautulli montre les jours sans historique par un contour vide et réserve le niveau zéro aux jours effectivement mesurés.

Conserver le dialogue commun et ses mécanismes de navigation. Présenter les indicateurs directement sur le fond, avec leur unité, leur libellé et leurs repères. Les modules choisissent des composants communs selon leurs données. Météo, Plex, Sorties et MyElectricalData conservent une composition particulière. Le choix du propriétaire sur les maquettes précède toute généralisation. Les affiches fictives d’une maquette de lecture ne changent pas le contrat public anonyme de Plex.

## 2026-12-30 · Décisions après les neuf pages de maquettes

- Les dimensions sur téléphone sont approuvées. Le cadre commun vise 640 px de haut sur ordinateur et garde une marge dans les petites fenêtres. Conserver la largeur choisie, les quatre compositions particulières et le même contenu fonctionnel. La [bibliothèque](docs/composants.md) rassemble titres, chiffres, unités, barres de style 1, listes, carrousels, graphiques et navigation. La fenêtre MyElectricalData reçoit un paysage électrique vectoriel continu.
- Toute vue de détail remplace la précédente dans le cadre. Les listes et le texte long occupent autant de pages que nécessaire. Les périodes ne sont proposées qu’en présence d’observations cohérentes. Les contrôles remplacent ceux qui exigeaient des accordéons. Ils vérifient le même contenu, la sélection, la visibilité des alertes utiles et le retour du focus.
- Pour Seerr, la décision finale remplace le détail par une liste paginée. Garder les demandes homonymes, leur type, leur état et la progression connue. Utiliser le lien du service pour la description. Ne pas publier de nouvel identifiant.
- Les moyennes et les maxima restent lisibles après consultation d’un point. Son heure et sa valeur se placent au milieu de l’axe des temps. Les couleurs de charge et température changent aux valeurs déclarées, indépendamment du domaine affiché. Les seuils de notification sont inchangés.
- Sur écran sans survol, l’entrée tardive d’un pointeur virtuel après un geste annulé ne doit pas reporter la rotation. Le contrôle utilise deux étapes de 5,5 s dans son délai initial de 11 s. Il vérifie également l’absence de changement anticipé.
- Le seuil de validation de l’horloge change de référence à la demande du destinataire. Comparer les pixels visibles des chiffres au milieu du contour complet. L’heure de la planche comparant les deux formats a été approuvée. Le premier essai de segment intérieur a été écarté au profit d’un reflet sur le tracé existant. Le logo gagne au plus 6 % au centre. La silhouette, les coordonnées tactiles et le texte ne changent pas.
- Freebox conserve son identifiant de configuration. Lire les [débits et capacités](https://dev.freebox.fr/sdk/os/connection/) dans leurs unités respectives. Vérifier la [permission de session](https://dev.freebox.fr/sdk/os/login/) avant toute lecture des [appels](https://dev.freebox.fr/sdk/os/call/). Ne garder que le nombre de nouveaux appels manqués sur relevé valide. Aucun appel n’est marqué comme lu. Aucun historique de personnes ni compteur d’appels n’est enregistré dans SQLite. Le rapport Alertes retrouve seulement l’indicateur de connexion dont il a besoin en mémoire.
- Les nouveaux fichiers communs sont énumérés dans les listes autorisées de Caddy, de Rust et du contexte Docker. Les essais gardent les refus de fichiers inconnus. La suite des fenêtres et les tests de composants rejoignent les contrôles bloquants. Le filtre de la démonstration vérifie les six champs attendus pour Freebox.
- L’avis sur les propositions autorise l’intégration en développement. La démonstration utilise uniquement des données fictives. Attendre la validation du reflet et des fenêtres intégrées avant la recette de livraison. Toute publication ou intervention sur la production conserve ses conditions propres.

## 2026-12-30 · Bilan écrit

La demande complémentaire du propriétaire remplace le volet vocal de D55. Retirer le bouton et tout le code de lecture, y compris l’inventaire des voix, les abonnements aux changements et l’arrêt à la fermeture. Le portail n’intervient donc pas dans la session d’un lecteur d’écran. Le texte, les conseils, les dates, les contrôles clavier et les notifications demeurent. Le test présentait une voix française de démonstration. Il constatait cinq consultations avant correction. Désormais, il doit en compter zéro et vérifier l’intégralité du bilan écrit, le changement de date et la conservation des actions accessibles.

## 2026-12-30 · Fin de la recette visuelle sur données fictives

- La bordure existante reçoit le dégradé du survol. Le centre de la lumière suit un cercle en 2,8 s. La face conserve le noir de base et reçoit au maximum 5 % de la couleur du contour au survol de la souris. Au retour d’une fenêtre ouverte à la souris, aucun cadre blanc ne subsiste. Le clavier conserve son repère. Sur la grille, MyElectricalData revient au logo et au nom complet. Le détail électrique garde sa consommation et ses courbes.
- Les trois pages de couleurs ont été approuvées. Le graphique de RAM indique « Mémoire utilisée », la barre « Mémoire actuelle ». Stockage conserve les seuils de 85 et 95 % sans ajouter de légende sous les volumes. Le pied commun garde l’heure de relevé et les états utiles sans répéter la date du jour.
- Tautulli répartit les mois en deux rectangles de cases carrées. Les emplacements hors période sont neutres. Les dates, les comptes connus au survol et la légende restent disponibles.
- Quatre volumes originaux sont préparés hors ligne dans Blender et intégrés à l’image. Le livre relié est destiné à la rubrique Livres de BookOrbit. Radarr, Sonarr, Deemix et les lectures Plex illustrées réutilisent respectivement le Blu-ray, le coffret DVD et le CD. Le décor Plex occupe toute la fenêtre. La lecture en cours conserve son fond durant le décodage et le fondu du suivant, tant que les données restent autorisées. La navigation dispose d’un espace stable quand le nombre de lectures change. Les exemples de `#plex` exigent la simulation gérée, le lien fictif et les trois images contrôlées. Une erreur laisse les sessions anonymes. Le relevé suivant peut reprendre la vérification.
- Pour Seedbox, distinguer les envois à débit positif des torrents en partage selon les [états du service](https://github.com/qbittorrent/qBittorrent/wiki/WebUI-API-%28qBittorrent-5.0%29). La [mesure du disque](https://github.com/qbittorrent/qBittorrent/blob/master/src/webui/api/synccontroller.cpp#L453) suppose un inventaire complet et des destinations d’écriture et de sauvegarde identiques au dossier par défaut. Ne conserver ni ces chemins ni les transferts individuels. Le repli sans espace connu garde les totaux autorisés.
- Les retraits suivent l’[inventaire des usages](docs/audit-0.3.md). Les révisions intermédiaires restent dans l’historique. Le périmètre est gelé. Une fois le dernier lot visuel accepté et les contrôles de livraison réussis, préserver la version et l’empreinte de retour, publier la stable puis utiliser `ghcr.io/mcflykid/next-portail:latest` pour l’installation cible. La pile de démonstration, son environnement de compilation et son tunnel restent séparés et disponibles.

## 2026-12-30 · Sources BookOrbit et vérifications de migration

- D51 distingue les noms des bibliothèques sources des rubriques d’affichage. La déclaration d’origine conserve son sens exact. Une autre clé autorise explicitement le libellé complet de la BD ou le pluriel de Manga. En cas de doublon ou de renommage, ne pas déduire une autre correspondance. Garder la vérification des supports audio avant toute lecture de page.
- Inclure le nom source exact dans la vérification des données réutilisables et dans le calcul du signal opaque de changement de fiche. Seuls les libellés de rubrique apparaissent dans le résultat public. Une correction de nom seule suffit à retirer l’ancienne galerie, même si le service ne répond plus au moment de la reprise.
- Vérifier le périmètre au moment du précontrôle et le comparer de nouveau avant migration. Conserver le bilan d’exploitation et les preuves de restauration dans un emplacement privé. Les exemples de configuration utilisent exclusivement des numéros fictifs.

## 2026-12-31 · Mesure des fermetures avec dismiss/4

- Remplacer `dismiss/3` pour les nouvelles mesures. Un instant de mesure est une valeur distincte et croissante de la chronologie du document pendant un effet actif. Seul l’instant initial peut être observé dès la pose de la classe. Les suivants sont lus dans `requestAnimationFrame`. Ces observations ne comptent pas les images physiques de l’écran.
- Lire la transformation calculée avant la largeur pour éviter de relever deux fois l’ancienne géométrie sous WebKit. Refuser les largeurs nulles, négatives ou non finies. Maintenir les trois instants, la croissance avant et pendant le geste, le retour décroissant et le rétablissement du focus.
- Transmettre une seule fois la visée depuis la page principale. Le second geste peut partir avant que le pilote confirme le premier. Les deux commandes doivent aboutir. Garder la cible réelle, le clic tactile effectivement reçu et les durées de 240 ms et 200 ms. Aucun nouvel essai automatique.

## 2026-12-31 · Réutilisation du calque et vérification de son échelle

- Limiter `will-change: transform, opacity` à `dialog.moving`. Le navigateur peut réutiliser le contenu pendant les changements d’échelle. Conserver intégralement le flou, les styles au repos, les courbes et les durées.
- Lorsque WebKit fige simultanément la largeur et la variable d’arrivée, relever la matrice calculée aux deux instants. Accepter uniquement une croissance stricte de l’échelle uniforme du trajet entre 0,16 et 1. Une translation, une rotation, une matrice invalide ou un simple changement de date ne prouvent aucun agrandissement. Garder la cible d’origine et la limite stricte de 240 ms.
- Accorder au seul travail macOS `animations` un plafond de 30 minutes. Le [contrôle 52903936366](https://github.com/mcflykid/next-portail/actions/runs/52903936366) a consommé environ 348 secondes jusqu’à la fin des fermetures sur le fond. La suite locale a encore pris environ 800 secondes. La projection de 19 min 08 s dépasse les 18 minutes initiales. Elle atteint 25 min 48 s si la suite prend une fois et demie le temps local. Les deux moteurs, les 19 appels, leurs délais individuels, le banc standard et les dépendances avant distribution restent identiques. Aucun réessai automatique.

## 2026-12-31 · Transmission des gestes de fermeture dans Chromium

- Pour les deux séries de `tests/moving-close.cjs`, conserver `tap` de Playwright et employer la file de gestes de Chromium via `SyntheticPointerActions`. La transmission attend toujours la ou les deux images distinctes exigées. Aucun événement DOM injecté, nouvelle tentative, horodatage fourni ou changement des limites. Conserver WebKit et les autres parcours inchangés.
- Playwright 1.65.1 construit une seule liste de fonctions Chromium. La reprendre intégralement dans un seul argument avec la fonction supplémentaire. À toute mise à jour de Playwright, comparer les options lancées aux valeurs par défaut, y compris dans le mode de capture antérieur. Aucune autre option du navigateur ne doit être retirée.
- Refuser un parcours tactile Chromium si les deux contacts ne sont pas distincts ou si leur début, leur fin et leur clic ne sont pas tous fiables et destinés à la bonne commande. Refuser toute annulation et tout événement supplémentaire.

## 2026-12-31 · Retour animé depuis la position visible

- Copier la transformation et l’opacité calculées avant l’annulation de l’aller. Animer directement les deux valeurs jusqu’à la tuile. En partant du repos, conserver l’échelle et l’opacité initiales de 1. Conserver la courbe, les 200 ms du retour et la préférence de réduction des animations.
- La mesure `dismiss/5` conserve les gestes, les seuils et les trois instants au départ. Enregistrer aussi la transformation, l’opacité et la largeur hors transformation à chaque image du retour. Comparer les résultats uniquement avec le même protocole.
- Si WebKit renvoie exactement le même rectangle du début à la fin, exiger au moins trois horodatages croissants, une largeur de référence constante et une matrice uniforme valide à chaque instant. Rapprocher sa première largeur du rectangle à un pixel près pour l’arrondi de `offsetWidth`. Exiger une diminution de plus d’un pixel et un fondu mesuré, sans rebond. Le temps écoulé et les seules poses demandées ne prouvent aucun mouvement.
- Conserver le refus du contact tardif Chromium sur BookOrbit. Les traces locales ne permettent pas d’attribuer son retard à un composant du portail.

## 2026-12-31 · Réponse de la station et ouverture de Plex

- Pour la requête HTTP scindée du banc de provenance, lire jusqu’à la fermeture annoncée par la station. Contrôler le statut, la longueur annoncée et le contenu exact de la session fictive. Conserver les délais et l’échec sur toute erreur de lecture ou d’écriture.
- Plex demande sa fiche dès le clic. Quand le calcul initial du cadre dépasse 25 ms, réutiliser le rendez-vous des galeries à la fin de l’ouverture avant la construction du lecteur, de la jaquette et du fond. Les contrôles de validité de la demande et de la sélection précèdent toujours l’affichage. La durée du mouvement, les dimensions et la transition entre lectures sont inchangées.
- Sur le fond, maintenir `tap` avec le transport standard. Le parcours à la croix mesure le début du contact. Celui du fond exige le clic final, qui peut arriver bien après ce premier contact. Le protocole `dismiss/6` conserve les garde-fous du précédent et relève le signal de départ et les contacts tactiles de Chromium. Exiger les deux gestes complets et distincts, sur la tuile puis sur le fond, sans substitution ni relance. La fermeture rapide exige toujours le clic direct en mouvement avant 240 ms.

## 2026-12-31 · Distinguer le mouvement, la transmission et le repos

- Pour la croix, le fond et Échap pendant le mouvement, séparer la mesure à vitesse réelle et la preuve fonctionnelle sur un second contexte isolé avec les mêmes données. À la visée de la croix ou après trois poses pour le fond et Échap, seule la preuve fonctionnelle fait jouer la suite de l’ouverture à mi-vitesse. Les positions viennent toujours du navigateur. Les deux essais exigent une action fiable pendant le mouvement avant 240 ms réelles. La seconde preuve impose également une [horloge de l’effet](https://developer.mozilla.org/en-US/docs/Web/API/Animation/currentTime) avant 240 ms. Aucune avance forcée, aucune pause, aucun changement de l’animation livrée.
- Conserver toute réception tardive comme un refus dans la mesure initiale. Uniquement en cas de retard de transmission documenté en Chromium tactile, demander une seconde observation réelle, unique et distincte, sur la même révision. Elle doit satisfaire tous les critères et les deux verdicts restent visibles. Ne pas confirmer si le rendu s’interrompt, si la commande part tard, si le contact est déjà arrivé avant la limite ou si une autre exigence échoue.
- Pour chaque appui immobile, vérifier le retrait de l’effet et trois poses stables de la croix avant de prendre le point de référence. La ressource reste retenue jusqu’à l’appui. Conserver les fenêtres de mesure de 120 et 200 ms, les événements fiables et les coordonnées fractionnaires en pixels CSS pendant toute la durée de l’appui. Refuser tout écart supérieur à 1 px, même transitoire.

- Lors d’un échec navigateur, poursuivre les groupes indépendants. Interdire un parcours dont la génération ou la projection a échoué. Garder le premier code non nul comme résultat final, bloquer la construction et conserver les diagnostics filtrés dans le journal de la recette avant le nettoyage. Les contrôles et les règles de publication restent obligatoires.
