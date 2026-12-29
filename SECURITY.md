# Sécurité

Signalez une vulnérabilité via [le signalement privé de GitHub](https://github.com/mcflykid/next-portail/security/advisories/new) lorsqu’il est disponible. Ne déposez aucun secret ni détail exploitable dans une issue publique. En l’absence de canal privé, demandez son activation sans publier la vulnérabilité.

La branche principale et la dernière version stable concentrent les correctifs. Le portail ne fournit pas d’authentification. Filtrez l’accès en amont et considérez tous les champs affichables comme publics. Les intégrations doivent utiliser des comptes de consultation et des API restreintes. Un administrateur Docker peut consulter les variables d’environnement.

Si vous avez exposé un secret, révoquez-le auprès de sa source avant de traiter les copies. Ne transmettez jamais votre configuration, vos captures de production, vos journaux bruts ou des archives de données.
