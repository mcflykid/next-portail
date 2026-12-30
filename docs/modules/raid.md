# RAID

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Vérifiez la synchronisation d’une grappe et, séparément, les indications SMART de ses disques.

![Fenêtre de démonstration de RAID](../previews/raid.png)

## Sur la grille

« Sain » exige un relevé récent qui confirme le bon état de la grappe et de chaque disque. Une panne ou un disque manquant donne « Erreur ». Une vérification en cours donne « À vérifier ».

Cliquez sur le cadran ou touchez-le pour voir l’état du RAID, le nombre de disques synchronisés et la progression de l’opération en cours, si elle est connue. Parcourez les pages avec les flèches pour consulter les emplacements, les rôles, la capacité en Gio et l’état SMART de chaque disque.

Quand la température est disponible, son indicateur passe à l’orange dès 45 °C et au rouge dès 55 °C. Pour les disques identifiés comme NVMe, ces seuils visuels sont de 65 °C et 75 °C.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, renseignez `NEXT_BESZEL_URL`, `BESZEL_USERNAME` et `BESZEL_PASSWORD`. Le compte doit pouvoir lire `systems` et `system_stats`. Sélectionnez une seule machine active avec `BESZEL_SYSTEM_ID` si plusieurs sont visibles. Autorisez aussi la lecture de `smart_devices`.

La collecte commune au RAID et au stockage suit la période la plus courte, 30 s par défaut, 15 s au minimum. La variable initiale est `NEXT_REFRESH_RAID`.

Facultatif, `PORTAL_MD=1` permet la lecture des métadonnées Linux visibles dans `/sys/block`. Aucun montage de disque ni privilège supplémentaire. En présence de plusieurs grappes Linux, la plus préoccupante est retenue. Un membre synchronisé sans mesure SMART individuelle garde une santé inconnue. Un inventaire incomplet peut rendre la source indisponible.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec RAID</summary>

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
  - {id: raid, categorie: accueil, taille: L}
raccourcis: []
collectes: {raid: 30}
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
