# Historique

## 0.3.0

- La grille en alvéoles remplace les icônes rondes. Les bordures indiquent la catégorie et les états s’appuient sur les relevés. Les raccourcis sans mesure affichent uniquement leur logo et leur nom.
- Le motif et les tuiles apparaissent à la même échelle dès la première image. La date de l’horloge s’aligne sur les titres. RAM indique la mémoire disponible sur la capacité mesurée. Les données tardives s’affichent sans déplacer les cartes.
- Choisissez le plastique, le métal brossé, le métal texturé ou le carbone avec Pulse, Balayage, Balayage libre ou une lumière fixe. Une image personnelle remplace entièrement ce fond. Le retrait d’une icône rétablit celle du portail. Les préférences de réduction des animations restent prioritaires.
- Le compteur Plex ne retient que les lectures récentes confirmées. La fenêtre distingue les sessions sans publier de titre, d’image ou d’identifiant de lecture.
- Personnalisation des cadrans, des pages, des raccourcis et des fenêtres depuis un [fichier YAML](config.example.yaml). Utilisez `afficher: false` pour désactiver un module facultatif sans perdre ses réglages. Rechargement après validation, restauration de la dernière configuration valide et persistance de l’historique dans SQLite.
- Nouveau cadran facultatif [Alertes](docs/modules/alerts.md). Le bilan public en français distingue incidents, rétablissements et données insuffisantes. La synthèse locale fonctionne sans clé. Le classement assisté et les notifications privées sont désactivés par défaut.
- Galeries à défilement contrôlable, conservation de la sélection, couvertures et teintes par collection. BookOrbit réunit quatre catégories de lecture avec des gestes séparés pour les ouvrages et les onglets.
- Amélioration du ciblage des commandes pendant l’animation, de la navigation clavier, du suivi de Plex, de l’actualisation et des états de collecte. Les raccourcis vers les services externes conservent leurs protections.
- Construction Linux amd64 et arm64, inventaire de l’image, [mentions et sources](THIRD_PARTY.md). Les [guides d’installation](docs/guide.md) et les fiches décrivent les données publiques, les permissions et des exemples de configuration.

**Mise à jour de 0.1.0.** Le stockage change. Sauvegardez la pile, l’image et les données, puis suivez la [procédure de migration et de restauration](docs/restauration.md#migrer-depuis-010) avant de démarrer la nouvelle version. Ne réutilisez pas une base migrée avec l’ancienne image.

## 0.1.0

Première distribution autonome. Un moteur Rust collecte les mesures des modules activés. Caddy sert le portail et ses fiches dans le même conteneur. L’installation minimale présente une horloge. La démonstration isolée utilise des réponses synthétiques.

La collecte SMART directe et l’authentification intégrée sont hors périmètre de cette version. Les résultats d’intégration dépendent des API accessibles et des droits de chaque compte.
