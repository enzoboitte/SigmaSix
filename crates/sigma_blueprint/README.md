# sigma_blueprint

Moteur de mini-jeux côté serveur pour les YAML v1 exportés par `tools/blueprint` avec une section `rules`. Il utilise `sigma_yaml`, `sigma_ecs` et le serveur de `nbnetv2`. La bibliothèque ne dépend ni de raylib ni du binaire du jeu.

## Branchement dans SigmaSix

Déjà fait : lancer `game host [port] [regles.yml]` (ordre libre). Sans fichier, le serveur tourne sans règles Blueprint. Les étapes ci-dessous décrivent ce branchement.

Dans les dépendances de `crates/sigmasix/Cargo.toml`, ajouter

```toml
sigma_blueprint = { path = "../sigma_blueprint" }
```

Dans `Server::start` de `crates/sigmasix/src/net/mod.rs`, déclarer le serveur existant avec `let mut server`. Immédiatement après sa construction et avant de le ranger dans `self.net`, installer la partie une seule fois.

```rust
sigma_blueprint::sigmasix!(&mut server, "crates/sigma_blueprint/tests/fixtures/battle.yml")?;
```

Le chemin est relatif au répertoire de lancement, ici la racine du dépôt. Remplacer le fichier par un export de Blueprint. Les exemples [Battle royale](tests/fixtures/battle.yml), [Capture de zone](tests/fixtures/capture.yml) et [Duel avec textes](tests/fixtures/duel.yml) peuvent aussi être ouverts dans l’éditeur.

Le chemin serveur existant `replication.poll(server, reg)` appelle le système après la création et la suppression des entités réseau. Aucun appel de mise à jour supplémentaire. Le serveur accepte 16 connexions au total. `rules.max` limite les participants. Les autres connectés restent spectateurs.

## Spectateurs et relance

- `State.names: BTreeMap<Entity, String>` contient le nom Blueprint de chaque connecté. Un nom déjà fourni dans `Player.name` est conservé. Les noms générés restent stables à la relance.
- `State.spectators: Vec<Entity>` contient les connectés hors partie, dans l’ordre de priorité pour les places libres. En fin de partie, utiliser aussi `State.finished` pour passer tous les joueurs en mode fantôme. Les vainqueurs restent disponibles dans `State.winners` et `State.winner` jusqu’à la relance.
- Le serveur traite toutes les arrivées du même poll avant de lancer la partie, même si `fastDelay` vaut zéro. Une arrivée pendant le jeu, entre deux manches ou pendant les résultats reste spectatrice jusqu’à la partie suivante. Les spectateurs ne déclenchent ni `join` ni `leave`. Ils sont exclus des statistiques, du HUD, des cibles, des conditions et de `Bindings::combat`.
- Pendant le salon et entre les manches, les commandes des participants sont bloquées. Pendant la partie, les joueurs éliminés sont bloqués. Les spectateurs gardent leurs entrées et personne n’est bloqué pendant les résultats.
- `Rules.restart: u64` correspond à `rules.restart` en secondes, de 1 à 9 999, avec 10 par défaut. Pendant les résultats, `State.remaining` indique le temps avant la relance. À zéro, le serveur publie `rules.waiting` pendant au moins un poll, remet les compteurs, équipes, variables et PV à leur état initial, puis reprend le décompte normal. Les spectateurs ont priorité sur les anciens participants. Si le nombre de connectés dépasse `rules.max`, les autres restent en file pour la prochaine place.

La macro accède aux types privés du binaire à l’endroit de l’appel. Elle synchronise la vie de `Player` et la position de `Transform2D`. Pour les tirs entre joueurs, elle compare les rectangles de `Collider` des projectiles et des joueurs à chaque poll. Cette approximation ignore la rotation et peut manquer un projectile qui traverse entièrement un joueur entre deux polls. Si le jeu traite déjà ces impacts, utiliser `attach_with` et des `Bindings` adaptés pour éviter de les compter deux fois.

## Autre serveur ECS

```rust
sigma_blueprint::Blueprint::load("mini-jeu.yml")?.attach(&mut server)?;
```

L’adaptateur réserve les composants `sigma_blueprint::Player` aux entités des pairs connectés et les initialise automatiquement. Il publie un composant global `State` (phase, décompte, temps, jours, variables, vainqueur) et un `Stats` par participant (éliminations, morts, score, objets et textes résolus). Les objets sont des quantités par nom propres à la partie. Ils ne modifient pas les emplacements d’armes privés du jeu.

Pour un autre moteur physique, écrire la position dans `Player.position` et déposer un `Damage { attacker: Some(tireur), amount: 25 }` sur la victime. Le système consomme ce composant au poll suivant. Une baisse directe des PV à zéro déclenche la mort sans créditer de tueur si la source est inconnue.

Pour les tests sans réseau, `Blueprint::parse(source)?.start()` crée une partie à horloge contrôlée. Ajouter un `Player` sur chaque entité participante et appeler `game.update(&mut registry, durée_écoulée)?`. Les entrées sont lues au début de l’intervalle. `game.messages()` contient les annonces du dernier appel.

