# Blueprint

Depuis `tools/blueprint`, lancer `npm ci` puis `npm run dev`. Le site fonctionne dans le navigateur. Il exporte la définition du mini-jeu en YAML et simule les règles localement. Il ne déploie rien sur un serveur.

## Essayer les modèles

- **Battle royale** — Dans **Simuler**, ajouter quatre joueurs et avancer de 30 secondes. Sélectionner J1 et éliminer successivement J2, J3 et J4. La troisième élimination rapporte 10 points, incrémente `bonus` et le dernier survivant gagne.
- **Capture de zone** — Ajouter deux joueurs, avancer de 30 secondes, entrer dans Drapeau puis avancer de 5 secondes. Chaque capture rapporte 10 points. Sortir et rentrer pour recommencer. À 30 points, le joueur gagne. Sortir avant les 5 secondes ou mourir remet la progression à zéro.

## Construire une partie

1. Dans **Partie**, régler les limites du salon et les deux délais. Le délai rapide plafonne le temps restant lorsque le seuil est atteint. Passer sous le minimum annule le décompte. Les quatre noms d’état sont libres et distincts. L’action de changement d’état accepte aussi un état intermédiaire, par exemple `prolongation`.
2. Cliquer sur un type pour ajouter un nœud. Tirer un lien de sa sortie vers l’entrée du suivant. **Début** s’exécute à la fin du décompte. Les **Événements** constituent des entrées indépendantes. Les liens sortants d’une même prise déclenchent plusieurs branches. Une sortie libre termine la branche. **Fin** termine la manche en cours.
3. Les bornes d’une condition sont inclusives. Combiner les tests avec ET ou OU, ou relier plusieurs conditions pour imbriquer les décisions. Pour une égalité numérique, donner la même valeur aux deux bornes. Une action **Attendre** suspend sa branche et conserve le joueur actif.
4. Le joueur actif est le tueur pour une élimination, la victime pour une mort, l’occupant pour une zone et le survivant pour une victoire par élimination. Les événements globaux comme **Début** n’ont pas de joueur actif. Choisir alors une cible comme **Tous**.
5. Les variables de partie sont partagées. Utiliser un identifiant sans espace, par exemple `captures`. Les compteurs `score`, `kills` et `deaths` sont individuels. Le simulateur avance manuellement et surligne le parcours. Toute modification du graphe réinitialise la simulation.
6. Dans **YAML**, télécharger le fichier pour conserver le graphe, ses positions et les règles. Recharger ce fichier pour reprendre le travail. L’historique d’annulation reste en mémoire pendant la session.

## Déclencher une prime tous les trois kills

Relier **Événement → Élimination** à **Condition → Tous les N kills** et régler le palier à 3. Relier la sortie **Vrai** à l’action ou à la condition suivante. Le modèle Battle royale utilise ce montage. Chaque joueur a son propre compteur. La branche est vraie à 3, 6, 9… éliminations et fausse à zéro. Une attente entre l’événement et le test conserve le compteur au moment du kill.

## Lier un écran

Dans UI Editor, placer des éléments **Label** avec des **Id** uniques, puis exporter l’écran. Dans **Partie → Écran UI Editor**, importer son YAML. Ajouter une action **Afficher un texte UI**, choisir le Label, le destinataire et le message, par exemple `{player} · {score} pts · {state}`. Un message vide reprend le texte du Label. Les valeurs sont recalculées pour chaque destinataire. **Masquer un texte UI** retire le texte.

L’import depuis UI Editor intègre le YAML de l’écran dans `ui.source` (256 Kio maximum). Le serveur envoie cet écran au participant avant ses premiers textes. Le client conserve la mise en page en mémoire pour la session. Il applique les positions, ancrages et styles de texte sans charger d’images, de polices ou d’actions distantes. Pour un ancien Blueprint, réimporter l’écran puis exporter de nouveau, ou placer son fichier à côté des règles ou dans `assets/ui/` sur le serveur. Le nom `hud.yml` reste réservé au HUD local de SigmaSix.

## Spectateurs et relance

Dans **Partie → Salon**, régler **Relance après la fin (s)** entre 1 et 9 999 secondes. Les anciens YAML sans `rules.restart` utilisent 10 secondes.

