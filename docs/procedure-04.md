# Revue et livraison 0.4.0

## Une modification, une revue

1. Ouvrir une petite PR par changement cohérent, avec son test et la documentation utile. Indiquer l’objectif, les risques, le résultat attendu et le moyen de revenir en arrière. Séparer les retouches de présentation des changements de sécurité ou de migration.
2. Sur données fictives, reproduire le défaut ou montrer le besoin avec un test qui échoue avant correction. Joindre les résultats ciblés avant et après. Faire relire le code et les critères par une autre personne.
3. Protéger les branches de référence. Exiger la revue et les contrôles obligatoires réussis sur le SHA exact proposé. Après modification, renouveler les preuves concernées. Vérifier également le SHA intégré qui servira à construire la version.

## Contrôles proportionnés

| Étape | Contrôles attendus |
|---|---|
| Chaque PR | Tests déterministes du lot et de ses interfaces, y compris les refus et les cas dégradés. |
| Cœur, accès ou données | Étendre aux modules dépendants, aux droits, à la révocation, aux données publiques et privées, aux interactions et aux anciens formats concernés. |
| Candidat à la livraison | Recette complète sur AMD64 et ARM64, installation neuve, migration depuis le prototype 0.1.0, confidentialité des sorties, sauvegarde et démarrage sur copie restaurée de la 0.4.0. |

Sur GitHub, exécuter sur Ubuntu avec WebKit et Chromium les tests obligatoires des gestes et des données. Publier séparément pour chaque moteur le verdict du diagnostic provisoire de rendu et de cadence. Un échec du diagnostic reste visible et ne bloque pas la PR. Une mesure absente ne vaut jamais réussite. Lier le [ticket de réactivation nº 7](https://github.com/mcflykid/next-portail/issues/7), les conditions de reproduction et les critères de retour au contrôle obligatoire. Séparer les latences du pilote distant des temps mesurés dans le navigateur. Conserver les seuils de la recette représentative sur Mac et sur le banc Linux.

Mesurer les performances dans un banc distinct et représentatif. Conserver les jeux, appareils, moteurs, versions et conditions de charge, distinguer démarrages à froid et réouvertures, puis comparer les distributions à une référence identifiée. Fixer les critères avant la mesure.

Un échec intermittent reste visible et conserve son verdict dans le contrôle concerné. Tout échec d’un contrôle obligatoire bloque la suite. Conserver la première trace, isoler la charge du produit, du pilote et du banc, puis vérifier la correction par une contre-épreuve. Une relance réussie seule ne suffit pas. Ne pas assouplir les seuils, supprimer un scénario ou contourner une protection pour obtenir un succès.

Pour un incident de distribution, appliquer le [protocole T7](../TESTS.md#t7--distribution-et-restauration). Documenter le SHA, la chaîne de construction et d’export réellement utilisée et les écarts avec le runner. Distinguer une preuve de lecture d’archive, une reproduction ciblée et la qualification de l’artefact exact. Conserver le motif expurgé du premier refus et sa contre-épreuve avant une relance complète.

## Décision de livraison

Dès la 0.4.0, seuls les contrôles de compilation, sécurité, usage essentiel et compatibilité fonctionnelle, intégrité des données et persistance, installation et distribution Docker, migration, restauration et retour arrière, ainsi que les régressions graves sont bloquants. Vérifier les résultats GitHub obligatoires sur le SHA final exact. Ne pas livrer si une preuve obligatoire manque.

Mesurer aussi la fluidité et la performance du banc. Conserver les rapports, même pour les écarts non bloquants. Qualifier les petits défauts visuels et les autres anomalies mineures, justifier leur impact et ouvrir un ticket par cas avec un correctif prévu en 0.4.1, 0.4.2 ou dans une version corrective suivante. Si l’usage essentiel, la sécurité ou les données sont affectés, bloquer la livraison. Aucun masquage ni reclassement opportuniste. Voir les [critères de décision](../TESTS.md#décision-de-livraison-à-partir-de-la-040).

## Version et retour arrière

- **0.4.0** pour les nouvelles fonctionnalités. **0.4.1** pour un correctif de la 0.4.0. **1.0.0** pour la première version stable. Ensuite, incrémenter la version majeure en cas de rupture de compatibilité.
- Protéger les tags de version et les rendre immuables. Promouvoir uniquement les artefacts vérifiés, identifiés par empreinte, sans reconstruction. Publier après accord explicite.
- Conserver par version un dossier de preuves avec SHA intégré, revue, exécutions CI, empreintes des images et de leur index, résultats, procédure de migration et preuve de démarrage après restauration. La première référence de reprise est la 0.4.0. Les données du prototype sont conservées pour la migration. Séparer les sauvegardes privées des preuves partageables. Exclure secrets, journaux bruts et données réelles.
- Avant la bascule, identifier l’image précédente par empreinte et vérifier la sauvegarde restaurable des données et réglages. En cas d’échec, appliquer la procédure répétée sur banc, contrôler l’accès et l’intégrité des données, puis consigner le résultat.
