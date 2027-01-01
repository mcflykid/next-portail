# Construire une fenêtre du portail

[Guide du portail](guide.md#fenêtres-et-gestes) · [Modules](../README.fr.md#modules) · [Contrôles](../TESTS.md)

Le module choisit les informations à présenter. Le cœur ouvre et ferme la fenêtre, place son titre, son éventuel lien **Ouvrir**, ses commandes et son heure de relevé. Tous les composants ci-dessous s’exécutent dans le navigateur à partir des données publiques déjà filtrées.

## Exemple de réutilisation

Pour présenter le remplissage et l’espace libre d’un volume, fournissez au module un relevé avec un pourcentage et deux quantités en Gio. Dans cet exemple, le contrat de données a déjà défini ces unités et les seuils de la mesure.

```js
import {capacity, fact, legend} from '../../portal/components.js'

export const showReading = true
export const readingSource = 'volume'

export function detailView({list, x, data}) {
  const thresholds = [85, 95]
  const stale = data.stale?.volume != null
  if (![x.percent, x.used, x.free].every(Number.isFinite)) {
    fact(list, {label: 'Volume', value: 'Mesure indisponible', tone: 'unknown'})
    return
  }
  const format = n => n.toLocaleString('fr-FR') + ' Gio'
  capacity(list, {
    label: 'Données', value: x.percent, thresholds, stale,
    used: format(x.used) + ' utilisés', free: format(x.free) + ' libres'
  })
  legend(list, thresholds)
}
```

`list` est le fragment que le cœur insère en une seule fois. `x` est la valeur courante de `readingSource`. Le nom `volume` sert ici d’exemple. Dans un module réel, utilisez la source déclarée et les unités du connecteur. Consultez [Stockage](../site/modules/storage/widget.js) et [DSM](../site/modules/dsm/widget.js) pour les deux variantes utilisées dans le portail.

## Choisir les composants

| Besoin | Point d’entrée | Paramètres et comportement |
| --- | --- | --- |
| En-tête et état | [core.js](../site/portal/core.js), [details.js](../site/portal/details.js) | Nom du module, `openLabel` pour le lien autorisé, état de fraîcheur et états de chargement ou d’absence. `line` place un message simple. |
| Section | `title(list, label, note)` | Titre et précision facultative. Le titre reste avec la ligne qui le suit lors de la pagination. |
| Chiffres principaux | `indicators(list, items, options)` | `number` pour les nombres et totaux, `compact` pour les états et `rate` pour les débits. Chaque indicateur déclare sa valeur, son unité et ses éventuels seuils. |
| Valeur et commentaire | `fact(list, item)` | Libellé, détail facultatif, valeur et état. Un zéro mesuré reste visible. Une absence reste identifiable. |
| Barre de style 1 | `bar(parent, options)` | Barre de progression accessible, avec le nom, l’unité et la valeur en clair. `max` vaut 100 par défaut. La version courte des températures RAID emploie la même barre. |
| Capacité et repères | `capacity`, `legend` | Remplissage, espace utilisé et disponible, libellé de niveau et repères d’avertissement. |
| Courbes | `chart` fourni par [media.js](../site/portal/media.js) | Historique du système, colonne de mesure, titre, seuils et option `thermal`. Le curseur suit un échantillon réel au pointeur, au doigt ou avec les flèches, Début et Fin. |
| Écarts datés | `compare` fourni par le cœur | Grandeur de référence, unité et facteur de conversion. Les boutons de période correspondent aux seules dates comparables. |
| Liste à jaquettes | `posterList` | [Seerr](../site/modules/seerr/widget.js) donne l’état de chaque demande et sa progression si elle est connue. Le lien du service donne accès à la description. |
| Liste avec détail | `reportList` dans [navigation.js](../site/portal/navigation.js) | [Alertes](../site/modules/alerts/widget.js) garde le résumé et les incidents en évidence. Le détail remplace la liste, puis Retour rétablit la page. |
| Navigation | [navigation.js](../site/portal/navigation.js), `action`, `pager` | Partition selon l’espace disponible après mesure des commandes. Page, période, bouton Retour et focus restent liés à l’ouverture courante. |
| Galerie | [carousel.js](../site/portal/carousel.js) | `createGallery` reçoit les rubriques, le support et le descriptif. [Ajouts](../site/modules/additions/widget.js) fournit la sélection et la fraîcheur. Radarr, Sonarr, Deemix et BookOrbit partagent navigation, pause et reprise. |
| Boîtier | `jacket(parent, kind)` dans [artwork.js](../site/portal/artwork.js) | `bluray` pour le film, `box` pour la série, `album` pour le CD et `book` pour le livre. `printCover(canvas, image)` conserve l’illustration entière et prolonge ses bords sous le papier. Les coques sont préparées hors ligne. La couleur se calcule sur la jaquette d’origine. |
| Calendrier | `activityMap` | Deux semestres à cases carrées. Les emplacements hors période restent neutres et n’annoncent aucune lecture. |
| Pied | `showReading` ou `footerView` | `readingTime` inscrit « Dernier relevé à » dans le fuseau du portail. Plusieurs heures sont admises pour des capteurs réellement asynchrones. Omettre la date du jour dans ce pied. En l’absence de relevé exploitable, présenter l’état de fraîcheur sans inventer d’heure. |

Les fonctions de base se trouvent dans [components.js](../site/portal/components.js). Les styles appartiennent au [cadre](../site/portal/panels.css), aux [composants](../site/portal/components.css) et au [carrousel](../site/portal/carousel.css). Le style 1 est l’unique style de barre livré. Si un style 2 devient utile, définissez sa variante ici, conservez le style 1 par défaut et vérifiez les deux dans les modules consommateurs. Les variantes sont des paramètres JavaScript du composant.

## Résumé, période et états courts

- Fournissez à `indicators` le compteur mesuré, y compris zéro, ou une valeur absente. `stale: true` neutralise les couleurs. Les options `period` et `note` placent le titre de la série qui suit, comme dans les vues historiques CPU et RAM.
- Calculez `percentage(part, total)` uniquement sur le même périmètre. Si le total est nul ou le rapport incohérent, le résultat est `null`. `bar` ne dessine alors aucun taux. Expliquez l’absence ou l’origine du compteur avec `fact`. Dockhand garde ainsi les mises à jour distinctes du nombre de conteneurs du relais.
- Utilisez `hourMinute(stamp)` avec l’instant du relevé en secondes Unix et `duration(seconds)` pour une durée. `showSeconds: true` conserve les secondes sous la minute. Par défaut, la durée courte indique moins d’une minute. L’heure du test de connexion et celle de la mesure restent deux informations distinctes. Ne substituez jamais l’heure d’ouverture de la fenêtre.
- Pour une liste courte, `facts(list, rows, {stale})` place chaque `{label, value, detail, tone}` dans le fragment de `renderDetail`. Une valeur absente ou ancienne prend la couleur inconnue. Gardez une raison lisible et le libellé de la source. Comme pour Seedbox et AirVPN, `mountPages` reçoit les lignes séparées et conserve la pagination existante. `present` et `viewSession` restent responsables de la fenêtre et de sa durée de vie.

## Couleurs et unités

Le premier seuil inclus déclenche l’orange, le second le rouge. Le vert s’applique au-dessous pour une mesure vérifiée. Ces seuils d’affichage ne déclenchent aucune notification. Les conditions du [bilan public](alertes.md) restent indépendantes.

| Mesure | Orange dès | Rouge dès |
| --- | --- | --- |
| Charge CPU du serveur | 75 % | 95 % |
| Température CPU | 75 °C | 85 °C |
| RAM utilisée, CPU et mémoire DSM | 75 % | 90 % |
| Remplissage des volumes | 85 % | 95 % |
| Disques hors NVMe | 45 °C | 55 °C |
| NVMe | 65 °C | 75 °C |

Les couleurs des courbes dépendent des valeurs physiques même quand les graduations changent. La série conserve les interruptions de mesure. Le calcul du maximum et de la moyenne utilise les seuls points disponibles. Les débits et progressions sans seuil d’alerte restent neutres. Le gris signale l’inconnu ou un relevé ancien. Ne transformez jamais un manque de données en zéro ou en bon état.

## Composition et contrôles

Le cadre standard vise une hauteur de 640 px sur ordinateur et 596 px sur téléphone, limitée à 92 % de la hauteur disponible. La largeur reste réglable avec `taille`. Présentez les lignes par pages, les périodes par sélecteur et les détails dans le même cadre. N’ajoutez pas de panneau dépliant. Les transitions restent facultatives pour les personnes qui limitent les animations.

Quatre modules ont une composition particulière. Météo garde son paysage et ses prévisions, Plex ses lectures anonymisées, Sorties son calendrier et MyElectricalData son illustration sur toute la fenêtre. Ces modules conservent le dialogue, la fermeture, le focus et les éléments communs compatibles. Seedbox utilise les indicateurs et les lignes du cadre standard pour des totaux anonymes. Le changement de lecture Plex conserve la géométrie du cadre même si le nombre de sessions change.

Pour tout changement, vérifiez l’ouverture depuis la grille, les données absentes ou anciennes, le retour après actualisation, les textes longs, le clavier, le toucher et une rotation. Les contrôles [des composants](../tests/components.test.mjs), [des fenêtres](../tests/windows.cjs), [des périodes](../tests/comparisons.cjs), [des galeries](../tests/galleries.cjs) et [des alertes](../tests/alerts.cjs) travaillent sur des relevés fictifs. L’ajout d’un fichier commun exige aussi de mettre à jour les listes fermées du contexte Docker, de Rust et de Caddy et leurs tests de refus.
