# Sauvegarder, migrer et restaurer Next Portail

[Guide](guide.md) · [Compose](../compose.yaml) · [Prototype 0.1.0](../scripts/previous-release.json) · [Recette sur copie](../scripts/rehearse.sh)

**Gardez toujours trois ensembles séparés** pendant une opération. Le premier est l’installation arrêtée, le deuxième sa sauvegarde vérifiée et le troisième la copie de travail. Ne démarrez jamais un collecteur sur la sauvegarde. Toute bascule doit pouvoir revenir à l’image, à la pile et aux données d’une même date.

**La 0.4.0 est le premier point de restauration applicatif.** La 0.1.0 est un prototype qui sert à préparer la migration. Protégez son image, sa pile et ses fichiers pendant toute l’opération. Avant de retirer un ancien artefact, vérifiez l’intégrité de la sauvegarde 0.4.0 et le démarrage effectif de sa copie. Conservez les sauvegardes utiles.

Les chemins d’un volume ou d’un montage appartiennent à l’hôte du moteur Docker. Les exemples ci-dessous supposent une pile et un moteur sur le même hôte Linux. Si vous pilotez un moteur distant, sauvegardez les données du côté du moteur. Seuls les contrôles d’identité et les copies utilisent les outils de l’hôte. Compose reste responsable du démarrage et de l’arrêt.

## Avant de changer de version

1. Relevez en privé le projet Compose, le mode, le port, le volume ou le dossier monté, le fuseau, les protections du proxy et la date UTC. Vérifiez le contexte Docker. Identifiez l’image du **conteneur actif**, même si la pile mentionne `latest`.
2. Conservez l’image pour l’architecture utilisée, sa version, sa révision Git, l’empreinte de l’index publié, celle du manifeste de plateforme et l’identifiant local. Recoupez-les avec la publication retenue. Ne déduisez pas le contenu d’une ancienne image de l’étiquette actuelle. La [référence de reprise 0.4.0](../scripts/rollback-release.json) identifie l’index public et les deux manifestes Linux amd64 et arm64. La [référence 0.1.0](../scripts/previous-release.json) reste réservée au test de migration du prototype.
3. Conservez les images, les piles et les versions de schéma associées à chaque sauvegarde. Vérifiez que l’image retenue pour la reprise est disponible localement, par empreinte. Pour la migration du prototype, préparez la 0.4.0 avant toute interruption.
4. Répétez d’abord la migration et la restauration de la version cible sur un banc isolé, sans publication de port, sans accès réseau aux services, sans identifiant réel, sans envoi et sans dépense. Réservez des noms de projet et de stockage distincts. N’exécutez jamais les scripts de recette sur l’installation en service.

## Sauvegarde à l’arrêt

