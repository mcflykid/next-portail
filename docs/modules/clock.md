# Horloge

[Tous les modules](../../README.md#modules) · [Guide](../guide.md)

Gardez l’heure du portail sous les yeux, même si votre appareil est réglé sur un autre fuseau.

![Icône de démonstration de Horloge](../previews/clock.png)

## Sur la grille

L’horloge reste au centre des 37 positions, même en mode déplacement. Les chiffres de l’heure restent au centre de la tuile. La date apparaît juste en dessous. Le jour et le mois sont abrégés en français. Le lecteur d’écran annonce la date complète. Le clic et le toucher n’ouvrent rien.

Sans fenêtre, `S`, `M`, `L` et `XL` n’ont aucun effet.

## Accès et données

Horloge, [Météo](weather.md), [Alertes](alerts.md) et Réglages gardent leur tuile à bord jaune. Conservez les entrées `clock` et `weather` dans le YAML. Dans `.env`, `TZ` choisit le fuseau IANA, par défaut `Europe/Paris`. Ni compte ni API.

Sur la page visible, le navigateur vérifie l’heure chaque seconde et actualise l’affichage au changement de minute dans le fuseau du portail. Au retour de veille, il rattrape le temps écoulé. Aucun état de collecte. En cas de décalage, vérifiez l’horloge de l’appareil et `TZ`.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec Horloge</summary>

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
raccourcis: []
collectes: {}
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
