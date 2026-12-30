# C411

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md)

Rejoignez le site C411 depuis le portail.

![Icône de démonstration de C411](../previews/c411-site.png)

## Raccourci

Le logo et le nom s’affichent sur la grille. Par défaut, l’anneau bleu signale un lien Internet. Cliquez, touchez l’icône ou pressez Entrée pour ouvrir le service dans un nouvel onglet.

Sans fenêtre, `S`, `M`, `L` et `XL` n’ont aucun effet.

## Accès et données

Les transferts se consultent sur [Seedbox](c411.md), dont l’identifiant est `c411`. Ce raccourci utilise `c411-site` et ne lit aucun transfert. Seuls le nom, l’icône et le lien sont proposés. Aucune autorisation d’API à donner au portail.

Aucune collecte, aucun intervalle ni état de fraîcheur. L’anneau ne mesure pas la disponibilité. En cas d’échec, vérifiez l’adresse, l’accès depuis votre appareil et vos droits dans le service.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_C411_SITE` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `c411-site`.

<details>
<summary>Exemple complet de config.yaml avec C411</summary>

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
  - {id: c411-site, categorie: accueil, lien: "https://c411-site.example.invalid/"}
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
