# GitLuneo

GitLuneo réunit les dépôts de ton compte GitHub et les copies présentes sur ce PC. L’application Windows et son interface sont écrites en Rust. Elle fonctionne sans abonnement, WebView ni serveur à installer.

![Accueil et liste des dépôts](../assets/accueil.png)

*Captures de GitLuneo avec des données fictives.*

## Prise en main

1. Installe GitLuneo ou extrais le ZIP complet. La connexion à GitHub fonctionne sans Git. Si Git manque, l’installeur propose de le télécharger pour les opérations locales. Décoche cette option si tu veux seulement consulter tes dépôts.
2. Lance **GitLuneo.exe**, sélectionne **Français** en haut à droite, puis choisis **Se connecter à GitHub** ou **Continuer en local**. En lecture seule, clique sur **Créer un jeton en lecture seule sur GitHub**. Choisis le propriétaire et les dépôts sur GitHub, vérifie les permissions et clique sur **Generate token**. Colle le jeton uniquement dans GitLuneo, confirme puis vide le presse-papiers. Ne le partage jamais.
3. Choisis **Ajouter un dossier** ou dépose un dossier de projets sur la fenêtre. Pour plusieurs copies d’un même dépôt, le bouton **Copie** permet de choisir le dossier actif.
4. Pour explorer le dépôt entier, ouvre **Graphe** et choisis le dépôt. Pour suivre une seule branche, ouvre **Mes dépôts**, puis clique sur le nom de la branche.

Les nouveaux profils démarrent en anglais. Tu peux changer de langue dans **Settings** ou **Réglages** sans redémarrer. Les profils déjà configurés avant la 0.4.3 restent en français.

Les compteurs de l’accueil servent de raccourcis. Clique sur **Branches** pour ouvrir le choix du dépôt dans le graphe. Les autres compteurs filtrent la liste. Survole un compteur pour en voir le détail.

### Lire le graphe

![Graphe de démonstration avec douze références et trois fusions](../assets/graphe.png)

Les commits récents sont en haut. Chaque trait descend d’un commit vers l’un de ses parents. Le double anneau marque une fusion. Quand plusieurs lignes se rejoignent en descendant, le point de rencontre est leur ancêtre commun. Les étiquettes colorées indiquent la position des branches. Un trait fin relie chaque groupe d’étiquettes à son commit. Les références qui pointent sur ce même commit partagent une couleur.

- Coche les références à superposer. La case **Branches** les masque ou les rétablit toutes. Si tu as saisi un filtre, la case **Résultats** agit uniquement sur les lignes trouvées. Par exemple, tape `origin/` et décoche les résultats pour masquer les branches d’`origin`. **Ctrl + clic** sur un nom, ou la cible au survol, permet d’en isoler une.
- Survole un nom pour mettre son historique en évidence. Clique sur le nom pour rejoindre son dernier commit et conserver la surbrillance. Le trait épais suit le premier parent à chaque fusion dans la couleur de la branche choisie. **Échap** quitte ce suivi.
- Clique sur une étiquette dans le tracé pour ouvrir l’historique de la branche. La flèche de retour rétablit la sélection et la position dans le graphe.
- Clique sur un commit pour voir son SHA, son auteur, ses parents et ses enfants chargés. Dans le graphe, les étiquettes du détail ouvrent ce même commit dans l’historique de la branche choisie. Les lignes du détail permettent de rejoindre les commits voisins. Le lien GitHub s’affiche quand le commit est connu sur GitHub.
- Les compteurs de fusions et de bifurcations en bas du graphe mènent au prochain point correspondant. **Maj + clic** remonte au précédent.

**Commits** affiche toutes les lignes chargées. **Repères** regroupe les séquences sans bifurcation ni étiquette. Clique sur un nombre dans **Masqués** pour déplier la séquence à cet endroit. Sur les historiques longs, GitLuneo peut ouvrir directement les repères pour montrer les branches ou les fusions éloignées.

Une branche Git désigne un commit. Plusieurs branches peuvent se suivre sur une même ligne, notamment après une avance rapide. Dans **Repères**, la colonne **Branches** compte les références sélectionnées qui atteignent le commit par les chemins chargés. Jusqu’à huit références, chaque marque correspond à une icône de la liste de gauche. De neuf à 64 références, une jauge indique la proportion des branches qui contiennent le commit. Survole la ligne pour voir les premiers noms ou ouvre le commit pour les retrouver tous. Au-delà de 64 références, consulte le détail du commit pour voir la liste.

