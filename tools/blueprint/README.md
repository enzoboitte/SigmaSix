# Blueprint

Depuis `tools/blueprint`, lancer `npm ci` puis `npm run dev`. Le site fonctionne dans le navigateur. Il exporte la définition du mini-jeu en YAML et simule les règles localement. Il ne déploie rien sur un serveur.

## Essayer les modèles

- **Battle royale** — Dans **Simuler**, ajouter quatre joueurs et avancer de 30 secondes. Sélectionner J1 et éliminer successivement J2, J3 et J4. La troisième élimination rapporte 10 points, incrémente `bonus` et le dernier survivant gagne.
- **Capture de zone** — Ajouter deux joueurs, avancer de 30 secondes, entrer dans Drapeau puis avancer de 5 secondes. Chaque capture rapporte 10 points. Sortir et rentrer pour recommencer. À 30 points, le joueur gagne. Sortir avant les 5 secondes ou mourir remet la progression à zéro.

## Construire une partie

1. Dans **Partie**, régler les limites du salon et les deux délais. Le délai rapide plafonne le temps restant lorsque le seuil est atteint. Passer sous le minimum annule le décompte. Les quatre noms d’état sont libres et distincts. L’action de changement d’état accepte aussi un état intermédiaire, par exemple `prolongation`.
2. Cliquer sur un type pour ajouter un nœud. Tirer un lien de sa sortie vers l’entrée du suivant. **Début** s’exécute à la fin du décompte. Les **Événements** constituent des entrées indépendantes. Les liens sortants d’une même prise déclenchent plusieurs branches. Une sortie libre termine la branche. **Fin** termine la partie.
3. Les bornes d’une condition sont inclusives. Combiner les tests avec ET ou OU, ou relier plusieurs conditions pour imbriquer les décisions. Pour une égalité numérique, donner la même valeur aux deux bornes. Une action **Attendre** suspend sa branche et conserve le joueur actif.
4. Le joueur actif est le tueur pour une élimination, la victime pour une mort, l’occupant pour une zone et le survivant pour une victoire par élimination. Les événements globaux comme **Début** n’ont pas de joueur actif. Choisir alors une cible comme **Tous**.
5. Les variables de partie sont partagées. Utiliser un identifiant sans espace, par exemple `captures`. Les compteurs `score`, `kills` et `deaths` sont individuels. Le simulateur avance manuellement et surligne le parcours. Toute modification du graphe réinitialise la simulation.
6. Dans **YAML**, télécharger le fichier pour conserver le graphe, ses positions et les règles. Recharger ce fichier pour reprendre le travail. L’historique d’annulation reste en mémoire pendant la session.

## Déclencher une prime tous les trois kills

Relier **Événement → Élimination** à **Condition → Tous les N kills** et régler le palier à 3. Relier la sortie **Vrai** à l’action ou à la condition suivante. Le modèle Battle royale utilise ce montage. Chaque joueur a son propre compteur. La branche est vraie à 3, 6, 9… éliminations et fausse à zéro. Une attente entre l’événement et le test conserve le compteur au moment du kill.

## Lier un écran

Dans UI Editor, placer des éléments **Label** avec des **Id** uniques, puis exporter l’écran. Dans **Partie → Écran UI Editor**, importer son YAML. Ajouter une action **Afficher un texte UI**, choisir le Label, le destinataire et le message, par exemple `{player} · {score} pts · {state}`. Un message vide reprend le texte du Label. Les valeurs sont recalculées pour chaque destinataire. **Masquer un texte UI** retire le texte.

La définition du mini-jeu conserve le nom du fichier, les identifiants et les textes par défaut. Sur chaque client, placer le YAML de l’écran dans `assets/ui/` sous le nom importé. Le serveur envoie les textes et leur cible. Le client lit localement les positions, les ancrages et les styles. Réimporter l’écran après modification des identifiants ou des textes par défaut. La simulation affiche les valeurs résolues sans reproduire la mise en page du jeu.

## Vérification

- `npm test` pour les règles et le YAML
- `npm run e2e` pour les parcours Chrome avec Vite lancé sur le port 5173 (ou définir `BLUEPRINT_URL`)
- `npm run build` pour produire le site statique dans `dist/`
