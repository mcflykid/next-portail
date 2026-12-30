# Historique

## 0.2.0

- Personnalisation des cadrans, des pages, des raccourcis et des fenêtres depuis un [fichier YAML](config.example.yaml). Utilisez `afficher: false` pour désactiver un module facultatif sans perdre ses réglages. Rechargement après validation, restauration de la dernière configuration valide et persistance de l’historique dans SQLite.
- Nouveau cadran facultatif [Alertes](docs/modules/alerts.md). Le bilan public en français distingue incidents, rétablissements et données insuffisantes. La synthèse locale fonctionne sans clé. Le classement assisté et les notifications privées sont désactivés par défaut.
- Galeries à défilement contrôlable, conservation de la sélection, couvertures et teintes par collection. BookOrbit réunit quatre catégories de lecture avec des gestes séparés pour les ouvrages et les onglets.
- Amélioration du ciblage des commandes pendant l’animation, de la navigation clavier, du suivi de Plex, de l’actualisation et des états de collecte. Les raccourcis vers les services externes conservent leurs protections.
- Construction Linux amd64 et arm64, inventaire de l’image, [mentions et sources](THIRD_PARTY.md). Les [guides d’installation](docs/guide.md) et les fiches décrivent les données publiques, les permissions et des exemples de configuration.

**Mise à jour de 0.1.0.** Le stockage change. Sauvegardez la pile, l’image et les données, puis suivez la [procédure de migration et de restauration](docs/restauration.md#migrer-depuis-010) avant de démarrer la nouvelle version. Ne réutilisez pas une base migrée avec l’ancienne image.

## 0.1.0

Première distribution autonome. Un moteur Rust collecte les mesures des modules activés. Caddy sert le portail et ses fiches dans le même conteneur. L’installation minimale présente une horloge. La démonstration isolée utilise des réponses synthétiques.

La collecte SMART directe et l’authentification intégrée sont hors périmètre de cette version. Les résultats d’intégration dépendent des API accessibles et des droits de chaque compte.