Un trait vertical interrompu sous le commit signale qu’il manque un parent dans la partie chargée. **Charger plus** remonte les branches sélectionnées. La première lecture du graphe demande de 80 à 512 commits par SHA de départ distinct disponible sur le PC. GitHub renvoie des pages de 80 commits par SHA manquant. Les commits partagés apparaissent une seule fois et restent visibles tant qu’une branche affichée permet de les atteindre.

### Distinguer une branche locale de son origine

- `main` est la branche locale de la copie sélectionnée. **HEAD** indique la branche active.
- `origin/main` désigne la position enregistrée dans `refs/remotes/origin/main` lorsqu’elle existe. En l’absence de cette référence locale, y compris sans clone, GitLuneo utilise ce nom pour la branche de GitHub.
- Si le SHA connu sur GitHub diffère de la référence récupérée par Git, **Graphe** montre aussi `GitHub main`. La mention **Fetch** identifie la référence du dernier fetch. Ouvrir le graphe ne déclenche aucun `git fetch`.
- Chaque référence a sa propre case et son propre historique. Si les deux pointent sur le même commit, les deux étiquettes apparaissent sur un seul point. Quand plusieurs étiquettes ne tiennent pas sur une ligne, clique sur le commit pour les retrouver et ouvrir l’historique de ton choix.

### Suivre une branche

**Mes dépôts → Branches** conserve la comparaison entre ce PC et GitHub. Clique sur un nom ou sur le SHA du côté qui t’intéresse. L’onglet **Historique** suit uniquement cette branche, y compris les commits intégrés par fusion. Sans sélection préalable, il choisit la branche active, puis la branche par défaut si elle est disponible. La liste en haut de l’historique permet de changer de branche.

- Le nom `origin/…` ouvre la référence de suivi. S’il est accompagné d’un petit SHA, il correspond au dernier fetch conservé sur le PC. Le SHA de la colonne **GitHub** ouvre la version connue sur le serveur. La référence du dernier fetch est consultable en lecture seule quand elle ne coïncide plus avec GitHub.
- Clique sur l’écart dans **Branches** pour comparer les versions. Les flèches ↑ et ↓ indiquent l’avance et le retard de la copie locale quand Git peut les calculer.
- **Voir le graphe** ouvre la vue du dépôt. Le menu **Graphe** et le nom du dépôt en haut permettent de changer de dépôt.
- **Activité** ouvre la branche concernée. Pour une branche supprimée, GitLuneo tente d’afficher le dernier commit connu. Un événement sans nom de branche ouvre le graphe complet.
- **PR & Actions** conserve les liens vers les pull requests et les exécutions GitHub.

![Historique de la branche origin/main du dépôt de démonstration](../assets/historique.png)

### Ouvrir un projet

**Ouvrir dans l’IDE** propose Cursor et VS Code et mémorise le dernier choix. GitLuneo cherche les exécutables dans les emplacements Windows habituels et dans les chemins d’installation reconnus via le PATH.

Tu peux ouvrir le dossier sans changer de branche ou demander explicitement l’activation d’une branche locale avant l’ouverture. Si la branche est uniquement sur GitHub, tu peux la cloner dans un nouveau dossier. Le clonage utilise HTTPS et `--single-branch`. Un dossier existant du même nom est conservé et le clonage s’arrête.

### Gérer une branche

