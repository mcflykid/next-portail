# Météo

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Voyez le temps actuel et le risque de pluie pour les prochaines heures. Ce cadran reste présent même sans service météo.

![Fenêtre de démonstration de Météo](../previews/weather.png)

## Sur la grille

Le cadran associe température, état du ciel, cycle solaire et phase lunaire. Une probabilité de pluie d’au moins 60 % dans l’heure déclenche un signal. La fenêtre indique aussi le ressenti, les extrêmes, le lever et le coucher, le décompte et jusqu’à huit prévisions horaires. Cliquez sur le cadran ou touchez-le pour consulter le détail.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, `METEO_URL` contient la requête complète vers une API compatible [Open-Meteo](https://open-meteo.com/en/docs). Autorisez uniquement la lecture des prévisions. Adaptez les coordonnées et le fuseau à `TZ`. Les heures sont des secondes Unix. `WEATHER_DAYS` peut associer à une date un libellé public de 64 caractères au plus.

La collecte `weather` a lieu toutes les 900 s au minimum et par défaut. Sans URL, la météo reste non configurée. Le collecteur attend 24 prévisions futures ordonnées et les extrêmes du jour. La vue écarte une observation de plus d’une heure ou de plus de 15 minutes dans le futur. Elle affiche alors « Météo indisponible » et conserve la date. La variable initiale est `NEXT_REFRESH_WEATHER`.

Exemple fictif, à adapter aux conditions de votre fournisseur.

```dotenv
TZ=Europe/Paris
METEO_URL='https://meteo.example.invalid/v1/forecast?latitude=48&longitude=2&timezone=Europe%2FParis&timeformat=unixtime&forecast_days=3&past_days=1&current=temperature_2m,apparent_temperature,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=temperature_2m_min,temperature_2m_max,sunrise,sunset'
WEATHER_DAYS='{"01-01":"Nouvel an"}'
```

Ce cadran ne prend pas de champ `lien`. Pour rejoindre un site, ajoutez un [raccourci distinct](../guide.md#personnaliser-la-grille).

<details>
<summary>Exemple complet de config.yaml avec Météo</summary>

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
  - {id: weather, categorie: accueil, taille: M}
raccourcis: []
collectes: {weather: 900}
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
