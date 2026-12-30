# AirVPN

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Vérifiez si Gluetun confirme la protection du tunnel. Une session AirVPN ouverte ne suffit pas à l’établir.

![Fenêtre de démonstration de AirVPN](../previews/airvpn.png)

## Sur la grille

Le nom accessible de l’icône et le bouclier de la fenêtre indiquent l’état du tunnel. Un inventaire valide peut signaler un conteneur absent, arrêté, en démarrage, sain ou en erreur. Une santé non renseignée ou un relevé ancien laisse l’état inconnu. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Chaque source est facultative et possède sa propre autorisation dans `.env`.

| Source | Lecture nécessaire | Période effective par défaut |
| --- | --- | --- |
| Tunnel | `NEXT_DOCKER_URL` via [proxy-portail](../guide.md#relais-docker) et `GLUETUN_CONTAINER`, par défaut `gluetun` | 10 s, minimum 5 s, partagée avec [Dockhand](dockhand.md) |
| Sortie | `NEXT_GLUETUN_URL` et `GLUETUN_API` pour `/v1/publicip/ip` | 30 s minimum |
| Compte | `AIRVPN_API` pour les informations du compte et `AIRVPN_DEVICE_API` pour le nom de l’appareil | 300 s minimum |

Le réglage `collectes.airvpn` s’applique aux trois lectures dans le respect de ces minima. La variable initiale est `NEXT_REFRESH_AIRVPN`.

L’échéance du compte est séparée. Seul un tunnel sain et récent permet d’afficher le pays, la ville et la carte approximative, sans adresse IP. La durée, les débits et le trafic nécessitent en plus une session associée à l’appareil. Les informations manquantes peuvent donner un état partiel.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_AIRVPN` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `airvpn`.

<details>
<summary>Exemple complet de config.yaml avec AirVPN</summary>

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
  - {id: airvpn, categorie: accueil, taille: M, lien: "https://airvpn.example.invalid/"}
raccourcis: []
collectes: {airvpn: 10}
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
