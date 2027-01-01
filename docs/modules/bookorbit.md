# BookOrbit

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Réunissez BD, Comics, Livres et Manga dans une seule fenêtre. Chaque rubrique conserve sa sélection, sa pause et la couleur de sa couverture.

![Fenêtre de démonstration de BookOrbit](../previews/bookorbit.png)

## Sur la grille

La grille indique « Sain » si chaque rubrique suivie a un relevé du jour complet et récent, même sans ajout. Sur grand écran, quatre panneaux s’organisent en deux rangées. Sur téléphone, balayez les onglets pour changer de rubrique et la couverture pour changer d’ouvrage, en portrait ou en paysage. Jusqu’à six ajouts par rubrique montrent le titre, la série, l’année, les pages, la date d’ajout et le compteur du jour selon les données disponibles. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `XL`.

## Accès et données

Dans `.env`, `NEXT_BOOKORBIT_URL` et `BOOKORBIT_API` doivent donner accès à la liste des bibliothèques et à la lecture des livres et vignettes autorisés. Dans `config.yaml`, remplacez les numéros fictifs par des identifiants positifs distincts. Supprimez les clés des rubriques à exclure.

Le réglage partagé `collectes.additions` vaut 300 s par défaut, au minimum 60 s. Sa variable initiale est `NEXT_REFRESH_ADDITIONS`. Une rubrique omise ne déclenche aucune lecture de livre ou de vignette.

Pour chaque rubrique, choisissez la clé qui correspond **au nom exact** dans BookOrbit. Le portail vérifie aussi le numéro. Il refuse les paires ambiguës et ne réaffecte jamais une bibliothèque renommée, inconnue ou audio.

| Rubrique publique | Nom exact dans BookOrbit | Clé privée |
| --- | --- | --- |
| BD | BD | `bd` |
| BD | Bandes dessinées | `bandes_dessinees` |
| Comics | Comics | `comics` |
| Livres | Livres | `livres` |
| Manga | Manga | `manga` |
| Manga | Mangas | `mangas` |

Utilisez une seule clé par rubrique. Par exemple, `bookorbit: {bandes_dessinees: 31, mangas: 46}` active deux rubriques. Les numéros sont fictifs. Si vous changez une clé, le portail attend un relevé de la nouvelle source avant de publier ses données, même si le numéro reste identique.

Les présentations distinguent l’album cartonné, le fascicule, le livre relié et le tome. Chaque rubrique peut être vide, partielle, ancienne ou expirée indépendamment des autres. Les [galeries](../guide.md#galeries) ouvrent sur le dernier ajout. Les boutons, les flèches et le balayage changent de titre. Une actualisation conserve la sélection et la pause tant que le titre reste accessible. Une image manquante laisse le texte visible.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_BOOKORBIT` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `bookorbit`.

<details>
<summary>Exemple complet de config.yaml avec BookOrbit</summary>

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
  - {id: bookorbit, categorie: accueil, taille: XL, lien: "https://bookorbit.example.invalid/"}
raccourcis: []
collectes: {additions: 300}
bookorbit: {bd: 11, comics: 12, livres: 13, manga: 14}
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
