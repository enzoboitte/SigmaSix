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

serverReplication.publish(server, registry, serverTick);
client.poll(registry, [&](Registry& r, const nbnetv2::Event& e) {
    clientReplication.apply(r, e);
});
```

`Registry::get<T>()` remains a local read of the latest replicated copy. Define
codecs explicitly for the component fields to send; each entity state is
limited to 1173 bytes. Clients send inputs/commands; the server validates and
replicates authoritative state. Snapshots carry a server tick, but are applied
on arrival; UDP provides neither same-instant delivery nor a lockstep barrier.

Decode `Event::data` with `PacketReader`; inspect `Event::type`, `peerId` and
`delivery`. Send methods return `false`
when disconnected, oversized, or the reliable queue is full; socket errors
throw `std::system_error`.

No encryption, authentication, anti-cheat, matchmaking, fragmentation or
WebRTC. Add security and load testing before public competitive deployment.
See [the SigmaSix ECS server/client example](docs/ecs-server-client.md) and
`LICENSE` for attribution.
