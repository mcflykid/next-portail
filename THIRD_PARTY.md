# Ressources et licences

Le code original de Next Portail est sous [Apache-2.0](LICENSE). Les composants tiers conservent leurs licences. Le [Dockerfile](Dockerfile) place `LICENSE`, `ICONS.md`, `THIRD_PARTY.md`, `cargo.txt`, `rust-runtime.txt`, `caddy-go.txt` et `alpine-3.24.4-NOTICE.txt` dans `/usr/share/licenses/next-portail/`. Les liens relatifs de ce document renvoient au dépôt.

## Boîtiers des médias

Les quatre fichiers `site/portal/boitier-*.webp` sont des rendus originaux de modèles 3D créés pour Next Portail avec Blender. Les boîtiers et le livre sont fournis sans illustration. L’inscription typographique « Blu-ray » désigne le format. Les illustrations fictives de la démonstration sont distinctes des données de lecture.

## Composants Rust

L’[inventaire Cargo](licenses/cargo.txt) couvre par précaution tous les paquets tiers de [Cargo.lock](Cargo.lock), y compris les outils de compilation, les tests et les cibles étrangères. La présence d’un paquet dans cette liste ne prouve pas qu’il soit lié au binaire Linux.

Chaque entrée indique la version, l’empreinte de l’archive, l’expression de licence du manifeste et les chemins des mentions trouvées. Les textes identiques sont réunis par SHA-256, sans changer leurs octets.

