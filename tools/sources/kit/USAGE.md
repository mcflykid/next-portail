# Reproduire et contrôler les sources des deux bases Alpine

Ce kit couvre le contenu commun des paquets Alpine 3.24.4 des bases Linux amd64 et arm64 vérifiées. Les archives de construction et les notices des compléments utmps et skalibs font partie du même ensemble. Le contrôle de Caddy et Go compare des empreintes indépendantes de l’archive de sources Alpine.

Utiliser Python standard 3.9 ou ultérieur dans un répertoire privé hors dépôt contenant le dossier `kit`. Les contrôles ont été réalisés avec Python 3.9.6 et curl 8.14.1. Conserver les octets de chaque fichier. Vérifier les SHA-256 diffusés par un canal de confiance avant usage. Les scripts ne lancent ni les recettes, ni les binaires de l’image, ni les scripts des archives.

## Vérification hors ligne

```sh
umask 077
shasum -a 256 -c KIT-SHA256SUMS
python3 -B -I kit/assemble.py --check alpine-3.24.4-sources.tar
python3 -B -I kit/test_sources.py --from-archive alpine-3.24.4-sources.tar --go-notice caddy-go.txt
```

Le test réassemble dans un dossier temporaire du répertoire courant, compare les empreintes des sources et de la notice Alpine, puis exige le refus de 17 altérations. Il utilise environ 84 Mo de disque libre. Le texte Caddy/Go fourni séparément est contrôlé par son empreinte lorsqu’on passe l’option `--go-notice`.

## Reconstruire sans écraser un fichier existant

Pour réassembler à partir de la seule archive déjà contrôlée et du kit, utiliser des noms de sortie libres. Les deux sorties doivent avoir les mêmes empreintes que celles distribuées.

```sh
python3 -B -I kit/assemble.py --from-archive alpine-3.24.4-sources.tar --build copie.tar --notices copie.txt
cmp copie.tar alpine-3.24.4-sources.tar
cmp copie.txt alpine-3.24.4-NOTICE.txt
```

Pour reconstruire indépendamment depuis les 45 ressources sources, les noms dans le cache sont les SHA-256 des URL. Le cache contient 22 archives de recettes, 21 entrées externes et deux réponses de SPDX sur GitHub. Un cache complet permet la commande suivante sans réseau.

```sh
python3 -B -I kit/assemble.py --cache cache --build rebuilt.tar --notices rebuilt.txt
python3 -B -I kit/test_sources.py --cache cache --go-notice caddy-go.txt
```

Ajouter `--download` à la commande de construction uniquement pour obtenir les fichiers absents. Cette option utilise curl en HTTPS sans redirection et vérifie chaque entrée. Les sources de skalibs 2.14.5.0 proviennent de [skarnet.org](https://skarnet.org/software/skalibs/skalibs-2.14.5.0.tar.gz). Le miroir Alpine v3.24 a renvoyé 404 pour cette version. Un changement du format d’archive du serveur ou une indisponibilité peut interrompre cette collecte. Conserver l’archive livrée pour les destinataires.

Le fichier `go-modules.lock` est une table de 147 lignes telle qu’observée sur les deux binaires Caddy. Chaque ligne donne la somme Go `h1:`, la version et le nom du module, séparés par des tabulations. Le vérificateur compare ces trois champs pour toutes les dépendances, dans l’ordre du binaire.

## Comparer une image finale

Utiliser un tar sauvegardé, non compressé extérieurement, au format OCI avec un manifeste unique, index.json, blobs SHA-256 et couches gzip ou brutes. Le contrôleur recoupe le manifest.json Docker si présent. Il lit en mémoire uniquement. Indiquer l’empreinte SHA-256 de l’archive connue au préalable et, si disponible, celle du manifeste individuel réellement exporté, en 64 caractères hexadécimaux minuscules. Le digest de l’index multiarchitecture et celui de l’image de base ne conviennent pas à la place du manifeste de l’image finale.

```sh
python3 -B -I kit/image_check.py \
  --arch "$ARCH" --image "$ARCHIVE" --sha256 "$ARCHIVE_SHA256" \
  --manifest "$MANIFEST_SHA256" --strict-compression \
  --alpine-notice "$CHEMIN_ALPINE_DANS_IMAGE" --go-notice "$CHEMIN_GO_DANS_IMAGE"
```

Lancer la comparaison une fois avec `ARCH=amd64`, puis avec `ARCH=arm64`. Renseigner les chemins effectifs des deux fichiers ordinaires de mentions dans l’image. Pour une base avant ajout des notices, omettre les deux options de chemin. Le résultat `notices_checked` permet de distinguer les deux situations. Une vérification des deux fichiers doit donner 2. Leur emplacement et l’accès à l’archive de sources restent à vérifier du côté des destinataires.

Le contrôle compare les cinq couches de base aux cinq empreintes décompressées du gel, puis 28 fichiers par architecture et les champs publics des 32 paquets. L’option `--strict-compression` exige aussi les cinq empreintes compressées. En cas de recompression, une exécution sans l’option indique les écarts dans `repacked` tout en contrôlant les contenus décompressés. Les suppressions de calques, le remplacement de fichiers de la base hors configuration Caddy et les entrées de suppression Docker provoquent un refus. Une différence nécessite une revue du périmètre et des sources concernées.

Le contrôleur vérifie 1 084 lignes de configuration BusyBox, les entrées DT_NEEDED, les références aux sockets utmps, Go 1.27.3 sans CGO, les 147 modules et leurs empreintes h1, et les 117 couples position et longueur associés aux empreintes des certificats de secours. Les positions dans les binaires sont propres aux deux versions contrôlées. Les tableaux [go-modules.lock](go-modules.lock) et [roots.tsv](roots.tsv) proviennent du gel de Caddy v2.11.9 et du fichier bundle.go de [la révision du module de secours](https://github.com/golang/crypto/tree/30a33513ff6dc70af58e35680e54167d239ce419/x509roots/fallback). Le champ `bundle_sha256` porte sur le lot DER complet.

Ce contrôle vise la réutilisation des notices et des sources de la base. Il ne valide ni le code du portail, ni la provenance de ses dépendances compilées, ni la livraison des fichiers. Les limites de lecture sont de 512 Mio pour le tar extérieur, de 64 couches et de 128 Mio par couche. Les exports avec d’autres structures ou un algorithme de compression différent nécessitent une revue séparée.
