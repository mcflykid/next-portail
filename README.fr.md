<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/identite/next-portail-sur-sombre.svg">
    <img alt="Next Portail" width="424" src="./docs/identite/next-portail.svg">
  </picture>
</h1>

[English](README.md) · **Français**

L’espace libre du NAS, les films arrivés ce matin, la pluie dans l’heure. Next Portail rassemble vos services en alvéoles autour d’une horloge. Touchez une tuile pour consulter le détail et gardez vos raccourcis à portée de main.

[Essayer en local](#installation) · [31 modules](#modules) · [Guide](docs/guide.md) · [Versions](https://github.com/mcflykid/next-portail/releases) · [Image Docker](https://github.com/mcflykid/next-portail/pkgs/container/next-portail)

![Grille de Next Portail en mode démonstration, avec des relevés et des services fictifs](docs/dashboard.png)

| Prévisions de la journée | Derniers ouvrages | État des services |
| --- | --- | --- |
| ![Météo sur téléphone](docs/weather.png) | ![Quatre bibliothèques de démonstration](docs/previews/bookorbit.png) | ![Bilan public de démonstration](docs/previews/alerts.png) |

**Un conteneur par défaut.** Le profil facultatif [Next Sonde](docs/sonde.md) isole la lecture du matériel. Rust collecte et filtre les données. Caddy sert le portail en français. La consultation est anonyme et chaque visiteur voit les mêmes informations. Par défaut, seul l’hôte y accède. Pour un portail public, choisissez les informations à partager avant de configurer le proxy HTTPS. L’accès aux [Réglages privés](docs/guide.md#accès-privé-aux-réglages) demande une connexion distincte.

Cette branche prépare la **0.5.0**. Le [Monitoring détaillé](docs/guide.md#monitoring-du-serveur) partage la session des Réglages. Les captures ci-dessus illustrent la démo précédente. Suivez les instructions de la version installée.

## Installation

Avec Docker Engine sous Linux et Compose v2, choisissez une [version publiée](https://github.com/mcflykid/next-portail/releases) compatible avec votre architecture et `PORTAL_APPDATA_DIR`. L’image 0.1.0 utilise un autre stockage. Prenez l’image et les deux fichiers de la même version.

1. Dans un dossier neuf, enregistrez [compose.yaml](compose.yaml) et le [modèle de variables](.env.example) sous les noms `compose.yaml` et `.env`.
2. Pour une démonstration sans clés ni appels aux services, remplacez ces deux lignes dans `.env`.

```dotenv
PORTAL_MODE=--demo
PORTAL_APPDATA_DIR=../appdata/next-portail-demo
```

3. Créez un dossier de données **neuf** appartenant à `1000:1000` en mode `0700`. Exécutez `install` avec les droits nécessaires, puis démarrez le portail.

```sh
chmod 600 .env
install -d -o 1000 -g 1000 -m 0700 ../appdata/next-portail-demo
docker compose config --quiet
docker compose pull
docker compose up -d
docker compose ps
```

Ouvrez [le portail local](http://127.0.0.1:8080). Les relevés et les destinations sont fictifs. La grille de démonstration compte 37 positions, dont l’horloge centrale. Horloge, Météo, Alertes et Réglages ont un liseré jaune permanent. La démo garde les modifications privées désactivées. Ajoutez [Alertes](docs/modules/alerts.md) à la liste `modules` du fichier `config.yaml` généré pour produire le bilan.

Pour [utiliser vos services](docs/guide.md#première-installation), passez à `--network` avec un **autre dossier de données**. Sans API, Horloge et Météo sont déjà présentes. Ajoutez des liens publics ou les modules de votre choix dans `config.yaml`. Les clés et les adresses de collecte restent dans `.env`.

Ajoutez `afficher: false` à l’entrée d’un module facultatif dans `config.yaml` pour [le désactiver sans perdre ses réglages](docs/guide.md#désactiver-un-module).

Choisissez [l’animation du fond et vos icônes](docs/guide.md#fonds-et-icônes-personnels). Les images placées dans le dossier de données survivent aux mises à jour.

## Modules

Chaque fiche propose un aperçu, les droits à prévoir et un exemple de configuration complet.

| Usage | Fiches |
| --- | --- |
| Au quotidien | [Horloge](docs/modules/clock.md) · [Météo](docs/modules/weather.md) · [Alertes](docs/modules/alerts.md) |
| Serveur | [CPU](docs/modules/cpu.md) · [RAM](docs/modules/ram.md) · [Stockage](docs/modules/storage.md) · [RAID](docs/modules/raid.md) · [DSM](docs/modules/dsm.md) · [Beszel](docs/modules/beszel.md) · [Dockhand](docs/modules/dockhand.md) |
| Réseau et maison | [Freebox](docs/modules/freebox-delta.md) · [AirVPN](docs/modules/airvpn.md) · [Cloudflare](docs/modules/cloudflare.md) · [Homebridge](docs/modules/homebridge.md) · [MyElectricalData](docs/modules/myelectricaldata.md) |
| Bibliothèques | [Plex](docs/modules/plex.md) · [Tautulli](docs/modules/tautulli.md) · [Seerr](docs/modules/seerr.md) · [Sorties](docs/modules/releases.md) · [Radarr](docs/modules/radarr.md) · [Sonarr](docs/modules/sonarr.md) · [Deemix](docs/modules/deemix.md) · [BookOrbit](docs/modules/bookorbit.md) |
| Transferts et outils | [Seedbox](docs/modules/c411.md) · [C411](docs/modules/c411-site.md) · [Agregarr](docs/modules/agregarr.md) · [Prowlarr](docs/modules/prowlarr.md) · [Posterizarr](docs/modules/posterizarr.md) |
| Services web | [Free TV](docs/modules/freetv.md) · [FreshRSS](docs/modules/freshrss.md) · [GitHub](docs/modules/github.md) |

Ouvrez le menu de **Réglages** par clic droit, appui long ou Maj + F10 pour retrouver les raccourcis publics sans connexion supplémentaire. Chaque destination conserve ses protections. Depuis la fenêtre d’une application, **Ouvrir** rejoint son interface. Les galeries de films, séries et albums utilisent les bibliothèques Plex. BookOrbit limite les lectures aux rubriques autorisées.

[Personnaliser la grille](docs/guide.md#personnaliser-la-grille) · [Exemple YAML](config.example.yaml) · [Variables](.env.example) · [Alertes et budgets](docs/alertes.md)

## Mise à jour

Sauvegardez la pile, l’image et les données à l’arrêt. Suivez la [procédure de mise à jour ou de migration](docs/guide.md#mise-à-jour) avant tout changement de version. Gardez une [copie restaurable](docs/restauration.md), particulièrement pour le passage depuis 0.1.0.

[Historique](CHANGELOG.md) · [Contribuer](CONTRIBUTING.md) · [Vérifications](https://github.com/mcflykid/next-portail/actions/workflows/check.yml) · [Sécurité](SECURITY.md) · [Apache 2.0](LICENSE) · [Crédits](THIRD_PARTY.md) · [Icônes](ICONS.md)
