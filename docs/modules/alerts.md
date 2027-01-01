# Alertes

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Sachez ce qui a changé, ce qui fonctionne encore et ce qui reste à vérifier. Le bilan français est identique pour tous les visiteurs.

![Fenêtre de démonstration des alertes](../previews/alerts.png)

## Sur la grille

La bordure jaune identifie une tuile native. La couleur de la cloche indique l’état du bilan. Le rouge signale un incident critique actuel et confirmé. L’orange indique une dégradation. Le gris marque le manque d’observations et le vert des mesures récentes sans anomalie détectée. Clic, toucher, Entrée ou Espace ouvrent le rapport daté.

Le bilan présente les incidents en cours. Selon les données disponibles, choisissez **Points à vérifier**, **Rétablissements**, **Services vérifiés** ou **Ressources du serveur**. Les flèches permettent de parcourir les éléments d’une rubrique. **Retour** ramène au bilan. **Voir la fiche** ouvre le détail du module concerné quand celui-ci est disponible.

En HTTPS, ouvrez **Gérer** après vous être connecté dans **Réglages**. **Masquer** retire une alerte confirmée du bilan et de son indicateur pour tous les visiteurs à la prochaine actualisation. **Réafficher** la remet dans le bilan. Seul le propriétaire voit cette liste. La surveillance, l’historique et les canaux d’envoi restent actifs. Un changement de gravité, de règle ou d’incident annule le masquage. Un manque de données reste visible. Une alerte qui revient après rétablissement est un nouvel incident.

Le Portail conserve uniquement les empreintes des acquittements en cours dans le fichier privé `.alertes-masquees.json` d’AppData. En cas de fichier invalide, les alertes restent visibles. Ne le publiez pas.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

La tuile reste présente. Ajoutez `alerts` à `modules` pour produire le bilan. Si l’ancienne configuration masquait ce module, la migration conserve ses réglages et limite le traitement au bilan local avec `alertes.local_uniquement`. Le collecteur produit le bilan à partir des seules données publiques des modules actifs, sans clé ni service tiers requis. Le navigateur relit normalement l’index toutes les 5 s avec ce cadran. Le bilan dépend des prochaines publications et des délais de confirmation, avec une validité maximale de trois minutes.

Sans relevé exploitable, hors connexion ou après expiration, la cloche reste grise. Une collecte impossible ne prouve pas une panne. Ajoutez une source de mesures pour obtenir un diagnostic. Les seuils de l’exemple sont laissés vides et les canaux désactivés.

Les avis du navigateur demandent un accord explicite et une page visible. Les [canaux privés, budgets et fournisseurs facultatifs](../alertes.md) se règlent séparément dans `.env` et `alertes`.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec Alertes</summary>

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
  - {id: alerts, categorie: accueil, taille: L}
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
