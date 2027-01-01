# MyElectricalData

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez la consommation des sept journées qui précèdent aujourd’hui et repérez les relevés manquants.

![Fenêtre de démonstration de MyElectricalData](../previews/myelectricaldata.png)

## Sur la grille

En mode géré, la tuile lilas affiche le total des sept jours civils terminés hier, en kWh. La courbe s’interrompt à chaque jour absent et le total devient indisponible. Un zéro mesuré compte dans le total. Cliquez sur la tuile ou utilisez Entrée pour ouvrir directement le service configuré dans un nouvel onglet.

Après minuit, tant que la dernière lecture reste fraîche, la courbe conserve les six jours qui font toujours partie de la semaine. Si le relevé d’hier manque, la tuile affiche « Incomplet » et un tiret à la place du total. Le total revient dès que les sept journées sont disponibles.

Dans la démo, touchez une barre ou utilisez les flèches, Début ou Fin pour consulter une journée. La couleur situe la consommation par rapport à la moyenne des sept jours.

La [fenêtre de démonstration](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. En mode géré, la tuile n’ouvre aucune fenêtre intermédiaire.

## Accès et données

Dans `.env`, `NEXT_MYELECTRICALDATA_URL` désigne l’API privée. Le collecteur lit `/api/pdl` et les consommations journalières en cache sans ajouter de jeton. Restreignez l’accès réseau à ces lectures. Un seul point actif avec consommation doit être visible. Son identifiant reste privé.

Lecture toutes les 1 800 s par défaut, minimum technique 5 s. Seules les journées closes en Wh sont prises en compte. Un doublon ou une valeur négative invalide le relevé. La comparaison des semaines exige 14 journées complètes. En cas de relevé ancien ou incomplet, vérifiez la date de fin et la couverture de la source. La variable initiale est `NEXT_REFRESH_MYELECTRICALDATA`.

Dans la démo, les [écarts datés](../guide.md#historique) portent sur le dernier **jour** reçu, même si vous sélectionnez une autre barre. Le bouton **Écarts** propose les périodes pour lesquelles une mesure est disponible.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_MYELECTRICALDATA` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `myelectricaldata`.

<details>
<summary>Exemple complet de config.yaml avec MyElectricalData</summary>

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
  - {id: myelectricaldata, categorie: accueil, taille: M, lien: "https://myelectricaldata.example.invalid/"}
raccourcis: []
collectes: {myelectricaldata: 1800}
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
