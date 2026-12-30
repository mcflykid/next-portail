# Tautulli

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Visualisez les jours de forte activité sur les douze mois calendaires qui se terminent au mois du dernier relevé.

![Fenêtre de démonstration de Tautulli](../previews/tautulli.png)

## Sur la grille

Les deux grilles de six mois indiquent l’intensité quotidienne, le total des lectures et le record. Touchez ou survolez un jour pour en lire la valeur. Les flèches verticales changent de jour, les flèches horizontales de semaine. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, renseignez `NEXT_TAUTULLI_URL` et `TAUTULLI_API`. Restreignez l’accès à la lecture des statistiques `get_plays_by_date` de l’API v2. Le portail regroupe les séries par jour, sans titre de média ni nom de spectateur.

Lecture toutes les 900 s par défaut, minimum 300 s. Les jours absents restent vides. Les dates répétées, les compteurs négatifs et les séries de longueurs différentes invalident la lecture. Vérifiez la réponse à la demande sur 366 jours si l’historique est indisponible. La variable initiale est `NEXT_REFRESH_TAUTULLI`.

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
