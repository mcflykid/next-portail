# DSM

[Tous les modules](../../README.fr.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez la charge de votre NAS Synology et le temps de réponse de DSM.

![Fenêtre de démonstration de DSM](../previews/dsm.png)

## Sur la grille

La fenêtre indique la durée de fonctionnement, les pourcentages CPU et mémoire et la latence de la requête système en millisecondes. L’espace libre et le taux d’occupation apparaissent si DSM renvoie un unique volume exploitable. Cliquez sur l’icône ou touchez-la pour consulter le détail. **Ouvrir** rejoint le service dans un nouvel onglet.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `M`.

## Accès et données

Dans `.env`, renseignez `DSM_HOST_API` sans schéma, `DSM_PORT_API` (HTTPS, 5001 par défaut), `DSM_USER_API` et `DSM_PASSWORD_API`. Le certificat doit être valide. Prévoyez un compte dédié pouvant ouvrir une session et lire `SYNO.Core.System` et `SYNO.Core.System.Utilization`, sans droit de modification.

Lecture toutes les 30 s par défaut, minimum 5 s. Avec une ancienne mesure, la fenêtre indique « Dernier état connu » et « Connexion à confirmer ». En cas de refus, vérifiez l’hôte, le certificat et les droits de lecture. La variable initiale est `NEXT_REFRESH_DSM`.

Le suivi porte sur l’espace libre de l’unique volume reconnu. Les [écarts datés](../guide.md#historique) à 7, 30 et 365 jours apparaissent seulement avec un point de comparaison.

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
