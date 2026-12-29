**English** · [Français](README.fr.md)

![Next Portail](docs/banner.svg)

[![Verification](https://github.com/mcflykid/next-portail/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/mcflykid/next-portail/actions/workflows/check.yml) [![GHCR](https://img.shields.io/badge/GHCR-next--portail-285967)](https://github.com/mcflykid/next-portail/pkgs/container/next-portail) [![Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-42586b)](LICENSE) [![Release](https://img.shields.io/github/v/release/mcflykid/next-portail)](https://github.com/mcflykid/next-portail/releases)

# Your server at a glance

Next Portail puts service shortcuts and live measurements on one page. A clock anchors the honeycomb. Select a dial to open its service or to inspect the latest reading without leaving the dashboard.

**Early release.** The interface is currently in French. Anyone with access to the page can read its data. Restrict access through a trusted network or an authenticated reverse proxy.

[Install](#installation) · [Modules](#modules) · [Operator guide in French](docs/guide.md) · [Security](SECURITY.md)

![Dashboard running on synthetic data](docs/dashboard.png)

## Installation

Use Docker Engine on Linux, Compose v2 and a current browser. Check the [release](https://github.com/mcflykid/next-portail/releases) for tested platforms. Keep both files in the same directory. With a public package you need neither a GitHub account nor a local build.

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

Open [the local dashboard](http://127.0.0.1:8080). An empty installation displays the clock. To try the entire interface on synthetic data, change both settings in `.env` and run `docker compose up -d` again.

```dotenv
PORTAL_MODE=--demo
PORTAL_VOLUME=next-portail-demo
```

Return to `--network` and the original volume to collect real data. The two modes reject each other’s state.

## Modules

Select modules in `PORTAL_MODULES`. Visitors see `NEXT_LINK_*` links. Collection endpoints and credentials stay on the server. Try a clock and a single shortcut first.

```dotenv
PORTAL_MODULES=clock,github
NEXT_LINK_GITHUB='https://example.org/'
TZ=Europe/Paris
```

| Area | Integrations |
| --- | --- |
| System | Beszel · CPU · RAM · RAID · Storage · DSM · Dockhand |
| Connectivity and home | Freebox Delta · AirVPN · Gluetun · MyElectricalData · Open-Meteo |
| Libraries | Plex · Tautulli · Seerr · Radarr · Sonarr · BookOrbit · Deemix |
| Transfers and links | Seedbox · C411 · Agregarr · Cloudflare · Free TV · FreshRSS · GitHub · Homebridge · Posterizarr · Prowlarr |

[All variables](.env.example) · [Service requirements and caveats](docs/guide.md)

<img src="docs/weather.png" width="510" alt="Weather panel with synthetic data">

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

The [full Compose file](compose.yaml) runs a single image with one Rust collector and a dedicated Caddy server. Service excerpt

```yaml
services:
  next-portail:
    image: ghcr.io/mcflykid/next-portail:0.1.0
    ports:
      - "127.0.0.1:8080:8080"
```

## Operations and FAQ

- The portal has no built-in authentication. Terminate HTTPS at your proxy for remote access. Prefer read-only accounts.
- Missing a shortcut? Check its module ID and public link. Missing a measurement? Check its API settings. The raw Docker socket is never required.
- Before an upgrade, back up your volume, Compose file and private settings. Select an explicit version, then run `docker compose pull && docker compose up -d`. To roll back, restore the previous files, image and volume. See the [operator guide](docs/guide.md).

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Apache-2.0](LICENSE) · [Third-party notices](THIRD_PARTY.md) · [Icons](ICONS.md)
