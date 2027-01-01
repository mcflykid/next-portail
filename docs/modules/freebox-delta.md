# Freebox

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Comparez les débits actuels aux capacités maximales de la Freebox et consultez le nombre d’appels manqués non consultés.

![Fenêtre de démonstration de Freebox](../previews/freebox-delta.png)

## Sur la grille

La tuile indique depuis combien de temps la Freebox est allumée. Cliquez sur l’icône ou touchez-la pour lire les débits descendant et montant, puis les capacités maximales Ethernet dans chaque sens, en Mbit/s. **Ouvrir** rejoint le service dans un nouvel onglet.

Le compteur indique uniquement les appels manqués non consultés. Un zéro confirme qu’il n’en reste aucun. « Indisponible » signifie que le portail n’a pas pu établir ce nombre. L’état de la connexion Internet est réservé au rapport Alertes.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Appairez le client au préalable. Dans `.env`, indiquez `FREEBOX_HOST_API` sans schéma, `FREEBOX_PORT_API` (443 par défaut), `FREEBOX_ID_API`, `FREEBOX_TOKEN_API` et `FREEBOX_CA_API`, l’autorité PEM encodée en base64. Accordez l’ouverture de session et la lecture de la connexion via l’API v8. La lecture facultative des informations système fournit la durée de fonctionnement.

Le collecteur compte les appels uniquement si la [permission `calls`](https://dev.freebox.fr/sdk/os/login/) vaut déjà `true` dans la session. Seuls les [appels](https://dev.freebox.fr/sdk/os/call/) manqués encore marqués comme nouveaux sont comptés. Le portail ne marque aucun appel comme lu et ne publie ni noms, ni numéros, ni liste d’appels.

Lecture toutes les 15 s par défaut, minimum 5 s. Si l’autorité est illisible ou l’appairage expiré, vérifiez ces paramètres. Un relevé ancien conserve l’heure et les derniers débits connus. Le compteur d’appels reste alors indisponible jusqu’à une nouvelle lecture autorisée. La variable initiale est `NEXT_REFRESH_FREEBOX_DELTA`.

Pour obtenir des Mbit/s, le portail convertit les [mesures de Freebox OS](https://dev.freebox.fr/sdk/os/connection/) selon leur unité.

- Les débits descendant (`down`) et montant (`up`) proviennent des champs `rate_down` et `rate_up` en octets par seconde. Le portail les multiplie par 8 puis les divise par 1 000 000.
- Les capacités `bandwidth_down` et `bandwidth_up` sont en bits par seconde. Le portail les divise par 1 000 000.

La fenêtre Freebox affiche le dernier relevé. Le guide décrit les [écarts datés](../guide.md#historique) disponibles dans les autres fenêtres.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_FREEBOX_DELTA` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `freebox-delta`.

<details>
<summary>Exemple complet de config.yaml avec Freebox</summary>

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
