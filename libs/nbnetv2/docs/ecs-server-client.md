# Réplication ECS serveur/client

`EcsRegistryReplicationServer` collecte les composants enregistrés à chaque
tick réseau. Les créations et destructions sont envoyées en fiable; les états
courants sont envoyés en non fiable ordonné. Le client maintient une table
ID serveur → entité locale et applique automatiquement les composants reçus.

`Registry::get<T>()` reste local : le client lit sa copie synchronisée. La
réplication ne transforme pas un accès C++ en requête distante bloquante.
La réplication relit les composants enregistrés à chaque `publish()` pour
capturer les mutations via les références `T&`. `Registry::setChangeListener()`
est un observateur optionnel; il ne transmet pas lui-même de paquets, et le
pointeur de composant fourni n'est valide que pendant son callback.

## Déclarer les composants

La connexion, les paquets, leur livraison et leur application sont gérés par
`nbnetv2`. Il faut seulement décrire les champs des composants à synchroniser,
avec les mêmes codecs et IDs des deux côtés. Les entités sans composant
enregistré sont omises.

```cpp
#include <cstdint>
#include <nbnetv2/EcsAdapter.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/ecs/Registry.hpp>

template <typename Sync>
void registerGameComponents(Sync& sync)
{
    sync.template registerComponent<Transform2D>(
        1,
        [](const Transform2D& value, nbnetv2::ComponentWriter& fields) {
            return fields.writeFloat(value.x) &&
                   fields.writeFloat(value.y) &&
                   fields.writeFloat(value.angle) &&
                   fields.writeU32(static_cast<std::uint32_t>(value.z));
        },
        [](nbnetv2::ComponentReader& fields, Transform2D& value) {
            std::uint32_t z = 0;
            if (!fields.readFloat(value.x) || !fields.readFloat(value.y) ||
                !fields.readFloat(value.angle) || !fields.readU32(z))
                return false;
            value.z = static_cast<int>(z);
            return true;
        });

    sync.template registerComponent<Sprite>(
        2,
        [](const Sprite& value, nbnetv2::ComponentWriter& fields) {
            return fields.writeU8(value.color.r) &&
                   fields.writeU8(value.color.g) &&
                   fields.writeU8(value.color.b) &&
                   fields.writeU8(value.color.a) &&
                   fields.writeFloat(value.w) && fields.writeFloat(value.h);
        },
        [](nbnetv2::ComponentReader& fields, Sprite& value) {
            return fields.readU8(value.color.r) &&
                   fields.readU8(value.color.g) &&
                   fields.readU8(value.color.b) &&
                   fields.readU8(value.color.a) &&
                   fields.readFloat(value.w) && fields.readFloat(value.h);
        });
}
```

## Serveur

Configurer les callbacks serveur existants, puis publier après la simulation
autoritaire :

```cpp
nbnetv2::EcsRegistryReplicationServer<Registry> replication;
registerGameComponents(replication);
std::uint32_t serverTick = 0;

void tick(Registry& registry, nbnetv2::ServerEcsAdapter<Registry>& server)
{
    replication.poll(server, registry); // Connexions, déconnexions, commandes.
    simulateAuthoritativeWorld(registry);
    replication.publish(server, registry, ++serverTick);
}
```

La publication détecte les créations/destructions depuis le tick précédent. Un
nouvel arrivant reçoit l'état complet à la prochaine publication. L'état
sérialisé par entité est limité à 1173 octets.

Le callback de commande et les systèmes restent la logique du jeu : le
connecteur réplique leur résultat dans le `Registry`, il ne transmet pas le
code des comportements. Le format des commandes client, s'il y en a, reste
propre au jeu; la réplication des composants n'exige pas de construire des
paquets manuellement.

## Client

```cpp
nbnetv2::ClientEcsAdapter<Registry> client(
    nbnetv2::Endpoint::fromIPv4("127.0.0.1", 27015), "sigmasix-v1");
nbnetv2::EcsRegistryReplicationClient<Registry> replication(
    [](Registry& registry, std::uint32_t) { return registry.create(); });
registerGameComponents(replication);

replication.poll(client, registry); // Reçoit et applique les états; nettoie à la déconnexion.
```

## Entrées Raylib

Dans les systèmes gameplay, inclure `SigmaSix/core/Input.hpp` et remplacer les
appels d'entrée Raylib par leur équivalent `SigmaUtils::Input`, en passant la
`Registry` et l'entité du joueur :

```cpp
if (SigmaUtils::Input::IsKeyPressed(registry, player, KEY_SPACE)) {
    // action ponctuelle
}
const bool moving = SigmaUtils::Input::IsKeyDown(registry, player, KEY_D);
const Vector2 mouse = SigmaUtils::Input::GetMousePosition(registry, player);
```

Sans connecteur ou sans connexion, ces fonctions appellent Raylib. Un client
connecté transmet les états au connecteur; les fonctions booléennes renvoient
`false`. Le serveur lit l'état du joueur associé à l'entité et obtient un
booléen normal. Appuis/relâchements sont fiables; états continus non fiables
ordonnés. Les événements Raylib (`GetKeyPressed`, `GetCharPressed`,
`GetGamepadButtonPressed`, gestes) sont transmis en file fiable. Le connecteur
gère ces paquets, sans code réseau dans les systèmes.

À la déconnexion, appeler `replication.clear(registry)`.
`lastServerTick()` indique le tick du dernier message traité. Le client applique
les messages à leur réception; le tick ne crée pas de barrière de synchronisation.
UDP ne garantit pas une arrivée au même instant réel et ce mécanisme n'est pas
du lockstep.

Le serveur est autoritaire : les mutations locales du client ne sont pas
répliquées comme décisions serveur. Le code des systèmes n'est pas transmis; il
doit être disponible des deux côtés. Remplacer les entrées Raylib gameplay par
`SigmaUtils::Input`; les appels Raylib d'interface restent locaux. Le jeu
configure les rôles et appelle `poll()`/`publish()` aux ticks réseau.
