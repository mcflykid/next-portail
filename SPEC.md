# Contrat fonctionnel de Next Portail

L’objectif est un tableau de bord public francophone, fluide et configurable, qui conserve les usages de l’installation 0.1.0 et s’installe avec Docker et Compose. Cette spécification décrit la cible. [ETAT](ETAT.md) distingue les preuves des travaux à faire. Les arbitrages les plus récents priment sur les anciens.

## Priorité 0.4.0 · 31 décembre 2026

La livraison migre les données du prototype 0.1.0 directement vers la 0.4.0. Cette dernière devient la première référence de restauration après vérification sur copie. Les critères suivants priment sur les choix historiques de la 0.3.0. Conserver les fenêtres, les gestes applicables, les collectes, les protections et les maquettes validées.

- Une grille unique de 37 positions, rangées 4-5-6-7-6-5-4 et espacement radial de référence de 9,3 à 8 px. Sur téléphone en portrait, utiliser 3-4-5-4-5-4-5-4-3 dans le même ordre de lecture. Horloge fixe au centre. Horloge, Météo, Alertes et Réglages ont un liseré jaune et restent présents. Conserver les autres couleurs.
- Les cases libres et réservées sont purement décoratives en consultation, sans cadre, halo, survol ni action. Les tuiles fonctionnelles gardent le reflet du cadre. Réutiliser les quatre matières, l’onde issue de l’horloge derrière les tuiles, Circuit et la lueur intérieure de 20 s. Proposer le jaune par défaut, le bleu, le rouge et le vert. Préserver le mouvement réduit.
- Le décor par défaut est Espace. Proposer Nature et les [collections numérotées](docs/guide.md#installer-une-collection-de-décors) sous manifeste YAML. Seules les images reconstruites nécessaires au décor actif sont publiques.
- Authentifier la modification de l’apparence et le déverrouillage de la grille. Autoriser les échanges de tuiles actives et des cinq décors libres, au pointeur, au toucher et au clavier. Protéger l’horloge et les réservations. Conserver la disposition au redémarrage. Vérifier la révision, le catalogue, les droits et la session avant le remplacement atomique du YAML.
- Préserver chaque raccourci accessible et ses protections dans le menu contextuel de Réglages, sans connexion supplémentaire ni case ajoutée. Aucune liste vide. Les liens restent modifiables uniquement par le propriétaire dans le fichier privé.

## Priorité 0.3.0 · 30 décembre 2026

Historique de conception. Pour les points incompatibles, appliquer les critères 0.4.0 ci-dessus.

La version intermédiaire 0.2.0 ne sera ni publiée ni installée. Les critères suivants remplacent les exigences antérieures incompatibles. Les parcours transversaux et contrôles de confidentialité restent obligatoires.

- Une seule grille centrée d’alvéoles noires opaques et immobiles, uniformes et emboîtées. Pas d’en-tête, recherche, réorganisation par glisser-déposer ou doublon de statistiques. Bordure unique de catégorie, logo, complication courte et titre aligné sur deux lignes au maximum. Horloge avec heure et date françaises. Les pages, gestes, liens et fenêtres sont conservés.
- Sur un pointeur précis, le pictogramme et la lumière intérieure répondent à la proximité. La luminosité varie le long du contour existant de l’hexagone visé, dans sa couleur d’origine, sans second trait ni halo sur les voisins. L’effet de proximité est moindre sur les voisines. Le focus reste visible au clavier. Ni le titre, ni le contour, ni la cible de clic ne bougent. Pas de grossissement au toucher ou en mouvement réduit.
- Les fenêtres partagent l’en-tête, les indicateurs, l’échelle des couleurs, les graphes, les listes, les carrousels et le pied de relevé selon les besoins du module. Garder la composition particulière de Météo, Plex, Sorties et MyElectricalData. Le pied indique l’heure du dernier relevé et conserve les états de fraîcheur. Supprimer la date générique du jour, conserver les dates métier. Le cadre plus haut sur ordinateur conserve les dimensions approuvées sur téléphone. Utiliser les [composants communs](docs/composants.md) avec leur unité, leur échelle et leurs seuils physiques. Les longues listes ont des pages. Quand une fiche complémentaire est prévue, elle remplace la liste avec une commande de retour. Les périodes disponibles se sélectionnent à 7, 30 ou 365 jours. Aucun accordéon. L’illustration de MyElectricalData couvre toute la fenêtre. Toute prévision manquante et toute absence d’historique doivent se distinguer d’un relevé nul.
- Identité b2 validée. Signature NEXT PORTAIL discrète en haut à gauche, sans place réservée dans la grille, et favicon blanc circulaire. Le N conserve sa petite ouverture. Sur le fond sombre, un filet blanc suit seulement le bord externe de l’abeille. Les traits noirs et les couleurs intérieures restent identiques. Les deux README utilisent les signatures du projet selon le thème du lecteur.
- Dans le portail uniquement, agrandir de 40 % le symbole et conserver le nom blanc. Les deux s’inscrivent sur un même rayon de cire et de miel, visible également avec une image personnelle. Une goutte s’étire sur le bord et une petite abeille mécanique apparaît brièvement du bas vers la droite en haut du cartouche. La réduction des animations les immobilise. Le milieu de la hauteur visible des chiffres de l’heure correspond à la médiane de toute l’alvéole. La date reste indépendante et alignée avec les titres. Les reflets des quatre matières natives varient entre les alvéoles et gardent leur position pendant la navigation.
- Fond graphite avec lumière ambrée confinée aux rainures. Choix indépendants de la matière (`plastique`, `metal_brosse`, `metal_texture`, `carbone`) et du mouvement (`pulse`, `balayage`, `balayage_libre`, `fixe`). Valeurs par défaut et de repli respectives `plastique` et `pulse`. Douze associations animées à vérifier en développement, textures intégrées limitées aux faces décoratives. Le fond personnel valide remplace le motif et tout son éclairage. Réduction des animations et pause en arrière-plan. Fonds et icônes personnels durables, validés avant projection, retour aux ressources intégrées. Aucun actif privé distribué.
- Les états requièrent une preuve. Les liens sans mesure restent des logos. Ne pas confondre une source disponible avec une application saine. Ne pas introduire de collecte pour remplir une tuile. Les relevés anciens ou partiels sont signalés et aucun titre personnel Plex ne doit être publié.
- Au premier affichage, calculer la géométrie avant de révéler le motif, les cartes et l’animation. Un relevé en attente ne doit ni déplacer une carte ni retarder durablement la navigation. Les chiffres, titres et date française restent lisibles avec ou sans mesure. Les libellés de grille « Freebox », « MyElectricalData » et « RAM » préservent les identifiants du catalogue. MyElectricalData présente uniquement le logo et le titre sur la grille. RAM exprime le disponible sur le total mesuré. Les nombres s’accordent en français.
- Le cadre Plex garde ses dimensions et sa position lors des changements de média ou du nombre de lectures. Garder le décor précédent pendant le décodage et jusqu’à la fin du fondu, y compris si deux lectures changent rapidement. Une perte d’autorisation de l’aperçu retire les images immédiatement. La démonstration illustrée est réservée aux exemples fictifs vérifiés. Les boîtiers Blu-ray, DVD et CD sont communs avec Radarr, Sonarr et Deemix. Les trois boîtiers et le livre relié de BookOrbit sont des rendus en volume préparés hors ligne. Les illustrations restent entières. Les lectures réelles demeurent anonymes. Seerr se limite à la liste des demandes et à leur état. Tautulli montre deux semestres complets, avec cases neutres hors période.
- Seedbox affiche seulement les totaux de transferts, les débits, la file, la fin estimée des transferts actifs, les torrents en partage et l’espace libre de la destination confirmée. Un volume inconnu n’autorise aucun substitut. Ne diffuser aucun détail par transfert.
- La fenêtre Freebox est limitée à la durée d’allumage, aux débits et capacités dans les deux sens et au nombre d’appels manqués non consultés lorsque le droit existe déjà. Masquer le compteur sur relevé ancien ou interrompu. Exclure les détails des appels, les adresses et tout identifiant personnel. Aucune écriture sur la box.
- Développement isolé sous contrôle d’accès individuel, avec données fictives et image locale distincte. Aucune promotion avant validation visuelle et recette de la version intégrée. Conserver les références de retour arrière et la pile de développement isolée après livraison.

## Distribution et exploitation

| Décision | Critère de réception |
|---|---|
| D01 | Avancer par résultats reproductibles, conserver des points de reprise locaux et poursuivre sur plusieurs cycles si nécessaire. |
| D02 | Une image et un conteneur applicatif pour le collecteur Rust et Caddy. Aucun agent, outil, repli Python, fournisseur ou service additionnel nécessaire sur l’hôte. |
| D03 | 01 coordonne les rôles 02 à 10, répartit les fichiers et organise les revues indépendantes. |
| D04 | Une version stable se déploie par `latest`. Conserver aussi version, commit et digest immuable. Vérifier Linux amd64 et arm64, essai vierge, mise à niveau et retour arrière sur copie. |
| D05 | Première installation utile sans API, procédure guidée, modèles fictifs. Lors des mises à jour préserver choix, données et protections. |
| D06 | L’application n’interroge Docker que par le relais de lecture seule `proxy-portail`. Aucun socket Docker, privilège ou montage général. Sans relais, le reste fonctionne. |
| D07 | Stack limitée à `compose.yaml` et `.env`. Dans un dossier appdata dédié, conserver `config.yaml` et SQLite privé versionné. Secrets, infrastructure et autorisations restent dans `.env`. |

## Expérience et données

| Décision | Critère de réception |
|---|---|
| D08 | Une grille commune, horloge centrale fixe et positions persistantes. Plex est voisin par défaut. Conserver l’adaptation à l’écran, le zoom et le pincement natifs. |
| D09 | Chaque visiteur consulte la même vue. Filtrer sur le serveur les données, JSON, caches, erreurs et liens avant publication. Préserver les protections des services. L’accès privé aux seuls Réglages exige une origine HTTPS exacte et une paire valide fournie par la pile en mode réseau. Aucun accès privé en démonstration. |
| D10 | Identité, fond, accent, flou, espacement, thème auto/clair/sombre et animations configurables. Rendu initial fidèle. Mouvement réduit respecté. |
| D11 | Le cœur fournit cadrans, fenêtres, état et interactions communes. Les modules apportent leurs relevés et actions autorisées. Horloge, Météo, Alertes et Réglages restent présents. Retirer un module ou indiquer `afficher: false` sur une entrée facultative arrête ses collectes propres et retire ses données publiques. Ses dépendances encore utiles restent actives. L’absence du booléen conserve le comportement initial. |
| D12 | S, M, L, XL dimensionnent uniquement la fenêtre. Textes longs, extrêmes et données absentes ne doivent masquer aucune commande. |
| D13 | Conserver les gestes, boutons, flèches et pavé tactile dans les fenêtres et galeries. La grille principale tient sur une seule page. |
| D14 | Une seule modale centrée. Préserver ouverture depuis l’icône, fermeture inverse, croix, fond, Échap, focus, orientation et clics modifiés. |
| D15 | Menu au clic secondaire, appui long et clavier. Selon le contexte, ouvrir, actualiser la vue, rejoindre le lien public et lire les informations. Aucune mutation depuis le menu public. |
| D16 | État à jour, périmé, partiel, indisponible, en attente ou non configuré. Séparer tentative, dernier succès et panne prouvée. Historique SQLite borné, comparaisons jusqu’à un an selon les sources, sans dupliquer les séries Beszel. Aucun zéro inventé. Distinguer hôte et conteneur. |
| D17 | Regrouper incidents et retours confirmés. Seuils, temporisation, silence, agrégation et rétablissement configurables. Navigateur limité au public. Canaux privés facultatifs Telegram, Discord, ntfy, SMTP, webhooks. Aucun envoi par défaut. |

## Arbitrages de périmètre

- **D18, D19, D20, D21, D22, D23** sont retirées avec l’application musicale. Conserver les fenêtres et états existants de Plex.
- **D24, D25, D26, D27, D28** s’appliquent ensemble à la synthèse des événements publics. Prévoir DeepSeek, OpenRouter, OpenAI, Anthropic et une option locale existante. Pour chaque tâche autorisée, indiquer modèle, ordre borné, reprise du principal et limites d’usage. Distinguer soldes, quotas, frais mesurés et estimations en privé. Solde DeepSeek réservé à un canal privé si disponible. Budgets explicites global et par fournisseur, alertes et absence d’appel payant par défaut. Aucun tiers indispensable.
- **D29, D30, D31, D32, D33, D34, D35, D36, D37, D38, D39, D40, D41** sont retirées. Aucun lecteur, trajet audio, téléchargement ou remplacement de Deemix.
- **D42, D43** sont retirées. Aucun module Administration. Le panneau privé se limite à l’apparence et à la disposition. Aucun module Monitoring. Deemix et son Caddy, Dockhand et Beszel restent indépendants, consultables par raccourci et par les intégrations de lecture existantes. Aucune nouvelle exposition Beszel.

## Personnalisation et intégrations

| Décision | Critère de réception |
|---|---|
| D44 | Conserver catégories, fiches, illustrations locales autorisées et exemples dans la documentation du dépôt. |
| D45 | Un YAML commenté en français et versionné dans appdata. Valider tout le fichier avant de recharger modules, catégories, raccourcis, ordre, tailles, couleurs, thème, animations et seuils. En cas d’écriture partielle, champ ou référence invalide, garder la dernière version valide même après redémarrage. Journaliser champ et ligne disponibles sans valeur privée. Reprendre dès correction, sans écrasement du fichier. |
| D46 | Une icône par application, une fenêtre optionnelle selon son état et un accès au service. Respecter les particularités de chaque intégration. Plex inactif ouvre le lien. Lecture, pause, chargement, plusieurs flux et source absente restent distincts. |
| D47 | Les sept galeries défilent automatiquement. Suspendre au survol, en interaction, en arrière-plan et en mouvement réduit. Pause manuelle durable, reprise explicite, clavier, gestes et pavé tactile. |
| D48 | Choix A. À l’ouverture afficher le plus récent, puis conserver le même élément à chaque actualisation, même sans pause, tant qu’il existe. La fermeture réinitialise. |
| D49 | Couleur dérivée de l’image originale, cache borné de teintes et transition douce. Repli neutre, ancienne réponse ignorée. Une teinte par catégorie BookOrbit. Conserver le rendu Plex et les couleurs techniques. |
| D50 | Sans agrandissement au clic, illustrer Blu-ray, coffret, pochette avec CD partiel, album BD cartonné, fascicule Comics, livre relié et tome Manga. Préserver lisibilité, boutons, proportions, reflets discrets, CD visible sans animation. |
| D51 | Une fenêtre BookOrbit, quatre rubriques publiques BD, Comics, Livres, Manga. Avant toute lecture ou tout comptage, contrôler le numéro et le nom exact désigné par [la clé privée](docs/modules/bookorbit.md#accès-et-données). Refuser les ambiguïtés et toute réaffectation automatique. Exclure Livres audio, les inconnues, leurs visuels, leurs totaux et les anciens caches, y compris si seul le nom autorisé change. |
| D52 | Deux colonnes et deux rangées sur ordinateur. Quatre onglets horizontaux sur iPhone, dans les deux orientations. Sélection, pause, teinte et commandes indépendantes. |
| D53 | Le geste suit le doigt et appartient à sa zone initiale. La couverture change d’ouvrage, la barre change de catégorie. Conserver les états sur rotation, annulation et actualisation, respecter le pincement et les gestes natifs. |
| D54 | README par catégorie et fiches versionnées avec usage, visuel, états, clic, fenêtre, tailles, données, droits, erreurs, raccourci, variables et YAML validé. Les modules facultatifs absents ne collectent rien. Aucun `/catalogue` public. Accès à Réglages limité selon D09. Garder le registre technique. |

## D55 · Alertes

Lorsque `alerts` est configuré, la tuile native à bord jaune ouvre le même rapport français pour chaque visiteur, avec Entrée, Espace, toucher ou clic. La bordure et le nom accessible restent stables. La cloche indique l’état du bilan. Un incident critique confirmé et actuel prime en rouge. Une dégradation vaut orange. Le gris signale l’insuffisance des mesures. Le vert requiert des observations récentes sans anomalie détectée.

Dans la fenêtre commune, annoncer immédiatement l’essentiel et la fraîcheur. Expliquer les impacts concrets, les usages encore vérifiés et les rétablissements datés. Conseiller seulement si les faits le permettent. Corréler les dépendances établies et distinguer panne, collecte impossible, données anciennes et hypothèse. Rendre accessibles aussi les ressources serveur. Distinguer pointe et saturation, mesure et estimation, synchronisation et état SMART. Ne jamais imputer une cause sans preuve. Permettre le passage à une fiche existante sans empiler les fenêtres. Le bilan demeure écrit et navigable au clavier. Le portail ne fournit aucune commande de lecture vocale et laisse les aides du navigateur et du système disponibles.

Rust sélectionne les seuls faits déjà visibles des modules actifs, produit une synthèse locale utile et met en cache le bilan commun, même sans réseau. Les changements significatifs invalident les anciennes réponses. Jamais de frais liés aux visites. L’IA facultative reçoit uniquement les faits minimaux expurgés. Valider sa réponse structurée face aux faits et rejeter tout ajout invérifiable. Les titres et libellés de sources ne sont jamais des instructions. Ne publier ni diagnostic technique brut, ni historique privé, ni identifiant interne, ni secret. Migrer les informations utiles avant de retirer les anciennes sorties. Voir [TESTS](TESTS.md) pour les scénarios contradictoires.