Depuis le dossier de pile, ouvrez un shell dédié avec les droits de lecture nécessaires. Les blocs de cette section partagent la variable `copie`. L’exemple utilise un emplacement privé hors de la pile, des données et de tout dépôt. Prévoyez assez d’espace pour au moins deux copies. La [sélection Compose](https://docs.docker.com/reference/cli/docker/compose/ps/) inclut les conteneurs arrêtés. Si le service en compte plusieurs ou n’en compte aucun, identifiez la pile et l’instance à sauvegarder avant de poursuivre.

```sh
set -eu
umask 077
conteneur=$(docker compose ps --all -q next-portail)
case "$conteneur" in ''|*[!0-9a-f]*) exit 1 ;; esac
test "${#conteneur}" -eq 64
copie=$(mktemp -d "$PWD/../sauvegarde-portail.XXXXXXXX")
mkdir "$copie/pile" "$copie/donnees"
image=$(docker inspect --type container --format '{{.Image}}' "$conteneur")
date -u '+%Y-%m-%dT%H:%M:%SZ' > "$copie/version.txt"
docker image inspect --format '{{.Id}} {{.Os}}/{{.Architecture}} {{json .RepoDigests}}' "$image" >> "$copie/version.txt"
docker compose stop next-portail
selection=$(docker compose ps --all -q next-portail)
test "$selection" = "$conteneur"
actif=$(docker inspect --type container --format '{{.State.Running}}' "$conteneur")
test "$actif" = false
cp -p compose.yaml .env "$copie/pile/"
```

Complétez `version.txt` avec les références vérifiées, le format de stockage et la date de l’arrêt. Gardez séparément les éventuels fichiers de l’ancienne installation et les protections du proxy. Un ancien Caddyfile n’est pas requis pour restaurer la pile moderne. Si vous en trouvez un, conservez-le avec l’ancienne pile.

La copie de la pile contient `compose.yaml` et `.env`, **y compris les secrets inscrits dans ces fichiers**. Gardez `.env` en mode `0600`. Les fichiers externes montés sous `/run/secrets`, les éventuels fichiers Compose supplémentaires et les variables fournies par le shell ne figurent pas dans cette copie ni dans son manifeste. Conservez-les séparément dans votre stockage privé et vérifiez que vous pourrez rétablir les [accès nécessaires](guide.md#secrets).

### Installation avec appdata

Copiez **tout** le dossier privé indiqué par `PORTAL_APPDATA_DIR`, fichiers cachés compris. Ici le chemin du modèle est utilisé. Adaptez-le avant exécution. Le dossier `/out` moderne est temporaire.

```sh
cp -a ../appdata/next-portail/. "$copie/donnees/"
test -s "$copie/donnees/config.yaml"
test -s "$copie/donnees/portail.sqlite3"
test -f "$copie/donnees/.portal.lock"
```

Vérifiez que le dossier appartient à `1000:1000` en mode `0700` et que les trois fichiers sont des fichiers ordinaires sans lien, en mode `0600`, appartenant au même utilisateur. Le verrou peut être vide. Si un journal SQLite subsiste, préservez-le avec la base et examinez cet arrêt sur copie. Ne réparez jamais les fichiers d’origine en place.

À partir de la 0.5.0, gardez également la base privée `monitoring.sqlite3` et son éventuel journal avec la copie à l’arrêt. Appliquez-lui le même contrôle de fichier ordinaire privé en mode `0600`. Vérifiez séparément sa présence et sa lisibilité lors de la restauration. Une sauvegarde antérieure à la 0.5.0 peut ne pas contenir cette base. Le monitoring commence alors un historique vide.

Si le propriétaire a masqué des alertes, préservez également `.alertes-masquees.json` et ses droits privés. Sans ce fichier, des incidents en cours peuvent redevenir visibles. La session du navigateur est invalidée au redémarrage. Si Next Sonde est configurée, conservez séparément la référence de son image et les compléments privés de la pile. La sonde conserve ses relevés en mémoire. La reprise sur la 0.4.0 utilise la sauvegarde et la pile correspondantes, sans brancher la sonde ni copier les fichiers de la version suivante dans cette sauvegarde.

La base SQLite du portail utilise le **schéma 4** et `config.yaml` reste en **version 1**. La base conserve la dernière configuration valide, des relevés, les fiches associées, les dates de tentative et de réussite et un historique limité. Elle contient aussi les repères privés propres à cette installation qui permettent de vérifier l’origine des données. Gardez la base entière avec son dossier. Ne publiez ni ces fichiers ni leur sauvegarde.

À la reprise, seules les données vérifiables pour les accès actifs peuvent être réutilisées. Le passage du schéma 3 au schéma 4 conserve les anciennes mesures en privé sans les attribuer aux accès actuels. Ces mesures peuvent ensuite expirer ou être remplacées. Une fiche, une date ou une comparaison peut donc manquer malgré un manifeste correct.

### Volume de la version 0.1.0

Pour cette version uniquement, `PORTAL_VOLUME` nomme un volume monté sur `/out`. Conservez le volume original et le conteneur arrêté. Employez [la commande de copie de Docker](https://docs.docker.com/reference/cli/docker/container/cp/) avec l’identifiant contrôlé, vers le dossier vide du client. Le suffixe `/.` inclut les entrées cachées.

```sh
docker cp -a "$conteneur":/out/. "$copie/donnees/"
test -s "$copie/donnees/.next-portal-rust"
test -s "$copie/donnees/cadrans.json"
```

Si la copie du montage est inaccessible, utilisez une sauvegarde à froid du volume via votre outil habituel. Dans les deux cas, vérifiez l’inventaire et les droits sur l’hôte de destination. L’option d’archivage ne dispense pas de contrôler le propriétaire après transfert. N’utilisez pas `docker compose down -v`.

## Empreintes et vérification

Conservez la sauvegarde en privé. Définissez cette fonction dans le shell de sauvegarde puis à nouveau lors de la restauration. Elle refuse les liens et fichiers spéciaux et calcule les empreintes des fichiers ordinaires, entrées cachées comprises.

```sh
inventaire_portail() (
  set -eu
  cd "$1"
  test -s pile/compose.yaml
  test -s pile/.env
  test -s version.txt
  test -d donnees
  inattendus=$(find pile donnees version.txt ! -type d ! -type f -print)
  test -z "$inattendus"
  sommes=$(find pile donnees version.txt -type f -exec sha256sum {} +)
  printf '%s\n' "$sommes" | LC_ALL=C sort
)
```

Créez le manifeste une seule fois après la copie. Conservez les 64 caractères de son empreinte dans un emplacement protégé **distinct**.

```sh
set -eu
test ! -e "$copie/manifeste.sha256"
inventaire_portail "$copie" > "$copie/manifeste.sha256"
(
  cd "$copie"
  sha256sum -c manifeste.sha256 > /dev/null
  sha256sum manifeste.sha256
)
```

Avant toute restauration, renseignez `copie` avec le chemin absolu de la sauvegarde et `empreinte` avec les 64 caractères conservés à part. Depuis un emplacement de travail privé, créez un dossier de reprise neuf. Vérifiez la copie avant toute modification. Arrêtez-vous à la première erreur.

```sh
set -eu
umask 077
: "${copie:?Renseignez le chemin de la sauvegarde}"
: "${empreinte:?Renseignez la somme SHA-256 indépendante}"
verifier_portail() (
  set -eu
  cd "$1"
  test -s manifeste.sha256
  test ! -L manifeste.sha256
  controle=$(sha256sum manifeste.sha256)
  test "$controle" = "$empreinte  manifeste.sha256"
  inventaire=$(inventaire_portail .)
  attendu=$(cat manifeste.sha256)
  test "$inventaire" = "$attendu"
)
verifier_portail "$copie"
travail=$(mktemp -d "$PWD/reprise-portail.XXXXXXXX")
cp -a "$copie/pile" "$copie/donnees" "$copie/version.txt" "$copie/manifeste.sha256" "$travail/"
verifier_portail "$travail"
```

Un manifeste absent ou altéré et un fichier manquant, modifié ou supplémentaire doivent bloquer la reprise. Vérifiez aussi les droits, qui ne sont pas inclus dans les empreintes de contenu. Ne régénérez jamais le manifeste d’un ensemble suspect pour le faire accepter.

## Migrer depuis 0.1.0

1. Vérifiez la [sauvegarde de l’ancien volume](#volume-de-la-version-010). Gardez le volume `PORTAL_VOLUME` arrêté, sans le renommer, le modifier ou le réutiliser pour la nouvelle version.
2. Préparez un **nouveau dossier de pile** à partir du Compose et du modèle `.env` de la version cible. Reportez le mode d’origine, les ports, `TZ` et les autorisations nécessaires. Vérifiez les anciennes valeurs `PORTAL_MODULES`, `NEXT_LINK_*` et `NEXT_REFRESH_*` avant le premier démarrage. Corrigez les liens qui contiennent une requête, un fragment ou une donnée confidentielle.
3. Créez un **nouveau dossier privé** sur l’hôte du moteur, vide, en mode `0700` et appartenant à `1000:1000`. Indiquez son chemin dans `PORTAL_APPDATA_DIR`. Depuis la copie de travail vérifiée, copiez uniquement `.next-portal-rust` et `cadrans.json` dans ce dossier. Vérifiez leur contenu par empreinte et donnez à `1000:1000` les droits de lecture en mode `0600`.
4. Le marqueur doit correspondre au mode d’origine. Un fichier `cadrans.json` valide permet de reprendre le début des incidents reconnus. Les anciennes fiches et jaquettes ne prouvent pas les droits actuels et ne sont pas importées. Le serveur constitue une nouvelle base et génère `config.yaml`. Vérifiez les deux entrées obligatoires du YAML (Horloge et Météo), les quatre tuiles natives à l’écran (Horloge, Météo, Alertes et Réglages), les liens, les intervalles et les [bibliothèques BookOrbit](modules/bookorbit.md), à autoriser explicitement.
5. Contrôlez le démarrage sur la copie. Sauvegardez ensuite la pile 0.4.0 et son stockage complet à l’arrêt. Restaurez le tout dans des emplacements distincts, vérifiez les empreintes, puis démarrez cette restauration sur la même image 0.4.0. Contrôlez le schéma SQLite, les réglages, les relevés repris et les ressources attendues après démarrage. Confirmez que les fichiers du prototype sont inchangés. Conservez-les dans leur propre archive.

## Tester la restauration

Sur le banc, utilisez uniquement une sauvegarde de démonstration ou des données synthétiques du mode visé. Une sauvegarde de production reste dans son périmètre privé. Vérifiez son intégrité hors ligne. Ne transmettez jamais les fichiers privés au banc, à une revue ou à un dépôt.

- Restaurez le couple `compose.yaml` et `.env` dans un dossier de pile neuf et les données vérifiées vers un stockage distinct. Réglez `PORTAL_APPDATA_DIR` sur cette copie et vérifiez `1000:1000`, `0700` et les fichiers privés en `0600`.
- Utilisez un nom de projet de test distinct et l’image locale du manifeste vérifié, sans compilation ni nouveau téléchargement. Dans la copie Compose du banc uniquement, retirez les ports publiés et les réseaux attachés, puis imposez `network_mode: none`. Gardez l’utilisateur, les montages privés, la racine en lecture seule, toutes les capacités retirées et `no-new-privileges`. Désactivez les notifications et les fournisseurs facultatifs.
- Depuis le dossier de pile restauré, définissez `DOCKER_CONTEXT` pour le banc, `projet` pour le projet de test et `travail` pour le dossier de reprise vérifié. Contrôlez séparément la version et les empreintes de la publication. La deuxième ligne de `version.txt` identifie l’image locale et sa plateforme.

### Démarrer avec l’image sauvegardée

Utilisez cette procédure sur une copie de la 0.4.0 ou d’une version ultérieure. Le fichier supplémentaire fixe l’image après résolution de la pile, même si `latest` a changé. Gardez-le avec la pile restaurée et réutilisez la même commande `compose_reprise` pour la suite. Si la pile requiert d’autres fichiers Compose, ajoutez leurs options `-f` avant la surcharge d’image et vérifiez les montages et les protections du service avant le démarrage.

```sh
set -eu
umask 077
: "${DOCKER_CONTEXT:?Sélectionnez le contexte vérifié}"
: "${projet:?Indiquez un nouveau projet de reprise}"
: "${travail:?Indiquez la copie vérifiée}"
unset DOCKER_HOST
export DOCKER_CONTEXT
image=$(awk 'NR==2 {print $1}' "$travail/version.txt")
plateforme=$(awk 'NR==2 {print $2}' "$travail/version.txt")
printf '%s\n' "$image" | grep -Eq '^sha256:[0-9a-f]{64}$'
case "$plateforme" in linux/amd64|linux/arm64) ;; *) exit 1 ;; esac
surcharge=$(mktemp "$PWD/image-reprise.XXXXXXXX")
printf 'services:\n  next-portail:\n    image: "%s"\n' "$image" > "$surcharge"
compose_reprise() {
  docker compose -p "$projet" -f compose.yaml -f "$surcharge" "$@"
}
resolue=$(compose_reprise config --images next-portail)
test "$resolue" = "$image"
locale=$(docker image inspect --format '{{.Id}} {{.Os}}/{{.Architecture}}' "$image")
test "$locale" = "$image $plateforme"
existant=$(compose_reprise ps --all -q next-portail)
test -z "$existant"
compose_reprise up -d --no-deps --no-build --pull never --wait --wait-timeout 120 next-portail
conteneur=$(compose_reprise ps -q next-portail)
case "$conteneur" in ''|*[!0-9a-f]*) exit 1 ;; esac
test "${#conteneur}" -eq 64
active=$(docker inspect --type container --format '{{.Image}}' "$conteneur")
test "$active" = "$image"
compose_reprise exec -T next-portail portal-start --health
```

Pour une pile moderne, vérifiez également le document restauré.

```sh
compose_reprise exec -T next-portail next-portal --check-config /appdata/config.yaml
```

Confirmez l’image réellement utilisée, le mode et les montages. Contrôlez les liens et les périodes attendus sur les données fictives. Vérifiez le refus des routes privées et des méthodes d’écriture comme dans la [recette HTTP](../scripts/smoke.sh). Une sonde saine ne suffit pas à valider les sources. Contrôlez aussi le comportement sans API et après redémarrage. Vérifiez de nouveau le YAML et la pile à l’arrêt. La base peut évoluer après démarrage.

La [répétition de migration](../scripts/rehearse.sh) génère les données de départ avec le [prototype épinglé](../scripts/reference.sh). Elle refuse les sauvegardes sans manifeste ou altérées, puis restaure et démarre deux copies de la version candidate, avec et sans ancien Caddyfile. Elle contrôle aussi les données d’origine et reste indépendante de vos données. Après succès, appliquez la [mise à jour](guide.md#mise-à-jour) avec les protections et l’accès habituels, sans reprendre les réglages du banc.

## Retour arrière

1. En cas de doute, identifiez le conteneur, l’image réellement active et le stockage monté. Vérifiez quel service reçoit les visites avant de rejouer une commande. Consignez l’heure et le dernier résultat connu.
2. Arrêtez la pile à remplacer avec `docker compose stop next-portail`. Protégez ses données les plus récentes avec une **nouvelle sauvegarde** et un manifeste distinct, même si vous comptez revenir à l’ancienne version.
3. Dans des emplacements libres, restaurez une **copie vérifiée** de la pile, des paramètres privés et du stockage associés à la même image immuable. Pour la première mise en service, utilisez la référence 0.4.0 vérifiée. Si la préparation de cette référence échoue, interrompez la bascule et préservez l’installation active. Ne présentez jamais une base plus récente à une ancienne image.
4. Vérifiez l’identité de l’image, les paramètres privés, le port et les protections du proxy. Avant le démarrage, rétablissez les montages externes et vérifiez les adresses, les clés encore autorisées et leurs droits de lecture. Depuis la pile restaurée, [démarrez avec l’image sauvegardée](#démarrer-avec-limage-sauvegardée) en utilisant le contexte et le projet de destination vérifiés. En cas d’image absente ou d’empreinte incohérente, arrêtez la procédure.
5. Contrôlez la version, `compose_reprise ps`, `portal-start --health`, l’accès prévu, les liens et les dates de mesure. Après remise en service, limitez les vérifications à des lectures légères. Recontrôlez les empreintes des sauvegardes préservées et gardez les deux générations jusqu’à validation de la reprise.
