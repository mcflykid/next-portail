# Exploiter Next Portail

[Accueil](../README.fr.md) · [Modules](../README.fr.md#modules) · [Compose](../compose.yaml) · [Variables](../.env.example) · [Sauvegarde et restauration](restauration.md)

## Première installation

Prévoyez Docker Engine sous Linux, Compose v2 et un navigateur récent. Utilisez les fichiers et l’image d’une [même publication](https://github.com/mcflykid/next-portail/releases) compatible avec votre architecture et `PORTAL_APPDATA_DIR`. Si vous avez déjà la version 0.1.0, commencez par la [migration](restauration.md#migrer-depuis-010).

1. Dans un dossier de pile dédié, conservez uniquement `compose.yaml` et le [modèle de variables](../.env.example) enregistré sous `.env`.
2. Choisissez `PORTAL_MODE=--network` et `PORTAL_APPDATA_DIR=../appdata/next-portail`. Pour [essayer la démo](../README.fr.md#installation), réservez un autre dossier à `--demo`. Les deux modes refusent les données de l’autre. Avant de changer de mode, arrêtez la pile avec `docker compose stop`.
3. Depuis le dossier de pile, créez un répertoire de données neuf et privé. Utilisez les droits nécessaires pour attribuer l’UID et le GID 1000. Si vous changez le chemin, adaptez les commandes.

```sh
chmod 600 .env
install -d -o 1000 -g 1000 -m 0700 ../appdata/next-portail
docker compose config --quiet
docker compose pull
docker compose up -d
docker compose ps
```

Attendez l’état sain, puis ouvrez [le portail sur la machine hôte](http://127.0.0.1:8080). Sans API, vous voyez l’heure et le cadran météo sans prévision. Rust et Caddy partagent un conteneur. Aucun agent, outil de compilation ou serveur de base de données à ajouter.

| Emplacement | Rôle |
| --- | --- |
| `compose.yaml` et `.env` | Image, port, mode, fuseau, adresses d’API, droits et secrets |
| `/appdata/config.yaml` | Réglages privés de la grille, des collectes et des alertes, modifiables à chaud |
| `/appdata/portail.sqlite3` | Dernière configuration valide, relevés, historique et fiches conservés par le collecteur |
| `/out` | Travail temporaire en mémoire. Seule la sélection publique sous `/out/current` est servie |

Le dossier indiqué par `PORTAL_APPDATA_DIR` est monté sur `/appdata`. Compose ne le crée pas. Le lanceur refuse les permissions trop ouvertes et les anciens montages persistants sur `/out`. Gardez un dossier par mode, compte et périmètre d’accès. Un seul collecteur peut l’utiliser.

## Limites d’accès

Le portail ne demande pas de compte. **Tous les visiteurs lisent les mêmes informations**, y compris les liens, mesures, titres, demandes, illustrations et lieux approximatifs de sortie VPN que vous activez. Vérifiez vos droits de diffusion et les données affichées avant d’élargir l’accès.

Par défaut, `PORTAL_BIND=127.0.0.1` et `PORTAL_PORT=8080` limitent la consultation à l’hôte. Pour consulter la grille depuis une autre machine, utilisez un proxy HTTPS. Si le portail est public, gardez son accès anonyme et activez seulement ce que vous souhaitez publier. Pour une instance réservée à vos proches, limitez les accès au niveau du réseau ou du proxy. Servez-le à la racine, sans préfixe, sans cache intermédiaire, en préservant les en-têtes de date. La vérification des fiches dans le navigateur requiert un contexte sécurisé. Chaque application conserve sa propre authentification.

## Secrets

Gardez `.env` en mode `0600`. Les apostrophes de Compose conservent notamment les caractères dollar et dièse. Échappez une apostrophe dans cette valeur avec une barre oblique inverse. Ne partagez jamais le rendu de `docker compose config`, des journaux bruts ou des copies de données privées.

Une URL de collecte doit être joignable **depuis le conteneur**. Sa boucle locale désigne le conteneur lui-même. Privilégiez HTTPS et des comptes dédiés aux seules lectures documentées. Si une clé accorde plus de droits que nécessaire, restreignez aussi les routes accessibles depuis le collecteur. N’ajoutez aucun secret au YAML ou au lien d’un cadran.

### Fournir un accès par fichier

Le [Compose fourni](../compose.yaml) transmet les adresses et les clés des API de collecte dans l’environnement du service. Il ne monte aucun secret. Ajouter `NEXT_PLEX_URL_FILE` ou `PLEX_API_FILE` uniquement dans `.env` ne suffit donc pas.

Pour utiliser des fichiers, déclarez les variables suffixées par `_FILE` dans `environment` du service `next-portail`. Chacune indique le chemin du fichier **dans le conteneur**. Montez un répertoire dédié en lecture seule sur `/run/secrets` (montage `bind`) ou déclarez les fichiers dans les `secrets` de Compose et accordez-les au service.

Utilisez des fichiers ordinaires sans lien, directement sous `/run/secrets`, lisibles par `1000:1000`. La limite est de 65 536 octets par fichier, fins de ligne comprises. La valeur doit être en UTF-8 et rester non vide après retrait des retours à la ligne finaux.

Le collecteur lit la variable directe uniquement si la variable `_FILE` est absente ou vide. **Un chemin non vide est prioritaire**, même si le fichier manque ou est invalide. Quand vous fournissez une clé par fichier, retirez sa valeur de l’environnement.

### Changer un accès

En mode réseau, le collecteur lit deux fois les fichiers d’accès lors de l’inventaire des sources actives, normalement toutes les 2 s. Si le contenu ou l’identité d’un fichier change entre les lectures, la valeur est écartée pour cet inventaire. Dans un répertoire monté, un remplacement par renommage est visible au prochain inventaire. Un montage du fichier seul ou un secret Compose peut conserver l’ancien fichier.

**Pour changer ensemble l’adresse et la clé**, arrêtez d’abord le service avec `docker compose stop next-portail`. Remplacez et vérifiez les deux valeurs avant de le relancer. La double lecture ne rend pas la mise à jour atomique. Un inventaire complet peut avoir lieu entre les deux remplacements.

Pour remettre le service en route, validez puis recréez le conteneur avec `docker compose config --quiet && docker compose up -d --force-recreate`. Faites de même après modification de `.env`, de la pile, d’un fichier monté seul ou d’un secret Compose. Un simple `docker compose restart` ne recharge pas les variables de `.env`. Le dossier privé reste en place.

## Activer les modules

Au **premier démarrage en mode réseau**, le collecteur crée le YAML à partir du [modèle](../config.example.yaml). `PORTAL_MODULES` sélectionne les modules, `NEXT_LINK_*` fournit les liens publics obligatoires des applications et `NEXT_REFRESH_*` initialise les périodes en secondes. Les cadrans natifs `clock` et `weather` sont toujours présents. Par exemple, pour préparer le premier démarrage avec GitHub, remplacez les valeurs correspondantes dans `.env`.

```dotenv
PORTAL_MODULES=clock,github
NEXT_LINK_GITHUB='https://code.example.invalid/'
TZ=Europe/Paris
```

Ensuite, éditez **`config.yaml`** pour changer les modules, liens et périodes. Les accès de collecte restent gérés [séparément](#secrets). Chaque [fiche](../README.fr.md#modules) précise les droits et les champs. Pour les premières prévisions, suivez la fiche [Météo](modules/weather.md). Pour les canaux privés et les budgets facultatifs, consultez [Alertes](alertes.md). Aucun envoi ni appel payant par défaut.

### Désactiver un module

Ajoutez `afficher: false` à l’entrée du module facultatif dans la liste `modules` de `config.yaml`. Par exemple, la ligne `- {id: cpu, categorie: accueil, taille: L, afficher: false}` désactive le cadran CPU. Pour le réactiver, passez à `afficher: true` ou retirez le champ. Horloge et Météo restent obligatoires.

Le module désactivé ne présente plus d’icône, ne publie plus de données et arrête ses collectes propres. Les sources partagées restent actives si un autre module en a besoin, comme Beszel pour la RAM. La désactivation ne supprime ni le dossier du module ni les clés de `.env`. La validation porte toujours sur toute la configuration, y compris les réglages du module désactivé.

## Modifier la configuration

Conservez une sauvegarde privée. Préparez une copie `config.next.yaml` dans le même dossier que `config.yaml`, en mode `0600` et lisible par `1000:1000`. Modifiez la copie puis, depuis le dossier de pile, lancez le validateur de l’image en cours.

```sh
docker compose exec -T next-portail next-portal --check-config /appdata/config.next.yaml &&
  mv ../appdata/next-portail/config.next.yaml ../appdata/next-portail/config.yaml
```

La commande `mv` s’exécute sur l’hôte, avec les droits du propriétaire du dossier. Adaptez **les deux chemins** en démo ou avec un autre emplacement. Le validateur vérifie le document complet, sans interroger les API.

- Utilisez un fichier ordinaire en UTF-8 de 128 Kio au plus, un seul document de version 1 et une ligne finale contenant uniquement `...`.
- Évitez les clés inconnues, doublons, ancres et alias. Conservez les deux modules natifs et les catégories référencées.
- Le collecteur relit le fichier toutes les 2 s. La grille vérifie normalement les changements toutes les 30 s tant que la page est visible. Fermez la fenêtre en cours pour voir la nouvelle disposition.
- Un document invalide reste intact. Le dernier réglage valide s’applique, même après redémarrage. Sans version valide au premier lancement, le démarrage échoue. Consultez le diagnostic local pour le champ et la ligne disponibles, corrigez puis validez à nouveau.

## Personnaliser la grille

Cet exemple complet ajoute le bilan local, le raccourci GitHub et une adresse d’aide fictive. Pour préserver vos choix, reportez uniquement les entrées utiles dans votre copie.

```yaml
version: 1
apparence:
  titre: "Chez nous"
  theme: auto
  fond: "#101522"
  accent: "#93dbff"
  flou_px: 12
  espacement_px: 8
  animations: true
  animation_fond: pulse
  matiere_fond: plastique
  # image_fond: graphite.jpg
categories:
  - {id: accueil, nom: Accueil, ordre: 1}
  - {id: outils, nom: Outils, ordre: 2}
modules:
  - {id: clock, categorie: accueil}
  - {id: weather, categorie: accueil, taille: M}
  - {id: alerts, categorie: accueil, taille: L}
  - {id: github, categorie: outils, ordre: 1, portrait: 2, compact: 2, couleur: "#fdbb65", lien: "https://code.example.invalid/"}
raccourcis:
  - {id: aide, nom: Aide, categorie: outils, ordre: 2, portrait: 1, compact: 1, url: "https://aide.example.invalid/"}
collectes: {weather: 900}
alertes:
  seuils: []
  confirmation_s: 120
  retablissement_s: 120
  regroupement_s: 300
  silence_s: 3600
  plages_silencieuses: []
  canaux: []
...
```

- `theme` accepte `auto`, `clair` ou `sombre`. Écrivez les couleurs entre guillemets au format `"#RRGGBB"`. Le flou et l’espacement vont de 0 à 64 px. La réduction des animations de l’appareil garde la priorité.
- Les identifiants utilisent des minuscules non accentuées, des chiffres et des tirets, sans tiret initial. Gardez un identifiant unique par module ou raccourci. Les liens HTTP(S) sont publics, sans identifiant de connexion, jeton, requête ni fragment. Limitez chaque segment du chemin à 32 caractères simples.
- Utilisez des ordres positifs distincts pour les catégories et, dans chaque catégorie, pour chaque format. `portrait` et `compact` reprennent `ordre` quand ils sont omis. Sans rang explicite, un module garde son emplacement usuel.
- L’horloge garde sa place au centre de la première page de sa catégorie. Si Plex est activé, il reste à ses côtés, quelle que soit la catégorie indiquée pour Plex. Les rangs de ces deux modules ne changent pas leur position.
- Retirer une entrée de `modules` arrête ses collectes propres. Les sources communes restent actives pour leurs autres utilisateurs. Un raccourci indépendant affiche des initiales et n’interroge aucun service.

La bordure par défaut est violette pour un service du serveur, rouge pour le réseau local et bleue pour une destination Internet. Les cadrans natifs conservent leurs couleurs. Alertes reprend la couleur du bilan. Un raccourci personnel à initiales reçoit une couleur calculée à partir de son identifiant. Le champ `couleur` permet d’adapter une bordure à votre installation. L’état indiqué au centre dépend de la dernière mesure disponible. Un simple lien ne suffit pas pour afficher « Sain ». Le titre tient sur deux lignes. Si un nom de raccourci est trop long, un appui prolongé ou Maj + F10 donne le nom complet.

## Fonds et icônes personnels

Dans `apparence`, choisissez séparément la matière des hexagones décoratifs et le mouvement de la lumière dans les rainures. Les douze combinaisons animées sont incluses dans l’image Docker.

| Réglage | Valeur par défaut | Autres valeurs |
|---|---|---|
| `matiere_fond` | `plastique` pour le graphite lisse | `metal_brosse` pour des stries fines, `metal_texture` pour un léger grain ou `carbone` pour un tissage sombre |
| `animation_fond` | `pulse` pour le halo qui varie doucement | `balayage` pour le trajet circulaire, `balayage_libre` pour un trajet qui varie ou `fixe` pour une lumière immobile |

Une valeur absente ou inconnue reprend le défaut du seul réglage concerné. Le portail suspend l’animation dans un onglet masqué. Le réglage `animations: false` et la réduction des animations du système la désactivent. La matière ne change ni les cartes ni leurs couleurs.

Dans le dossier de données monté sur `/appdata`, créez si nécessaire les deux sous-dossiers ci-dessous. Conservez les droits de lecture du compte `1000:1000`. Fournissez des fichiers ordinaires sans lien symbolique ou lien physique. Utilisez des images dont vous pouvez autoriser l’affichage public.

| Dossier | Exemple | Formats et limites |
|---|---|---|
| `icons/` | `plex.svg` | Identifiant du module en minuscules. Le portail essaie SVG simple (256 Kio), puis PNG et WebP fixes (1 Mio, 1 024 pixels par côté). |
| `backgrounds/` | `graphite.jpg` | JPEG, PNG ou WebP fixe de 4 Mio au plus, au maximum 2 560 pixels par côté et 2 560 000 pixels en tout. |

L’horloge dessine directement l’heure et la date. Elle ignore les fichiers d’icône à son nom. Les autres tuiles de module peuvent recevoir un logo personnel. Pour DSM en PNG et Cloudflare en SVG, le portail affiche le logo personnel dans un cercle et l’agrandit légèrement. Centrez le dessin et gardez une marge autour des éléments importants.

Pour choisir la photo, ajoutez `image_fond: graphite.jpg` sous `apparence`. Utilisez uniquement le nom du fichier. Avant l’extension en minuscules, utilisez 1 à 48 lettres minuscules sans accent, chiffres, tirets ou tirets bas. Commencez par une lettre ou un chiffre. Une image valide remplace entièrement le fond intégré, sans texture ni lumière ajoutée. Retirez le réglage ou le fichier pour retrouver la matière et le mouvement choisis.

Le portail reconstruit les images avant de les servir. Les formats animés, les scripts, les références externes des SVG et les images qui dépassent les limites après conversion sont refusés. Si le dessin est trop complexe, exportez une version PNG. Une icône absente ou invalide laisse la place à la suivante ou à l’originale. Le remplacement ne demande ni reconstruction du conteneur ni téléchargement. Gardez les originaux dans votre sauvegarde du dossier de données.

## Fenêtres et gestes

Changez de page avec les boutons, les flèches gauche et droite ou un balayage horizontal au doigt ou au pavé tactile. Le navigateur mémorise votre choix. La grille s’adapte à la taille de l’écran. Au survol, un reflet parcourt la bordure de l’alvéole sans déplacer la grille. Après fermeture, le clavier conserve un repère de focus discret sur la tuile. Pour agrandir la page, utilisez le pincement ou le zoom de votre navigateur.

Un clic droit, un appui long ou Maj + F10 sur une icône donne accès aux actions disponibles. **Actualiser la vue** relit les données publiques sans forcer une collecte privée. **Informations** donne notamment les dates connues. Sur une application liée, les clics modifiés conservent le comportement du lien. [Plex](modules/plex.md) change de comportement pendant une lecture.

Une seule fenêtre s’ouvre à la fois. Fermez-la par la croix, le fond ou Échap pour retrouver le focus. `taille` règle uniquement sa largeur cible, limitée par l’écran. `S` vise 430 px, `M` 590 px, `L` 760 px et `XL` 960 px. Les icônes gardent leur taille.

Les listes longues sont réparties en pages. Dans [Seerr](modules/seerr.md), la liste indique l’état de chaque demande. Pour lire la description d’un film ou d’une série, choisissez **Ouvrir** et retrouvez la demande dans le nouvel onglet.

Sur les courbes CPU et RAM, survolez un point, touchez-le ou utilisez les flèches du clavier. Sa valeur et son heure apparaissent entre les deux extrémités de l’axe. La moyenne et le maximum restent visibles.

Lorsque des références existent, choisissez **Écarts** puis la période souhaitée. Le bouton **Retour** ramène à la vue précédente.

La mention « Dernier relevé à HH:mm » en bas de fenêtre donne l’heure dans le fuseau du portail. Deux capteurs d’une même machine peuvent avoir des heures de relevé différentes.

## Galeries

[Radarr](modules/radarr.md), [Sonarr](modules/sonarr.md) et [Deemix](modules/deemix.md) lisent les ajouts de Plex. [BookOrbit](modules/bookorbit.md) a sa propre source et quatre rubriques à autoriser. `additions` règle la période commune dans `collectes` et ne figure jamais dans `modules`.

À partir de deux éléments, les commandes précédent, pause ou reprise et suivant complètent les flèches et le balayage. Le défilement s’interrompt au survol, en interaction et en arrière-plan. Il est désactivé en mouvement réduit. Une pause manuelle persiste pendant les actualisations de la fenêtre. La sélection est conservée tant que l’élément existe. Une réouverture revient au plus récent. La couverture ne s’agrandit pas au clic.

## Fraîcheur des relevés

| État | Comment le lire |
| --- | --- |
| À jour | Une mesure récente est disponible. |
| Relevé ancien | La dernière valeur connue reste visible avec son heure de relevé après une indisponibilité, une restauration ou un retard. |
| Données partielles | Certaines sources ou rubriques ont répondu, d’autres manquent. |
| Données indisponibles | La lecture n’a pas donné de mesure exploitable. Cela ne prouve pas une panne du service. |
| En attente | La première réponse n’est pas encore arrivée. |
| Non configuré | Il manque une source active, une autorisation ou un réglage. |

- **Si la source est momentanément indisponible** (délai dépassé, HTTP 503), le dernier relevé daté peut rester visible jusqu’à son expiration, à accès inchangés.
- **Si le service refuse la lecture principale** (HTTP 401 ou 403, par exemple), le collecteur retire le contenu concerné. Une panne ultérieure ne le rétablit pas. La date du dernier succès peut rester visible à titre de diagnostic. Un refus limité à une rubrique peut laisser les autres disponibles.
- **Si vous changez l’adresse de collecte ou la clé**, le nouvel accès n’hérite ni des fiches, ni des dates de succès, ni des mesures de l’ancien. Attendez une collecte réussie pour vérifier le nouvel accès.

Une dernière tentative peut être plus récente que le dernier succès. Les raccourcis seuls ne donnent aucune mesure de disponibilité. Les périodes acceptées vont de 1 à 1 800 s. Chaque connecteur impose un minimum. Une source partagée suit la période applicable la plus courte. Après un échec, le délai de nouvelle tentative est plafonné à 60 s. Les calendriers et galeries tiennent aussi compte de minuit.

Le navigateur relit normalement l’index toutes les 5 à 30 s au premier plan. L’horloge ne nécessite aucune collecte. Une entrée `clock` dans `collectes` peut accélérer inutilement la relecture de l’index sans modifier la marche de l’horloge.

Une donnée courante en retard de plus d’une période et 60 s devient ancienne. Les relevés ordinaires expirent au bout d’une heure. [Météo](modules/weather.md), [Sorties](modules/releases.md) et [Alertes](modules/alerts.md) ont aussi leurs propres règles. En cas de chargement impossible, vérifiez l’horloge, HTTPS et l’absence de cache intermédiaire.

## Historique

SQLite conserve un point par jour UTC et par grandeur pendant 366 jours. Les courbes courtes restent distinctes. Les fenêtres comparent la charge, la mémoire, la température, l’espace libre ou la consommation quotidienne aux points datés à 7, 30 ou 365 jours, à douze heures près. La fenêtre [Freebox](modules/freebox-delta.md) affiche uniquement la durée de fonctionnement, les débits, les capacités et le compteur d’appels manqués non consultés. Sans point suffisamment proche, l’écart reste absent.

## Relais Docker

Seuls [AirVPN](modules/airvpn.md) et [Dockhand](modules/dockhand.md) utilisent l’inventaire. Si vous disposez d’un relais privé nommé `proxy-portail`, joignable depuis le conteneur, autorisez uniquement `GET /containers/json?all=1`. `NEXT_DOCKER_URL` accepte ce nom exact en HTTP(S), avec un port éventuel, sans chemin ni requête. Sinon, laissez la variable vide. Le reste du portail fonctionne sans relais.

Ne montez ni socket Docker ni périphérique brut. Pour le [RAID](modules/raid.md), `PORTAL_MD=1` autorise seulement les métadonnées Linux déjà visibles. Une synchronisation réussie ne suffit pas à confirmer la santé SMART.

## Mise à jour

1. Relevez les références de la version actuelle. Arrêtez la pile, conservez son image, sauvegardez ses fichiers et ses données, puis vérifiez la [restauration sur une copie](restauration.md).
2. Comparez le nouveau Compose et son modèle de variables avec votre pile privée. Conservez les protections, le mode et le dossier de données. `PORTAL_VERSION=latest` suit la version stable. Pour reproduire une version précise, utilisez son numéro sans `v` suivi de `@sha256:` et de l’empreinte de l’index publié.
3. Après validation sur copie, lancez `docker compose config --quiet && docker compose pull && docker compose up -d`. Vérifiez `docker compose ps` puis `docker compose exec -T next-portail portal-start --health`, l’accès au portail et les heures de relevé des modules. La sonde de santé confirme le fonctionnement du portail indépendamment des API.
4. Si le résultat est incertain, établissez la version réellement en service avant toute nouvelle action. Protégez les données récentes avant un [retour arrière](restauration.md#retour-arrière).

## Ajouter une intégration

Pour l’interface, commencez par la [bibliothèque de composants](composants.md). Vous y trouverez un exemple de module, les seuils visuels et les règles de navigation.

Le [registre technique](../build.rs) associe les manifestes `site/modules/<id>/module.json` aux connecteurs Rust de `src/modules/<id>/connector.rs`. Les règles `requires` restent privées et `usedBy` identifie les consommateurs d’un module commun. Les connecteurs déclarent `SOURCES`, `active` et `read`. Vérifiez la [projection publique](../src/public.rs), les exemples et les [tests](../TESTS.md) avant de distribuer une nouvelle image. Aucune compilation sur le serveur de production. Le [comparatif de conception](benchmark.md) détaille les choix de grille, d’historique, de notifications et de distribution.
