# Sécurité

Signalez une vulnérabilité via [le signalement privé de GitHub](https://github.com/mcflykid/next-portail/security/advisories/new) lorsqu’il est disponible. Ne déposez aucun secret ni détail exploitable dans une issue publique. En l’absence de canal privé, demandez son activation sans publier la vulnérabilité.

La branche principale et la dernière version stable concentrent les correctifs. Le portail ne fournit pas d’authentification. Filtrez l’accès en amont et considérez tous les champs affichables comme publics. Les intégrations doivent utiliser des comptes de consultation et des API restreintes. Un administrateur Docker peut consulter les variables d’environnement.

Si vous avez exposé un secret, révoquez-le auprès de sa source avant de traiter les copies. Ne transmettez jamais votre configuration, vos captures de production, vos journaux bruts ou des archives de données.

Les icônes et les fonds personnels sont privés sur disque. Le portail en publie une version filtrée pour les modules actifs et le fond sélectionné. Choisissez des images que vous acceptez de rendre visibles. Gardez les sauvegardes et les fichiers de configuration hors des dossiers d’images.

## Isolation de la version 0.3.0

Conservez le [Compose fourni](compose.yaml), notamment l’utilisateur `1000:1000`, `cap_drop: [ALL]` et `no-new-privileges`. Gardez un espace de noms réseau propre au conteneur. Ne partagez pas celui de l’hôte ou d’un service privilégié. N’ajoutez pas `NET_ADMIN`.

Au 30 décembre 2026, la [base Caddy épinglée](Dockerfile) fournit musl 1.2.6-r3. Le correctif de l’[avis OVE-20261229-0001](https://musl.libc.org/releases.html) figure dans [Alpine 3.24, révision r5](https://github.com/alpinelinux/aports/blob/3.24-stable/main/musl/APKBUILD). Le scénario décrit exige un processus disposant de `CAP_NET_ADMIN` dans le périmètre réseau concerné. Le Compose retire cette capacité et n’y place aucun autre processus privilégié. Cette isolation ne met pas à jour la bibliothèque.

Lors du renouvellement de l’image, vérifier à la fois les paquets de la base finale et les [bibliothèques liées statiquement](THIRD_PARTY.md) au collecteur. Une mise à jour des paquets Alpine ne modifie pas les objets déjà incorporés au binaire Rust. Reconstruire les deux architectures et refaire les vérifications de provenance et de reprise.
