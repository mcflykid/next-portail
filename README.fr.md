[English](README.md) · **Français**

![Next Portail](docs/banner.svg)

[![Verification](https://github.com/mcflykid/next-portail/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/mcflykid/next-portail/actions/workflows/check.yml) [![GHCR](https://img.shields.io/badge/GHCR-next--portail-285967)](https://github.com/mcflykid/next-portail/pkgs/container/next-portail) [![Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-42586b)](LICENSE) [![Release](https://img.shields.io/github/v/release/mcflykid/next-portail)](https://github.com/mcflykid/next-portail/releases)

# Votre serveur en un coup d’œil

Next Portail réunit les raccourcis et les mesures de vos services dans une page légère. Le cadran central donne l’heure. Les autres ouvrent un service ou sa fenêtre de détail, en conservant la grille à portée de clic.

**Première version expérimentale.** L’interface est en français. La consultation est ouverte à toute personne qui peut atteindre le portail. Réservez son accès à un réseau ou un proxy de confiance.

[Installation](#installation) · [Modules](#modules) · [Guide technique](docs/guide.md) · [Sécurité](SECURITY.md)

![Portail avec des données de démonstration](docs/dashboard.png)

## Installation

Prévoyez Docker Engine sous Linux, Compose v2 et un navigateur récent. Choisissez une plateforme vérifiée dans la [release](https://github.com/mcflykid/next-portail/releases) et conservez les fichiers ensemble. Aucun compte GitHub ni compilation locale ne sont nécessaires une fois le paquet public.

```sh
mkdir next-portail && cd next-portail
curl -fSLO https://raw.githubusercontent.com/mcflykid/next-portail/v0.1.0/compose.yaml
curl -fSLO https://raw.githubusercontent.com/mcflykid/next-portail/v0.1.0/.env.example
umask 077
cp .env.example .env
docker compose config --quiet
docker compose up -d
docker compose ps
```

Ouvrez [le portail local](http://127.0.0.1:8080). La configuration minimale affiche uniquement l’horloge. Pour explorer toutes les fonctions avec des données fictives, modifiez ces deux lignes dans `.env` puis relancez `docker compose up -d`.

```dotenv
PORTAL_MODE=--demo
PORTAL_VOLUME=next-portail-demo
```

Pour revenir aux API, rétablissez `--network` et le volume d’origine. Un volume initialisé en démonstration est refusé en mode réel.

## Modules

Les entrées de `PORTAL_MODULES` activent les modules. Les liens `NEXT_LINK_*` sont publics. Les adresses de collecte et les secrets restent côté serveur. Un exemple avec un raccourci et l’horloge

```dotenv
PORTAL_MODULES=clock,github
NEXT_LINK_GITHUB='https://example.org/'
TZ=Europe/Paris
```

| Fonction | Intégrations |
| --- | --- |
| Système | Beszel · CPU · RAM · RAID · Stockage · DSM · Dockhand |
| Réseau et maison | Freebox Delta · AirVPN · Gluetun · MyElectricalData · Open-Meteo |
| Bibliothèques | Plex · Tautulli · Seerr · Radarr · Sonarr · BookOrbit · Deemix |
| Transferts et raccourcis | Seedbox · C411 · Agregarr · Cloudflare · Free TV · FreshRSS · GitHub · Homebridge · Posterizarr · Prowlarr |

[Chaque variable](.env.example) · [Dépendances et limites par service](docs/guide.md)

<img src="docs/weather.png" width="510" alt="Prévisions fictives">

## Architecture

```mermaid
flowchart LR
  A[APIs] --> R
  subgraph next-portail
    R[Rust] --> V[Cache + JSON]
    V --> C[Caddy]
  end
  C --> B[Web UI]
```

Le [Compose complet](compose.yaml) utilise une image unique, un moteur Rust et Caddy. Extrait du service

```yaml
services:
  next-portail:
    image: ghcr.io/mcflykid/next-portail:0.1.0
    ports:
      - "127.0.0.1:8080:8080"
```

## Exploitation et dépannage

- Le portail ne fournit pas d’authentification. Terminez HTTPS sur votre proxy pour les accès distants. Utilisez des comptes en lecture seule.
- Une icône manque ? Vérifiez le nom du module et son lien public. Un relevé manque ? Vérifiez ses paramètres d’API. Une source n’a jamais besoin du socket Docker brut.
- Avant une mise à jour, sauvegardez le volume, le Compose et le fichier privé. Choisissez une version précise puis lancez `docker compose pull && docker compose up -d`. En cas de problème, restaurez les fichiers, l’image et le volume précédents. Consultez le [guide](docs/guide.md).

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Apache-2.0](LICENSE) · [Third-party notices](THIRD_PARTY.md) · [Icons](ICONS.md)
