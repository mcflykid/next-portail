# Dockhand

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Voyez combien de conteneurs sont en cours d’exécution sans erreur signalée et combien de mises à jour Dockhand signale dans ses environnements.

![Fenêtre de démonstration de Dockhand](../previews/dockhand.png)

## Sur la grille

Quand un relevé récent signale des mises à jour, leur nombre apparaît en orange. La mention « 0 MAJ » apparaît quand Dockhand ne signale aucune mise à jour et que l’inventaire récent et non vide ne signale ni arrêt ni erreur de santé. Un arrêt ou une alerte donne alors « Problème ».

Cliquez sur l’icône ou touchez-la pour consulter les deux indicateurs. Celui du relais Docker passe à l’orange si un ou deux conteneurs sont arrêtés ou en défaut, au rouge à partir de trois. Celui de Dockhand passe à l’orange dès la première mise à jour et au rouge à partir de cinq. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `NEXT_DOCKER_URL` désigne exclusivement le [relais de lecture](../guide.md#relais-docker). `NEXT_DOCKHAND_URL` permet la lecture de `/api/dashboard/stats` sans en-tête d’authentification ajouté par le portail. Limitez l’accès à cette route depuis le collecteur.

L’inventaire passe toutes les 30 s, au minimum toutes les 5 s. Avec [AirVPN](airvpn.md), la période commune tombe par défaut à 10 s. Les mises à jour sont interrogées au mieux toutes les 900 s, même si `collectes.dockhand` demande moins. La variable initiale est `NEXT_REFRESH_DOCKHAND`.

Le relais compte les conteneurs en cours d’exécution et retire ceux en échec de santé. Certains conteneurs n’ont aucun contrôle de santé ou démarrent encore. Ce nombre ne garantit donc pas la disponibilité des applications. Un inventaire vide ou incertain masque le ratio. Le cumul de plusieurs environnements reste un nombre, sans division par le total du relais. Une source manquante peut laisser l’autre disponible. Toute action reste dans Dockhand.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_DOCKHAND` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `dockhand`.

<details>
<summary>Exemple complet de config.yaml avec Dockhand</summary>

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
  - {id: dockhand, categorie: accueil, taille: M, lien: "https://dockhand.example.invalid/"}
raccourcis: []
collectes: {dockhand: 30}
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
