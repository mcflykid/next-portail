# Exploiter Next Portail

[Accueil](../README.md) · [Modules](../README.md#modules) · [Compose](../compose.yaml) · [Variables](../.env.example) · [Sauvegarde et restauration](restauration.md)

Ce guide décrit la cible **0.5.0** en préparation. Vérifiez la version de votre image avant d’appliquer ces réglages. La 0.3.0 reste une étape de développement.

## Première installation

Prévoyez Docker Engine sous Linux, Compose v2 et un navigateur récent. Utilisez les fichiers et l’image d’une [même publication](https://github.com/mcflykid/next-portail/releases) compatible avec votre architecture et `PORTAL_APPDATA_DIR`. Si vous avez déjà la version 0.1.0, commencez par la [migration](restauration.md#migrer-depuis-010).

1. Dans un dossier de pile dédié, conservez uniquement `compose.yaml` et le [modèle de variables](../.env.example) enregistré sous `.env`.
2. Choisissez `PORTAL_MODE=--network` et `PORTAL_APPDATA_DIR=../appdata/next-portail`. Pour [essayer la démo](../README.md#installation), réservez un autre dossier à `--demo`. Les deux modes refusent les données de l’autre. Avant de changer de mode, arrêtez la pile avec `docker compose stop`.
3. Depuis le dossier de pile, créez un répertoire de données neuf et privé. Utilisez les droits nécessaires pour attribuer l’UID et le GID 1000. Si vous changez le chemin, adaptez les commandes.

```sh
chmod 600 .env
install -d -o 1000 -g 1000 -m 0700 ../appdata/next-portail
docker compose config --quiet
docker compose pull
docker compose up -d
docker compose ps
```

Attendez l’état sain, puis ouvrez [le portail sur la machine hôte](http://127.0.0.1:8080). Sans API, la grille présente l’heure, les cadrans météo et célestes, Alertes, Réglages, la tuile commune CPU et RAM et Stockage. Les relevés absents apparaissent sans valeur. RAID exige une déclaration dans la configuration. Rust et Caddy partagent un conteneur. [Next Sonde](sonde.md) est facultative.

| Emplacement | Rôle |
| --- | --- |
| `compose.yaml` et `.env` | Image, port, mode, fuseau, adresses d’API, droits et secrets |
| `/appdata/config.yaml` | Réglages privés de la grille, des collectes et des alertes, modifiables à chaud |
| `/appdata/portail.sqlite3` | Dernière configuration valide, relevés, historique et fiches conservés par le collecteur |
| `/appdata/monitoring.sqlite3` | Historique privé neuf, limité à 60 jours, sans import de Beszel |
| `/out` | Travail temporaire en mémoire. Caddy sert les fichiers publics de `/out/current` et relaie les routes autorisées au collecteur sur un socket privé |

Le dossier indiqué par `PORTAL_APPDATA_DIR` est monté sur `/appdata`. Compose ne le crée pas. Le lanceur refuse les permissions trop ouvertes et les anciens montages persistants sur `/out`. Gardez un dossier par mode, compte et périmètre d’accès. Un seul collecteur peut l’utiliser.

## Limites d’accès

La consultation ne demande pas de compte. **Tous les visiteurs lisent les mêmes informations**, y compris les liens, mesures, titres, demandes, illustrations et lieux approximatifs de sortie VPN que vous activez. Vérifiez vos droits de diffusion et les données affichées avant d’élargir l’accès.

Par défaut, `PORTAL_BIND=127.0.0.1` et `PORTAL_PORT=8080` limitent la consultation à l’hôte. Pour consulter la grille depuis une autre machine, utilisez un proxy HTTPS. Si le portail est public, gardez son accès anonyme et activez seulement ce que vous souhaitez publier. Pour une instance réservée à vos proches, limitez les accès au niveau du réseau ou du proxy. Servez-le à la racine, sans préfixe, sans cache intermédiaire, en préservant les en-têtes de date. La vérification des fiches dans le navigateur requiert un contexte sécurisé. Chaque application conserve sa propre authentification.

## Secrets

Gardez `.env` en mode `0600`. Les apostrophes de Compose conservent notamment les caractères dollar et dièse. Échappez une apostrophe dans cette valeur avec une barre oblique inverse. Ne partagez jamais le rendu de `docker compose config`, des journaux bruts ou des copies de données privées.

Une URL de collecte doit être joignable **depuis le conteneur**. Sa boucle locale désigne le conteneur lui-même. Privilégiez HTTPS et des comptes dédiés aux seules lectures documentées. Si une clé accorde plus de droits que nécessaire, restreignez aussi les routes accessibles depuis le collecteur. N’ajoutez aucun secret au YAML ou au lien d’un cadran.

### Accès privé aux Réglages

Les trois variables facultatives du modèle restent vides par défaut. Pour modifier les réglages ou consulter le monitoring privé depuis le navigateur, utilisez le service continu de la pile en mode `--network`. Dans le seul `.env` privé, renseignez les trois valeurs ensemble.

| Variable | Valeur attendue |
| --- | --- |
| `PORTAL_SETTINGS_ORIGIN` | Origine HTTPS exacte vue par le navigateur, avec le port si non standard, sans barre finale, chemin, requête ni fragment |
| `PORTAL_SETTINGS_USER` | 3 à 64 caractères. Commencez par une lettre ou un chiffre. Les signes `.`, `_`, `@` et `-` sont aussi permis ensuite. |
| `PORTAL_SETTINGS_PASSWORD` | 8 à 128 caractères, dont au moins six distincts. Préférez un mot de passe long et unique, généré par un gestionnaire. Le Portail refuse l’identifiant dans le mot de passe, les suites banales reconnues, les caractères de contrôle et les espaces aux extrémités. |

Préservez l’hôte et l’origine sur le proxy HTTPS. La saisie et l’envoi des identifiants sont désactivés en HTTP. Après tout changement de ces variables, [recréez le conteneur](#changer-un-accès). Un accès incomplet ou invalide laisse l’édition fermée. La démo et l’exécution ponctuelle ne l’activent jamais.

Ouvrez **Réglages** et choisissez **Se connecter**. Par défaut, la session expire après cinq minutes sans accès privé réussi ou dix minutes au total. Après cinq échecs en une minute, attendez une minute avant de réessayer.

Sur votre navigateur personnel, vous pouvez cocher **Rester connecté 7 jours sur cet appareil privé**. Toute personne utilisant ce profil aura accès aux réglages et aux vues privées. Le navigateur conserve un cookie opaque HTTPS inaccessible au JavaScript. Le Portail n’enregistre pas le mot de passe dans le navigateur. Les sept jours courent dès la connexion, même si vous fermez le navigateur. Une consultation ne repousse jamais cette échéance. Les vues de suivi sont masquées après cinq minutes au plus. Actualisez pour revérifier la session.

**Se déconnecter**, une nouvelle connexion, un redémarrage du service ou un changement d’identifiants pris en compte invalident la session précédente. La suppression des cookies retire aussi l’accès de ce navigateur.

Après **Se déconnecter**, les autres fenêtres du même portail et du même profil reçoivent un signal de fermeture si le navigateur autorise les échanges entre onglets. Les réglages non enregistrés et les déplacements en cours dans ces fenêtres sont alors annulés. Le signal ne contient aucune donnée de session. Si les fenêtres ne peuvent pas communiquer, la prochaine lecture privée vérifie la session sur le serveur. Fermez les vues privées avant de quitter un appareil partagé.

### Fournir un accès par fichier

Le [Compose fourni](../compose.yaml) transmet les adresses et les clés des API de collecte dans l’environnement du service. Il ne monte aucun secret. Ajouter `NEXT_PLEX_URL_FILE` ou `PLEX_API_FILE` uniquement dans `.env` ne suffit donc pas.

Pour utiliser des fichiers, déclarez les variables suffixées par `_FILE` dans `environment` du service `next-portail`. Chacune indique le chemin du fichier **dans le conteneur**. Montez un répertoire dédié en lecture seule sur `/run/secrets` (montage `bind`) ou déclarez les fichiers dans les `secrets` de Compose et accordez-les au service.

Utilisez des fichiers ordinaires sans lien, directement sous `/run/secrets`, lisibles par `1000:1000`. La limite est de 65 536 octets par fichier, fins de ligne comprises. La valeur doit être en UTF-8 et rester non vide après retrait des retours à la ligne finaux.

Le collecteur lit la variable directe uniquement si la variable `_FILE` est absente ou vide. **Un chemin non vide est prioritaire**, même si le fichier manque ou est invalide. Quand vous fournissez une clé par fichier, retirez sa valeur de l’environnement.

### Changer un accès

En mode réseau, le collecteur lit deux fois les fichiers d’accès lors de l’inventaire des sources actives, normalement toutes les 2 s. Si le contenu ou l’identité d’un fichier change entre les lectures, la valeur est écartée pour cet inventaire. Dans un répertoire monté, un remplacement par renommage est visible au prochain inventaire. Un montage du fichier seul ou un secret Compose peut conserver l’ancien fichier.

**Pour changer ensemble l’adresse et la clé**, arrêtez d’abord le service avec `docker compose stop next-portail`. Remplacez et vérifiez les deux valeurs avant de le relancer. La double lecture ne rend pas la mise à jour atomique. Un inventaire complet peut avoir lieu entre les deux remplacements.

Pour remettre le service en route, validez puis recréez le conteneur avec `docker compose config --quiet && docker compose up -d --force-recreate`. Faites de même après modification de `.env`, de la pile, d’un fichier monté seul ou d’un secret Compose. Un simple `docker compose restart` ne recharge pas les variables de `.env`. Le dossier privé reste en place.

## Monitoring du serveur

Sur la tuile violette, vous voyez ensemble la charge CPU, l’utilisation de la RAM et la température du processeur. Cliquez ou appuyez sur la tuile pour ouvrir **Monitoring**. Au clavier, utilisez Entrée ou Espace. Les courbes couvrent une heure. Un intervalle sans mesure interrompt le tracé. Les barres indiquent l’occupation et l’espace libre des volumes configurés. Les tuiles [Stockage](modules/storage.md) et [RAID](modules/raid.md) ouvrent chacune leur propre fenêtre.

Connectez-vous dans **Réglages** pour les détails privés. Le bouton **Voir le détail** de la fenêtre Monitoring ouvre `/monitoring` sur le même portail dans un nouvel onglet. La grille reste dans l’onglet initial et le lien de retour conduit à l’accueil. Les lectures du monitoring ne prolongent pas la session. Si elle expire, reconnectez-vous dans Réglages.

Choisissez une période de **1 minute à 60 jours** en haut de page. Survolez un graphique ou touchez un point pour lire sa date et sa valeur. Au clavier, placez le focus sur le graphique et parcourez les relevés avec les flèches. Une interruption laisse un trou. Pour les données regroupées par heure, l’infobulle indique la moyenne et le nombre de relevés, ainsi que les extrêmes lorsqu’ils sont connus. Les minutes manquantes ne sont jamais reconstituées.

Sur les cartes qui le proposent, **⋯** (« Voir plus ») ouvre un panneau latéral. Sur **Utilisation du CPU**, vous y trouverez les temps par état et les cœurs disponibles. Vous pouvez changer la période du panneau indépendamment de la page. Fermez-le avec la croix ou la touche Échap pour retrouver votre position. Si une mesure expire, **Actualiser** relit les données disponibles sans déclencher de collecte.

En mode réseau géré, la tuile commune CPU et RAM et la tuile Stockage restent présentes même sans mesure. Ajoutez une entrée `- {id: raid, categorie: accueil}` dans `modules` pour [déclarer la grappe](modules/raid.md). Choisissez une catégorie existante. Sa détection matérielle seule ne crée aucune tuile. En cas de perte d’accès, gardez la déclaration pour suivre l’incident. Sans cette entrée, la grille et le bilan omettent le RAID.

Le [profil Next Sonde](sonde.md) est facultatif pour utiliser le Portail. Activez-le pour mesurer la machine, les volumes, la grappe déclarée et les disques explicitement autorisés. Sans ce profil, les mesures système restent indisponibles. Beszel peut rester un raccourci indépendant. Son accès au matériel doit être qualifié avant activation. Le tableau privé **S.M.A.R.T.** présente les disques lorsque la grappe est déclarée ou que la Sonde fournit des disques. Sélectionnez une ligne pour voir son détail. L’état synchronisé du RAID ne garantit pas la santé des disques. Sur un petit écran, faites défiler le tableau horizontalement pour lire les dernières colonnes.

## Activer les modules

Au **premier démarrage en mode réseau**, le collecteur crée le YAML à partir du [modèle](../config.example.yaml). `PORTAL_MODULES` sélectionne les modules, `NEXT_LINK_*` fournit les liens publics obligatoires des applications et `NEXT_REFRESH_*` initialise les périodes en secondes. Le YAML initial contient automatiquement `clock` et `weather`. La tuile Alertes reste visible et l’entrée `alerts` active le bilan. Réglages est intégré à la grille. Ne l’ajoutez ni à `PORTAL_MODULES` ni à la liste `modules`. Par exemple, pour préparer le premier démarrage avec GitHub, remplacez les valeurs correspondantes dans `.env`.

```dotenv
PORTAL_MODULES=clock,github
NEXT_LINK_GITHUB='https://code.example.invalid/'
TZ=Europe/Paris
```

Ensuite, éditez **`config.yaml`** pour changer les modules, liens et périodes. Les accès de collecte restent gérés [séparément](#secrets). Chaque [fiche](../README.md#modules) précise les droits et les champs. Pour les premières prévisions, suivez la fiche [Météo](modules/weather.md). Pour les canaux privés et les budgets facultatifs, consultez [Alertes](alertes.md). Aucun envoi ni appel payant par défaut.

### Désactiver un module

Pour masquer un module facultatif, ajoutez `afficher: false` à son entrée dans `modules`. Par exemple, `- {id: github, categorie: accueil, lien: "https://example.invalid/", afficher: false}` masque GitHub. Retirez le champ ou passez-le à `true` pour réafficher le module. Attendez la prochaine lecture du fichier et fermez les fenêtres ouvertes pour voir la nouvelle grille. Ce choix ne s’applique ni aux tuiles permanentes ni au RAID déclaré. Une ancienne entrée Alertes masquée passe en mode `alertes.local_uniquement` et conserve ses options sans activer de canal externe.

Le module désactivé ne présente plus d’icône, ne publie plus de données et arrête ses collectes propres. Sa place reste réservée et un décor y apparaît jusqu’à sa réactivation. Les sources partagées restent actives si un autre module en a besoin. La désactivation conserve le dossier du module, ses réglages dans le YAML et ses clés dans `.env`. La validation porte toujours sur toute la configuration, y compris les réglages du module désactivé.

## Modifier la configuration

Conservez une sauvegarde privée. Préparez une copie `config.next.yaml` dans le même dossier que `config.yaml`, en mode `0600` et lisible par `1000:1000`. Modifiez la copie puis, depuis le dossier de pile, lancez le validateur de l’image en cours.

```sh
docker compose exec -T next-portail next-portal --check-config /appdata/config.next.yaml &&
  mv ../appdata/next-portail/config.next.yaml ../appdata/next-portail/config.yaml
```

La commande `mv` s’exécute sur l’hôte, avec les droits du propriétaire du dossier. Adaptez **les deux chemins** en démo ou avec un autre emplacement. Le validateur vérifie le document complet, sans interroger les API.

- Utilisez un fichier ordinaire en UTF-8 de 128 Kio au plus, un seul document de version 1 et une ligne finale contenant uniquement `...`.
- Évitez les clés inconnues, doublons, ancres et alias. Conservez `clock`, `weather`, les catégories référencées et les positions déjà enregistrées.
- Le collecteur relit le fichier toutes les 2 s. La grille vérifie normalement les changements toutes les 30 s tant que la page est visible. Fermez la fenêtre en cours pour voir la nouvelle disposition. Pour synchroniser les déplacements entre onglets, laissez passer `GET` et `HEAD` sur `/api/positions` et l’en-tête de réponse `X-Portal-Grid`. Ce repère dépend uniquement des positions et des images publiques affichables.
- Un document invalide reste intact. Le dernier réglage valide s’applique, même après redémarrage. Sans version valide au premier lancement, le démarrage échoue. Consultez le diagnostic local pour le champ et la ligne disponibles, corrigez puis validez à nouveau.

### Rétablir la configuration d’origine

La lecture d’un ancien YAML ne le réécrit pas. Le premier changement enregistré par **Réglages** normalise le document et conserve le fichier antérieur dans `/appdata/.reglages-original.yaml`. Les sauvegardes suivantes gardent cet original et remplacent `.reglages-precedent.yaml` par la version juste avant le changement. Les commentaires et la présentation peuvent changer. Gardez aussi une [sauvegarde complète](restauration.md).

Pour annuler les modifications, interrompez les éditions, sauvegardez le fichier courant et copiez l’original ou le précédent dans `config.next.yaml`. Gardez le propriétaire du dossier et le mode `0600`. Reprenez la [validation et le remplacement](#modifier-la-configuration), puis vérifiez la grille après rechargement. Ces fichiers couvrent le YAML seul. Si une sauvegarde reste incertaine ou si un fichier `.edition.*` subsiste, conservez tous les fichiers, contrôlez leur état sur copie et ne rejouez pas l’écriture.

## Personnaliser la grille

La grille compte **37 positions** en sept rangées de 4, 5, 6, 7, 6, 5 et 4 cases. Sur téléphone en portrait, les mêmes positions suivent neuf rangées. L’horloge reste au centre. En mode géré, Soleil prend la place de l’ancien cadran RAM. Lune et Ce soir suivent les deux premières des cinq positions libres. Date occupe toujours la troisième case libre et partage le fuseau de l’horloge. Les deux dernières et les réservations des modules absents gardent leur décor.

La signature noire et or **NEXT PORTAIL** et son abeille apparaissent par défaut en haut à gauche, hors des 37 cases. Pour la remplacer, déposez dans AppData un `logo.webp` ou `logo.png` fixe de 1 Mio au maximum et de 1 024 pixels par côté au plus. Le Portail essaie le WebP en premier et ne publie que les pixels réencodés en PNG. Si toutes les images fournies sont invalides, une signature neutre les remplace. Retirez les fichiers pour revenir à l’abeille. Le marqueur `logo.next` contenant `next-portail` utilisé en 0.5.0 reste accepté.

**Alertes** permet d’ajuster les seuils CPU, RAM et stockage déjà déclarés. Choisissez des pourcentages entiers de 0 à 100. Le seuil critique doit dépasser l’avertissement. Les canaux et identifiants restent hors de l’écran.

Dans **Réglages**, passez d’une page à l’autre avec les flèches du bas. Le nombre de pages dépend de l’espace disponible. Les changements sur toutes les pages restent en mémoire jusqu’au clic sur **Enregistrer**. Au bout de cinq minutes au plus, les champs sont masqués. **Vérifier la session** retrouve vos saisies si la fenêtre est restée ouverte et si la session et la configuration n’ont pas changé. **Annuler** ferme la fenêtre sans écrire. La déconnexion ferme la session privée.

1. Après [connexion](#accès-privé-aux-réglages), choisissez dans **Apparence** le titre, la matière, le décor, l’éclairage et la lueur. Les autres réglages d’apparence permettent de choisir la couleur de fond, l’accent des commandes, le flou derrière les fenêtres et l’espacement des tuiles. La grille limite l’écart visible selon la taille de l’écran. Cliquez sur **Enregistrer** avant de déplacer les tuiles. L’apparence s’applique dans l’onglet ouvert. Attendez la prochaine lecture de la configuration avant de recharger la page.
2. Choisissez **Déverrouiller la grille**. Faites glisser une tuile ou sélectionnez deux cases à échanger. Au clavier, utilisez les flèches puis Entrée ou Espace. Vous pouvez déplacer Date, les cadrans du ciel et les décors libres. L’horloge et les réservations des modules indisponibles restent fixes.
3. Choisissez **Verrouiller et enregistrer** pour conserver la disposition commune, ou **Annuler** pour revenir au point de départ. Après un conflit, une expiration ou une réponse incertaine, relisez la grille avant toute autre édition.

Les raccourcis déjà publics restent accessibles dans le menu de **Réglages** par clic droit, appui long ou Maj + F10. Aucune connexion supplémentaire au portail n’est nécessaire pour les suivre. Chaque service garde ses protections. La liste apparaît seulement si elle contient des liens. Seul le propriétaire modifie ces liens dans le YAML privé.

### Exemple de configuration

Cet exemple complet ajoute le bilan local, la tuile GitHub et un raccourci d’aide fictif. Pour préserver vos choix, reportez uniquement les entrées utiles dans votre copie.

```yaml
version: 1
apparence:
  titre: "Chez nous"
  theme: sombre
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

- Le Portail et la page Monitoring restent sombres. Les anciennes valeurs `auto` et `clair` du champ `theme` sont lues comme `sombre`. Un simple démarrage ne réécrit pas le fichier existant. Écrivez les couleurs entre guillemets au format `"#RRGGBB"`. Le flou et l’espacement vont de 0 à 64 px. La réduction des animations de l’appareil garde la priorité.
- Les identifiants utilisent des minuscules non accentuées, des chiffres et des tirets, sans tiret initial. Gardez un identifiant unique par module ou raccourci. Les liens HTTP(S) sont publics, sans identifiant de connexion, jeton, requête ni fragment. Limitez chaque segment du chemin à 32 caractères simples.
- Utilisez des ordres positifs distincts pour les catégories et, dans chaque catégorie, pour chaque format. `portrait` et `compact` reprennent `ordre` quand ils sont omis. Ces rangs trient les raccourcis dans le menu de **Réglages** sans déplacer les tuiles. Un ancien raccourci d’identifiant `settings` reçoit un identifiant disponible sans changer de nom affiché ni de destination.
- Sans `positions` ni `libres`, le portail utilise la disposition initiale. À la racine du YAML, `positions` contient une fois chacun des 32 identifiants, même pour les modules absents, et cinq valeurs `null`. Gardez `clock` à l’indice 18 en comptant depuis zéro. Avec `positions`, la liste `libres` ordonne les cinq indices vides. Si elle manque, l’ordre croissant s’applique.
- Retirer une entrée de `modules` arrête ses collectes propres. Les sources communes restent actives pour leurs autres utilisateurs. Un raccourci indépendant n’interroge aucun service.

Le liseré apparaît au survol, à l’appui ou au focus clavier. Il est jaune pour Horloge, Date, Météo, Alertes et Réglages, violet pour les services du serveur et Sorties, rouge pour le réseau local et bleu pour Internet. Le champ `couleur` du module et la lueur du fond ne changent pas ces repères. La cloche indique l’état du bilan. Un simple lien ne suffit pas pour afficher « Sain ».

## Fonds et icônes personnels

Dans `apparence`, réglez séparément la matière, la lumière et le décor. Les collections Espace et Nature restent indépendantes du mode sombre.

| Réglage | Valeur par défaut | Autres valeurs |
|---|---|---|
| `matiere_fond` | `plastique` pour le graphite lisse | `metal_brosse` pour des stries fines, `metal_texture` pour un léger grain ou `carbone` pour un tissage sombre |
| `animation_fond` | `pulse` | `balayage`, `balayage_libre`, `circuit`, `interieur` pour la lueur intérieure de 20 s ou `fixe` |
| `couleur_lueur` | `jaune` | `bleu`, `rouge`, `vert` |
| `theme_decor` | `espace` | `nature` ou l’identifiant d’une collection installée |

Une matière ou une animation absente ou inconnue reprend sa valeur par défaut. Le portail suspend l’animation dans un onglet masqué. Le réglage `animations: false` et la réduction des animations du système la désactivent. La matière ne change ni les cartes ni leurs couleurs.

Dans le dossier de données monté sur `/appdata`, créez si nécessaire les sous-dossiers ci-dessous. Conservez les droits de lecture du compte `1000:1000`. Fournissez des fichiers ordinaires sans lien symbolique ou lien physique. Utilisez des images dont vous pouvez autoriser l’affichage public.

| Dossier | Exemple | Formats et limites |
|---|---|---|
| `icons/` | `plex.svg` | Identifiant du module en minuscules. Le portail essaie SVG simple (256 Kio), puis PNG et WebP fixes (1 Mio, 1 024 pixels par côté). |
| `backgrounds/` | `graphite.jpg` | JPEG, PNG ou WebP fixe de 4 Mio au plus, au maximum 2 560 pixels par côté et 2 560 000 pixels en tout. |
| `themes/` | `themes/foret/theme.yaml` | Une collection par dossier avec 36 images WebP fixes numérotées de `01.webp` à `36.webp`. |

L’horloge dessine l’heure et la date dans deux alvéoles distinctes. Elle ignore les fichiers d’icône à son nom. Les autres tuiles de module peuvent recevoir un logo personnel. Pour DSM en PNG et Cloudflare en SVG, le portail affiche le logo personnel dans un cercle et l’agrandit légèrement. Centrez le dessin et gardez une marge autour des éléments importants.

Pour choisir la photo, ajoutez `image_fond: graphite.jpg` sous `apparence`. Utilisez uniquement le nom du fichier. Avant l’extension en minuscules, utilisez 1 à 48 lettres minuscules sans accent, chiffres, tirets ou tirets bas. Commencez par une lettre ou un chiffre. Une image valide remplace entièrement le fond intégré, sans texture ni lumière ajoutée. Retirez le réglage ou le fichier pour retrouver la matière et le mouvement choisis.

Le portail reconstruit les images avant de les servir. Les formats animés, les scripts, les références externes des SVG et les images qui dépassent les limites après conversion sont refusés. Si le dessin est trop complexe, exportez une version PNG. Une icône absente ou invalide laisse la place à la suivante ou à l’originale. Le remplacement ne demande ni reconstruction du conteneur ni téléchargement. Gardez les originaux dans votre sauvegarde du dossier de données.

### Installer une collection de décors

Préparez le dossier complet hors de `themes/`, puis déplacez-le dans ce répertoire. Utilisez au plus 32 caractères pour son identifiant, avec une lettre minuscule ASCII initiale, puis des lettres minuscules ASCII, des chiffres ou des tirets. Les noms et identifiants Espace et Nature sont réservés. Le portail refuse aussi les identifiants `null`, `true`, `false`, `yes`, `no`, `on`, `off`, `constructor` et `prototype`.

- Copiez le [manifeste Espace](../site/themes/espace/theme.yaml) comme modèle de `theme.yaml` en UTF-8, limité à 4 Kio. Remplacez `name` par un nom distinct de 48 caractères au plus, commençant par une lettre. Deux collections au même nom, même avec une casse différente, sont écartées. Dans `order`, listez chacun des 36 fichiers une seule fois dans l’ordre souhaité. Gardez ces deux champs seuls, sans tabulations.
- Les cinq premières illustrations suivent l’ordre de `libres`. Lune, Ce soir et Date conservent le rang de leur illustration sans l’afficher. Les suivantes occupent les emplacements réservés aux modules absents ou désactivés, dans l’ordre de la grille.
- Utilisez des images fixes de **362 × 362 px**, sans métadonnées. Les limites s’appliquent aux sources et aux images reconstruites, à raison de 600 Kio par image et 12 Mio pour les 36. Gardez au plus 12 collections personnelles et 128 entrées dans `themes/`. Dépasser ces deux dernières limites, même une seule, écarte le catalogue personnel.
- Sélectionnez la collection dans **Réglages** ou indiquez son dossier dans `theme_decor`. Le portail publie les décors utilisés du thème actif. Si le thème choisi manque, il essaie Espace, puis le premier identifiant installé dans l’ordre lexical, puis la matière seule. La préférence reste disponible pour la réinstallation.

## Fenêtres et gestes

La grille tient sur une seule page. Les listes et galeries conservent leurs commandes de navigation. La grille s’adapte à la taille de l’écran. Au survol d’une tuile fonctionnelle, un reflet parcourt la bordure de l’alvéole sans déplacer la grille. Après fermeture, le clavier conserve un repère de focus discret sur la tuile. Pour agrandir la page, utilisez le pincement ou le zoom de votre navigateur.

Un clic droit, un appui long ou Maj + F10 sur une icône donne accès aux actions disponibles. **Actualiser la vue** relit les données publiques sans forcer une collecte privée. **Informations** donne notamment les dates connues. Sur une application liée, les clics modifiés conservent le comportement du lien. [Plex](modules/plex.md) change de comportement pendant une lecture.

Une seule fenêtre s’ouvre à la fois. Fermez-la par la croix, le fond ou Échap pour retrouver le focus. `taille` règle uniquement sa largeur cible, limitée par l’écran. `S` vise 430 px, `M` 590 px, `L` 760 px et `XL` 960 px. Les icônes gardent leur taille.

Les listes longues sont réparties en pages. Dans [Seerr](modules/seerr.md), la liste indique l’état de chaque demande. Pour lire la description d’un film ou d’une série, choisissez **Ouvrir** et retrouvez la demande dans le nouvel onglet.

En mode géré, passez par **Monitoring** puis **Voir le détail** pour consulter les valeurs exactes des courbes CPU et RAM. Dans la démo, survolez un point, touchez-le ou utilisez les flèches du clavier dans la fenêtre du cadran.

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

Monitoring démarre avec sa propre base `monitoring.sqlite3` dans AppData, sans importer d’historique Beszel. La rétention maximale est de 60 jours pour les relevés et les agrégats. Les heures complètes de plus de 48 heures sont compactées. Monitoring additionne deux moyennes horaires uniquement si les relevés couvrent les mêmes minutes. Pour les anciennes heures partielles dont les minutes sont inconnues, les mesures individuelles restent consultables et le total est absent. Les comparaisons quotidiennes des mesures natives utilisent les points disponibles à 7 et 30 jours. Les autres modules gardent leur historique quotidien jusqu’à 366 jours. Sans point suffisamment proche, l’écart reste absent.

## Relais Docker

[AirVPN](modules/airvpn.md) et [Dockhand](modules/dockhand.md) partagent un inventaire. Avec Dockhand actif, la page privée réutilise cette lecture pour présenter au maximum 128 conteneurs. Les colonnes manquantes restent inconnues. Le relais actuel ne fournit ni charge CPU, ni mémoire, ni trafic par conteneur. Un [raccord privé à Next Sonde](sonde.md#compteurs-privés-de-conteneurs-sur-banc) permet de qualifier ces mesures sur un banc disposant d’une projection de compteurs explicitement autorisée. Il reste inactif par défaut. Les noms, images et ports restent hors du JSON public et de l’historique. Si vous disposez d’un relais privé nommé `proxy-portail`, joignable depuis le conteneur, autorisez uniquement `GET /containers/json?all=1`. `NEXT_DOCKER_URL` accepte ce nom exact en HTTP(S), avec un port éventuel, sans chemin ni requête. Sinon, laissez la variable vide. Le reste du portail fonctionne sans relais.

Ne montez ni socket Docker ni périphérique brut dans le service Next Portail. Pour le [RAID](modules/raid.md), `PORTAL_MD=1` permet à Next Sonde de lire les seules métadonnées Linux déjà visibles. Une synchronisation réussie ne suffit pas à confirmer la santé SMART.

## Mise à jour

1. Relevez les références de la version actuelle. Arrêtez la pile, conservez son image, sauvegardez ses fichiers et ses données, puis vérifiez la [restauration sur une copie](restauration.md). Si BookOrbit est actif, vérifiez en lecture seule chaque paire numéro et nom de bibliothèque et comparez la sélection au contrôle préalable avant de changer de version.
2. Comparez le nouveau Compose et son modèle de variables avec votre pile privée. Conservez les protections, le mode et le dossier de données. `PORTAL_VERSION=latest` suit la version stable. Pour reproduire une version précise, utilisez son numéro sans `v` suivi de `@sha256:` et de l’empreinte de l’index publié.
3. Après validation sur copie, lancez `docker compose config --quiet && docker compose pull && docker compose up -d`. Vérifiez `docker compose ps` puis `docker compose exec -T next-portail portal-start --health`, l’accès au portail et les heures de relevé des modules. La sonde de santé confirme le fonctionnement du portail indépendamment des API. Après un redémarrage ciblé, vérifiez aussi la persistance des réglages et l’absence de données privées dans la vue publique.
4. Si le résultat est incertain, établissez la version réellement en service avant toute nouvelle action. Protégez les données récentes avant un [retour arrière](restauration.md#retour-arrière).

## Ajouter une intégration

Pour l’interface, commencez par la [bibliothèque de composants](composants.md). Vous y trouverez un exemple de module, les seuils visuels et les règles de navigation.

Le [registre technique](../build.rs) associe les manifestes `site/modules/<id>/module.json` aux connecteurs Rust de `src/modules/<id>/connector.rs`. Les règles `requires` restent privées et `usedBy` identifie les consommateurs d’un module commun. Les connecteurs déclarent `SOURCES`, `active` et `read`. Vérifiez la [projection publique](../src/public.rs), les exemples et les [tests](../TESTS.md) avant de distribuer une nouvelle image. Aucune compilation sur le serveur de production. Le [comparatif de conception](benchmark.md) détaille les choix de grille, d’historique, de notifications et de distribution.
