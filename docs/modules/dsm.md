# DSM

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez la charge de votre NAS Synology et le temps de réponse de DSM.

![Fenêtre de démonstration de DSM](../previews/dsm.png)

## Sur la grille

Cliquez sur l’icône ou touchez-la pour consulter la durée de fonctionnement du NAS et le temps de réponse de DSM en millisecondes. Les indicateurs du processeur et de la mémoire passent à l’orange dès 75 % et au rouge dès 90 %. **Ouvrir** rejoint le service dans un nouvel onglet.

Si DSM renvoie un unique volume exploitable, la fenêtre affiche l’espace libre sur le total et le taux d’occupation. La barre d’occupation passe à l’orange dès 85 % et au rouge dès 95 %.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, renseignez `DSM_HOST_API` sans schéma, `DSM_PORT_API` (HTTPS, 5001 par défaut), `DSM_USER_API` et `DSM_PASSWORD_API`. Le certificat doit être valide. Prévoyez un compte dédié pouvant ouvrir une session et lire `SYNO.Core.System` et `SYNO.Core.System.Utilization`, sans droit de modification.

Lecture toutes les 30 s par défaut, minimum 5 s. Avec une ancienne mesure, la fenêtre indique « Dernier état connu » et « Connexion à confirmer ». En cas de refus, vérifiez l’hôte, le certificat et les droits de lecture. La variable initiale est `NEXT_REFRESH_DSM`.

Le bouton **Écarts** apparaît si l’espace libre du volume peut être comparé à un relevé antérieur. Choisissez parmi les périodes disponibles de 7, 30 ou 365 jours pour lire les [écarts datés](../guide.md#historique) en Go. **Retour** ramène aux mesures du NAS.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_DSM` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `dsm`.

<details>
<summary>Exemple complet de config.yaml avec DSM</summary>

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
  - {id: dsm, categorie: accueil, taille: M, lien: "https://dsm.example.invalid/"}
raccourcis: []
collectes: {dsm: 30}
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
