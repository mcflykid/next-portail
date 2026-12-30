# Arbitrages techniques

Les exigences fonctionnelles restent dans [SPEC](SPEC.md). Ce journal explique les choix d’implémentation, leurs coûts et leurs limites.

## 2026-12-30 · Point de départ

- Conserver le dépôt existant et utiliser une branche locale dédiée. Le tag v0.1.0, le commit eacf1db et les manifestes Linux amd64 et arm64 sont les références de comparaison. L’index public est consigné dans [previous-release.json](scripts/previous-release.json). Une empreinte identifiée ne suffit pas à démontrer une restauration.
- Garder le collecteur Rust et Caddy avec export de fichiers. Le navigateur a uniquement besoin de lectures. Ajouter une pile HTTP dynamique axum/Tokio pour servir les mêmes fichiers doublerait le routage, la surface à vérifier et les états de cache. Réévaluer si un besoin de flux ou d’action serveur apparaît. Isoler les opérations bloquantes, borner collecte, délais et écritures.
- Reprendre le mode de démonstration, l’inventaire technique et les tests existants. Épingler Playwright dans le lock npm de développement pour que les mêmes moteurs soient sélectionnés sur les postes et en CI. Ne pas embarquer Node, outils d’audit ou fixtures dans l’image finale.
- Réserver les données de référence hors Git et de l’image. Une copie synthétique autorise les scénarios intrusifs et la comparaison de la même charge. Le relevé du portail réel reste passif, sans capture ni navigation externe.
- Ne pas attribuer aux anciens cas F02 et F06 un mécanisme inexistant dans le dépôt initial. Le seul manifeste du module est `module.json`. Tester aussi le manifeste des sauvegardes modernes, sa présence à l’inventaire et la restauration indépendante du Caddyfile antérieur.
- Travailler avec un banc Docker préexistant autorisé, distinct de la production. La disponibilité d’une image publique, d’une vérification statique ou d’un ancien succès CI ne valide pas le nouveau candidat. Ne pas installer implicitement Docker, lancer les premières vérifications dans GitHub ou publier si ce banc manque.
