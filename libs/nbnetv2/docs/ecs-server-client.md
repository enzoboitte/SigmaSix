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

Les codecs doivent être identiques côté serveur et client. Seuls les types
enregistrés sont répliqués; les entités sans composant enregistré sont omises.
Les composants complexes comme `Tag` ou `ShaderComponent` demandent un codec
explicite.

```cpp
#include <cstdint>
#include <nbnetv2/EcsAdapter.hpp>
#include <SigmaSix/components/Components.hpp>

template <typename Sync>
void registerGameComponents(Sync& sync)
{
    sync.template registerComponent<Transform2D>(
        1,
        [](const Transform2D& value, nbnetv2::PacketWriter& packet) {
            return packet.writeFloat(value.x) &&
                   packet.writeFloat(value.y) &&
                   packet.writeFloat(value.angle) &&
                   packet.writeU32(static_cast<std::uint32_t>(value.z));
        },
        [](nbnetv2::PacketReader& packet, Transform2D& value) {
            std::uint32_t z = 0;
            if (!packet.readFloat(value.x) || !packet.readFloat(value.y) ||
                !packet.readFloat(value.angle) || !packet.readU32(z))
                return false;
            value.z = static_cast<int>(z);
            return true;
        });

    sync.template registerComponent<Sprite>(
        2,
        [](const Sprite& value, nbnetv2::PacketWriter& packet) {
            return packet.writeU8(value.color.r) &&
                   packet.writeU8(value.color.g) &&
                   packet.writeU8(value.color.b) &&
                   packet.writeU8(value.color.a) &&
                   packet.writeFloat(value.w) && packet.writeFloat(value.h);
        },
        [](nbnetv2::PacketReader& packet, Sprite& value) {
            return packet.readU8(value.color.r) &&
                   packet.readU8(value.color.g) &&
                   packet.readU8(value.color.b) &&
                   packet.readU8(value.color.a) &&
                   packet.readFloat(value.w) && packet.readFloat(value.h);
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
    server.poll(registry);          // Connexions, déconnexions, commandes.
    simulateAuthoritativeWorld(registry);
    replication.publish(server, registry, ++serverTick);
}
```

La publication détecte les créations/destructions depuis le tick précédent. Un
nouvel arrivant reçoit l'état complet à la prochaine publication. L'état
sérialisé par entité est limité à 1173 octets.

## Client

```cpp
nbnetv2::ClientEcsAdapter<Registry> client(
    nbnetv2::Endpoint::fromIPv4("127.0.0.1", 27015), "sigmasix-v1");
nbnetv2::EcsRegistryReplicationClient<Registry> replication(
    [](Registry& registry, std::uint32_t) { return registry.create(); });
registerGameComponents(replication);

client.poll(registry, [&](Registry& r, const nbnetv2::Event& event) {
    replication.apply(r, event);
});
```

Envoyer les commandes/entrées avec `client.sendCommand()` ou
`client.sendInput()`. À la déconnexion, appeler `replication.clear(registry)`.
`lastServerTick()` indique le tick du dernier message traité. Le client applique
les messages à leur réception; le tick ne crée pas de barrière de synchronisation.
UDP ne garantit pas une arrivée au même instant réel et ce mécanisme n'est pas
du lockstep.

Le serveur est autoritaire : les changements locaux du client ne sont pas
envoyés comme mutations arbitraires. Le client envoie des commandes/entrées; le
serveur valide puis réplique le résultat. Les systèmes ECS restent inchangés,
mais le jeu doit configurer le rôle, les codecs et appeler `publish()`/`poll()`
depuis sa boucle réseau.
