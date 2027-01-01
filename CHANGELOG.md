# Historique

## 0.5.0 en préparation

- La ruche gérée conserve ses 37 positions. CPU, RAM et température partagent une tuile. Les cadrans météo et célestes sont informatifs. La consommation porte sur sept jours complets.
- Le [Monitoring privé](docs/guide.md#monitoring-du-serveur) partage la session des Réglages et conserve ses propres mesures pendant 60 jours au maximum. La grappe RAID doit être déclarée. [Next Sonde](docs/sonde.md) isole la lecture du matériel lorsqu’elle est configurée.
- Les Réglages regroupent Apparence, Affichage et Alertes. La signature personnalisable reste hors grille. Le rendu WebGL+ conserve le repli Canvas et la réduction des mouvements.
- L’accès privé accepte un mot de passe à partir de huit caractères avec les autres contrôles habituels. Préférez un mot de passe long et unique. La connexion de sept jours sur un appareil privé reste facultative.
- Le propriétaire peut masquer une alerte confirmée et la réafficher. La surveillance continue. Une aggravation confirmée, une nouvelle règle ou une récidive la rend de nouveau visible.
- L’édition conserve la taille des alvéoles et retire la surimpression sur les décors. Le bouton Ouvrir garde sa zone de clic jusqu’au bord. Les changements de collection et d’éclairage tiennent compte de la dernière sauvegarde.
- La sonde et le Portail ont des images et des sources distinctes. Les deux architectures passent les mêmes contrôles de couplage et de retour arrière.

## 0.4.0

- La ruche compte 37 positions, centrées sur l’horloge. Les mêmes tuiles se réorganisent en hauteur sur téléphone. Au survol ou au clavier, le contour de la tuile prend la couleur de sa catégorie. Les images décoratives restent inactives en consultation.
- Avec [Réglages](docs/guide.md#accès-privé-aux-réglages), le propriétaire peut modifier l’apparence et déplacer les tuiles à la souris, au clavier ou au toucher. La connexion exige une origine HTTPS et deux identifiants privés. Elle reste désactivée sans configuration et dans la démonstration. La lecture publique ne demande aucun compte.
- Deux collections de 36 images, Espace et Nature, occupent les positions libres. On peut ajouter ses propres thèmes. Une tuile réactivée retrouve sa place. Un service en panne reste visible.
- Le motif et les tuiles apparaissent à la même échelle dès la première image. La date de l’horloge s’aligne sur les titres. RAM indique la mémoire disponible sur la capacité mesurée. Les données tardives s’affichent sans déplacer les cartes.
- Quatre matières et quatre couleurs de lumière accompagnent Pulse, Balayage, Balayage libre, Lueur intérieure, Circuit et le mode fixe. Le premier démarrage utilise Espace et une lumière jaune. Un fond personnel remplace la matière et son éclairage. Les préférences de réduction des animations restent prioritaires.
- Le compteur Plex ne retient que les lectures récentes confirmées. La fenêtre distingue les sessions sans publier de titre, d’image ou d’identifiant de lecture.
- Le [fichier YAML](config.example.yaml) personnalise les modules, les raccourcis et les fenêtres. L’option `afficher: false` désactive un module facultatif sans perdre ses réglages. La dernière configuration valide peut être restaurée. L’historique persiste dans SQLite.
- [Alertes](docs/modules/alerts.md) fait partie des quatre tuiles natives avec Horloge, Météo et Réglages. Le bilan public en français distingue incidents, rétablissements et données insuffisantes. La synthèse locale fonctionne sans clé. Le classement assisté et les notifications privées sont désactivés par défaut.
- Galeries à défilement contrôlable, conservation de la sélection, couvertures et teintes par collection. BookOrbit réunit quatre catégories de lecture avec des gestes séparés pour les ouvrages et les onglets.
- Amélioration du ciblage des commandes pendant l’animation, de la navigation clavier, du suivi de Plex, de l’actualisation et des états de collecte. Les raccourcis vers les services externes conservent leurs protections.
- Construction Linux amd64 et arm64, inventaire de l’image, [mentions et sources](THIRD_PARTY.md). Les [guides d’installation](docs/guide.md) et les fiches décrivent les données publiques, les permissions et des exemples de configuration.

**Mise à jour de 0.1.0.** Le stockage change. Sauvegardez la pile, l’image et les données, puis suivez la [procédure de migration et de restauration](docs/restauration.md#migrer-depuis-010) avant de démarrer la nouvelle version. Ne réutilisez pas une base migrée avec l’ancienne image.

## 0.1.0

Première distribution autonome. Un moteur Rust collecte les mesures des modules activés. Caddy sert le portail et ses fiches dans le même conteneur. L’installation minimale présente une horloge. La démonstration isolée utilise des réponses synthétiques.

La collecte SMART directe et l’authentification intégrée sont hors périmètre de cette version. Les résultats d’intégration dépendent des API accessibles et des droits de chaque compte.
