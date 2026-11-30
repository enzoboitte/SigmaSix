# nbnetv2

C++17 IPv4/UDP client-server transport. It replaces nbnet's native UDP path,
but is not API- or wire-compatible. Client and server must use the same
protocol name. Link `nbnetv2::nbnetv2`.

## ECS replication

Include `nbnetv2/EcsAdapter.hpp`. Register matching component codecs on both
sides. The Registry serializer collects component state after the server tick;
entity create/destroy events are reliable and state snapshots are unreliable
ordered:

```cpp
nbnetv2::EcsRegistryReplicationServer<Registry> serverReplication;
nbnetv2::EcsRegistryReplicationClient<Registry> clientReplication(
    [](Registry& r, std::uint32_t) { return r.create(); });
registerGameComponents(serverReplication);
registerGameComponents(clientReplication);

serverReplication.poll(server, registry); // Before authoritative simulation.
serverReplication.publish(server, registry, serverTick);
clientReplication.poll(client, registry); // Applies state and handles disconnect cleanup.
```

`Registry::get<T>()` remains a local read of the latest replicated copy. Define
component field codecs once on each side; `ComponentWriter`/`ComponentReader`
describe component data, not network packets. Each entity state is limited to
1173 bytes. The connector handles packet encoding, delivery, entity mapping and
state application. Snapshots carry a server tick, but are applied on arrival;
UDP provides neither same-instant delivery nor a lockstep barrier.

For gameplay input, replace direct Raylib checks with
`SigmaUtils::Input::IsKeyPressed(registry, entity, key)`,
`IsKeyDown`, `IsKeyReleased`, or the mouse/gamepad equivalents. Offline or
disconnected, they use Raylib; a connected client sends input and gets `false`
for digital checks; the server queries it by the owning entity. Queued input
events such as `GetKeyPressed()` are sent reliably and consumed in order.

Decode `Event::data` with `PacketReader`; inspect `Event::type`, `peerId` and
`delivery`. Send methods return `false`
when disconnected, oversized, or the reliable queue is full; socket errors
throw `std::system_error`.

No encryption, authentication, anti-cheat, matchmaking, fragmentation or
WebRTC. Add security and load testing before public competitive deployment.
See [the SigmaSix ECS server/client example](docs/ecs-server-client.md) and
`LICENSE` for attribution.
