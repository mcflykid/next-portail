# Plex

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Repérez les lectures en cours et consultez les détails de chaque flux. Les commandes de lecture restent dans Plex.

![Fenêtre de démonstration de Plex](../previews/plex.png)

## Sur la grille

Au repos ou sans donnée exploitable, le logo est un lien direct vers Plex. Dès qu’une session est disponible, un compteur le remplace. Une seule lecture de durée connue affiche un anneau de progression. Cliquez ou touchez ce compteur pour ouvrir la fenêtre. **Ouvrir** rejoint Plex. Au-delà d’un flux, utilisez les flèches, les boutons, le pavé tactile ou le balayage. Après dix sessions, un compteur remplace les points. Un changement d’ordre conserve le flux consulté.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, donnez à `NEXT_PLEX_URL` et `PLEX_API` les droits de lire les sessions, les métadonnées et les images utiles. La fenêtre publie selon le média le titre, la série, l’épisode, l’artiste, l’album, l’année, l’affiche, le fond, la qualité vidéo et audio, le mode de diffusion et le débit.

Lecture toutes les 5 s par défaut et au minimum. En cas d’échec, vérifiez le droit de consulter `/status/sessions`. La progression estimée s’arrête en pause, pendant le chargement ou sur un relevé ancien. La variable initiale est `NEXT_REFRESH_PLEX`.

Une durée connue permet d’afficher le temps écoulé et restant, ainsi que l’heure de fin pour une vidéo active. Si la dernière lecture s’arrête, la fenêtre reste ouverte avec « Aucune lecture en cours ». Une perte de données affiche « Données indisponibles ».

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_PLEX` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `plex`.

<details>
<summary>Exemple complet de config.yaml avec Plex</summary>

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
  - {id: plex, categorie: accueil, taille: L, lien: "https://plex.example.invalid/"}
raccourcis: []
collectes: {plex: 5}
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
