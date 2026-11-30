#pragma once

#include "nbnetv2/Network.hpp"

#include <cstdint>
#include <functional>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace nbnetv2 {

class ComponentWriter {
public:
    bool writeU8(std::uint8_t value) { return writer_.writeU8(value); }
    bool writeU16(std::uint16_t value) { return writer_.writeU16(value); }
    bool writeU32(std::uint32_t value) { return writer_.writeU32(value); }
    bool writeU64(std::uint64_t value) { return writer_.writeU64(value); }
    bool writeFloat(float value) { return writer_.writeFloat(value); }
    bool writeString(std::string_view value) { return writer_.writeString(value); }
    bool writeBytes(const std::uint8_t* data, std::size_t size)
    {
        return writer_.writeBytes(data, size);
    }

    const std::vector<std::uint8_t>& data() const noexcept { return writer_.data(); }

private:
    PacketWriter writer_;
};

class ComponentReader {
public:
    explicit ComponentReader(const std::vector<std::uint8_t>& data) noexcept
        : reader_(data)
    {
    }

    bool readU8(std::uint8_t& value) { return reader_.readU8(value); }
    bool readU16(std::uint16_t& value) { return reader_.readU16(value); }
    bool readU32(std::uint32_t& value) { return reader_.readU32(value); }
    bool readU64(std::uint64_t& value) { return reader_.readU64(value); }
    bool readFloat(float& value) { return reader_.readFloat(value); }
    bool readString(std::string& value) { return reader_.readString(value); }
    bool readBytes(std::uint8_t* data, std::size_t size)
    {
        return reader_.readBytes(data, size);
    }
    std::size_t remaining() const noexcept { return reader_.remaining(); }

private:
    PacketReader reader_;
};

template <typename Registry>
class ServerEcsAdapter {
public:
    using Entity =
        typename std::decay<decltype(std::declval<Registry&>().create())>::type;
    using SpawnPlayer = std::function<Entity(Registry&, std::uint32_t)>;
    using HandleCommand = std::function<void(Registry&, Entity, const Event&)>;
    using RemovePlayer = std::function<void(Registry&, Entity)>;

    ServerEcsAdapter(std::uint16_t port, std::string protocol,
                     SpawnPlayer spawnPlayer, HandleCommand handleCommand,
                     RemovePlayer removePlayer, std::size_t maxPeers = 16)
        : server_(port, std::move(protocol), maxPeers),
          spawnPlayer_(std::move(spawnPlayer)),
          handleCommand_(std::move(handleCommand)),
          removePlayer_(std::move(removePlayer))
    {
        if (!spawnPlayer_ || !handleCommand_ || !removePlayer_)
            throw std::invalid_argument("ECS server callbacks must be provided");
    }

    std::uint16_t localPort() const { return server_.localPort(); }

    std::vector<Event> poll(Registry& registry)
    {
        auto events = server_.poll();
        for (const auto& event : events) {
            if (event.type == EventType::Connected) {
                const Entity player = spawnPlayer_(registry, event.peerId);
                peerEntities_.insert_or_assign(event.peerId, player);
            } else if (event.type == EventType::Disconnected) {
                removePeer(registry, event.peerId);
            } else if (event.type == EventType::Message) {
                const auto player = entityForPeer(event.peerId);
                if (player)
                    handleCommand_(registry, *player, event);
            }
        }
        return events;
    }

    std::optional<Entity> entityForPeer(std::uint32_t peerId) const
    {
        const auto it = peerEntities_.find(peerId);
        if (it == peerEntities_.end())
            return std::nullopt;
        return it->second;
    }

    std::vector<std::uint32_t> connectedPeerIds() const
    {
        std::vector<std::uint32_t> peers;
        peers.reserve(peerEntities_.size());
        for (const auto& peer : peerEntities_)
            peers.push_back(peer.first);
        return peers;
    }

    bool sendSnapshot(std::uint32_t peerId, const PacketWriter& snapshot)
    {
        return server_.sendUnreliable(peerId, snapshot);
    }