Le serveur accepte 16 connexions en tout. Le maximum de joueurs fixe le nombre de participants. Les arrivées du même tick que le lancement sont prises en compte avant le départ, dans la limite des places disponibles. Une fois la partie lancée, les nouveaux connectés restent spectateurs jusqu’à la relance, y compris entre deux manches.

Dans **Simuler**, utiliser **+ Spectateur** puis avancer le temps après la victoire. Le salon réapparaît avec les scores remis à zéro. Les spectateurs prennent les premières places et les joueurs en surnombre attendent leur tour.

## Manches et placement

Dans **Partie → Manches**, régler le nombre de manches (1 par défaut), la durée en secondes (0 pour une durée libre) et la pause (5 secondes par défaut). **Début** ne se déclenche qu’une fois. **Début de manche** se déclenche à chaque manche, y compris la première. Le nœud **Fin** ou la limite de temps déclenche **Fin de manche**. Déclarer le vainqueur avant **Fin** pour créditer sa victoire. Sans vainqueur déclaré, personne ne marque de victoire.

Les joueurs récupèrent leurs PV à chaque nouvelle manche. Le blocage, le temps de présence dans les zones et les attentes de la manche précédente sont annulés. Les scores, éliminations et variables persistent. Les textes et les conditions peuvent utiliser `round`, `rounds` et `wins`. À la fin de la partie, les joueurs qui ont gagné le plus de manches partagent la victoire en cas d’égalité.

Exemple de branche pour préparer chaque départ avec la cible **Tous**

**Début de manche → Téléporter → Bloquer les déplacements → Attendre 2 s → Autoriser les déplacements**.

La téléportation utilise un point précis, un tirage parmi 1 à 64 points ou un tirage uniforme dans un disque autour d’un des points. Le tirage se fait par joueur. Utiliser les coordonnées du monde et choisir des zones dégagées. Plusieurs joueurs peuvent tomber sur le même point. Le blocage des déplacements laisse libres la visée et le tir.

Importer [arena.yml](../../crates/sigma_blueprint/tests/fixtures/arena.yml) pour essayer une partie à deux joueurs en trois manches.

## Équipes

Choisir **Arène 2 contre 2** pour essayer [le modèle en trois manches](src/examples/teams.yml). Ajouter quatre joueurs dans **Simuler**. J1 et J3 rejoignent Rouge, J2 et J4 rejoignent Bleu. Avec J1, éliminer J2 puis J4 pour donner la manche à Rouge. Chaque élimination rapporte un point et chaque palier de trois éliminations individuelles rapporte dix points supplémentaires.

Dans **Partie → Équipes**, activer le mode, nommer les équipes et saisir leurs points de départ en coordonnées du monde. Le serveur choisit l’équipe la moins nombreuse puis le point le moins utilisé. En cas d’égalité, l’ordre du YAML départage les choix. Les joueurs gardent leur équipe et leur point à chaque manche et réapparition. Un départ libère la place. Les scores et victoires restent acquis. Les tirs entre coéquipiers sont ignorés.

- **Ajouter du score** crédite le joueur et son équipe pour chaque cible. Utiliser **Joueur actif** pour compter une seule fois.
- **Dernière équipe en vie → Déclarer vainqueur → Fin** attribue la manche à tous ses membres, éliminés compris. Lors du changement de mode, l’éditeur adapte le déclencheur de survie si l’autre déclencheur est absent.
- Pour une victoire aux points, tester **Score de l’équipe**, puis utiliser **Déclarer vainqueur** avec la cible **Équipe en tête aux points**. Les équipes à égalité partagent la victoire.
- Les textes acceptent `{team}`, `{teamScore}`, `{teamWins}` et `{teamsAlive}`. Les trois compteurs sont disponibles comme conditions. Les points et les victoires se cumulent sur toute la partie.

## Vérification

- `npm test` pour les règles et le YAML
- `npm run e2e` pour les parcours Chrome avec Vite lancé sur le port 5173 (ou définir `BLUEPRINT_URL`)
- `npm run build` pour produire le site statique dans `dist/`
