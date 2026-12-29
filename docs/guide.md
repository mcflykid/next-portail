# Exploiter Next Portail

[Accueil](../README.fr.md) · [Compose complet](../compose.yaml) · [Variables](../.env.example)

## Limites d’accès

Le bind par défaut est local, sur le port 8080. Placez un proxy HTTPS authentifié devant le portail avant d’ouvrir l’accès à distance. Le navigateur a besoin d’un contexte sécurisé pour vérifier les empreintes des fiches. Transmettez la racine du site, les en-têtes de date et les chemins sans préfixe. Ne mettez pas les réponses du portail en cache côté proxy. Aucun service tiers ne transite par le Caddy intégré.

Tous les visiteurs peuvent lire les mesures, les lieux de sortie VPN, titres, demandes et illustrations des modules actifs. Utilisez des médias que vous avez le droit de diffuser. Les adresses de navigation sont publiques, même lorsque le libellé indique un service local. Les valeurs de `NEXT_LINK_*` ne doivent contenir ni identifiant, ni secret, y compris dans le chemin. Les valeurs de `NEXT_*_URL` sont des bases d’API accessibles au conteneur. Un hôte local à l’intérieur du conteneur désigne le conteneur lui-même.

## Activer les modules

Dans `.env`, donnez à `PORTAL_MODULES` une liste séparée par des virgules. Conservez `clock` pour voir l’heure. Les raccourcis ont besoin de `NEXT_LINK_` suivi de l’identifiant en majuscules avec des soulignements à la place des tirets. Exemple pour `freebox-delta` avec `NEXT_LINK_FREEBOX_DELTA`. Les autres cadrans sans lien sont `cpu,ram,raid,storage,weather,releases`. Les modules retirés ne demandent plus de collecte. Les sources communes continuent pour les consommateurs encore actifs.