Le clonage, les commandes sur les branches locales, le push et la suppression distante nécessitent Git. Pour l’ajouter, relance l’installeur ou utilise [le téléchargement officiel de Git pour Windows](https://git-scm.com/install/windows). Pour le clonage, le push et la suppression distante, GitLuneo utilise le jeton du compte actif. Les identifiants habituels de Git restent séparés.

Ouvre **Branches → …** sur la ligne voulue, ou **Actions** depuis son historique. Vérifie le dépôt, le chemin, la branche source et la destination avant de confirmer.

| Action | Effet et garde-fous |
| --- | --- |
| Créer une branche locale | Crée une référence depuis un commit local sans changer les fichiers ni la branche active |
| Activer une branche | Vérifie la branche active et exige une copie de travail propre |
| Push vers GitHub | Publie les commits enregistrés vers la branche du même nom. Vérifie la destination d’`origin` et refuse un push qui réécrirait l’historique. Aucun envoi forcé de commits |
| Fusionner sur ce PC | Choisis une autre branche locale. GitLuneo vérifie l’état du dossier et simule la fusion avec `git merge-tree` avant tout changement de branche. Après réussite, la destination reste active. Aucun push automatique |
| Fusionner sur GitHub | Fusion directe via [l’API GitHub](https://docs.github.com/en/rest/branches/branches#merge-a-branch), sans ouverture de PR. Les deux pointes sont relues avant l’envoi du SHA source. Les règles et permissions du dépôt s’appliquent |
| Supprimer sur ce PC | Refuse la branche active et les branches non intégrées à la branche active. Git peut aussi refuser une branche utilisée dans un autre worktree ou non intégrée à sa branche de suivi |
| Supprimer sur GitHub | Retire la référence distante pour tous les collaborateurs, sans supprimer la branche locale. Vérifie la branche par défaut et exige que le SHA distant n’ait pas changé lors de la [suppression conditionnelle](https://git-scm.com/docs/git-push) |

Les suppressions exigent de recopier le nom exact. GitLuneo protège `main`, `master` et la branche par défaut connue. **Supprimer une branche distante non fusionnée peut rendre ses commits inaccessibles.** En cas de conflit ou de réponse réseau incertaine, actualise le dépôt et vérifie son état avant de réessayer.

Les opérations GitHub nécessitent les droits adaptés. Le push et la suppression distante utilisent Git en HTTPS. GitLuneo vérifie le dépôt visé et refuse les redirections de l’adresse Git. Le push conserve la configuration locale des branches de suivi.

## Mettre à jour GitLuneo

Dans **Réglages**, clique sur **Rechercher des mises à jour**. Par défaut, avec un compte connecté, la recherche commence cinq secondes après l’affichage de la fenêtre, puis se répète toutes les six heures. En mode local, elle reste désactivée sauf si tu as coché **Automatique**.

Une nouvelle version stable apparaît dans la barre latérale avec sa taille. **Plus tard** masque cette annonce. Tu peux retrouver la proposition dans **Réglages**. **Mettre à jour et redémarrer** lance le téléchargement, que tu peux annuler. Attends la fin des opérations Git avant de redémarrer.

GitLuneo vérifie la signature et le contenu du ZIP, puis remplace ses fichiers et se relance. Si la nouvelle version ne démarre pas, il tente de restaurer la précédente. Les projets et les réglages restent en place. La version portable doit être extraite en entier dans un dossier accessible en écriture. Si nécessaire, ferme GitLuneo et réinstalle la dernière version depuis [GitHub](https://github.com/ozekri/GitLuneo/releases/latest).

## Raccourcis

| Touche | Effet |
| --- | --- |
| Ctrl + K | Rechercher un dépôt, une branche ou un langage |
| Ctrl + F | Chercher un titre, un auteur, une branche ou un début de SHA dans les commits chargés |
| Entrée et Maj + Entrée | Avancer et reculer dans les résultats de l’historique |
| ↑ et ↓, Début et Fin | Sélectionner un commit ou un repère. Entrée ouvre son détail |
| Ctrl + B | Replier ou développer la barre latérale |
| F5 | Actualiser GitHub et les copies locales déjà connues |
| Échap | Fermer une boîte de dialogue, quitter la recherche ou revenir à la vue précédente |

## Affichage

L’interface utilise les polices présentes sur le PC. GitLuneo privilégie Inter pour le texte et Cascadia Mono pour les identifiants, avec Segoe UI et Consolas en repli. Le paysage de l’accueil est calculé localement une seule fois au démarrage.

Les transitions du graphe suivent les commits visibles quand les colonnes changent de place. Elles respectent le réglage des effets d’animation de Windows au démarrage. Sur une fenêtre étroite, survole un commit pour voir son titre complet, son auteur et son SHA.

## Comptes et confidentialité

**Depuis la 0.4.1** — La synchronisation est suspendue jusqu’à la création du nouveau jeton. Clique sur **Révoquer l’ancien accès OAuth**, ou ouvre [les applications autorisées](https://github.com/settings/applications) et révoque GitLuneo dans **Authorized OAuth Apps**. Cette étape reste nécessaire pour supprimer les droits accordés à l’ancienne version. Reconnecte le même compte pour retrouver tes favoris.

**Réglages → Confidentialité et accès** ouvre le formulaire de création d’un [jeton personnel à permissions fines](https://docs.github.com/fr/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens). Choisis **Only select repositories** pour limiter les dépôts privés. Le jeton garde accès en lecture aux données publiques. Il couvre un seul propriétaire à la fois, ton compte ou une organisation. Celle-ci peut exiger une approbation. GitLuneo enregistre un jeton par identifiant GitHub sur ce profil Windows.

| Permission GitHub | Lecture seule par défaut | Lecture et écriture |
| --- | --- | --- |
| Contents | Lecture | Lecture et écriture |
| Pull requests, Actions, Metadata | Lecture | Lecture |

GitHub propose une expiration à 90 jours avec le formulaire de GitLuneo. Change le nom si tu as déjà un jeton du même nom. Tu peux te reconnecter après expiration. Vérifie les permissions sur GitHub avant de créer le jeton. GitLuneo ne peut pas déduire tous les droits accordés à partir du texte collé.

**Passer en lecture seule** bloque les modifications distantes dans GitLuneo. Cela ne modifie pas les droits du jeton sur GitHub. Pour réduire ces droits aussi, remplace le jeton par un jeton de lecture puis supprime l’ancien sur GitHub. Les opérations purement locales restent possibles.

**Réglages → Révoquer l’accès** te déconnecte après confirmation et ouvre [les jetons GitHub](https://github.com/settings/personal-access-tokens). Clique sur **Delete** pour chaque jeton GitLuneo à révoquer. La suppression sur GitHub est indispensable, y compris si le navigateur ne s’ouvre pas.

**Réglages → Compte GitHub** permet de se reconnecter, de changer de compte ou de déconnecter GitLuneo. Les jetons GitLuneo sont protégés par le gestionnaire d’identifiants Windows. Le changement de compte remplace les données GitHub et efface les favoris. Les dossiers locaux restent suivis. **Effacer mes données** supprime aussi les sessions GitLuneo de ce profil et réinitialise les dossiers suivis et les préférences, sans supprimer les projets ni les identifiants gérés par Git.

## Actualisation et confidentialité

La fenêtre affiche le cache dès le démarrage. Le premier rendu Direct3D 11 utilise WARP pendant l’initialisation du GPU. Le rendu bascule ensuite sur l’accélération matérielle quand elle est disponible. La fenêtre se réveille sur les entrées, les réponses des tâches de fond et les échéances d’actualisation.

- GitHub est interrogé toutes les deux minutes. Le dépôt ouvert est vérifié toutes les 30 secondes lorsque la fenêtre est active. Après une opération distante, une lecture ciblée actualise le dépôt concerné. Les événements signalent les différences observées entre deux lectures, sans garantie de capter tous les changements intermédiaires.
- Les fichiers locaux sont surveillés et les événements rapprochés sont regroupés. **Réglages → Analyser** relance la découverte. Celle-ci parcourt jusqu’à huit niveaux, ignore les liens, les dépendances et certains répertoires de compilation, puis s’arrête au premier dossier contenant `.git`. Ajoute directement un dépôt imbriqué pour le voir.
- L’historique utilise les objets Git déjà présents sur le PC. Les requêtes complémentaires à GitHub regroupent jusqu’à huit pointes et reprennent chaque branche à son propre curseur. Une référence exclusivement locale n’est jamais demandée à GitHub.
- **Réglages → Pause** suspend les nouvelles synchronisations GitHub. L’historique distant non disponible sur le PC nécessite une connexion. Les branches locales d’une autre machine restent invisibles tant qu’elles n’ont pas été publiées.
- Le cache SQLite non chiffré se trouve dans `%LOCALAPPDATA%\GitLuneo\workspace.sqlite3`. Il conserve les chemins locaux, les métadonnées des dépôts, les branches, les SHA de pointe, les préférences et jusqu’à 500 changements détectés. Le jeton reste hors du cache. Les titres des commits consultés sont gardés en mémoire pendant l’exploration.
- La consultation ne publie aucun fichier ni commit. Les opérations d’écriture sont déclenchées par l’utilisateur. Les outils Git et les hooks installés localement peuvent intervenir pendant une commande.

## Compiler et tester sous Windows

Utilise une version stable récente de Rust avec la cible MSVC, les Visual Studio Build Tools C++, le SDK Windows et Git pour Windows récent. Le projet utilise egui, winit et Direct3D 11. Les dépendances natives comprennent SQLite et libgit2.

```powershell
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo build --release --locked
.\target\release\gitluneo.exe
```

Le paramètre `--root` accepte un chemin absolu et peut être répété. Les tests ordinaires utilisent des données fictives et des dépôts temporaires, y compris un dépôt distant Git nu. La requête de fusion GitHub est testée avec un transport simulé. Les tests du graphe comparent les arêtes et les branches visibles aux liens de parenté d’un vrai dépôt temporaire. Les tests facultatifs marqués `ignore` vérifient la lecture GitHub, un dossier indiqué par `GITLUNEO_TEST_ROOT` et la présence des deux IDE. Ils mesurent aussi la lecture d’un graphe local et le changement de filtre en mémoire.

La fonctionnalité de développement `qa` est désactivée par défaut. Avec `GITLUNEO_QA`, elle lit un cache dans le dossier spécifié et y enregistre des captures de la vraie interface. Ces fichiers peuvent contenir des informations privées. Utilise uniquement des données fictives pour créer une capture destinée à la documentation.
