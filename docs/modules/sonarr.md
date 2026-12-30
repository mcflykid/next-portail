# Sonarr

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Découvrez les séries qui viennent de recevoir un nouvel épisode dans Plex.

![Fenêtre de démonstration de Sonarr](../previews/sonarr.png)

## Sur la grille

La grille compte les séries ajoutées ou enrichies aujourd’hui dans Plex, une fois par série quel que soit le nombre d’épisodes. Sans ajout, le logo reste seul. Ce nombre ne renseigne pas sur la santé de Sonarr. La fenêtre montre jusqu’à six séries distinctes sous forme de coffrets DVD. Elle précise la saison, le numéro et le titre de l’épisode, l’année et la date d’ajout si disponibles. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `NEXT_PLEX_URL` et `PLEX_API` donnent accès en lecture aux sections concernées, à leurs titres et à leurs images, même sans raccourci [Plex](plex.md). Les variables `NEXT_SONARR_URL` et `SONARR_API` servent au calendrier [Sorties](releases.md) et aux affiches de [Seerr](seerr.md).

Le réglage partagé `collectes.additions` vaut 300 s par défaut, au minimum 60 s. Sans section Séries lisible ou sans identifiants cohérents, l’aperçu peut être indisponible ou partiel. Une liste vide signifie « Aucun ajout ». Une collecte en retard reste datée. La variable initiale est `NEXT_REFRESH_ADDITIONS`.

Les [galeries](../guide.md#galeries) ouvrent sur le dernier ajout. Les boutons, les flèches et le balayage changent de titre. Une actualisation conserve la sélection et la pause tant que le titre reste accessible. Une image manquante laisse le texte visible.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_SONARR` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `sonarr`.

<details>
<summary>Exemple complet de config.yaml avec Sonarr</summary>

Pour une installation existante, [reportez les lignes utiles](../guide.md#modifier-la-configuration) dans votre fichier. Les liens et les valeurs de cet exemple sont fictifs.

```yaml
version: 1
apparence:
  titre: "Mon portail"
  theme: auto
  fond: "#101522"
  accent: "#93dbff"
  flou_px: 12
  espacement_px: 8
  animations: true
categories:
  - {id: accueil, nom: Accueil, ordre: 1}
modules:
  - {id: clock, categorie: accueil}
  - {id: weather, categorie: accueil}
  - {id: sonarr, categorie: accueil, taille: M, lien: "https://sonarr.example.invalid/"}
raccourcis: []
collectes: {additions: 300}
alertes:
  seuils: []
  confirmation_s: 120
  retablissement_s: 120
  regroupement_s: 300
  silence_s: 3600
  plages_silencieuses: []
  canaux: []
...
```

</details>
