# RAID

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Vérifiez la synchronisation d’une grappe et, séparément, les indications SMART de ses disques.

![Fenêtre de démonstration de RAID](../previews/raid.png)

## Sur la grille

« Sain » exige un relevé récent qui confirme le bon état de la grappe et des disques contrôlés. Le décompte indique les membres synchronisés sur le total connu. Une panne SMART reste visible même si l’état de la grappe est inconnu.

En mode géré, cliquez ou appuyez sur la tuile turquoise pour ouvrir la fenêtre RAID. Au clavier, utilisez Entrée ou Espace. La fenêtre distingue état de la grappe et résultat SMART. Une session valide donne accès aux disques. Pour chaque membre identifié, la fenêtre et le tableau privé indiquent le modèle fourni par Linux et le numéro d’emplacement dans la grappe. Deux disques identiques restent ainsi distinguables. Si le modèle manque ou si l’association est incertaine, seul l’emplacement est affiché. Le nom ne renseigne pas sur la santé SMART. Pour les courbes d’E/S et le tableau **S.M.A.R.T.**, ouvrez la tuile violette et choisissez [Voir le détail](../guide.md#monitoring-du-serveur). Sélectionnez un disque dans le tableau pour consulter sa fiche.

L’aperçu montre la [fenêtre de démonstration](../guide.md#fenêtres-et-gestes). Les tailles `S`, `M`, `L` ou `XL` de cette fenêtre sont sans effet sur la page du monitoring.

## Accès et données

La session de Réglages est nécessaire pour lire les mesures privées. Seule l’entrée `raid` de `modules` dans `config.yaml` déclare une grappe. Elle reste visible même avec `afficher: false`. Retirer cette entrée supprime la tuile et son contrôle dans le bilan. Si la grappe devient inaccessible, gardez l’entrée et vérifiez la cause.

La collecte commune au RAID et au stockage suit la période la plus courte, 30 s par défaut, 15 s au minimum. La variable initiale est `NEXT_REFRESH_RAID`.

`PORTAL_MD=1` dans `.env` permet la lecture des métadonnées déjà visibles dans `/sys/block`. Sans accès ou en présence de plusieurs grappes, le portail ne peut pas identifier une grappe unique et affiche un état inconnu. Ne donnez aucun accès aux périphériques bruts.

La page privée indique séparément la dernière mesure SMART disponible. Un disque en veille ou une lecture omise conservent un état indéterminé. Ces tentatives ne confirment ni une panne ni une guérison.

Sans source SMART native activée, la lecture SMART transitoire nécessite l’accès existant à `smart_devices`, `NEXT_BESZEL_URL`, `BESZEL_USERNAME`, `BESZEL_PASSWORD` et `BESZEL_SYSTEM_ID` explicite. Une erreur SMART récente reste signalée même si le RAID est inconnu. Une synchronisation réussie ne valide pas SMART.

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
