# Next Sonde · qualification avant activation

Next Sonde fournit au [Monitoring du serveur](guide.md#monitoring-du-serveur) un relevé de santé en mémoire. Ce profil de banc est facultatif. Le monitoring, le cache, les alertes et la base locale restent dans Next Portail. L’entrée `raid` du YAML est la seule déclaration de grappe.

**La lecture de matériel réel reste à qualifier.** Aucun appareil n’est configuré dans la pile de base. Les noms `EXEMPLE-A` et `EXEMPLE-B` désignent des emplacements fictifs. Laisser Beszel en place pendant la comparaison. L’historique natif débute dans une base neuve, sans import, avec un maximum de 60 jours, agrégats compris.

## Choisir une seule source

| Composition de la pile | Source et comportement |
|---|---|
| `compose.yaml` seul | Les fonctions du Portail restent accessibles. Les mesures de la machine, des volumes et de SMART sont indisponibles. Le raccourci facultatif vers Beszel ne fournit aucune mesure. |
| Complément [sonde](../compose.sonde.yaml) et profil `sonde` | Deux services applicatifs, sans disque exposé. Next Sonde lit le CPU, la mémoire, la durée de fonctionnement et les sources accessibles. Sans disque autorisé, la santé SMART physique reste inconnue. |
| Complément sonde puis copie locale privée du [modèle de disques](../compose.smart.example.yaml), même profil | Les deux services partagent le nombre d’emplacements. Seule la sonde connaît les périphériques et identités. Avec un nombre positif, SMART provient exclusivement de cette sonde. Une panne reste visible sans bascule automatique vers Beszel. |

Charger un complément modifie aussi les variables du Portail. Pour renoncer au profil, retirer les compléments. Conserver les références antérieures et les données de l’installation avant chaque essai.

| Fonction | Emplacement et accès | Limite de la preuve |
|---|---|---|
| SMART | Next Sonde seule. Un nœud bloc explicite par emplacement, sous `/dev/npdiskN`, règle de périphérique `r`. | Aucun accès matériel du Portail. La lecture du nœud et l’autorisation des commandes du pilote sont deux questions distinctes. |
| Température et ventilation | Sonde si active. Lecture d’au plus 16 canaux de `/sys/class/hwmon` déjà exposés. | L’étiquette du paquet CPU doit être vérifiée. Une absence ou un refus n’est pas une vitesse nulle. Pas de second lecteur local dans ce profil. |
| Disponibilité et réseau | Sonde si active. `/proc/uptime`, `/proc/net/dev` et `/sys/class/net`. Démarrage estimé, état du lien et compteurs d’une seule interface physique identifiée. | Une interface virtuelle de la pile ne prouve pas le trafic de l’hôte. Vérifier le périmètre et les remises à zéro. Aucun cumul en cas d’ambiguïté. |
| CPU et mémoire | Next Sonde lit `/proc/stat`, `/proc/meminfo` et `/proc/loadavg` après vérification de procfs. | Comparer les compteurs à ceux de l’hôte sur le même intervalle. Vérifier le nombre de cœurs et la mémoire totale. |
| RAID, volumes et E/S | Next Sonde lit les métadonnées md visibles dans `/sys/block` lorsque `PORTAL_MD=1`. Les fichiers témoins désignent les systèmes de fichiers et leurs blocs. | Aucun accès à AppData. Un montage absent ou ambigu, une racine overlay ou des grappes concurrentes ne fournissent aucune preuve. Une grappe active ne prouve pas sa capacité montée. |
| Docker et Dockhand | Relais filtré existant, séparé de la sonde. Inventaire privé autorisé et agrégat public existant. | Aucune action Docker. Ni socket moteur, ni détail public, ni extrapolation de CPU, mémoire ou trafic par conteneur. |

Une mesure non attestée reste indisponible. Tout montage supplémentaire exige une décision préalable et une réduction démontrée de la surface d’accès.

## Choisir l’image

Dans les [versions du projet](https://github.com/mcflykid/next-portail/releases), relever les deux empreintes d’index Linux pour la même révision. L’étiquette du Portail porte le numéro de version, celle de la sonde le préfixe `sonde-` suivi du même numéro. Dans `PORTAL_SONDE_IMAGE`, utiliser `ghcr.io/mcflykid/next-portail@sha256:` suivi des 64 chiffres hexadécimaux de l’index de la sonde. L’étiquette `latest` désigne uniquement le Portail. En l’absence d’empreinte vérifiée, garder la composition sans sonde. Consulter les [notices et les deux archives de sources](../THIRD_PARTY.md).

## Construction locale

Depuis la racine du dépôt, sur un moteur de banc isolé, utiliser `docker buildx build --pull --load --provenance=false -f sonde/Dockerfile -t next-sonde:local .`. L’image utilise l’index multiarchitecture épinglé d’Alpine 3.24.4 et le paquet smartmontools 7.5-r0. La construction conserve le lecteur `/usr/sbin/smartctl`, la base des modèles de disque, les bibliothèques nécessaires et la traçabilité APK. Les fichiers d’administration de smartd, la mise à jour des modèles et le journal de construction Alpine restent hors de l’image finale. Aucun disque n’est consulté pendant cette étape. Garder les attributs de licence et les sources correspondantes de l’image de la sonde séparés de l’inventaire du Portail. Le nom local est réservé au banc. Utiliser uniquement une image vérifiée par empreinte pour une configuration réelle.

## Configuration privée du banc

- Réserver `PORTAL_SONDE_IMAGE` à l’image acceptée par empreinte. Le modèle exige une valeur. Le contrôle de l’empreinte incombe à la qualification de l’image.
- Fournir aux deux services la même `PORTAL_PROBE_KEY` dans le seul `.env` privé. Utiliser 32 octets aléatoires propres à l’installation, écrits en 64 caractères hexadécimaux. Renouveler ensemble la clé et la configuration en cas de réaffectation d’un emplacement. Ne pas imprimer la configuration résolue avec des secrets.
- Associer chaque lien stable local à `/dev/npdisk1`, `/dev/npdisk2` et ainsi de suite. Définir `x-smart-count` dans le complément privé. Garder la correspondance avec les emplacements md numérotés à partir de 1. Limite de 16. Aucune découverte ni chemin distant.
- `PORTAL_SMART_DEVICES` ne va qu’à la sonde. Liste ordonnée séparée par des virgules. Pour ATA ou SAT, `ata:wwn-` ou `sat:wwn-` puis 16 chiffres hexadécimaux minuscules. Pour un numéro de série, employer le transport suivi de `:serial-` et du SHA-256 hexadécimal minuscule du numéro privé sans blancs périphériques. NVMe utilise cette seconde forme avec `nvme`. Les identités et leurs empreintes restent privées. Refuser les doublons et les partitions prises pour des disques.
- Le serveur répond en TCP interne sur `next-sonde:9625`. Aucun port publié. La sonde n’appartient qu’au [réseau interne](https://docs.docker.com/reference/compose-file/networks/). Requête fixe avec défi aléatoire et preuve HMAC, réponse système liée au défi, plafonnée à 48 Kio hors en-tête (8 Kio pour l'ancien format). Le transport vérifie l’authenticité et l’intégrité. Il ne chiffre pas le contenu. Les numéros de série, les WWN et les chemins de périphériques restent dans la Sonde. Les repères de génération, les numéros de bloc et les compteurs cumulés permettent le rapprochement interne. Seul un libellé de modèle validé peut figurer dans le détail privé.
- L’interface lit le dernier relevé. Elle ne pilote aucune commande. La sonde n’a ni base, ni configuration du Portail, ni accès au relais Docker. L’utilisateur `1000:1000`, le système de fichiers en lecture seule, la suppression de toutes les capacités et `no-new-privileges` s’appliquent en configuration proposée.

## Compatibilité des deux images

Les numéros du Portail et de la Sonde peuvent évoluer indépendamment. C’est la version de la requête authentifiée qui fixe le contenu de la réponse. Le flux Docker facultatif conserve son propre domaine et une limite de 128 Kio.

| Portail | Sonde | Contrat et limites |
|---|---|---|
| 0.5.0 | 0.5.0 | Trame hôte v1, au plus 8 Kio. |
| 0.5.0 | Nouvelle | La demande v1 reçoit une projection v1 du même relevé. La Sonde ne relance aucune collecte. |
| Nouveau | 0.5.0 | Après une fermeture sans le moindre octet en réponse à v2, le Portail essaie v1 une seule fois avec un défi différent. Le délai global reste d’une seconde. Les mesures absentes du contrat v1 restent indisponibles. |
| Nouveau | Nouvelle | V2, au plus 48 Kio, incluant la taille dans la preuve. Les mesures système, volumes, RAID et capteurs dépendent des sources disponibles et déclarées. |

Une erreur d’authentification, une longueur invalide, une lecture partielle ou une version inconnue dans une réponse n’autorisent aucun nouvel essai v1. Le Portail public continue à fonctionner sans inventer de mesure. Chaque changement de contrat doit garder une réponse valide pour le lecteur précédent ou annoncer une migration coordonnée. Une nouvelle donnée est facultative et doit être absente de la projection d’un lecteur qui ne la comprend pas.

## Interpréter le relevé

Next Sonde relève le CPU et la mémoire toutes les 5 secondes, les blocs et md toutes les 15 secondes, les capteurs, le lien et les capacités toutes les 30 secondes. Chaque famille expire au bout de trois périodes. Le Portail partage la lecture en mémoire pendant 4 secondes, échecs compris. Une cadence de lecture du Portail plus lente que la fraîcheur d’un relevé peut laisser des trous.

Deux lectures SMART sont espacées de 30 minutes après un passage. La Sonde interroge un seul périphérique à la fois, avec un délai de 5 secondes et 64 Kio maximum de JSON accepté par appareil. Un contrôle léger du numéro de génération Linux, indépendant de la lecture des volumes, vérifie le rattachement au disque avant de réutiliser un résultat. Ce contrôle ne prolonge jamais les 35 minutes de validité de SMART. Le RAID et chaque disque expirent séparément.

Pour les températures et ventilateurs, le lecteur respecte les [indicateurs facultatifs du noyau Linux](https://docs.kernel.org/hwmon/sysfs-interface.html). Un défaut signalé par `*_fault=1` ou un canal désactivé par `*_enable=0` rend sa mesure indisponible. Une alarme de seuil ne masque pas une température valide. Une vitesse nulle mesurée sur un canal valide reste affichable.

Dans la vue privée `GET /api/monitoring/storage`, `at` date les capacités. `ioAt` et `ioUntil` datent les compteurs de bloc présents et leur limite de validité. Pour un volume adossé à une grappe déclarée, les E/S de la grappe utilisent la date de `/api/monitoring/raid`. Ne jamais emprunter la date d’un autre relevé.

La sonde utilise exclusivement les lectures d’information, d’état de santé et d’attributs de [smartctl](https://man.archlinux.org/man/smartctl.8). Pour ATA et SAT, `--nocheck=standby,3,5` distingue une lecture sautée et une vérification non prise en charge. Vérifier le comportement réel du pont. Le statut de sortie est un masque. Un JSON cohérent, une identité reconnue et le bit 3 positionné signalent une défaillance, y compris si un autre bit est positionné. Une lecture sautée ne prouve aucune guérison et ne renouvelle aucune date. Une confirmation exige un autre relevé.

Le code de sortie 3 seul ne démontre aucune veille. [smartctl 7.5](https://github.com/smartmontools/smartmontools/blob/RELEASE_7_5/smartmontools/ataprint.cpp#L3171-L3189) peut annoncer `SLEEP` et la valeur ATA −1 lors d'un échec de la commande de contrôle d'alimentation. La Sonde le classe indéterminé ou refusé si une erreur de permission est explicite. Pour un mode structuré, seuls les couples `0/STANDBY` et `1/STANDBY_Y` concordants prouvent une veille. Les anciens formats doivent nommer explicitement ce même état. Un échec de santé avec identité confirmée reste prioritaire. Avant de restituer un état de santé ou de veille en cache, la Sonde vérifie que le numéro bloc et la génération Linux du périphérique correspondent toujours. Si le disque a changé, son état reste indéterminé jusqu’au prochain relevé.

En présence d’une grappe déclarée, les détails apparaissent dans **RAID**. Une grappe inconnue ne dissimule pas une panne SMART attestée. Si la grappe est identifiée, la sonde et md doivent désigner le même disque physique. Sans grappe, les seuls disques explicitement déclarés apparaissent dans **Stockage**. La grille et les alertes n’acquièrent pas de RAID. Aucun résultat par disque ne rejoint le JSON public ou les séries SQLite.

## Critères avant tout essai matériel

1. Sur la révision publiée rapprochée, consigner le noyau, l’architecture native, le moteur, Buildx, BuildKit, les pilotes, le format d’export et les deux empreintes candidates. Vérifier la base Alpine par empreinte, la version verrouillée de smartmontools, le chemin du binaire, les licences distribuées et l’architecture effective. Rejouer les tests ci-dessous. Une validation Compose seule ne prouve pas le démarrage.
2. Sur un banc autorisé sans disque, contrôler l’absence de port publié, les réseaux, les capacités et les seuls montages prévus. Vérifier les refus de session, la perte et la rotation de clé, la confidentialité des journaux, le redémarrage ciblé et l’absence de double collecte. Confirmer l’origine des mesures au même instant que sur l’hôte. Garder les canaux de notification coupés.
3. Avant d’ajouter un seul appareil, présenter le type, le pilote ou pont, le mode d’ouverture exigé, le groupe du nœud, la politique du noyau et les restrictions de conteneur. Ne pas publier les identités. Commencer uniquement avec le mapping et les droits admis. Une permission `r` ne garantit ni l’autorisation ni le confinement des requêtes `ioctl`. Aucune commande d’écriture, de test interne, de réveil forcé ou d’administration.
4. Si l’accès est refusé, s’arrêter à ce refus. Pour ATA, [le lecteur de smartmontools](https://github.com/smartmontools/smartmontools/blob/RELEASE_7_5/smartmontools/os_linux.cpp#L429-L436) utilise notamment `HDIO_DRIVE_CMD`. [Le pilote libata sous Linux 6.12](https://github.com/torvalds/linux/blob/v6.12/drivers/ata/libata-scsi.c#L644-L654) conditionne cette voie à `SYS_ADMIN` et `SYS_RAWIO` simultanément. Un nœud en lecture seule et son groupe peuvent donc ne pas suffire. Le cas dépend du noyau et du transport effectifs. Pour NVMe, le [pilote Linux](https://github.com/torvalds/linux/blob/master/drivers/nvme/host/ioctl.c) contrôle les opérations d’administration et peut exiger `SYS_ADMIN`. La sonde ne prend en charge qu’un nœud bloc vérifiable. Un contrôleur caractère seul, un pont non pris en charge ou un besoin de droit plus large impose un arbitrage séparé. Conserver SMART Beszel dans l’intervalle. Ne jamais ajouter ces [capacités](https://man7.org/linux/man-pages/man7/capabilities.7.html) par défaut, au service web ou au profil d’essai.
5. Pour une lecture autorisée, comparer à Beszel au même instant et sur les mêmes appareils, sans modifier l’état du disque. Éprouver les erreurs et la veille sur fixtures. Mesurer la mémoire et le CPU du N150, la veille, les temps de collecte, la purge réelle à 60 jours et le retour à l’image connue. Documenter les écarts avant toute bascule. Conserver Beszel et ses données. La décision ultérieure de retrait du routage Cloudflare reste distincte.

## Vérifications sans matériel

```sh
cargo test --manifest-path sonde/Cargo.toml --locked --offline -- --test-threads=1
cargo clippy --manifest-path sonde/Cargo.toml --locked --offline --all-targets -- -D warnings
cargo test --locked --offline --lib -- --test-threads=1 sonde private_monitoring_socket_routes_and_no_store
node --test tests/monitoring.test.mjs sonde/stack.test.mjs
```

Le contrôle de stack utilise uniquement la commande de configuration de Docker Compose, avec des entrées fictives et un chemin de socket inexistant. Voir également le [manuel du collecteur](https://github.com/AnalogJ/scrutiny/blob/master/docs/TROUBLESHOOTING_DEVICE_COLLECTOR.md), la [sélection des périphériques Docker](https://docs.docker.com/engine/containers/run/) et les [profils Compose](https://docs.docker.com/reference/compose-file/profiles/).

### Compteurs privés de conteneurs sur banc

L’inventaire de Dockhand ne fournit pas de compteurs. Sans producteur de confiance, laisser `PORTAL_PROBE_DOCKER` absent des deux services. La pile livrée n’installe aucun producteur et n’accorde aucun droit supplémentaire. Vérifier les mesures sur une installation isolée avant toute activation.

Pour qualifier un relais capable de fournir une projection filtrée, conserver Dockhand configuré, la Sonde active et la même clé privée de Sonde. Passer explicitement `PORTAL_PROBE_DOCKER=1` dans l’environnement de **chacun** des deux conteneurs. Une variable dans le seul fichier de substitution Compose ne suffit pas. Le Portail obtient alors l’inventaire de Monitoring et les mesures de la Sonde sur le canal interne authentifié existant. Dockhand et AirVPN continuent d’utiliser leur relais pour leurs propres indicateurs.

- Partager uniquement un répertoire temporaire dédié sur **un même tmpfs**. Le producteur en a l’écriture exclusive. Monter ce répertoire dans la Sonde à `/run/next-containers` en lecture seule. Le Portail n’y a aucun accès. Conserver les capacités supprimées, sans socket Docker, interface de gestion, journaux de conteneur ni accès réseau de la Sonde au relais.
- Publier `stats.json` par remplacement atomique dans ce répertoire. Dossier `0750`, fichier ordinaire `0640`, propriétaire racine ou UID 1000, groupe lisible par la Sonde. Aucun lien, sous-montage, répertoire partagé avec d’autres producteurs ou copie dans AppData. La Sonde refuse une autre source.
- Le schéma d’entrée est défini dans [sonde/containers.rs](../sonde/containers.rs) et [le contrat commun](../src/smart_wire/containers.rs). Maximum de 256 Kio, 128 lignes et 30 secondes d’âge. Le type `summary` ne permet qu’un nom court, une pile, une image réduite, un état, une santé et des ports de conteneur. Chaque `sample` exige une génération opaque stable depuis le dernier démarrage, une date Unix en secondes commune au lot et un instant monotone en microsecondes. Renouveler la révision à chaque lot.
- Confirmer l’identité et le démarrage avant et après lecture. Lier la génération à la source, à l’identité complète et à ce démarrage. Ne jamais la réutiliser pour un autre conteneur, même s’il reprend le nom. En cas de redémarrage de la Sonde, cette attestation permet de relire les anciens relevés CPU et mémoire. Les courbes réseau et disque reprennent seulement après confirmation de leurs périmètres respectifs. Sans confirmation d’identité, fournir `sample: null`. Ne transmettre ni identifiant brut, nom de machine, montage, adresse publiée, secret ou sortie brute du moteur. Isoler la portée du groupe réseau et celle des périphériques bloc. Un groupe partageant le réseau déclare tous ses membres et un seul rapporteur.
- La Sonde calcule le CPU en pourcentage de l’hôte à partir des deux compteurs cumulés en nanosecondes, la mémoire en octets hors cache inactif, les débits réseau et disque en octets par seconde. Elle ignore les taux sans deux relevés compatibles. Une lecture de la copie intervient toutes les cinq secondes de chaque côté. Viser initialement un lot toutes les quinze secondes sur banc, en mesurant délai et coût du relais.
- Le Portail réserve ces détails à la session privée. L’historique conserve seulement des clés dérivées et les mesures, une fois par minute au plus, pendant 60 jours au maximum. Chaque page est liée au même relevé et bornée à 4 096 points. Une perte de preuve laisse une lacune. Un trafic commun ne devient jamais une valeur individuelle.

Avant une mise en service, contrôler le coût à charge réelle, les dates, les réinitialisations et les refus sur le relais exact. Pour revenir à l’inventaire seul, rétablir les deux environnements sans le drapeau et retirer le montage de cette projection. Ne pas supprimer l’historique ni élargir les autorisations du relais.

### Interface hôte en réseau isolé

La sonde peut mesurer un seul lien physique explicitement désigné sans partager le réseau de l’hôte. Vérifier localement, sur l’hôte, que c’est bien l’interface à suivre. Ne pas sélectionner automatiquement la première interface active. Le choix reste privé.

Après accord sur les accès, ajouter à la **sonde seule** quatre montages individuels de type `bind`, chacun avec `read_only: true` et `bind.create_host_path: false`. Les sources sont les fichiers de la même interface sous `/sys/class/net/<interface>/`, après résolution de son chemin physique.

| Source relative | Cible dans la sonde | Usage |
|---|---|---|
| `ifindex` | `/run/host-net/ifindex` | Détecter un changement d’interface |
| `operstate` | `/run/host-net/operstate` | Afficher l’état du lien |
| `statistics/rx_bytes` | `/run/host-net/rx_bytes` | Octets reçus |
| `statistics/tx_bytes` | `/run/host-net/tx_bytes` | Octets émis |

Les erreurs et rejets disposent d’un groupe facultatif de quatre fichiers du **même** lien. Monter individuellement `statistics/rx_errors`, `statistics/tx_errors`, `statistics/rx_dropped` et `statistics/tx_dropped` en lecture seule sous `/run/host-net/`, chacun sous son nom final. Si l’un des quatre manque ou ne correspond pas au lien, le trafic reste mesurable et les erreurs et rejets restent indéterminés. Les graphiques privés comptent les événements entre deux observations historiques. Les remises à zéro interrompent la série concernée.

Ne pas monter le répertoire réseau ni celui des périphériques. Vérifier les quatre lignes de montage du processus en lecture seule sur le même sysfs matériel. Toute sélection partielle, virtuelle ou mélangée rend la mesure indisponible. Sans répertoire `/run/host-net`, la détection existante ne retient qu’une interface physique unique du contexte courant.

Comparer les cumuls au relevé de l’hôte juste avant et après le relevé de la sonde. Un seul point initial ne permet pas de calculer le débit. Vérifier la période suivante, les trous en cas de perte et la reprise après réinitialisation. Si l’interface est remplacée, revalider ses fichiers et les montages avant toute reprise. Aucun compteur de conteneur ne se déduit de ces valeurs.

### Connexions TCP de l’hôte

La carte TCP utilise deux compteurs agrégés du noyau, indépendamment de l’interface choisie. Les namespaces réseau du conteneur et de l’hôte sont distincts. La lecture de `/proc/net` dans le conteneur mesurerait le mauvais périmètre.

Après validation de l’hôte Linux du moteur Docker et accord sur ces deux accès, monter **seulement ces fichiers** dans la Sonde, chacun en `bind` avec `read_only: true` et `bind.create_host_path: false`.

| Source sur l’hôte | Cible dans la Sonde | Mesure |
|---|---|---|
| `/proc/1/net/snmp` | `/run/host-tcp/snmp` | `Tcp: CurrEstab` inclut les états ESTABLISHED et CLOSE_WAIT |
| `/proc/1/net/sockstat` | `/run/host-tcp/sockstat` | `TCP: tw` inclut TIME_WAIT et certains FIN_WAIT2 orphelins |

Vérifier que le processus 1 utilise bien l’espace réseau à surveiller. Avec une VM Docker, c’est celui de la VM. Les deux fichiers doivent venir du même montage proc de l’hôte, distinct de celui de la Sonde. Linux peut marquer la racine d’un fichier procfs déjà monté avec le suffixe [`//deleted`](https://github.com/torvalds/linux/blob/master/fs/d_path.c#L355-L356). La Sonde le reconnaît uniquement en fin de ces deux noms exacts. Elle lit de nouveau les compteurs et maintient les contrôles du montage en lecture seule et de son origine. En leur absence ou si la lecture est ambiguë, la courbe reste sans nouveau point. Une valeur zéro exige une lecture explicite. Les deux nombres rejoignent uniquement le Monitoring privé. Aucune adresse de connexion, table de sockets ou liste de processus n’est nécessaire.

### Volumes hôte optionnels

Le bloc YAML facultatif `volumes: {root: Système, home: Home, data: Data}` sélectionne des rôles et des noms publics. Retirer les rôles absents. Utiliser des noms distincts de 1 à 12 caractères, lettres, chiffres, espaces et traits d’union. Aucun chemin ou secret. Après relecture, une source absente ou remplacée doit redevenir indisponible jusqu’à un vrai relevé. Un changement de nom conserve le rôle. Sans ce bloc, seules les capacités locales réellement identifiées sont utilisables.

Le profil de base n’ajoute aucun montage. Le protocole est conçu pour un fichier témoin ordinaire vide, sans contenu ni identifiant, par système de fichiers, aux chemins fixes `/run/volumes/root`, `/run/volumes/home` et `/run/volumes/data` dans la sonde uniquement. Le rôle doit être vérifié avant toute mise en service. Les montages des dossiers, des racines et des appareils de stockage ne sont pas requis pour cette mesure.

Sur un futur banc Linux autorisé, vérifier pour chaque source le point de montage, son identité et sa disponibilité avant démarrage. Refuser les répertoires, liens symboliques, fichiers non vides et chemins créés implicitement. Prévoir un montage individuel en lecture seule avec `bind.create_host_path` désactivé. Vérifier la vue effective du processus, le numéro de périphérique et l’absence de doublon. Le collecteur contrôle le montage exact, le type de système de fichiers, le mode de lecture, la taille et la cohérence des compteurs. Il utilise `statvfs` sans lire le contenu. Un périphérique partagé entre deux rôles explicites reste ambigu. Écarter les deux mesures jusqu’à correction.

Comparer au même instant les octets totaux, utilisés et disponibles hors réserves au relevé de référence. Simuler la perte d’un témoin, la perte de la sonde et l’expiration de sa date de lecture. L’interface ne doit jamais emprunter la racine d’un autre système de fichiers. L’historique des rôles hôte est distinct des séries locales. Next Sonde lit les E/S sur le seul bloc identifié par le témoin courant, en vérifiant le numéro du périphérique dans sysfs. Pour une partition, seule la génération peut venir du disque parent. Une grappe déjà mesurée apparaît dans RAID, sans duplication dans Stockage. Un compteur absent, réinitialisé ou remplacé ne produit pas de débit fictif. Cette lecture ne nécessite ni périphérique brut ni montage supplémentaire. Le branchement de ces témoins et la validation de la correspondance après redémarrage restent à effectuer avant activation.
