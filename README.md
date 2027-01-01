<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/identite/next-portail-sur-sombre.svg">
    <img alt="Next Portail" width="424" src="./docs/identite/next-portail.svg">
  </picture>
</h1>

**English** · [Français](README.fr.md)

Check the free space on your NAS, browse this morning’s new films, or see when the rain will start. Next Portail arranges your services in a honeycomb around a clock. Tap a tile for the latest readings or follow a shortcut to the service.

[Try it locally](#installation) · [31 modules](#modules) · [Guide in French](docs/guide.md) · [Releases](https://github.com/mcflykid/next-portail/releases) · [Docker image](https://github.com/mcflykid/next-portail/pkgs/container/next-portail)

![Next Portail dashboard with simulated services and readings](docs/dashboard.png)

| Today’s forecast | Recent books | Service health |
| --- | --- | --- |
| ![Weather on a phone](docs/weather.png) | ![Four sample libraries](docs/previews/bookorbit.png) | ![Sample public report](docs/previews/alerts.png) |

**One container by default.** The optional [Next Sonde](docs/sonde.md) profile isolates hardware access. Rust filters readings and Caddy serves the French interface. Visitors share the same anonymous view. The optional **Réglages** panel requires a separate sign-in. Access is limited to the host by default. Review the public data before enabling an HTTPS reverse proxy.

This branch targets **0.5.0**. [Detailed monitoring](docs/guide.md#monitoring-du-serveur) shares the settings session. The screenshots above show the earlier demo. Use the instructions that match your installed release.

## Installation

Use Docker Engine on Linux and Compose v2. Pick a [release](https://github.com/mcflykid/next-portail/releases) that supports your platform and `PORTAL_APPDATA_DIR`. Version 0.1.0 uses a different storage layout. Get the image and both files from the same release.

1. Save [compose.yaml](compose.yaml) and the [environment template](.env.example) in a new directory as `compose.yaml` and `.env`.
2. To try the demo without credentials or calls to your services, replace these two lines in `.env`.

```dotenv
PORTAL_MODE=--demo
PORTAL_APPDATA_DIR=../appdata/next-portail-demo
```

3. Create a **new** data directory owned by `1000:1000` with mode `0700`. Run `install` with the permissions needed to set ownership, then start the portal.

```sh
chmod 600 .env
install -d -o 1000 -g 1000 -m 0700 ../appdata/next-portail-demo
docker compose config --quiet
docker compose pull
docker compose up -d
docker compose ps
```

Open [the local dashboard](http://127.0.0.1:8080). The demo uses synthetic readings and fictional links. The demo grid has 37 positions. Clock stays in the center. Clock, Weather, Alerts and Settings keep their yellow borders. Empty positions show artwork. The demo leaves private editing disabled.

To [connect your services](docs/guide.md#première-installation), switch to `--network` with a **separate data directory**. Add public shortcuts or modules in `config.yaml`. Include [Alerts](docs/modules/alerts.md) in `modules` to generate the report. Keep credentials and collection URLs in `.env`.

Add `afficher: false` to an optional module’s entry in `config.yaml` to [disable it without losing its settings](docs/guide.md#désactiver-un-module).

To [enable editing](docs/guide.md#accès-privé-aux-réglages) in the managed network service, set `PORTAL_SETTINGS_ORIGIN` to the exact HTTPS origin without a trailing slash. Supply `PORTAL_SETTINGS_USER` and `PORTAL_SETTINGS_PASSWORD` in the private `.env`, then recreate the container. Leave all three blank to keep editing off. Once signed in, choose [artwork and lighting](docs/guide.md#fonds-et-icônes-personnels) or unlock the grid to move tiles. Saved changes apply to all visitors.

## Modules

Each guide is in French and includes a preview, access requirements and a complete configuration example.

| Purpose | Guides |
| --- | --- |
| Daily essentials | [Clock](docs/modules/clock.md) · [Weather](docs/modules/weather.md) · [Alerts](docs/modules/alerts.md) |
| Server | [CPU](docs/modules/cpu.md) · [RAM](docs/modules/ram.md) · [Storage](docs/modules/storage.md) · [RAID](docs/modules/raid.md) · [DSM](docs/modules/dsm.md) · [Beszel](docs/modules/beszel.md) · [Dockhand](docs/modules/dockhand.md) |
| Network and home | [Freebox](docs/modules/freebox-delta.md) · [AirVPN](docs/modules/airvpn.md) · [Cloudflare](docs/modules/cloudflare.md) · [Homebridge](docs/modules/homebridge.md) · [MyElectricalData](docs/modules/myelectricaldata.md) |
| Libraries | [Plex](docs/modules/plex.md) · [Tautulli](docs/modules/tautulli.md) · [Seerr](docs/modules/seerr.md) · [Releases](docs/modules/releases.md) · [Radarr](docs/modules/radarr.md) · [Sonarr](docs/modules/sonarr.md) · [Deemix](docs/modules/deemix.md) · [BookOrbit](docs/modules/bookorbit.md) |
| Transfers and tools | [Seedbox](docs/modules/c411.md) · [C411](docs/modules/c411-site.md) · [Agregarr](docs/modules/agregarr.md) · [Prowlarr](docs/modules/prowlarr.md) · [Posterizarr](docs/modules/posterizarr.md) |
| Web services | [Free TV](docs/modules/freetv.md) · [FreshRSS](docs/modules/freshrss.md) · [GitHub](docs/modules/github.md) |

Right-click or long-press **Réglages**, or focus it and press Shift+F10, to open existing public shortcuts without signing in. Each destination keeps its own access rules. In an application panel, **Ouvrir** opens the service. Films, series and albums come from Plex libraries. BookOrbit only reads books from explicitly authorized libraries.

[Customize the grid](docs/guide.md#personnaliser-la-grille) · [Sample YAML](config.example.yaml) · [Environment variables](.env.example) · [Alerts and budgets](docs/alertes.md)

## Updates

Stop the service and back up the stack, image and data. Follow the [update or migration guide](docs/guide.md#mise-à-jour) before switching versions. Keep a [verified backup](docs/restauration.md), particularly for upgrades from 0.1.0.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Checks](https://github.com/mcflykid/next-portail/actions/workflows/check.yml) · [Security](SECURITY.md) · [Apache 2.0](LICENSE) · [Third-party notices](THIRD_PARTY.md) · [Icons](ICONS.md)
