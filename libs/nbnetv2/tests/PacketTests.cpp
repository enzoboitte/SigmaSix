#include "nbnetv2/Packet.hpp"
#include "nbnetv2/Network.hpp"
#include "nbnetv2/EcsAdapter.hpp"
#include "nbnetv2/UdpSocket.hpp"
#include "ecs/Registry.hpp"

#include <chrono>
#include <cstdint>
#include <iostream>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>

using namespace nbnetv2;

struct TestRegistry {
    using Entity = std::uint32_t;
    using InputQuery = Registry::InputQuery;
    using InputValue = Registry::InputValue;
    using InputProvider = Registry::InputProvider;
    struct ChangeSuppression {};

    Entity create() { return nextEntity++; }
    void destroy(Entity) { ++removed; }
    void setInputProvider(InputProvider provider) { inputProvider = std::move(provider); }
    ChangeSuppression suppressChanges() { return {}; }
    std::optional<InputValue> queryInput(
        Entity entity, const InputQuery& query, const InputValue& local) const
    {
        return inputProvider ? inputProvider(entity, query, local) : std::nullopt;
    }

    Entity nextEntity = 1;
    int spawned = 0;
    int removed = 0;
    int receivedCommands = 0;
    int appliedSnapshots = 0;
    InputProvider inputProvider;
    std::unordered_map<Entity, std::vector<std::uint8_t>> replicaStates;
};

struct TrackedComponent {
    int value = 0;
};

#define CHECK(expression)                                                       \
    do {                                                                        \
        if (!(expression)) {                                                    \
            std::cerr << "Check failed at line " << __LINE__ << ": "           \
                      << #expression << '\n';                                   \
            return 1;                                                           \
        }                                                                       \
    } while (false)

