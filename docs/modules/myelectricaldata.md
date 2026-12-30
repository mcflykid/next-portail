# MyElectricalData

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Comparez la consommation des sept derniers jours complets disponibles à celle des sept jours précédents.

![Fenêtre de démonstration de MyElectricalData](../previews/myelectricaldata.png)

## Sur la grille

La tuile affiche uniquement le logo et le nom **MyElectricalData**. Cliquez sur l’icône ou touchez-la pour ouvrir la fenêtre. Vous y trouverez les consommations par jour, les dates de la semaine, le total en kWh, la moyenne quotidienne et l’écart entre les deux semaines. La variation en pourcentage exige un total précédent positif. **Ouvrir** rejoint le service dans un nouvel onglet.

Touchez une barre ou utilisez les flèches, Début ou Fin pour consulter une journée. La couleur de la barre situe la consommation par rapport à la moyenne des sept jours. La légende indique « Faible » sous 90 % de cette moyenne, « Élevée » au-dessus de 110 % et « Moyenne » entre ces deux seuils inclus.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `NEXT_MYELECTRICALDATA_URL` désigne l’API privée. Le collecteur lit `/api/pdl` et les consommations journalières en cache sans ajouter de jeton. Restreignez l’accès réseau à ces lectures. Un seul point actif avec consommation doit être visible. Son identifiant reste privé.

Lecture toutes les 1 800 s par défaut, minimum technique 5 s. Il faut 14 journées consécutives en Wh avant aujourd’hui, sans doublon ni valeur négative. En cas de relevé ancien ou incomplet, vérifiez la date de fin et la couverture de la source. La variable initiale est `NEXT_REFRESH_MYELECTRICALDATA`.

Les [écarts datés](../guide.md#historique) portent sur le dernier **jour** reçu, même si vous sélectionnez une autre barre. Le bouton **Écarts** propose les périodes de 7, 30 ou 365 jours pour lesquelles une mesure est disponible. **Retour** ramène au bilan hebdomadaire.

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
