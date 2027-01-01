# Comprendre et régler Alertes

[Guide d’installation](guide.md) · [Fiche du cadran](modules/alerts.md) · [Réglages de départ](../config.example.yaml) · [Modèle de variables](../.env.example)

**Le bilan fonctionne sans clé, sans fournisseur et sans frais d’IA.** Le collecteur le prépare une fois pour tous les visiteurs. Un clic, un toucher, Entrée ou Espace ouvre le rapport public dans la fenêtre commune. L’ouverture ne commande aucun calcul externe.

Seul le service continu peut déclencher les notifications et la synthèse externe autorisées. Si vous lancez le collecteur avec `--once` et un dossier appdata, il actualise les relevés et le bilan local. Il ne contacte ni les canaux de notification ni les fournisseurs d’IA. Les sources configurées restent consultées en mode réseau. À la reprise du service, une ouverture ou un retour constaté entre-temps peut encore déclencher un avis si les faits et les autorisations le confirment. Un canal ne signale un retour que s’il avait déjà signalé l’incident.

![Bilan local sur le jeu de démonstration](previews/alerts.png)

## Lire le bilan

| Couleur de l’état | Ce que sait le portail | Ce que vous pouvez faire |
| --- | --- | --- |
| Vert | Les vérifications disponibles et récentes n’indiquent aucune anomalie. | Choisissez **Services vérifiés** ou **Ressources du serveur** pour lire les mesures. |
| Gris | Des observations manquent, ont expiré ou restent à confirmer. | Vérifiez la date de la dernière réussite. Attendez la prochaine collecte. |
| Orange | Une dégradation ou une mesure inhabituelle demande de l’attention. | Consultez la durée et les autres observations disponibles. |
| Rouge | Un incident critique a été confirmé et reste actuel. | Ouvrez la fiche proposée pour en savoir plus. Un autre service peut encore fonctionner. |

Le bilan présente les incidents en cours et les rubriques disponibles. Sélectionnez une rubrique pour lire ses fiches. Parcourez les éléments avec les boutons de page et utilisez **Retour** pour retrouver le bilan. Si un message est long, ses propres commandes permettent de lire la suite.

Un échec de collecte ne démontre pas une panne. Si les trois galeries de nouveautés perdent leur source commune, une seule explication cite les rubriques concernées. Les mesures de lecture Plex gardent leur propre état. Le rouge confirmé reste prioritaire sur une information manquante. Les retours prouvés restent visibles pendant au plus 24 heures. La durée d’une interruption est omise si les observations ne permettent pas de la calculer.

Le rapport expire au plus tard trois minutes après sa production, parfois plus tôt suivant les sources. Regardez la date à côté de chaque information avant de comparer deux relevés. **Voir la fiche** remplace la fenêtre active. L’application liée conserve ses protections.

## Activer le cadran

En mode réseau, ajoutez `alerts` à `modules` dans votre propre `config.yaml`. Conservez les autres entrées dont vous avez besoin. Voici un fichier complet pour commencer, avec les deux entrées YAML obligatoires et le bilan. La tuile native reste présente même quand le bilan est désactivé. Sans autre source, le bilan peut rester gris.

```yaml
version: 1
apparence:
  titre: "Chez nous"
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
  - {id: alerts, categorie: accueil, taille: L}
raccourcis: []
collectes: {}
alertes:
  seuils:
    - {mesure: cpu, avertissement: 75, critique: 95}
    - {mesure: ram, avertissement: 75, critique: 90}
    - {mesure: stockage, avertissement: 85, critique: 95}
  confirmation_s: 120
  retablissement_s: 120
  avis_retablissement: true
  regroupement_s: 300
  silence_s: 3600
  plages_silencieuses:
    - {debut: "22:30", fin: "07:00"}
  canaux: []
...
```

