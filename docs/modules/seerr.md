# Seerr

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez les demandes qui attendent encore une réponse ou la mise à disposition du média.

![Fenêtre de démonstration de Seerr](../previews/seerr.png)

## Sur la grille

La grille indique le nombre de demandes ouvertes, y compris zéro, si le relevé est récent. La fenêtre distingue les demandes en attente, en traitement, partiellement disponibles et disponibles. Les plus récentes déjà disponibles complètent la liste jusqu’à huit entrées si nécessaire. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `NEXT_SEERR_URL` et `SEERR_API` doivent permettre la lecture des demandes et des fiches de film ou de série. Les titres, types, statuts et progressions connus sont publics. Pour les affiches, activez [Radarr](radarr.md) ou [Sonarr](sonarr.md) et renseignez leur paire URL et clé.

Lecture toutes les 60 s par défaut, minimum 15 s. Après 1 h sans changement des volumes d’un transfert incomplet, la fiche le signale. Un inventaire incohérent est rejeté. Une liste valide mais vide donne « Aucune demande ». Sur un relevé ancien, « À vérifier » remplace le nombre. La variable initiale est `NEXT_REFRESH_SEERR`.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_SEERR` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `seerr`.

<details>
<summary>Exemple complet de config.yaml avec Seerr</summary>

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
  - {id: seerr, categorie: accueil, taille: M, lien: "https://seerr.example.invalid/"}
raccourcis: []
collectes: {seerr: 60}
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
