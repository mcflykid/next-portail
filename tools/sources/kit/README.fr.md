# Sources des composants Alpine Linux 3.24.4 pour linux/amd64 et linux/arm64

Cette archive fournit les sources et les notices des 32 paquets énumérés dans [packages.tsv](packages.tsv). Elle couvre les 20 répertoires de recettes correspondants dans [Alpine aports](https://github.com/alpinelinux/aports). Les noms correspondants dans Alpine sont x86_64 et aarch64. Les conditions de redistribution de chaque composant restent applicables.

- [packages.tsv](packages.tsv) donne le nom, la version, la licence déclarée, le nom de la recette et sa révision. Plusieurs paquets proviennent de la même recette.
- [build.tsv](build.tsv) donne, pour deux dépendances de construction de BusyBox, le nom, la version, la licence déclarée et la révision du dépôt aports consultée. Elles s’ajoutent aux 20 origines des paquets installés.
- [aports/main](aports/main) contient les recettes, configurations, correctifs et scripts d’installation dans leur état à la révision indiquée. Chaque sous-répertoire a sa propre révision. Les dépendances de compilation et les outils de construction sont décrits dans les recettes.
- [distfiles](distfiles) contient les 21 fichiers externes issus du [miroir Alpine](https://distfiles.alpinelinux.org/distfiles/v3.24/) et du [site de skalibs](https://skarnet.org/software/skalibs/skalibs-2.14.5.0.tar.gz), sous les noms utilisés par les recettes. Les fichiers sources restent dans leur format d’origine.
- [sources.tsv](sources.tsv) donne les liens des archives de recettes et des fichiers externes. Le champ SHA-512 des archives de recettes porte un tiret. Les empreintes des fichiers individuels, les identifiants des objets Git et les SHA-512 fournis par les éditeurs des recettes figurent dans [alpine.lock.json](alpine.lock.json).
- [NOTICE.txt](NOTICE.txt) regroupe les mentions et donne les emplacements des fichiers. Les textes de référence MIT et MPL 2.0 proviennent de [SPDX v3.27.0](https://github.com/spdx/license-list-data/tree/v3.27.0/text).

## Retrouver les sources d’un paquet

Pour BusyBox 1.37.0-r31, consulter [APKBUILD](aports/main/busybox/APKBUILD), [busyboxconfig](aports/main/busybox/busyboxconfig) et les correctifs du même répertoire. La recette place la configuration de la variante dynamique dans `.config` puis lance `silentoldconfig`. La configuration fournie ici est celle du dépôt Alpine. Le code de la version amont se trouve dans [busybox-1.37.0.tar.bz2](distfiles/busybox-1.37.0.tar.bz2). Le programme ssl_client est fourni par [ssl_client.c](aports/main/busybox/ssl_client.c).

Pour les paquets fournis par Alpine sans archive amont distincte, consulter le répertoire de la recette. Les fichiers protocols-6.4 et services-6.4 utilisés par alpine-baselayout se trouvent dans [distfiles](distfiles). Le seul lien symbolique des recettes associe `alpine-baselayout.post-upgrade` à `alpine-baselayout.post-install` dans le même répertoire.

## Dépendances de construction de BusyBox

Les journaux Alpine de BusyBox 1.37.0-r31 pour [x86_64](https://build.alpinelinux.org/buildlogs/build-edge-x86_64/main/busybox/busybox-1.37.0-r31.log) et [aarch64](https://build.alpinelinux.org/buildlogs/build-edge-aarch64/main/busybox/busybox-1.37.0-r31.log) répertorient utmps 0.1.3.2-r0 et skalibs 2.14.5.0-r0. Le verrou conserve les empreintes des journaux consultés. Les deux recettes complémentaires sont celles de la révision aports indiquée pour BusyBox. Les sources et les notices de ces bibliothèques sont jointes. Les documents originaux de skalibs, y compris les conditions de diffusion de sa documentation dans doc/license.html, sont conservés sans modification dans son archive amont.

## Vérifier l’intégrité

Comparer d’abord l’empreinte SHA-256 de l’archive à la valeur diffusée avec l’image. Après ouverture dans un répertoire vierge, `sha256sum -c SHA256SUMS` vérifie les fichiers ordinaires. Le lien symbolique est décrit dans le manifeste. Aucune exécution des recettes n’est nécessaire pour ces contrôles.