| Identifiants | Configuration côté serveur |
| --- | --- |
| cpu, ram, raid, storage | `NEXT_BESZEL_URL`, `BESZEL_USERNAME`, `BESZEL_PASSWORD`. Indiquez `BESZEL_SYSTEM_ID` si plusieurs machines sont visibles et `BESZEL_VOLUME` pour choisir le volume supplémentaire. Les mesures de système de fichiers concernent les montages vus par le conteneur. |
| dockhand | Statistiques via `NEXT_DOCKHAND_URL` et décompte via `NEXT_DOCKER_URL`, une passerelle restreinte à la consultation de la liste des conteneurs. N’exposez jamais Docker directement. |
| airvpn | `NEXT_DOCKER_URL` fournit l’état de santé de `GLUETUN_CONTAINER`. `NEXT_GLUETUN_URL` et `GLUETUN_API` donnent la sortie. `AIRVPN_API` et `AIRVPN_DEVICE_API` fournissent les mesures du compte. Une session seule ne valide pas le tunnel. |
| dsm | Hôte, port HTTPS, compte et mot de passe de lecture seule dans `DSM_*_API`. Certificat valide requis. |
| freebox-delta | Variables `FREEBOX_*_API`. Appairez le client au préalable. Configurez l’hôte et le port TLS, l’identifiant d’application, le jeton et le certificat PEM de l’autorité encodé en base64. |
| myelectricaldata | Base de l’API `NEXT_MYELECTRICALDATA_URL`. Accès restreint à la source. Une semaine complète et la précédente sont nécessaires. |
| c411 | Seedbox avec API compatible de transferts, `NEXT_SEEDBOX_URL` et `SEEDBOX_API` comme jeton Bearer. |
| plex, tautulli, seerr | Renseignez la paire `NEXT_PLEX_URL` et `PLEX_API` ou l’équivalent Tautulli ou Seerr. Radarr et Sonarr fournissent les affiches des demandes lorsqu’ils sont actifs. |
| radarr, sonarr, deemix | Ajouts de films, séries et albums via les bibliothèques de Plex. Définissez la paire Plex même si son propre raccourci est absent. Aucun proxy Deemix intégré. |
| releases | Sélectionnez également radarr ou sonarr, son lien, son URL d’API et sa clé, par exemple `NEXT_RADARR_URL` et `RADARR_API`. |
| bookorbit | `NEXT_BOOKORBIT_URL` et `BOOKORBIT_API` pour les livres, comics et mangas. |
| weather | URL complète `METEO_URL` pour l’API compatible [Open-Meteo](https://open-meteo.com/en/docs). Demandez current avec temperature_2m, apparent_temperature, weather_code, is_day. Demandez hourly avec temperature_2m, weather_code, precipitation_probability, is_day et daily avec temperature_2m_min, temperature_2m_max, sunrise, sunset. Utilisez timeformat=unixtime, forecast_days=3, past_days=1 et le même fuseau que TZ. `WEATHER_DAYS` peut contenir un dictionnaire JSON de libellés publics autorisés, par exemple `{"01-01":"Nouvel an"}`. Respectez les conditions de la source météo choisie. |
| agregarr, beszel, c411-site, cloudflare, freetv, freshrss, github, homebridge, posterizarr, prowlarr | Raccourcis sans collecte, lien public uniquement. |

Les variables `NEXT_REFRESH_*` fixent la période en secondes, dans la limite de 1 à 1800 et du minimum de chaque connecteur. Deux consommateurs d’une même source partagent la période la plus courte autorisée. Les galeries partagent `NEXT_REFRESH_ADDITIONS`. Le serveur expose les dernières observations et distingue les fiches périmées des données indisponibles. L’activation de la démonstration est explicite et exige un volume différent.

## Secrets

Protégez `.env` avec des permissions 0600. Les apostrophes de Compose conservent notamment les caractères dollar et dièse. Échappez une apostrophe dans cette valeur avec une barre oblique inverse. Ne partagez jamais le résultat complet de `docker compose config`. Pour éviter de placer un jeton dans l’environnement, utilisez un fichier lisible par l’UID 1000 et un fichier `compose.override.yaml` local. Supprimez la valeur du jeton de `.env`.

```yaml
services:
  next-portail:
    environment:
      PLEX_API_FILE: /run/secrets/plex
    secrets: [plex]
secrets:
  plex:
    file: ./secrets/plex
```

Le suffixe `_FILE` est prioritaire pour les paramètres d’intégration lus par Rust. Le fichier doit être ordinaire, dans /run/secrets, de 64 Kio au plus. Les fins de ligne terminales sont supprimées. Après une modification, utilisez `docker compose config --quiet && docker compose up -d --force-recreate`.

## État, sauvegarde et retour arrière

L’image contient l’interface et les connecteurs. Le volume monté sur /out conserve les fiches et le catalogue projeté. Utilisez un volume distinct par installation, mode et changement de périmètre de confiance. Montez un répertoire vide inscriptible par 1000:1000 si vous remplacez le volume. Ne partagez jamais un volume entre deux moteurs. L’état applicatif ne contient pas les données sources complètes.

1. Relevez l’empreinte de l’image, conservez cette image et copiez le Compose et les fichiers privés dans un espace protégé.
2. Arrêtez le portail avec `docker compose stop`. Créez une sauvegarde cohérente du volume avec votre outil de sauvegarde, vérifiez-en la lecture puis conservez l’original.
3. Définissez `PORTAL_VERSION` sur la version vérifiée, éventuellement suivie de `@sha256` et de son empreinte. Lancez `docker compose config --quiet && docker compose pull && docker compose up -d`.
4. Vérifiez `docker compose ps`, `docker compose exec -T next-portail portal-start --health` et les heures de relevé des modules actifs. La santé du processus ne garantit pas la disponibilité de chaque fournisseur.
5. Pour revenir en arrière, arrêtez la nouvelle version, rétablissez les fichiers précédents et restaurez le volume sous un nom distinct. Renseignez ce nom dans `PORTAL_VOLUME`, puis exécutez `docker compose up -d --pull never` avec l’image précédente conservée. Ne supprimez pas les volumes.

## Diagnostic matériel

Par défaut, aucun disque ni socket n’est monté. `PORTAL_MD=1` permet au module RAID de lire les métadonnées Linux déjà visibles dans /sys/block. Cela ne lance aucune commande SMART. Une grappe synchronisée peut contenir un disque défaillant. Si Beszel ne fournit pas de mesure individuelle, l’état reste inconnu. Aucun numéro de série n’est requis pour l’affichage. N’activez ni conteneur privilégié ni accès brut aux disques.

## Ajouter une intégration

Un dossier `site/modules/<id>` déclare dans `module.json` le cadran ou le lien, les fichiers de présentation, la fréquence et les sources. Les règles `requires` ne sont pas projetées. Un module technique peut déclarer ses consommateurs avec `usedBy`. Le registre est construit à partir des fichiers `src/modules/<id>/connector.rs`. Fournissez les fonctions `active`, `read` et la constante `SOURCES`. Vérifiez les règles de projection des données dans `src/modules/export.rs`, les exemples et les tests avant tout ajout. L’ajout de code Rust exige une nouvelle image. Un réglage ordinaire exige seulement de recréer le conteneur.
