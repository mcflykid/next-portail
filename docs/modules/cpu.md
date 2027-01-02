# CPU

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Repérez une hausse de charge et voyez si elle coïncide avec une montée de température.

![Fenêtre de démonstration de CPU](../previews/cpu.png)

## Sur la grille

La tuile violette réunit charge CPU, RAM utilisée et température du processeur. Un tiret indique une valeur indisponible.

En mode géré, cliquez sur cette tuile ou utilisez Entrée ou Espace pour ouvrir [Monitoring](../guide.md#monitoring-du-serveur). La fenêtre montre les tendances du CPU, de la RAM, du débit reçu et de la température CPU, puis les volumes configurés. **Voir le détail** ouvre la page privée dans un nouvel onglet. Choisissez une période puis utilisez **⋯** sur la carte **Utilisation du CPU** pour explorer les états du processeur et les cœurs disponibles.

L’aperçu montre la [fenêtre de démonstration](../guide.md#fenêtres-et-gestes). Les tailles `S`, `M`, `L` ou `XL` de cette fenêtre sont sans effet sur la page du monitoring.

## Accès et données

La session de Réglages est nécessaire pour lire les mesures privées. En mode géré, [Next Sonde](../sonde.md) est nécessaire pour lire les compteurs de l’hôte. Le calcul utilise les variations des compteurs Linux. Il exclut le repos et l’attente des E/S. Après un redémarrage ou une remise à zéro, il faut deux relevés compatibles.

CPU et RAM utilisent le même relevé de Next Sonde. Le Portail applique la plus courte des deux cadences, avec un minimum de 5 s. Les compteurs expirent après 15 s. Le capteur de température suit sa propre cadence.

La température dépend du capteur Linux `coretemp`, paquet 0. Sans ce capteur, la charge reste consultable. La page privée présente aussi la charge moyenne, les états CPU et jusqu’à 32 cœurs logiques. Avec Next Sonde, elle indique le dernier démarrage estimé, les températures et les vitesses de ventilateurs lorsque ces données sont accessibles. Une lecture refusée est signalée à part.

`NEXT_REFRESH_CPU` initialise sa cadence. Une mesure absente reste indisponible.

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec CPU</summary>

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
  - {id: cpu, categorie: accueil, taille: L}
raccourcis: []
collectes: {cpu: 5}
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
