# Cloudflare

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md)

Ouvrez votre interface Cloudflare pour consulter vos services.

![Icône de démonstration de Cloudflare](../previews/cloudflare.png)

## Raccourci

Le logo et le nom s’affichent sur la grille. Par défaut, l’anneau bleu signale un lien Internet. Cliquez, touchez l’icône ou pressez Entrée pour ouvrir le service dans un nouvel onglet.

Sans fenêtre, `S`, `M`, `L` et `XL` n’ont aucun effet.

## Accès et données

Le portail ne demande pas de jeton Cloudflare et ne lit ni zones ni paramètres DNS. Préférez un point d’entrée générique, sans identifiant de compte. Seuls le nom, l’icône et le lien sont proposés. Aucune autorisation d’API à donner au portail.

Aucune collecte, aucun intervalle ni état de fraîcheur. L’anneau ne mesure pas la disponibilité. En cas d’échec, vérifiez l’adresse, l’accès depuis votre appareil et vos droits dans le service.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_CLOUDFLARE` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `cloudflare`.

<details>
<summary>Exemple complet de config.yaml avec Cloudflare</summary>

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
  - {id: cloudflare, categorie: accueil, lien: "https://cloudflare.example.invalid/"}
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
