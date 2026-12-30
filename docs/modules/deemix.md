# Deemix

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Feuilletez les derniers albums de votre bibliothèque Plex. Le raccourci conserve l’accès à l’interface indépendante de Deemix.

![Fenêtre de démonstration de Deemix](../previews/deemix.png)

## Sur la grille

La grille compte les albums distincts ajoutés aujourd’hui dans Plex. Sans ajout, le logo reste seul. Ce nombre ne renseigne pas sur la santé de Deemix. La fenêtre montre jusqu’à six albums distincts, avec boîtier de CD et disque partiellement visible, titre, artiste, année, date d’ajout et compteur du jour si disponibles. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `NEXT_PLEX_URL` et `PLEX_API` donnent accès en lecture aux sections concernées, à leurs titres et à leurs images, même sans raccourci [Plex](plex.md). Aucune clé Deemix. La consultation des pochettes ne lance ni lecture ni téléchargement. Le service Deemix conserve son propre accès.

Le réglage partagé `collectes.additions` vaut 300 s par défaut, au minimum 60 s. Si la galerie est indisponible, vérifiez la présence d’une section Plex contenant des albums et ses droits. Une liste vide affiche « Aucun ajout ». Un aperçu incomplet ou ancien est signalé. La variable initiale est `NEXT_REFRESH_ADDITIONS`.

Les [galeries](../guide.md#galeries) ouvrent sur le dernier ajout. Les boutons, les flèches et le balayage changent de titre. Une actualisation conserve la sélection et la pause tant que le titre reste accessible. Une image manquante laisse le texte visible.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_DEEMIX` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `deemix`.

<details>
<summary>Exemple complet de config.yaml avec Deemix</summary>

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
  - {id: deemix, categorie: accueil, taille: M, lien: "https://deemix.example.invalid/"}
raccourcis: []
collectes: {additions: 300}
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
