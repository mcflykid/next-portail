# Stockage

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Identifiez le volume mesuré et l’espace disponible pour les données du portail.

![Fenêtre de démonstration de Stockage](../previews/storage.png)

## Sur la grille

La tuile bleue présente le nom, l’occupation et l’espace disponible. Elle alterne toutes les six secondes entre Système, Data et Home, selon les volumes configurés. Une alerte critique prend la priorité, puis une mesure indisponible. Le survol, le focus, une fenêtre ouverte et le mouvement réduit suspendent l’alternance.

Cliquez ou appuyez sur la tuile pour ouvrir la fenêtre Stockage. Au clavier, utilisez Entrée ou Espace. Les autres volumes restent consultables pendant une alerte. Pour l’historique, ouvrez la tuile violette et choisissez [Voir le détail](../guide.md#monitoring-du-serveur). Retrouvez les cartes de chaque volume configuré et ouvrez **⋯** sur sa carte d’E/S pour examiner son activité.

L’aperçu montre la [fenêtre de démonstration](../guide.md#fenêtres-et-gestes). Les tailles `S`, `M`, `L` ou `XL` de cette fenêtre sont sans effet sur la page du monitoring.

## Accès et données

La session de Réglages est nécessaire pour lire les mesures privées. Les montages locaux sont vérifiés individuellement. Une racine de type overlay ou un montage absent restent indisponibles. Pour les volumes de l’hôte, déclarez les rôles et les libellés de [Next Sonde](../sonde.md#volumes-hôte-optionnels). Par exemple, `volumes: {root: Système, data: Archives}` affiche ces deux volumes. Sans leurs témoins valides, le portail conserve les libellés et indique les mesures absentes.

Sans grappe déclarée, la page privée **Stockage** présente aussi la santé des disques explicitement confiés à Next Sonde. Ces emplacements sont indépendants des points de montage. Cette lecture réutilise le relevé de la sonde, sans activer de tuile ni d’alerte RAID. Avec une grappe déclarée, consultez **RAID** pour ce tableau.

La collecte commune au RAID et au stockage suit la période la plus courte, 30 s par défaut, 15 s au minimum. La variable initiale est `NEXT_REFRESH_STORAGE`.

La racine du conteneur et `/appdata` sont regroupées quand elles partagent le même système de fichiers. Les E/S se rapportent au périphérique identifié pour les données du portail. La ligne Hôte reste indisponible sans mesure dédiée.

Dans l’ancien parcours Beszel, les accès passaient par `NEXT_BESZEL_URL`, `BESZEL_USERNAME`, `BESZEL_PASSWORD` et `BESZEL_SYSTEM_ID`. `BESZEL_VOLUME` désignait le volume distant. La lecture native des montages locaux ne requiert aucune de ces variables.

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