    bool sendReliable(std::uint32_t peerId, const PacketWriter& message)
    {
        return server_.sendReliable(peerId, message);
    }

    std::size_t broadcastSnapshot(const PacketWriter& snapshot)
    {
        std::size_t sent = 0;
        for (const auto& peer : peerEntities_)
            sent += server_.sendUnreliable(peer.first, snapshot) ? 1u : 0u;
        return sent;
    }

    void disconnect(Registry& registry, std::uint32_t peerId)
    {
        server_.disconnect(peerId);
        removePeer(registry, peerId);
    }

private:
    void removePeer(Registry& registry, std::uint32_t peerId)
    {
        const auto it = peerEntities_.find(peerId);
        if (it == peerEntities_.end())
            return;
        removePlayer_(registry, it->second);
        peerEntities_.erase(it);
    }

    Server server_;
    SpawnPlayer spawnPlayer_;
    HandleCommand handleCommand_;
    RemovePlayer removePlayer_;
    std::unordered_map<std::uint32_t, Entity> peerEntities_;
};

struct EcsEntitySnapshot {
    std::uint32_t id;
    std::vector<std::uint8_t> state;
};

template <typename Registry>
class EcsRegistrySnapshotSerializer {
public:
    using Entity =
        typename std::decay<decltype(std::declval<Registry&>().create())>::type;

    template <typename T>
    void registerComponent(
        std::uint8_t componentId,
        std::function<bool(const T&, ComponentWriter&)> encode,
        std::function<bool(ComponentReader&, T&)> decode)
    {
        if (componentId == 0 || !encode || !decode)
            throw std::invalid_argument("ECS component codec is invalid");
        if (decoders_.count(componentId) != 0)
            throw std::invalid_argument("ECS component ID is already registered");

        collectors_.emplace_back(
            [componentId, encode = std::move(encode)](
                Registry& registry,
                std::unordered_map<std::uint32_t,
                                   std::vector<EncodedComponent>>& entities) {
                registry.template each<T>([&](Entity entity, T& component) {
                    ComponentWriter payload;
                    if (!encode(component, payload))
                        throw std::runtime_error("Failed to encode ECS component");
                    entities[static_cast<std::uint32_t>(entity)].push_back(
                        {componentId, payload.data()});
                });
            });
        decoders_.emplace(
            componentId,
            [decode = std::move(decode)](
                Registry& registry, Entity entity,
                const std::vector<std::uint8_t>& bytes) {
                ComponentReader reader(bytes);
                T component{};
                if (!decode(reader, component) || reader.remaining() != 0)
                    return false;
                registry.template add<T>(entity, std::move(component));
                return true;
            });
    }

    std::vector<EcsEntitySnapshot> collect(Registry& registry) const
    {
        auto suppress = registry.suppressChanges();
        std::unordered_map<std::uint32_t, std::vector<EncodedComponent>> entities;
        for (const auto& collectComponent : collectors_)
            collectComponent(registry, entities);

        std::vector<EcsEntitySnapshot> snapshots;
        snapshots.reserve(entities.size());
        for (const auto& entity : entities) {
            if (entity.first == 0)
                throw std::invalid_argument("Replicated entity IDs must be non-zero");
            if (entity.second.size() > 255)
                throw std::length_error("Too many replicated components on entity");

            PacketWriter state;
            if (!state.writeU8(state_version) ||
                !state.writeU8(static_cast<std::uint8_t>(entity.second.size())))
                throw std::length_error("Failed to encode ECS entity state");
            for (const auto& component : entity.second) {
                if (component.bytes.size() > std::numeric_limits<std::uint16_t>::max() ||
                    !state.writeU8(component.id) ||
                    !state.writeU16(
                        static_cast<std::uint16_t>(component.bytes.size())) ||
                    !state.writeBytes(component.bytes.data(), component.bytes.size()))
                    throw std::length_error("ECS entity state exceeds packet limit");
            }
            if (state.size() > max_message_size - replication_envelope_size)
                throw std::length_error("ECS entity state exceeds message limit");
            snapshots.push_back({entity.first, state.data()});
        }
        return snapshots;
    }

