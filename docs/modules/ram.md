# RAM

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Suivez l’utilisation de la mémoire de l’hôte et vérifiez la quantité encore disponible.

![Fenêtre de démonstration de RAM](../previews/ram.png)

## Sur la grille

La tuile violette affiche le pourcentage de mémoire utilisée en même temps que la charge CPU et la température. Un tiret indique une valeur indisponible.

En mode géré, cliquez sur la tuile violette ou utilisez Entrée ou Espace. La fenêtre [Monitoring](../guide.md#monitoring-du-serveur) réunit les quatre tendances et les volumes. Choisissez **Voir le détail**. Dans le nouvel onglet, la carte **Utilisation de la mémoire** distingue la mémoire utilisée du cache et des tampons. Pour consulter les entrées et sorties du swap, ouvrez **⋯** sur **Utilisation du swap**.

L’aperçu montre la [fenêtre de démonstration](../guide.md#fenêtres-et-gestes). Les tailles `S`, `M`, `L` ou `XL` de cette fenêtre sont sans effet sur la page du monitoring.

## Accès et données

La session de Réglages est nécessaire pour lire les mesures privées. En mode géré, la mesure native reste disponible sans compte Beszel si les compteurs sont accessibles. La mémoire utilisée correspond à la mémoire totale moins celle disponible dans `/proc/meminfo`. Les séries de cache et de swap dépendent des champs fournis par le noyau.

CPU et RAM utilisent un même relevé du noyau Linux visible. La cadence est la plus courte des deux, avec 5 s par défaut et au minimum. La portée hôte doit être confirmée sur l’installation.

Le pourcentage libre vaut 100 % moins la part utilisée. Si le relevé récent ne fournit aucune valeur fiable, la grille affiche « Inconnu ».

Dans l’ancien parcours Beszel, les accès passaient par `NEXT_BESZEL_URL`, `BESZEL_USERNAME`, `BESZEL_PASSWORD` et `BESZEL_SYSTEM_ID`. La collecte native de ce cadran ne requiert aucune de ces variables. `NEXT_REFRESH_RAM` initialise sa cadence. Une mesure absente reste indisponible.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec RAM</summary>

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
  - {id: ram, categorie: accueil, taille: M}
raccourcis: []
collectes: {ram: 5}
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