[Validez le fichier avant de le remplacer](guide.md#modifier-la-configuration). Le collecteur prend les modifications valides à chaud. Une erreur laisse la dernière configuration valide en service.

- Chaque seuil concerne le pourcentage utilisé. Indiquez une seule ligne par mesure, avec un avertissement inférieur au seuil critique et un maximum de 100. Les valeurs illustrées sont les valeurs par défaut. `seuils: []` les conserve.
- `confirmation_s` et `retablissement_s` sont des durées minimales en secondes, strictement positives. Une même observation relue plusieurs fois ne confirme rien. Une source lente peut donc mettre davantage de temps à confirmer une situation.
- `regroupement_s` laisse arriver les avis proches avant l’envoi. `silence_s` espace les répétitions d’un même type. Zéro est admis pour ces deux valeurs. Un incident inchangé n’est pas renvoyé à chaque fin de période.
- Les plages suivent le fuseau `TZ`, début inclus, fin exclue. Dans l’exemple, les avis attendent de 22 h 30 à 7 h. Leur actualité est revérifiée au réveil. Utilisez `plages_silencieuses: []` pour supprimer cette attente.
- `avis_retablissement: false` supprime les notifications de retour. Le bilan conserve les rétablissements vérifiés. Un avis de retour doit correspondre à une ouverture réservée sur le même canal.

## Choisir les destinataires

**Navigateur.** Sur un appareil compatible, ouvrez le cadran puis choisissez **Activer les notifications**. Acceptez la demande du navigateur. La page doit rester visible. Seuls une alerte critique publique et son retour peuvent être signalés. Le navigateur ignore les signaux vieux de 90 secondes ou plus. Les frais, les soldes et les diagnostics demeurent privés. Le même bouton permet de désactiver les notifications.

Les onglets d’un même profil partagent les avis pour cette adresse. Le portail utilise le verrou du navigateur et une transaction IndexedDB pour enregistrer un avis avant de l’afficher. Les deux dates traitées et le compteur de retraits restent sur l’appareil, sans texte du bilan ni nom de service. Si le navigateur refuse l’enregistrement, aucun nouvel avis n’est envoyé. Si le bouton signale que le retrait reste à confirmer, réessayez ou retirez la permission dans les réglages du navigateur. Le bilan écrit reste accessible.

**Canaux privés.** Un canal exige à la fois son nom dans `alertes.canaux` et son interrupteur à `1` dans le fichier privé `.env`. Par exemple, pour ntfy, utilisez `canaux: [ntfy]` et `NEXT_NOTIFY_NTFY=1`. Donnez aussi à `NEXT_NOTIFY_NTFY_URL` l’adresse HTTPS de votre sujet privé. Les valeurs secrètes restent dans `.env`. Les variables de chaque ligne ci-dessous se forment en ajoutant un trait de soulignement puis le suffixe à l’interrupteur.

| Nom YAML | Interrupteur | Suffixes et destination |
| --- | --- | --- |
| `ntfy` | `NEXT_NOTIFY_NTFY` | `URL` du sujet sans paramètres, `TOKEN` facultatif. Corps en texte brut. |
| `webhook` | `NEXT_NOTIFY_WEBHOOK` | `URL` HTTPS, `TOKEN` facultatif. Objet JSON avec le champ `message`. |
| `telegram` | `NEXT_NOTIFY_TELEGRAM` | `TOKEN` du robot et `CHAT_ID` numérique du destinataire. |
| `discord` | `NEXT_NOTIFY_DISCORD` | `URL` HTTPS du webhook sur `discord.com/api/webhooks/…`. Les mentions automatiques sont désactivées. |
| `smtp` | `NEXT_NOTIFY_SMTP` | `HOST`, `PORT`, `FROM`, `TO`. Fournissez ensemble `USER` et `PASSWORD` si requis. [TLS dès l’ouverture](https://docs.rs/lettre/0.11.27/lettre/transport/smtp/struct.SmtpTransport.html#method.relay), port 465 par défaut. |

Réservez ces destinations aux personnes autorisées à lire les avertissements financiers. Les deux jetons facultatifs HTTP utilisent l’en-tête Bearer. Le portail n’emprunte pas les redirections des destinataires HTTPS. Après toute modification de `.env`, [recréez le conteneur](guide.md#secrets).

Les tentatives sont enregistrées avant l’émission. Un arrêt brutal ou une réponse perdue peut donc faire manquer un avis. Le portail évite de répéter un envoi incertain. Un départ écarté avant l’appel peut être réexaminé uniquement sur un relevé actuel. Retirez le canal du YAML pour arrêter les nouveaux avis et désactivez aussi son interrupteur si vous ne l’utilisez plus.

## Classement facultatif par un modèle

Rust écrit les phrases à partir des informations publiques autorisées. Le modèle reçoit au plus douze faits sélectionnés, sans titre de média, identifiant de bibliothèque, URL privée, journal brut ni compte de visiteur. Il propose entre un et trois indices et leur ordre de priorité. Le serveur vérifie les indices, les relations et les incidents critiques puis assemble lui-même le texte. Une proposition qui ajoute du texte libre, change une priorité ou arrive trop tard est écartée. La synthèse locale reste disponible.

Un classement peut être demandé pour un changement confirmé. Une simple visite, une variation ordinaire ou l’absence isolée d’une source ne le déclenchent pas. Une seule tâche de classement peut être en cours. Les réponses sont bornées à 32 Kio et la demande de génération à 192 jetons de sortie. Le contenu envoyé reste soumis aux conditions et règles de conservation du service que vous choisissez.

### Utiliser un service local existant

Le portail n’installe aucun modèle. Ce modèle de configuration laisse l’appel désactivé. Adaptez le nom du modèle et l’URL depuis le réseau du conteneur. Vérifiez que le service est effectivement gratuit avant de modifier `PORTAL_AI_ALERTS`.

```dotenv
PORTAL_AI_ALERTS=0
PORTAL_AI_ORDER=local
PORTAL_AI_LOCAL_FREE=1
PORTAL_AI_LOCAL_URL=http://modele:8080/v1/chat/completions
PORTAL_AI_LOCAL_MODEL=modele-local
PORTAL_AI_LOCAL_KEY=
PORTAL_AI_DAILY_REQUESTS=10
PORTAL_AI_MIN_INTERVAL_SECONDS=900
PORTAL_AI_TIMEOUT_SECONDS=12
```

Le mode gratuit impose `PORTAL_AI_ORDER=local`, sans autre fournisseur. Le service compatible Chat Completions doit répondre sur `/v1/chat/completions` ou `/chat/completions`. Utilisez une adresse privée, un nom simple ou un nom en `.internal`, `.lan` ou `.local`. Toutes les adresses résolues doivent rester privées ou locales. Avec une clé, utilisez HTTPS hors adresse numérique de boucle locale. La boucle locale désigne le conteneur lui-même.

### Choisir un fournisseur payant

Laissez `PORTAL_AI_ALERTS=0` tant que vous n’avez pas vérifié les modèles, les prix, les plafonds et le traitement des données. `PORTAL_AI_ORDER` indique l’ordre des essais, par exemple `deepseek,openrouter`. Un fournisseur apparaît au plus une fois. Le prochain changement significatif reprend en tête de liste. La panne du dernier fournisseur laisse le rapport local en place.

| Nom dans l’ordre | Préfixe des variables | Contrat à vérifier auprès du fournisseur |
| --- | --- | --- |
| `deepseek` | `PORTAL_AI_DEEPSEEK` | [Chat Completions](https://api-docs.deepseek.com/api/create-chat-completion/) avec JSON et réflexion désactivée |
| `openrouter` | `PORTAL_AI_OPENROUTER` | [Routage](https://openrouter.ai/docs/guides/routing/provider-selection) sans repli interne demandé, paramètres requis et collecte de données refusée |
| `openai` | `PORTAL_AI_OPENAI` | [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create) avec JSON et `store=false` |
| `anthropic` | `PORTAL_AI_ANTHROPIC` | [Messages](https://platform.claude.com/docs/en/api/messages/create), un bloc texte contenant la sélection JSON |
| `local` | `PORTAL_AI_LOCAL` | Service privé tarifé, avec `PORTAL_AI_LOCAL_FREE=0` et l’adresse locale décrite ci-dessus |

Pour chaque fournisseur choisi, complétez le préfixe par `_MODEL`, `_KEY`, `_MONTHLY_MICRO_USD` et `_MAX_MICRO_USD`. Seule la clé locale est facultative. Fixez aussi `PORTAL_AI_MONTHLY_MICRO_USD`, plafond global du mois. Pour activer les appels, passez `PORTAL_AI_ALERTS` à `1` puis recréez le conteneur. Une liste invalide ou un montant requis manquant, nul ou hors limites laisse le classement externe inactif.

### Prévoir la dépense et arrêter les appels

- Les montants sont des **millionièmes de dollar US** entiers, de 1 à 1 000 000 000 000. Un plafond de 500 000 représente 0,50 USD. Un maximum de 2 000 réserve 0,002 USD par requête.
- `_MAX_MICRO_USD` est votre estimation haute pour le modèle choisi. Le portail la réserve avant chaque tentative, y compris un repli. **Cette estimation ne garantit pas la facture du fournisseur.** Prévoyez aussi un plafond chez le fournisseur. Si un coût mesuré dépasse votre maximum, les nouvelles réservations payantes sont suspendues jusqu’à correction.
- Le portail distingue réservations et montants mesurés. Pour [OpenRouter](https://openrouter.ai/docs/cookbook/administration/usage-accounting), un champ numérique `usage.cost` valide peut remplacer l’estimation. Sans montant exploitable, la réservation reste comptée. Une tentative dont le résultat est incertain après un redémarrage reste également comptée.
- `PORTAL_AI_DAILY_REQUESTS` vaut 10 par défaut et accepte 1 à 10 000. L’intervalle entre deux nouvelles tâches va de 60 à 86 400 secondes, 900 par défaut. Le délai par fournisseur va de 1 à 30 secondes, 12 par défaut. Les quotas quotidiens et les budgets mensuels suivent UTC. Le décompte privé conserve le mois courant et jusqu’à douze mois antérieurs.
- Les avis privés indiquent les seuils à partir de 80 % et les suspensions. `PORTAL_AI_DEEPSEEK_BALANCE=1` permet une [consultation du solde](https://api-docs.deepseek.com/api/get-user-balance/) après une réponse exploitable, uniquement si les deux requêtes ont été réservées. Le solde reste utilisable au plus 24 heures. Il ne représente ni un quota ni le coût de la requête.
- Pour couper les appels, ramenez `PORTAL_AI_ALERTS` à `0` et recréez le conteneur. Retirer le cadran du YAML interrompt également la production des nouveaux bilans. Conservez la base de données pour préserver les limites déjà engagées.

## Contrôler le fonctionnement

Validez le YAML avec le [binaire de l’image](guide.md#modifier-la-configuration). Vérifiez la fraîcheur des fiches et le rapport sans clé. Le mode de démonstration utilise des mesures fictives et ne transmet aucun avis. Pour examiner une erreur, consultez les événements du collecteur sur l’hôte et rapprochez `time`, `component`, `operation`, `correlation` et `result`. Une correction de l’horloge suspend les avis concernés pendant le rattrapage. Une collecte en retard doit être confirmée à nouveau avant d’annoncer un retour.

Si un canal reste silencieux, vérifiez l’activation aux deux endroits, la plage horaire, les deux temporisations et la disponibilité de la destination. Ne transmettez jamais votre `.env`, les fichiers de reprise, un lien de webhook ou les sorties brutes du serveur.