    bool apply(Registry& registry, Entity entity,
               const std::vector<std::uint8_t>& bytes) const
    {
        PacketReader reader(bytes);
        std::uint8_t version = 0, componentCount = 0;
        if (!reader.readU8(version) || version != state_version ||
            !reader.readU8(componentCount))
            return false;

        std::vector<EncodedComponent> components;
        components.reserve(componentCount);
        for (std::uint8_t i = 0; i < componentCount; ++i) {
            std::uint8_t id = 0;
            std::uint16_t size = 0;
            if (!reader.readU8(id) || !reader.readU16(size) ||
                size > reader.remaining() || decoders_.count(id) == 0)
                return false;
            std::vector<std::uint8_t> payload(size);
            if (!reader.readBytes(payload.data(), size))
                return false;
            components.push_back({id, std::move(payload)});
        }
        if (reader.remaining() != 0)
            return false;

        auto suppress = registry.suppressChanges();
        for (const auto& component : components) {
            if (!decoders_.at(component.id)(registry, entity, component.bytes))
                return false;
        }
        return true;
    }

private:
    struct EncodedComponent {
        std::uint8_t id;
        std::vector<std::uint8_t> bytes;
    };
    using Collector = std::function<void(
        Registry&,
        std::unordered_map<std::uint32_t, std::vector<EncodedComponent>>&)>;
    using Decoder = std::function<bool(
        Registry&, Entity, const std::vector<std::uint8_t>&)>;

    static constexpr std::uint8_t state_version = 1;
    static constexpr std::size_t replication_envelope_size = 11;
    std::vector<Collector> collectors_;
    std::unordered_map<std::uint8_t, Decoder> decoders_;
};

class EcsReplicationServer {
public:
    template <typename Registry>
    void publish(ServerEcsAdapter<Registry>& server,
                 const std::vector<EcsEntitySnapshot>& snapshots,
                 std::uint32_t serverTick = 0)
    {
        std::unordered_map<std::uint32_t, const std::vector<std::uint8_t>*> current;
        current.reserve(snapshots.size());
        for (const auto& snapshot : snapshots) {
            if (snapshot.id == 0)
                throw std::invalid_argument("Replicated entity IDs must be non-zero");
            if (snapshot.state.size() > max_state_size)
                throw std::length_error("Replicated entity state exceeds the message limit");
            if (!current.emplace(snapshot.id, &snapshot.state).second)
                throw std::invalid_argument("Duplicate replicated entity ID");
        }

        const auto connected = server.connectedPeerIds();
        const std::unordered_set<std::uint32_t> connectedSet(connected.begin(),
                                                            connected.end());
        for (auto peer = peerEntities_.begin(); peer != peerEntities_.end();) {
            if (connectedSet.count(peer->first) == 0)
                peer = peerEntities_.erase(peer);
            else
                ++peer;
        }

        for (const auto peerId : connected) {
            auto& known = peerEntities_[peerId];
            for (const auto& snapshot : snapshots) {
                if (known.count(snapshot.id) == 0) {
                    const auto message = encode(MessageKind::Create, snapshot.id,
                                                serverTick, snapshot.state);
                    if (server.sendReliable(peerId, message))
                        known.insert(snapshot.id);
                }
                if (known.count(snapshot.id) != 0) {
                    const auto message = encode(MessageKind::Update, snapshot.id,
                                                serverTick, snapshot.state);
                    server.sendSnapshot(peerId, message);
                }
            }

            for (auto entity = known.begin(); entity != known.end();) {
                if (current.count(*entity) != 0) {
                    ++entity;
                    continue;
                }
                const auto message =
                    encode(MessageKind::Destroy, *entity, serverTick, {});
                if (server.sendReliable(peerId, message))
                    entity = known.erase(entity);
                else
                    ++entity;
            }
        }
    }

private:
    enum class MessageKind : std::uint8_t { Create = 1, Update, Destroy };
    static constexpr std::uint8_t magic = 0xE7;
    static constexpr std::uint8_t version = 1;
    static constexpr std::size_t envelope_size = 11;
    static constexpr std::size_t max_state_size =
        max_message_size - envelope_size;

