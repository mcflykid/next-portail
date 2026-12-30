# CPU

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Repérez une hausse de charge et voyez si elle coïncide avec une montée de température sur la machine suivie par Beszel.

![Fenêtre de démonstration de CPU](../previews/cpu.png)

## Sur la grille

La température en °C apparaît à côté de la charge en pourcentage si la sonde répond. Dans la fenêtre, les deux courbes couvrent jusqu’à quatre heures, avec moyennes, maxima et heures des derniers points. Parcourez les valeurs au pointeur ou au clavier. Cliquez sur le cadran ou touchez-le pour consulter le détail.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, renseignez `NEXT_BESZEL_URL`, `BESZEL_USERNAME` et `BESZEL_PASSWORD`. Le compte doit pouvoir lire `systems` et `system_stats`. Sélectionnez une seule machine active avec `BESZEL_SYSTEM_ID` si plusieurs sont visibles.

La collecte commune [CPU](cpu.md) et [RAM](ram.md) suit la période la plus courte, 5 s par défaut et au minimum. Un échantillon Beszel d’une minute en retard de plus de 180 s ou en avance de plus de 30 s est écarté. La variable initiale est `NEXT_REFRESH_CPU`.

Sans la sonde `coretemp_package_id_0`, la charge reste consultable. Une interruption laisse un trou dans la courbe. Les [écarts datés](../guide.md#historique) à 7, 30 et 365 jours apparaissent seulement avec un point de comparaison.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec CPU</summary>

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
  - {id: cpu, categorie: accueil, taille: L}
raccourcis: []
collectes: {cpu: 5}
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
