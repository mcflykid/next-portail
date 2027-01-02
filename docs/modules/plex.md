# Plex

[Tous les modules](../../README.md#modules) · [Guide](../guide.md) · [Lire les états](../guide.md#fraîcheur-des-relevés)

Consultez le nombre de lectures actives et l’état de chaque session anonyme. Les commandes de lecture restent dans Plex.

![Fenêtre de démonstration de Plex](../previews/plex.png)

## Sur la grille

Seules les lectures actives confirmées par un relevé récent sont comptées sous le logo. À zéro, le nombre disparaît. Sans session connue, un clic ou un toucher ouvre Plex directement. Dès qu’une session existe, même en pause, le même geste ouvre la fenêtre. Passez d’une session à l’autre avec les flèches, les boutons, le pavé tactile ou un balayage. Au-delà de dix sessions, un compteur remplace les points. **Ouvrir** rejoint Plex.

La [fenêtre](../guide.md#fenêtres-et-gestes) accepte `S`, `M`, `L` ou `XL`. L’exemple choisit `L`.

## Accès et données

Dans `.env`, `NEXT_PLEX_URL` et `PLEX_API` donnent accès à la lecture des sessions. La fenêtre les numérote « Session Plex 1 », « Session Plex 2 », etc. Elle indique « En lecture », « En pause », « Chargement » ou « État inconnu ».

Lecture toutes les 5 s par défaut et au minimum. En cas d’échec, vérifiez le droit de consulter `/status/sessions`. La variable initiale est `NEXT_REFRESH_PLEX`. Si la dernière lecture s’arrête, la fenêtre reste ouverte avec « Aucune lecture en cours ». Une perte de données affiche « Données indisponibles ».

Pour mettre à jour le cadran, le catalogue lit uniquement `/status/sessions`. La réponse doit identifier les sessions sans ambiguïté. Un message d’erreur ne peut pas faire tomber le compteur à zéro. Un lecteur dont l’état n’est pas reconnu reste dans le compte et porte la mention « État inconnu ». Une panne conserve les mêmes règles de fraîcheur et de reprise que les autres collectes.

Le test Rust `playback_is_exclusive_and_independent_of_the_transport` vérifie les états sans réseau. Le test `plex_privacy_from_real_connector_to_both_indexes_and_sheets` vérifie le nombre de lectures sur un service fictif, les deux index et la fiche publiée. Pour reproduire ces contrôles, exécutez `cargo test --locked --lib plex`. Les appels directs au connecteur Rust conservent leurs détails et les galeries gardent leur accès propre.

Pour les sessions, le portail ne publie ni identité, ni titre de média, ni image, ni progression, ni détail du flux. Les galeries de Radarr, Sonarr et Deemix présentent les ajouts à la bibliothèque sans les associer aux lectures.

Le champ `lien` est public. Au premier démarrage, `NEXT_LINK_PLEX` dans `.env` peut le fournir si `PORTAL_MODULES` inclut `plex`.

<details>
<summary>Exemple complet de config.yaml avec Plex</summary>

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
  - {id: plex, categorie: accueil, taille: L, lien: "https://plex.example.invalid/"}
raccourcis: []
collectes: {plex: 5}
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

## Essayer les lectures fictives

Avec la démonstration intégrée et son catalogue d’exemple, ouvrez la page à l’adresse habituelle puis touchez Plex pour voir les sessions anonymes. Pour essayer les illustrations, ajoutez `#plex` à l’adresse de la grille, rechargez et ouvrez Plex. Les flèches permettent de passer du film à la série et à l’album. Le fond couvre le cadre entier. La position et la taille de la fenêtre restent fixes à écran et réglages identiques.

Ces exemples dépendent du mode de démonstration, de l’adresse fictive de Plex et de la vérification des trois jaquettes. Si une vérification échoue, les sessions restent anonymes. Ajouter `#plex` à une installation connectée ne permet pas de voir les médias en cours.
