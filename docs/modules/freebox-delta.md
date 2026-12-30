# Freebox Delta

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Suivez les débits de votre connexion et distinguez une coupure signalée par la box d’un relevé devenu trop ancien.

![Fenêtre de démonstration de Freebox Delta](../previews/freebox-delta.png)

## Sur la grille

La tuile « Freebox » indique la durée de fonctionnement de la box ou « Erreur » si la box signale une coupure Internet. La fenêtre indique la fibre, la connexion Internet ou une interruption. Elle trace les débits descendant et montant en Mbit/s sur quinze minutes. Elle ajoute, si disponibles, le nombre d’appareils actifs, la température maximale et la durée de fonctionnement. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Appairez le client au préalable. Dans `.env`, indiquez `FREEBOX_HOST_API` sans schéma, `FREEBOX_PORT_API` (443 par défaut), `FREEBOX_ID_API`, `FREEBOX_TOKEN_API` et `FREEBOX_CA_API`, l’autorité PEM encodée en base64. Accordez l’ouverture de session et la lecture de la connexion via l’API v8. Les lectures système et réseau local sont facultatives.

Lecture toutes les 15 s par défaut, minimum 5 s. Si l’autorité est illisible ou l’appairage expiré, vérifiez ces paramètres. Un relevé ancien donne l’heure de la mesure et cesse d’annoncer un état actuel. La variable initiale est `NEXT_REFRESH_FREEBOX_DELTA`.

Les deux débits peuvent être comparés séparément. Les [écarts datés](../guide.md#historique) à 7, 30 et 365 jours apparaissent seulement avec un point de comparaison.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_FREEBOX_DELTA` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `freebox-delta`.

<details>
<summary>Exemple complet de config.yaml avec Freebox Delta</summary>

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
  - {id: freebox-delta, categorie: accueil, taille: M, lien: "https://freebox-delta.example.invalid/"}
raccourcis: []
collectes: {freebox-delta: 15}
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