## Règles et affichage

- Le décompte commence au minimum de joueurs. Au seuil rapide, sa durée restante est plafonnée. Un départ sous le minimum l’annule.
- Une zone est un disque en coordonnées du monde. Une présence continue déclenche une fois la branche. Une sortie ou une mort réarme la zone.
- `wait` suspend seulement sa branche et conserve le joueur actif. Les branches prêtes sont traitées dans l’ordre du graphe, avec une limite de 500 étapes immédiates et 1 000 branches en attente.
- Les noms et les textes par défaut des labels sont dans le YAML de Blueprint. Les variables sont résolues par destinataire à chaque mise à jour. Le serveur envoie les changements en messages fiables ordonnés. Il ne rend pas les écrans.
- Chaque message commence par les quatre octets ASCII `SBP1`, suivis d’un octet de type (0 annonce, 1 afficher, 2 masquer, 3 fragment d’écran, 4 dernier fragment), puis trois chaînes `PacketWriter::write_string` (fichier, Id, texte). Les champs inutilisés sont vides. Le paquet doit tenir dans `nbnetv2::MAX_MESSAGE_SIZE`. Le client SigmaSix les décode avec `DisplayMessage::decode`. Le format des snapshots ECS reste inchangé.
- La condition `metric: killsEvery` utilise le champ `every` (entier de 1 à 9 999). Reliée à un événement `kill`, elle vérifie si le nombre d’éliminations du tueur est un multiple strictement positif de cet intervalle. Une attente conserve la valeur au moment du kill.

## Manches et déplacement

Les champs `rules.rounds`, `rules.duration` et `rules.intermission` valent respectivement 1, 0 (sans limite) et 5 secondes par défaut. Les événements `roundStart` et `roundEnd` encadrent chaque manche. Un nœud `end` termine une manche. Les victoires déclarées avant ce nœud sont cumulées dans `Stats.wins`. Les actions `lockMovement` et `unlockMovement` pilotent `Stats.movement_locked`. L’action `teleport` utilise une liste `points` de coordonnées `x` et `y`, le mode `fixed`, `random` ou `radius`, et un rayon `radius` pour ce dernier mode.

Voir [l’exemple à trois manches](tests/fixtures/arena.yml) et [le guide de l’éditeur](../../tools/blueprint/README.md).

## Équipes

Chaque entrée de `rules.teams` comporte un nom unique `name` et une liste `spawns` de 1 à 64 points `x` et `y`. Omettre la liste pour jouer en individuel. Le serveur affecte automatiquement chaque arrivant à l’équipe la moins nombreuse et bloque les dégâts entre alliés. Le composant `Stats.team` identifie son équipe. La table `State.teams` conserve le score et les manches gagnées indépendamment des départs.

L’événement `teamSurvivor` se déclenche quand le nombre d’équipes vivantes passe de plusieurs à une. Son joueur actif est un survivant de cette équipe. `addScore` crédite aussi son équipe et `declareWinner` étend la victoire à tous ses membres. La cible `leader` de cette dernière action compare les scores collectifs. Voir [le modèle 2 contre 2](../../tools/blueprint/src/examples/teams.yml).

## Affichage dans SigmaSix

L’import depuis UI Editor intègre le YAML de l’écran dans `ui.source` (256 Kio maximum). Le serveur envoie cet écran au participant avant ses premiers textes. Le client conserve la mise en page en mémoire pour la session. Il applique les positions, ancrages et styles de texte sans charger d’images, de polices ou d’actions distantes. Pour un ancien Blueprint, réimporter l’écran puis exporter de nouveau, ou placer son fichier à côté des règles ou dans `assets/ui/` sur le serveur. Les actions `showText` et `hideText` visent l’Id d’un `Label`, même imbriqué. L’écran est chargé en mode texte seul avec les positions, les ancrages et les styles nommés du YAML. Le thème global et les contrôles du fichier ne sont pas activés. Pour `hud.yml`, un `showText` remplace le texte d’un label du HUD existant après sa mise à jour par le jeu. Un `hideText` ne masque pas le label : il retire le texte Blueprint et rend le label au jeu, avec son texte et sa visibilité d’origine.

Les annonces `broadcastMessage` utilisent `assets/ui/announcements.yml` et ses trois emplacements `notice1`, `notice2` et `notice3`. Chaque annonce reste cinq secondes, la plus récente en premier.

Pour essayer, démarrer `game host 7777 crates/sigma_blueprint/tests/fixtures/duel.yml`, puis deux clients avec `game join 127.0.0.1 7777`. Chaque joueur voit son propre identifiant à l’emplacement `status` de `assets/ui/match.yml`.

## Tests

Depuis la racine, lancer `cargo test -p sigma_blueprint`. Le test UDP utilise trois clients locaux et un port éphémère. Le reste de la suite utilise une horloge contrôlée.
