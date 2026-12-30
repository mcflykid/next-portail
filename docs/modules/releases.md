# Sorties

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez les sorties de films et d’épisodes pour aujourd’hui et les six jours suivants, dans le fuseau du portail.

![Fenêtre de démonstration de Sorties](../previews/releases.png)

## Sur la grille

La grille indique le total des sorties sur sept jours. La mention « Aucune sortie » signifie qu’un relevé valide a renvoyé un total nul. Un relevé de la veille donne « À vérifier ». La fenêtre regroupe les titres par jour, avec une pastille par type et les affiches disponibles. Touchez un jour rempli pour filtrer la liste, puis le même jour pour tout revoir. Cliquez sur le cadran ou touchez-le pour consulter le détail.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Activez au moins [Radarr](radarr.md) ou [Sonarr](sonarr.md) avec son lien. Dans `.env`, configurez le couple `NEXT_RADARR_URL` et `RADARR_API` ou `NEXT_SONARR_URL` et `SONARR_API`. La lecture du calendrier v3 suffit pour les titres. Les affiches utilisent `MediaCover`. Plex est facultatif pour ce calendrier.

Lecture toutes les 1 800 s par défaut, minimum 60 s. Une semaine vide vaut zéro. Une erreur de calendrier peut empêcher le renouvellement du relevé commun. À minuit, le calendrier de la veille disparaît en attendant le nouveau. La variable initiale est `NEXT_REFRESH_RELEASES`.

Pour un film, le collecteur retient la première date de la semaine parmi les sorties en salle, numérique ou physique. Pour une série, il retient la date de diffusion de chaque épisode.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec Sorties</summary>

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
  - {id: radarr, categorie: accueil, lien: "https://radarr.example.invalid/"}
  - {id: releases, categorie: accueil, taille: L}
raccourcis: []
collectes: {releases: 1800}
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
