# Ressources et licences

Le code original de Next Portail est sous [Apache-2.0](LICENSE). Les composants tiers conservent leurs licences. Le [Dockerfile](Dockerfile) place `LICENSE`, `ICONS.md`, `THIRD_PARTY.md` et `cargo.txt` dans `/usr/share/licenses/next-portail/`. Les liens relatifs de ce document renvoient au dépôt.

## Composants Rust

L’[inventaire Cargo](licenses/cargo.txt) couvre par précaution tous les paquets tiers de [Cargo.lock](Cargo.lock), y compris les outils de compilation, les tests et les cibles étrangères. La présence d’un paquet dans cette liste ne prouve pas qu’il soit lié au binaire Linux.

Chaque entrée indique la version, l’empreinte de l’archive, l’expression de licence du manifeste et les chemins des mentions trouvées. Les textes identiques sont réunis par SHA-256, sans changer leurs octets.

- **Licences multiples.** Conserver les conditions cumulatives. Pour `encoding_rs`, voir aussi `LICENSE-WHATWG`. Pour `ring`, consulter `LICENSE-BoringSSL`, `LICENSE-other-bits` et les mentions de `fiat` et `once_cell`. Les textes intégrés de `granit-parser` et `ureq` figurent également dans l’inventaire.
- **Cible UEFI.** L’archive `r-efi` 7.2.0 fournit `AUTHORS` et déclare trois options de licence sans en joindre le texte intégral. Cette dépendance est conditionnelle à UEFI. Avant de distribuer une telle cible, consulter la section de licence du `README.md` de cette version et joindre les textes nécessaires.
- **Données embarquées.** Le portail compile [SQLite](https://www.sqlite.org/copyright.html) via `libsqlite3-sys`. La déclaration de domaine public de SQLite et la licence MIT des liaisons Rust ont des périmètres différents. Consulter également les notices des fuseaux horaires `jiff-tzdb` et des certificats racines `webpki-roots`.

## Interface et démonstration

[ICONS.md](ICONS.md) détaille les pictogrammes, les marques, la cloche Alertes et les 28 jaquettes synthétiques intégrées au binaire. Les contours de la carte VPN proviennent des données du domaine public de [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/). La carte ne charge aucune tuile distante. Les polices viennent du système du visiteur.

Le navigateur utilise le JavaScript du dossier [site](site). [Playwright](package-lock.json) sert aux essais et à la création des illustrations. Le conteneur ne reçoit ni les paquets Node ni les navigateurs de test.

## Vérification hors ligne

Depuis la racine, `node scripts/licenses.mjs` rapproche l’inventaire du verrou, contrôle les empreintes des textes et vérifie les ressources citées dans `ICONS.md`. Exécuter aussi `node --test tests/licenses.test.mjs`.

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

## Points à contrôler avant publication

L’inventaire Cargo ne couvre pas toute l’image. Pour chaque architecture, vérifier les versions réellement livrées et réunir les mentions, licences et sources correspondantes lorsqu’elles sont requises.

- Contrôler les bibliothèques liées par [Rust](https://github.com/rust-lang/rust/blob/1.101.0/COPYRIGHT) et les composants de [musl](https://musl.libc.org/).
- Le serveur [Caddy 2.11.9](https://github.com/caddyserver/caddy/blob/v2.11.9/LICENSE) est sous Apache-2.0. Vérifier séparément [Go](https://go.dev/LICENSE), les [modules de Caddy](https://github.com/caddyserver/caddy/blob/v2.11.9/go.mod) et le contenu de l’[image officielle](https://github.com/caddyserver/caddy-docker).
- Examiner les [paquets Alpine](https://pkgs.alpinelinux.org/), leurs [recettes de construction](https://github.com/alpinelinux/aports) et les [conditions de redistribution de BusyBox](https://busybox.net/license.html) si ce dernier est présent.

Ces contrôles documentaires ne constituent pas une garantie juridique.
