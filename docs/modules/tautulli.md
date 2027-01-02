# Tautulli

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Visualisez les jours de forte activité sur les douze mois calendaires qui se terminent au mois du dernier relevé.

![Fenêtre de démonstration de Tautulli](../previews/tautulli.png)

## Sur la grille

Cliquez sur l’icône ou touchez-la pour ouvrir les deux grilles de six mois. La couleur de chaque jour indique l’intensité des lectures. Des cases neutres complètent les semaines en début et en fin de grille, en dehors de la période affichée.

Le record correspond au plus grand nombre de lectures en une journée. Touchez ou survolez un jour renseigné pour lire sa date et son nombre de lectures. Au clavier, les flèches verticales passent au jour renseigné précédent ou suivant. Les flèches horizontales rejoignent le même jour de la semaine en sautant les semaines sans relevé pour ce jour. **Ouvrir** rejoint Tautulli dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, renseignez `NEXT_TAUTULLI_URL` et `TAUTULLI_API`. Restreignez l’accès à la lecture des statistiques `get_plays_by_date` de l’API v2. Le portail regroupe les séries par jour, sans titre de média ni nom de spectateur.

Lecture toutes les 900 s par défaut, minimum 300 s. Les jours absents restent vides. Un calendrier sans série est indisponible. Une valeur mesurée à zéro reste visible. La série `Total`, si elle est fournie avec les catégories, doit correspondre à leur somme. Les dates répétées, les compteurs négatifs et les séries de longueurs différentes invalident la lecture. Vérifiez la réponse à la demande sur 366 jours si l’historique est indisponible. La variable initiale est `NEXT_REFRESH_TAUTULLI`.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_TAUTULLI` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `tautulli`.

<details>
<summary>Exemple complet de config.yaml avec Tautulli</summary>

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
  - {id: tautulli, categorie: accueil, taille: L, lien: "https://tautulli.example.invalid/"}
raccourcis: []
collectes: {tautulli: 900}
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