- **Licences multiples.** Conserver les conditions cumulatives. Pour `encoding_rs`, voir aussi `LICENSE-WHATWG`. Pour `ring`, consulter `LICENSE-BoringSSL`, `LICENSE-other-bits` et les mentions de `fiat` et `once_cell`. Les textes intégrés de `granit-parser` et `ureq` figurent également dans l’inventaire.
- **Cible UEFI.** L’archive `r-efi` 7.2.0 fournit `AUTHORS` et déclare trois options de licence sans en joindre le texte intégral. Cette dépendance est conditionnelle à UEFI. Avant de distribuer une telle cible, consulter la section de licence du `README.md` de cette version et joindre les textes nécessaires.
- **Données embarquées.** Le portail compile [SQLite](https://www.sqlite.org/copyright.html) via `libsqlite3-sys`. La déclaration de domaine public de SQLite et la licence MIT des liaisons Rust ont des périmètres différents. Consulter également les notices des fuseaux horaires `jiff-tzdb` et des certificats racines `webpki-roots`.

La [bibliothèque standard, les objets de liaison et musl](licenses/rust/rust-runtime.txt) livrés avec [Rust 1.101.0](https://github.com/rust-lang/rust/blob/1.101.0/COPYRIGHT) ont leur propre recueil. La [procédure de contrôle](licenses/rust/README.md) distingue les deux cibles Linux, les versions corrigées du code de [musl](https://musl.libc.org/) fourni par Rust et les paquets système de chaque image.

## Serveur et système

[Caddy 2.11.9](https://github.com/caddyserver/caddy/blob/v2.11.9/LICENSE) est sous Apache-2.0. Les [mentions du serveur](licenses/caddy-go.txt) couvrent [Go](https://go.dev/LICENSE) 1.27.3 et 147 modules, dont Caddy. Les références indiquent les archives et leurs empreintes. Consulter aussi les [dépendances déclarées](https://github.com/caddyserver/caddy/blob/v2.11.9/go.mod) et la [construction de l’image officielle](https://github.com/caddyserver/caddy-docker).

La [notice Alpine](licenses/alpine-3.24.4-NOTICE.txt) couvre les 32 [paquets](https://pkgs.alpinelinux.org/) de la base finale et deux bibliothèques nécessaires à la construction de BusyBox. Les deux architectures utilisent les mêmes versions. Pour obtenir les sources, les [recettes Alpine](https://github.com/alpinelinux/aports), les correctifs et les réglages de compilation, y compris ceux de [BusyBox](https://busybox.net/license.html), télécharger l’archive de la version qui correspond à l’image.

Les deux archives de la version 0.5.22 doivent être jointes à sa préversion publique. Les sources du Portail conservent la même empreinte que pour la 0.4.0. Pour Next Sonde, conserver également le complément décrit plus bas.

- [Sources Alpine 3.24.4 pour Next Portail 0.5.22](https://github.com/mcflykid/next-portail/releases/download/v0.5.22/alpine-3.24.4-sources.tar) · 82 585 600 octets, pour Linux amd64 et arm64.
- SHA-256 `36b766d8b177c258fb621fe93cf2f6eddfdccdd82ff4adb751f2d0b57b40fdd3`.

Le [kit de vérification](tools/sources/kit/USAGE.md) permet de contrôler l’archive et de reconstruire la notice sans réseau. Copier `tools/sources/kit`, `tools/sources/KIT-SHA256SUMS`, les deux notices Alpine et Caddy et l’archive dans un même répertoire privé avant de suivre les commandes du kit. Le fichier `kit/README.fr.md` est le modèle du guide placé dans l’archive. Ces outils sont réservés au contrôle de la distribution. Le portail ne les exécute jamais.

## Next Sonde

Les [19 paquets APK](tools/sources/sonde/packages.tsv) sont communs aux deux architectures de la sonde. Seize sont déjà couverts par l’archive Alpine du Portail. Le [complément de sources](https://github.com/mcflykid/next-portail/releases/download/v0.5.22/alpine-3.24.4-sonde-sources.tar) de 102 512 640 octets contient les archives de smartmontools 7.5 et GCC 15.2.0, les recettes Alpine, leurs correctifs et les mentions de licence. Son empreinte SHA-256 est `4028f50b2fdada184721afe4316948019029ff019f6f011b35bb92bdf725b470`. Distribuer les deux archives ensemble avant les images.

La [notice de la sonde](licenses/alpine-3.24.4-sonde-NOTICE.txt) accompagne celle d’Alpine et les notices Rust sous `/usr/share/licenses/next-sonde/`. Elle précise notamment les licences de `smartmontools`, de `libgcc` et de `libstdc++`. Consulter les textes applicables, dont la [GPL, section 3](https://spdx.org/licenses/GPL-2.0-or-later.html) et l’[exception des bibliothèques d’exécution GCC](https://spdx.org/licenses/GCC-exception-3.1.html). Les versions et sommes des dépendances Rust de la sonde doivent se retrouver dans l’inventaire Cargo du Portail.

Le [complément du kit](tools/sources/sonde/assemble.py) réutilise le lecteur de recettes Alpine et le format du kit commun. Il vérifie les empreintes des fichiers, le lien entre versions et recettes, les sommes SHA-512 des sources et les notices, sans exécuter les recettes. Depuis la racine du dépôt, après avoir réservé un dossier privé vide `$OUT`, utiliser `python3 -B -I tools/sources/sonde/assemble.py --cache "$OUT/cache" --network --build "$OUT/alpine-3.24.4-sonde-sources.tar" --notices "$OUT/NOTICE.txt"`. Retirer `--network` pour réutiliser un cache vérifié. Comparer les deux empreintes imprimées à celles de [distribution.mjs](scripts/distribution.mjs). Le script refuse de remplacer un fichier de sortie.

## Interface et démonstration

[ICONS.md](ICONS.md) détaille les pictogrammes, les marques, la cloche Alertes et les 28 jaquettes synthétiques intégrées au binaire. Les contours de la carte VPN proviennent des données du domaine public de [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/). La carte ne charge aucune tuile distante. Les polices viennent du système du visiteur.

Le navigateur utilise le JavaScript du dossier [site](site). [Playwright](package-lock.json) sert aux essais et à la création des illustrations. Le conteneur ne reçoit ni les paquets Node ni les navigateurs de test.

## Vérification hors ligne

Depuis la racine, `node scripts/licenses.mjs` rapproche l’inventaire du verrou, contrôle les empreintes des textes et vérifie les ressources citées dans `ICONS.md`, les notices, les outils de provenance et les bases épinglées. Exécuter aussi `node --test tests/licenses.test.mjs`.

Pour comparer les notices aux archives d’un cache Cargo complet, garder les [métadonnées](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html) dans un fichier privé temporaire. Elles peuvent contenir des chemins locaux.

```sh
(
  set -eu
  umask 077
  metadata=$(mktemp)
  trap 'rm -f -- "$metadata"' EXIT
  cargo metadata --offline --locked --format-version 1 > "$metadata"
  node scripts/licenses.mjs --check "$metadata"
)
```

Après modification du verrou, ajouter `node scripts/licenses.mjs --write "$metadata"` juste avant la commande `--check`. Relire le diff, notamment les nouveaux formats de notices et les en-têtes de fichiers sources.

## Avant chaque publication

Recouper les composants du Portail et de la sonde avec leurs inventaires, vérifier les mentions, puis contrôler la disponibilité et l’empreinte des deux archives publiques avant de diffuser les images. Pour une nouvelle base, revoir chaque périmètre et fournir les sources correspondantes. Conserver les archives des versions déjà livrées.

Ces contrôles documentaires ne constituent pas une garantie juridique.