int main()
{
    Registry observedRegistry;
    std::vector<std::pair<Registry::Change::Type, int>> observedChanges;
    observedRegistry.setChangeListener([&](const Registry::Change& change) {
        int value = 0;
        if (change.component)
            value = static_cast<const TrackedComponent*>(change.component)->value;
        observedChanges.emplace_back(change.type, value);
    });
    const Entity observedEntity = observedRegistry.create();
    CHECK(observedChanges.size() == 1);
    CHECK(observedChanges.back().first == Registry::Change::Type::EntityCreated);
    observedRegistry.add<TrackedComponent>(observedEntity, TrackedComponent{1});
    CHECK(observedChanges.size() == 2);
    CHECK(observedChanges.back().second == 1);
    observedRegistry.get<TrackedComponent>(observedEntity).value = 2;
    CHECK(observedChanges.size() == 2);
    observedRegistry.flushChanges();
    CHECK(observedChanges.size() == 3);
    CHECK(observedChanges.back().second == 2);
    observedRegistry.each<TrackedComponent>(
        [](Entity, TrackedComponent& component) { component.value = 3; });
    CHECK(observedChanges.size() == 4);
    CHECK(observedChanges.back().second == 3);
    {
        auto suppress = observedRegistry.suppressChanges();
        observedRegistry.add<TrackedComponent>(observedEntity, TrackedComponent{4});
    }
    CHECK(observedChanges.size() == 4);
    observedRegistry.destroy(observedEntity);
    CHECK(observedChanges.size() == 5);
    CHECK(observedChanges.back().first == Registry::Change::Type::EntityDestroyed);

    EcsRegistrySnapshotSerializer<Registry> registrySerializer;
    registrySerializer.registerComponent<TrackedComponent>(
        1,
        [](const TrackedComponent& component, ComponentWriter& packet) {
            return packet.writeU32(static_cast<std::uint32_t>(component.value));
        },
        [](ComponentReader& packet, TrackedComponent& component) {
            std::uint32_t value = 0;
            if (!packet.readU32(value))
                return false;
            component.value = static_cast<int>(value);
            return true;
        });
    Registry sourceRegistry;
    Registry targetRegistry;
    const Entity sourceEntity = sourceRegistry.create();
    sourceRegistry.add<TrackedComponent>(sourceEntity, TrackedComponent{17});
    const auto entitySnapshots = registrySerializer.collect(sourceRegistry);
    CHECK(entitySnapshots.size() == 1);
    const Entity targetEntity = targetRegistry.create();
    CHECK(registrySerializer.apply(targetRegistry, targetEntity,
                                   entitySnapshots.front().state));
    CHECK(targetRegistry.getUntracked<TrackedComponent>(targetEntity).value == 17);
    sourceRegistry.get<TrackedComponent>(sourceEntity).value = 23;
    const auto updatedSnapshots = registrySerializer.collect(sourceRegistry);
    CHECK(registrySerializer.apply(targetRegistry, targetEntity,
                                   updatedSnapshots.front().state));
    CHECK(targetRegistry.getUntracked<TrackedComponent>(targetEntity).value == 23);
    EcsRegistryReplicationServer<Registry> registryReplicationServer;
    EcsRegistryReplicationClient<Registry> registryReplicationClient(
        [](Registry& registry, std::uint32_t) { return registry.create(); });
    const auto encodeTracked = [](const TrackedComponent& component,
                                  ComponentWriter& packet) {
        return packet.writeU32(static_cast<std::uint32_t>(component.value));
    };
    const auto decodeTracked = [](ComponentReader& packet,
                                  TrackedComponent& component) {
        std::uint32_t value = 0;
        if (!packet.readU32(value))
            return false;
        component.value = static_cast<int>(value);
        return true;
    };
    registryReplicationServer.registerComponent<TrackedComponent>(
        1, encodeTracked, decodeTracked);
    registryReplicationClient.registerComponent<TrackedComponent>(
        1, encodeTracked, decodeTracked);
    ServerEcsAdapter<Registry> registryServer(
        0, "registry-replication-test",
        [](Registry& registry, std::uint32_t) { return registry.create(); },
        [](Registry&, Entity, const Event&) {},
        [](Registry& registry, Entity entity) { registry.destroy(entity); });
    registryReplicationServer.poll(registryServer, sourceRegistry);
    registryReplicationServer.publish(registryServer, sourceRegistry, 1);
    ClientEcsAdapter<Registry> registryClient(
        Endpoint::fromIPv4("127.0.0.1", 1), "registry-replication-test");
    registryReplicationClient.poll(registryClient, targetRegistry);
    registryClient.disconnect();

    PacketWriter writer;
    CHECK(writer.writeU8(0xAB));
    CHECK(writer.writeU16(0x1234));
    CHECK(writer.writeU32(0x12345678));
    CHECK(writer.writeFloat(1.5f));
    CHECK(writer.writeString("SigmaSix"));

    PacketReader reader(writer.data());
    std::uint8_t u8 = 0;
    std::uint16_t u16 = 0;
    std::uint32_t u32 = 0;
    float number = 0;
    std::string text;
    CHECK(reader.readU8(u8) && u8 == 0xAB);
    CHECK(reader.readU16(u16) && u16 == 0x1234);
    CHECK(reader.readU32(u32) && u32 == 0x12345678);
    CHECK(reader.readFloat(number) && number == 1.5f);
    CHECK(reader.readString(text) && text == "SigmaSix");
    CHECK(reader.remaining() == 0);
    CHECK(!reader.readU8(u8));

    PacketWriter bounded;
    std::vector<std::uint8_t> too_large(max_datagram_size + 1, 0);
    CHECK(!bounded.writeBytes(too_large.data(), too_large.size()));

    UdpSocket receiver;
    receiver.bind(Endpoint::fromIPv4("127.0.0.1", 0));
    UdpSocket sender;
    const auto destination = Endpoint::fromIPv4("127.0.0.1", receiver.localPort());
    CHECK(sender.sendTo(destination, writer.data()) == writer.size());

    auto datagram = receiver.receive();
    for (int attempt = 0; !datagram && attempt < 100; ++attempt)
    {
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
        datagram = receiver.receive();
    }
    CHECK(datagram);
    CHECK(datagram->payload == writer.data());
    CHECK(datagram->sender.port != 0);

    Server server(0, "sigmasix-test");
    UdpSocket relay;
    relay.bind(Endpoint::fromIPv4("127.0.0.1", 0));
    const auto serverEndpoint =
        Endpoint::fromIPv4("127.0.0.1", server.localPort());
    const auto relayEndpoint =
        Endpoint::fromIPv4("127.0.0.1", relay.localPort());
    std::optional<Endpoint> clientEndpoint;
    bool droppedFirstReliable = false;
    const auto pumpRelay = [&]() {
        while (auto packet = relay.receive()) {
            if (packet->sender == serverEndpoint) {
                if (clientEndpoint)
                    relay.sendTo(*clientEndpoint, packet->payload);
                continue;
            }

            clientEndpoint = packet->sender;
            if (!droppedFirstReliable && packet->payload.size() >= 16 &&
                packet->payload[3] == 4 && packet->payload[12] == 0 &&
                packet->payload[13] == 0 && packet->payload[14] == 0 &&
                packet->payload[15] == 0) {
                droppedFirstReliable = true;
                continue;
            }
            relay.sendTo(serverEndpoint, packet->payload);
        }
    };

    Client client("sigmasix-test");
    client.connect(relayEndpoint);

    bool connected = false;
    std::uint32_t serverPeer = 0;
    for (int attempt = 0; attempt < 1000 && !connected; ++attempt) {
        pumpRelay();
        for (const auto& event : server.poll()) {
            if (event.type == EventType::Connected)
                serverPeer = event.peerId;
        }
        pumpRelay();
        for (const auto& event : client.poll())
            connected = connected || event.type == EventType::Connected;
        pumpRelay();
        if (!connected)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(connected);
    CHECK(serverPeer != 0);

    PacketWriter firstWriter;
    PacketWriter secondWriter;
    CHECK(firstWriter.writeU8('a'));
    CHECK(secondWriter.writeU8('b'));
    const auto firstMessage = firstWriter.data();
    const auto secondMessage = secondWriter.data();
    CHECK(client.sendReliable(firstWriter));
    CHECK(client.sendReliable(secondWriter));
    CHECK(client.sendUnreliable(writer));

    std::vector<std::vector<std::uint8_t>> reliableMessages;
    bool gotUnreliable = false;
    for (int attempt = 0; attempt < 1000 &&
                           (reliableMessages.size() < 2 || !gotUnreliable);
         ++attempt) {
        pumpRelay();
        for (const auto& event : server.poll()) {
            if (event.type != EventType::Message)
                continue;
            if (event.delivery == Delivery::ReliableOrdered)
                reliableMessages.push_back(event.data);
            else if (event.delivery == Delivery::UnreliableOrdered)
                gotUnreliable = event.data == writer.data();
        }
        pumpRelay();
        client.poll();
        pumpRelay();
        if (reliableMessages.size() < 2 || !gotUnreliable)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(reliableMessages.size() == 2);
    CHECK(reliableMessages[0] == firstMessage);
    CHECK(reliableMessages[1] == secondMessage);
    CHECK(gotUnreliable);
    CHECK(droppedFirstReliable);

    PacketWriter responseWriter;
    CHECK(responseWriter.writeString("ok"));
    const auto response = responseWriter.data();
    CHECK(server.sendReliable(serverPeer, responseWriter));
    bool receivedResponse = false;
    for (int attempt = 0; attempt < 1000 && !receivedResponse; ++attempt) {
        pumpRelay();
        for (const auto& event : client.poll()) {
            if (event.type == EventType::Message &&
                event.delivery == Delivery::ReliableOrdered &&
                event.data == response)
                receivedResponse = true;
        }
        server.poll();
        pumpRelay();
        if (!receivedResponse)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(receivedResponse);
    client.disconnect();
    pumpRelay();
    server.poll();
    pumpRelay();

    client.connect(relayEndpoint);
    bool reconnected = false;
    for (int attempt = 0; attempt < 1000 && !reconnected; ++attempt) {
        pumpRelay();
        server.poll();
        pumpRelay();
        for (const auto& event : client.poll())
            reconnected = reconnected || event.type == EventType::Connected;
        pumpRelay();
        if (!reconnected)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(reconnected);
    client.disconnect();
    pumpRelay();
    server.poll();

    Client rejected("wrong-protocol");
    rejected.connect(relayEndpoint);
    bool gotRejected = false;
    for (int attempt = 0; attempt < 1000 && !gotRejected; ++attempt) {
        pumpRelay();
        server.poll();
        pumpRelay();
        for (const auto& event : rejected.poll())
            gotRejected = gotRejected || event.type == EventType::Disconnected;
        pumpRelay();
        if (!gotRejected)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(gotRejected);

    TestRegistry serverRegistry;
    TestRegistry clientRegistry;
    ServerEcsAdapter<TestRegistry> ecsServer(
        0, "ecs-test",
        [](TestRegistry& registry, std::uint32_t) {
            ++registry.spawned;
            return registry.create();
        },
        [](TestRegistry& registry, TestRegistry::Entity, const Event& event) {
            PacketReader command(event.data);
            std::uint8_t value = 0;
            if (command.readU8(value) && value == 9)
                ++registry.receivedCommands;
        },
        [](TestRegistry& registry, TestRegistry::Entity entity) {
            registry.destroy(entity);
        });
    ClientEcsAdapter<TestRegistry> ecsClient(
        Endpoint::fromIPv4("127.0.0.1", ecsServer.localPort()), "ecs-test");

    bool ecsConnected = false;
    for (int attempt = 0; attempt < 1000 && !ecsConnected; ++attempt) {
        ecsServer.poll(serverRegistry);
        for (const auto& event : ecsClient.poll(clientRegistry, {}))
            ecsConnected = ecsConnected || event.type == EventType::Connected;
        if (!ecsConnected)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(ecsConnected);
    CHECK(serverRegistry.spawned == 1);

    PacketWriter command;
    CHECK(command.writeU8(9));
    CHECK(ecsClient.sendInput(command));
    for (int attempt = 0; attempt < 1000 && !serverRegistry.receivedCommands; ++attempt) {
        ecsServer.poll(serverRegistry);
        ecsClient.poll(clientRegistry, {});
        if (!serverRegistry.receivedCommands)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(serverRegistry.receivedCommands == 1);

    PacketWriter snapshot;
    CHECK(snapshot.writeU32(42));
    CHECK(ecsServer.broadcastSnapshot(snapshot) == 1);
    bool snapshotApplied = false;
    for (int attempt = 0; attempt < 1000 && !snapshotApplied; ++attempt) {
        ecsServer.poll(serverRegistry);
        ecsClient.poll(clientRegistry, [&](TestRegistry& registry, const Event& event) {
            PacketReader state(event.data);
            std::uint32_t value = 0;
            if (state.readU32(value) && value == 42) {
                ++registry.appliedSnapshots;
                snapshotApplied = true;
            }
        });
        if (!snapshotApplied)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(snapshotApplied);
    CHECK(clientRegistry.appliedSnapshots == 1);

    EcsRegistryReplicationServer<TestRegistry> inputServer;
    EcsRegistryReplicationClient<TestRegistry> inputClient(
        [](TestRegistry& registry, std::uint32_t) { return registry.create(); });
    const auto playerEntity = ecsServer.entityForPeer(ecsClient.peerId());
    CHECK(playerEntity);
    inputClient.poll(ecsClient, clientRegistry);
    const auto checkServerInput = [&](InputAction action, std::int32_t code) {
        const TestRegistry::InputQuery query{
            static_cast<std::uint8_t>(InputDevice::Keyboard),
            static_cast<std::uint8_t>(action), code};
        const auto value = serverRegistry.inputProvider(
            *playerEntity, query, TestRegistry::InputValue{});
        return value && value->button;
    };

    const TestRegistry::InputQuery pressedQuery{
        static_cast<std::uint8_t>(InputDevice::Keyboard),
        static_cast<std::uint8_t>(InputAction::Pressed), 32};
    const auto clientPressed = clientRegistry.queryInput(
        1, pressedQuery, TestRegistry::InputValue{true, 0.f, 0.f});
    CHECK(clientPressed && !clientPressed->button);
    inputClient.poll(ecsClient, clientRegistry);
    bool pressedReceived = false;
    for (int attempt = 0; attempt < 1000 && !pressedReceived; ++attempt) {
        inputServer.poll(ecsServer, serverRegistry);
        inputClient.poll(ecsClient, clientRegistry);
        pressedReceived = checkServerInput(InputAction::Pressed, 32);
        if (!pressedReceived)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(pressedReceived);

    const TestRegistry::InputQuery downQuery{
        static_cast<std::uint8_t>(InputDevice::Keyboard),
        static_cast<std::uint8_t>(InputAction::Down), 68};
    const auto clientDown = clientRegistry.queryInput(
        1, downQuery, TestRegistry::InputValue{true, 0.f, 0.f});
    CHECK(clientDown && !clientDown->button);
    inputClient.poll(ecsClient, clientRegistry);
    bool downReceived = false;
    for (int attempt = 0; attempt < 1000 && !downReceived; ++attempt) {
        inputServer.poll(ecsServer, serverRegistry);
        inputClient.poll(ecsClient, clientRegistry);
        downReceived = checkServerInput(InputAction::Down, 68);
        if (!downReceived)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(downReceived);

    const TestRegistry::InputQuery keyEventQuery{
        static_cast<std::uint8_t>(InputDevice::Keyboard),
        static_cast<std::uint8_t>(InputAction::ScalarEvent), 0};
    const auto clientKeyEvent = clientRegistry.queryInput(
        1, keyEventQuery, TestRegistry::InputValue{false, 65.f, 0.f});
    CHECK(clientKeyEvent && clientKeyEvent->x == 0.f);
    const auto clientKeyEvent2 = clientRegistry.queryInput(
        1, keyEventQuery, TestRegistry::InputValue{false, 66.f, 0.f});
    CHECK(clientKeyEvent2 && clientKeyEvent2->x == 0.f);
    inputClient.poll(ecsClient, clientRegistry);
    bool keyEventReceived = false;
    float secondKeyEvent = 0.f;
    for (int attempt = 0; attempt < 1000 && !keyEventReceived; ++attempt) {
        inputServer.poll(ecsServer, serverRegistry);
        inputClient.poll(ecsClient, clientRegistry);
        const auto value = serverRegistry.inputProvider(
            *playerEntity, keyEventQuery, TestRegistry::InputValue{});
        if (value && value->x == 65.f) {
            const auto next = serverRegistry.inputProvider(
                *playerEntity, keyEventQuery, TestRegistry::InputValue{});
            secondKeyEvent = next ? next->x : 0.f;
            keyEventReceived = true;
        }
        if (!keyEventReceived)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(keyEventReceived);
    CHECK(secondKeyEvent == 66.f);

    EcsReplicationServer replicationServer;
    EcsReplicationClient<TestRegistry> replicationClient(
        [](TestRegistry& registry, std::uint32_t) {
            return registry.create();
        },
        [](TestRegistry& registry, TestRegistry::Entity entity,
           const std::vector<std::uint8_t>& state) {
            registry.replicaStates[entity] = state;
        });
    const std::vector<EcsEntitySnapshot> initialEntities{
        {100, {1, 2}}, {101, {3}}};
    replicationServer.publish(ecsServer, initialEntities, 1);

    const auto applyReplication = [&](TestRegistry& registry, const Event& event) {
        replicationClient.apply(registry, event);
    };
    for (int attempt = 0; attempt < 1000 &&
                           (!replicationClient.entityFor(100) ||
                            !replicationClient.entityFor(101));
         ++attempt) {
        ecsServer.poll(serverRegistry);
        ecsClient.poll(clientRegistry, applyReplication);
        if (!replicationClient.entityFor(100) || !replicationClient.entityFor(101))
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(replicationClient.entityFor(100));
    CHECK(replicationClient.entityFor(101));
    CHECK(replicationClient.lastServerTick() == 1);

    const std::vector<EcsEntitySnapshot> updatedEntities{{100, {4, 5}}};
    replicationServer.publish(ecsServer, updatedEntities, 2);
    for (int attempt = 0; attempt < 1000 &&
                           (replicationClient.entityFor(101) ||
                            clientRegistry.replicaStates[
                                *replicationClient.entityFor(100)] !=
                                std::vector<std::uint8_t>{4, 5});
         ++attempt) {
        ecsServer.poll(serverRegistry);
        ecsClient.poll(clientRegistry, applyReplication);
        if (replicationClient.entityFor(101) ||
            clientRegistry.replicaStates[
                *replicationClient.entityFor(100)] !=
                std::vector<std::uint8_t>{4, 5})
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(!replicationClient.entityFor(101));
    CHECK(replicationClient.entityFor(100));
    CHECK((clientRegistry.replicaStates[
               *replicationClient.entityFor(100)] ==
           std::vector<std::uint8_t>{4, 5}));
    CHECK(replicationClient.lastServerTick() == 2);
    CHECK(clientRegistry.removed == 1);

    bool oversizedStateRejected = false;
    try {
        replicationServer.publish(
            ecsServer, {{102, std::vector<std::uint8_t>(
                                   max_message_size - 6, 0)}});
    } catch (const std::length_error&) {
        oversizedStateRejected = true;
    }
    CHECK(oversizedStateRejected);

    replicationClient.clear(clientRegistry);
    CHECK(clientRegistry.removed == 2);

    TestRegistry secondClientRegistry;
    ClientEcsAdapter<TestRegistry> secondEcsClient(
        Endpoint::fromIPv4("127.0.0.1", ecsServer.localPort()), "ecs-test");
    bool secondEcsConnected = false;
    for (int attempt = 0; attempt < 1000 && !secondEcsConnected; ++attempt) {
        ecsServer.poll(serverRegistry);
        for (const auto& event : secondEcsClient.poll(secondClientRegistry, {}))
            secondEcsConnected =
                secondEcsConnected || event.type == EventType::Connected;
        if (!secondEcsConnected)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(secondEcsConnected);
    CHECK(serverRegistry.spawned == 2);

    EcsReplicationClient<TestRegistry> secondReplicationClient(
        [](TestRegistry& registry, std::uint32_t) {
            return registry.create();
        },
        [](TestRegistry& registry, TestRegistry::Entity entity,
           const std::vector<std::uint8_t>& state) {
            registry.replicaStates[entity] = state;
        });
    const auto applySecondReplication = [&](TestRegistry& registry,
                                            const Event& event) {
        secondReplicationClient.apply(registry, event);
    };
    replicationServer.publish(ecsServer, updatedEntities, 3);
    for (int attempt = 0;
         attempt < 1000 && !secondReplicationClient.entityFor(100); ++attempt) {
        ecsServer.poll(serverRegistry);
        ecsClient.poll(clientRegistry, applyReplication);
        secondEcsClient.poll(secondClientRegistry, applySecondReplication);
        if (!secondReplicationClient.entityFor(100))
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(secondReplicationClient.entityFor(100));
    CHECK((secondClientRegistry.replicaStates[
               *secondReplicationClient.entityFor(100)] ==
           std::vector<std::uint8_t>{4, 5}));
    CHECK(secondReplicationClient.lastServerTick() == 3);

    ecsClient.disconnect();
    secondEcsClient.disconnect();
    for (int attempt = 0; attempt < 1000 && serverRegistry.removed < 2; ++attempt) {
        ecsServer.poll(serverRegistry);
        if (serverRegistry.removed < 2)
            std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    CHECK(serverRegistry.removed == 2);

    return 0;
}
