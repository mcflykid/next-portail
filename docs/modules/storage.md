# Stockage

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Distinguez le disque suivi par Beszel de l’espace accessible au conteneur et aux données du portail.

![Fenêtre de démonstration de Stockage](../previews/storage.png)

## Sur la grille

La grille indique le nom et le taux d’occupation du volume le plus rempli parmi ceux mesurés. Cliquez sur le cadran ou touchez-le pour voir, volume par volume, l’espace utilisé, la capacité totale et l’espace disponible en Gio. L’espace réservé est exclu du disponible local.

L’état de chaque volume figure sous sa barre d’occupation. La barre passe à l’orange dès 85 % (« Espace limité ») et au rouge dès 95 % (« Presque plein »).

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, renseignez `NEXT_BESZEL_URL`, `BESZEL_USERNAME` et `BESZEL_PASSWORD`. Le compte doit pouvoir lire `systems` et `system_stats`. Sélectionnez une seule machine active avec `BESZEL_SYSTEM_ID` si plusieurs sont visibles. `BESZEL_VOLUME` sélectionne un volume supplémentaire de l’hôte par son nom. Sans sélection, seul un volume supplémentaire unique est accepté. Stockage seul ne consulte pas SMART.

La collecte commune au RAID et au stockage suit la période la plus courte, 30 s par défaut, 15 s au minimum. La variable initiale est `NEXT_REFRESH_STORAGE`.

La racine du conteneur et `/appdata` sont regroupées quand elles partagent le même système de fichiers. Le volume de l’hôte reste distinct. « Mesure indisponible » signale notamment un choix ambigu. Avec [RAID](raid.md), une erreur de la source commune peut aussi retarder le relevé.

Lorsque des [écarts datés](../guide.md#historique) sont disponibles, ouvrez **Écarts** pour comparer l’espace libre de chaque volume en Gio. Choisissez parmi les périodes proposées de 7, 30 ou 365 jours. **Retour** ramène aux volumes.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec Stockage</summary>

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
  - {id: storage, categorie: accueil, taille: M}
raccourcis: []
collectes: {storage: 30}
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