    static PacketWriter encode(MessageKind kind, std::uint32_t id,
                               std::uint32_t serverTick,
                               const std::vector<std::uint8_t>& state)
    {
        PacketWriter message;
        if (!message.writeU8(magic) || !message.writeU8(version) ||
            !message.writeU8(static_cast<std::uint8_t>(kind)) ||
            !message.writeU32(id) ||
            !message.writeU32(serverTick) ||
            !message.writeBytes(state.data(), state.size()))
            throw std::length_error("Failed to encode ECS replication message");
        return message;
    }

    std::unordered_map<std::uint32_t, std::unordered_set<std::uint32_t>>
        peerEntities_;
};

template <typename Registry>
class EcsReplicationClient {
public:
    using Entity =
        typename std::decay<decltype(std::declval<Registry&>().create())>::type;
    using CreateEntity = std::function<Entity(Registry&, std::uint32_t)>;
    using ApplyState =
        std::function<void(Registry&, Entity, const std::vector<std::uint8_t>&)>;

    EcsReplicationClient(CreateEntity createEntity, ApplyState applyState)
        : createEntity_(std::move(createEntity)), applyState_(std::move(applyState))
    {
        if (!createEntity_ || !applyState_)
            throw std::invalid_argument("ECS replication callbacks must be provided");
    }

    bool apply(Registry& registry, const Event& event)
    {
        PacketReader message(event.data);
        std::uint8_t magic = 0, version = 0, kind = 0;
        std::uint32_t id = 0, serverTick = 0;
        if (!message.readU8(magic) || magic != expected_magic ||
            !message.readU8(version) || version != expected_version ||
            !message.readU8(kind) || kind < create_kind || kind > destroy_kind ||
            !message.readU32(id) || id == 0 || !message.readU32(serverTick))
            return false;

        const auto existing = entities_.find(id);
        if (kind == destroy_kind) {
            if (event.delivery != Delivery::ReliableOrdered ||
                message.remaining() != 0)
                return false;
            if (existing != entities_.end()) {
                registry.destroy(existing->second);
                entities_.erase(existing);
            }
            lastServerTick_ = serverTick;
            return true;
        }

        if (kind == create_kind && event.delivery != Delivery::ReliableOrdered)
            return false;
        if (kind == update_kind && event.delivery != Delivery::UnreliableOrdered)
            return false;

        std::vector<std::uint8_t> state(message.remaining());
        if (!message.readBytes(state.data(), state.size()))
            return false;

        auto entity = entities_.find(id);
        if (entity == entities_.end()) {
            if (kind == update_kind) {
                lastServerTick_ = serverTick;
                return true;
            }
            const Entity created = createEntity_(registry, id);
            entity = entities_.emplace(id, created).first;
        }
        applyState_(registry, entity->second, state);
        lastServerTick_ = serverTick;
        return true;
    }

    void clear(Registry& registry)
    {
        for (const auto& entity : entities_)
            registry.destroy(entity.second);
        entities_.clear();
    }

    std::optional<Entity> entityFor(std::uint32_t networkId) const
    {
        const auto it = entities_.find(networkId);
        if (it == entities_.end())
            return std::nullopt;
        return it->second;
    }

    std::uint32_t lastServerTick() const noexcept { return lastServerTick_; }

private:
    static constexpr std::uint8_t expected_magic = 0xE7;
    static constexpr std::uint8_t expected_version = 1;
    static constexpr std::uint8_t create_kind = 1;
    static constexpr std::uint8_t update_kind = 2;
    static constexpr std::uint8_t destroy_kind = 3;

    CreateEntity createEntity_;
    ApplyState applyState_;
    std::unordered_map<std::uint32_t, Entity> entities_;
    std::uint32_t lastServerTick_ = 0;
};

template <typename Registry>
class EcsRegistryReplicationServer {
public:
    std::vector<Event> poll(ServerEcsAdapter<Registry>& server,
                            Registry& registry)
    {
        return server.poll(registry);
    }

    template <typename T>
    void registerComponent(
        std::uint8_t componentId,
        std::function<bool(const T&, ComponentWriter&)> encode,
        std::function<bool(ComponentReader&, T&)> decode)
    {
        serializer_.template registerComponent<T>(
            componentId, std::move(encode), std::move(decode));
    }

    void publish(ServerEcsAdapter<Registry>& server, Registry& registry,
                 std::uint32_t serverTick)
    {
        replication_.publish(server, serializer_.collect(registry), serverTick);
    }

private:
    EcsRegistrySnapshotSerializer<Registry> serializer_;
    EcsReplicationServer replication_;
};

template <typename Registry>
class ClientEcsAdapter;

template <typename Registry>
class EcsRegistryReplicationClient {
public:
    using Entity =
        typename std::decay<decltype(std::declval<Registry&>().create())>::type;
    using CreateEntity =
        typename EcsReplicationClient<Registry>::CreateEntity;

    explicit EcsRegistryReplicationClient(CreateEntity createEntity)
        : replication_(
              std::move(createEntity),
              [this](Registry& registry, Entity entity,
                     const std::vector<std::uint8_t>& state) {
                  stateApplied_ =
                      serializer_.apply(registry, entity, state);
              })
    {
    }

    template <typename T>
    void registerComponent(
        std::uint8_t componentId,
        std::function<bool(const T&, ComponentWriter&)> encode,
        std::function<bool(ComponentReader&, T&)> decode)
    {
        serializer_.template registerComponent<T>(
            componentId, std::move(encode), std::move(decode));
    }

    bool apply(Registry& registry, const Event& event)
    {
        auto suppress = registry.suppressChanges();
        stateApplied_ = true;
        const bool handled = replication_.apply(registry, event);
        return handled && stateApplied_;
    }

    std::vector<Event> poll(ClientEcsAdapter<Registry>& client,
                            Registry& registry);

    void clear(Registry& registry)
    {
        auto suppress = registry.suppressChanges();
        replication_.clear(registry);
    }
    std::optional<Entity> entityFor(std::uint32_t id) const
    {
        return replication_.entityFor(id);
    }
    std::uint32_t lastServerTick() const noexcept
    {
        return replication_.lastServerTick();
    }

private:
    EcsRegistrySnapshotSerializer<Registry> serializer_;
    EcsReplicationClient<Registry> replication_;
    bool stateApplied_ = true;
};

template <typename Registry>
class ClientEcsAdapter {
public:
    using ApplySnapshot = std::function<void(Registry&, const Event&)>;

    ClientEcsAdapter(const Endpoint& server, std::string protocol)
        : client_(std::move(protocol))
    {
        client_.connect(server);
    }

    std::vector<Event> poll(Registry& registry, const ApplySnapshot& applySnapshot)
    {
        auto events = client_.poll();
        for (const auto& event : events) {
            if (event.type == EventType::Message && applySnapshot)
                applySnapshot(registry, event);
        }
        return events;
    }

    bool connected() const noexcept { return client_.connected(); }
    std::uint32_t peerId() const noexcept { return client_.peerId(); }

    bool sendInput(const PacketWriter& input)
    {
        return client_.sendUnreliable(input);
    }

    bool sendCommand(const PacketWriter& command)
    {
        return client_.sendReliable(command);
    }

    void disconnect() { client_.disconnect(); }

private:
    Client client_;
};

template <typename Registry>
std::vector<Event> EcsRegistryReplicationClient<Registry>::poll(
    ClientEcsAdapter<Registry>& client, Registry& registry)
{
    auto events = client.poll(registry, [this](Registry& r, const Event& event) {
        apply(r, event);
    });
    for (const auto& event : events) {
        if (event.type == EventType::Disconnected)
            clear(registry);
    }
    return events;
}

} // namespace nbnetv2
