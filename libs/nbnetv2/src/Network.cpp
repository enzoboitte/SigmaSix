#include "nbnetv2/Network.hpp"

#include "nbnetv2/Packet.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <map>
#include <random>
#include <stdexcept>
#include <utility>

namespace nbnetv2 {
namespace {

using Clock = std::chrono::steady_clock;
constexpr std::uint16_t wire_magic = 0x4E32;
constexpr std::uint8_t wire_version = 1;
constexpr std::size_t wire_header_size = 16;
constexpr std::size_t max_pending_reliable = 256;
constexpr std::uint32_t reliable_receive_window = 256;
constexpr auto retransmit_interval = std::chrono::milliseconds(100);
constexpr auto keepalive_interval = std::chrono::seconds(1);
constexpr auto connection_timeout = std::chrono::seconds(10);
constexpr auto handshake_interval = std::chrono::milliseconds(250);

enum class PacketType : std::uint8_t {
    Hello = 1,
    Welcome,
    Reject,
    Reliable,
    Unreliable,
    Acknowledge,
    KeepAlive,
    Disconnect
};

struct WirePacket {
    PacketType type;
    std::uint64_t session;
    std::uint32_t sequence;
    std::vector<std::uint8_t> payload;
};

bool encode(const WirePacket& packet, std::vector<std::uint8_t>& output)
{
    PacketWriter writer;
    if (!writer.writeU16(wire_magic) || !writer.writeU8(wire_version) ||
        !writer.writeU8(static_cast<std::uint8_t>(packet.type)) ||
        !writer.writeU64(packet.session) || !writer.writeU32(packet.sequence) ||
        !writer.writeBytes(packet.payload.data(), packet.payload.size()))
        return false;
    output = writer.data();
    return true;
}

bool decode(const std::vector<std::uint8_t>& input, WirePacket& packet)
{
    if (input.size() < wire_header_size || input.size() > max_datagram_size)
        return false;

    PacketReader reader(input);
    std::uint16_t magic = 0;
    std::uint8_t version = 0;
    std::uint8_t type = 0;
    if (!reader.readU16(magic) || !reader.readU8(version) ||
        !reader.readU8(type) || !reader.readU64(packet.session) ||
        !reader.readU32(packet.sequence) || magic != wire_magic ||
        version != wire_version || type < static_cast<std::uint8_t>(PacketType::Hello) ||
        type > static_cast<std::uint8_t>(PacketType::Disconnect))
        return false;

    packet.type = static_cast<PacketType>(type);
    packet.payload.resize(reader.remaining());
    return reader.readBytes(packet.payload.data(), packet.payload.size());
}

bool isNewer(std::uint32_t lhs, std::uint32_t rhs) noexcept
{
    const std::uint32_t distance = lhs - rhs;
    return distance != 0 && distance < 0x80000000u;
}

std::uint64_t randomNonzero()
{
    std::random_device random;
    std::uint64_t value = 0;
    while (value == 0)
        value = (static_cast<std::uint64_t>(random()) << 32) ^
                static_cast<std::uint64_t>(random());
    return value;
}

std::uint32_t randomNonce()
{
    std::random_device random;
    std::uint32_t value = 0;
    while (value == 0)
        value = static_cast<std::uint32_t>(random());
    return value;
}

void sendPacket(UdpSocket& socket, const Endpoint& target, PacketType type,
                std::uint64_t session, std::uint32_t sequence,
                const std::vector<std::uint8_t>& payload = {})
{
    std::vector<std::uint8_t> bytes;
    if (!encode(WirePacket{type, session, sequence, payload}, bytes))
        throw std::length_error("nbnetv2 packet exceeds the UDP datagram limit");
    socket.sendTo(target, bytes);
}

struct PendingPacket {
    std::vector<std::uint8_t> bytes;
    Clock::time_point lastSent;
};

struct ReliableChannel {
    std::uint32_t nextOutgoing = 0;
    std::uint32_t expectedIncoming = 0;
    std::map<std::uint32_t, PendingPacket> pending;
    std::map<std::uint32_t, std::vector<std::uint8_t>> reordered;
};

struct Transport {
    ReliableChannel reliable;
    std::uint32_t nextUnreliable = 0;
    std::uint32_t lastUnreliable = 0;
    bool hasUnreliable = false;

    bool send(UdpSocket& socket, const Endpoint& target, std::uint64_t session,
              Delivery delivery, const std::vector<std::uint8_t>& message,
              Clock::time_point now)
    {
        if (delivery != Delivery::ReliableOrdered &&
            delivery != Delivery::UnreliableOrdered)
            return false;
        if (message.size() > max_message_size)
            return false;

        const bool useReliable = delivery == Delivery::ReliableOrdered;
        if (useReliable && pendingFull())
            return false;

        const std::uint32_t sequence =
            useReliable ? reliable.nextOutgoing : nextUnreliable;
        const PacketType type =
            useReliable ? PacketType::Reliable : PacketType::Unreliable;
        std::vector<std::uint8_t> bytes;
        if (!encode(WirePacket{type, session, sequence, message}, bytes))
            return false;
        socket.sendTo(target, bytes);

        if (useReliable) {
            reliable.pending.emplace(sequence, PendingPacket{std::move(bytes), now});
            ++reliable.nextOutgoing;
        } else {
            ++nextUnreliable;
        }
        return true;
    }

    bool pendingFull() const noexcept
    {
        return reliable.pending.size() >= max_pending_reliable;
    }

    void acknowledge(std::uint32_t sequence)
    {
        reliable.pending.erase(sequence);
    }

    template <typename Emit>
    bool receive(UdpSocket& socket, const Endpoint& target, std::uint64_t session,
                 const WirePacket& packet, Emit&& emit)
    {
        if (packet.type == PacketType::Acknowledge) {
            if (!packet.payload.empty())
                return false;
            acknowledge(packet.sequence);
            return true;
        }

        if (packet.type == PacketType::Reliable) {
            const std::uint32_t distance = packet.sequence - reliable.expectedIncoming;
            if (distance < reliable_receive_window) {
                if (packet.sequence != reliable.expectedIncoming)
                    reliable.reordered.emplace(packet.sequence, packet.payload);
                else {
                    emit(Delivery::ReliableOrdered, packet.payload);
                    ++reliable.expectedIncoming;
                    while (true) {
                        auto next = reliable.reordered.find(reliable.expectedIncoming);
                        if (next == reliable.reordered.end())
                            break;
                        emit(Delivery::ReliableOrdered, next->second);
                        reliable.reordered.erase(next);
                        ++reliable.expectedIncoming;
                    }
                }
            } else if (isNewer(reliable.expectedIncoming, packet.sequence)) {
                // A duplicate already delivered is still acknowledged.
            } else {
                return false;
            }
            sendPacket(socket, target, PacketType::Acknowledge, session, packet.sequence);
            return true;
        }

        if (packet.type == PacketType::Unreliable) {
            if (!hasUnreliable || isNewer(packet.sequence, lastUnreliable)) {
                hasUnreliable = true;
                lastUnreliable = packet.sequence;
                emit(Delivery::UnreliableOrdered, packet.payload);
            }
            return true;
        }
        return false;
    }

    void update(UdpSocket& socket, const Endpoint& target, Clock::time_point now)
    {
        for (auto& item : reliable.pending) {
            auto& pendingPacket = item.second;
            if (now - pendingPacket.lastSent < retransmit_interval)
                continue;
            socket.sendTo(target, pendingPacket.bytes);
            pendingPacket.lastSent = now;
        }
    }
};

Event makeEvent(EventType type, std::uint32_t peerId,
                Delivery delivery = Delivery::ReliableOrdered,
                std::vector<std::uint8_t> data = {})
{
    return Event{type, peerId, delivery, std::move(data)};
}

} // namespace

struct Server::Impl {
    struct Peer {
        std::uint32_t id;
        std::uint64_t session;
        std::uint32_t nonce;
        Endpoint endpoint;
        Transport transport;
        Clock::time_point lastSeen;
        Clock::time_point lastKeepAlive;
    };

    Impl(std::uint16_t port, std::string protocolName, std::size_t peerLimit)
        : protocol(std::move(protocolName)), maxPeers(peerLimit)
    {
        if (protocol.empty() || protocol.size() > 64)
            throw std::invalid_argument("Protocol name must contain 1 to 64 bytes");
        if (maxPeers == 0)
            throw std::invalid_argument("Server must allow at least one peer");
        socket.bind(Endpoint::fromIPv4("0.0.0.0", port));
    }

    void welcome(const Peer& peer)
    {
        PacketWriter payload;
        payload.writeU32(peer.id);
        sendPacket(socket, peer.endpoint, PacketType::Welcome, peer.session,
                   peer.nonce, payload.data());
    }

    UdpSocket socket;
    std::string protocol;
    std::size_t maxPeers;
    std::uint32_t nextPeerId = 1;
    std::vector<Peer> peers;
};

Server::Server(std::uint16_t port, std::string protocol, std::size_t maxPeers)
    : impl_(std::make_unique<Impl>(port, std::move(protocol), maxPeers))
{
}

Server::~Server() = default;
Server::Server(Server&&) noexcept = default;
Server& Server::operator=(Server&&) noexcept = default;

std::uint16_t Server::localPort() const
{
    return impl_->socket.localPort();
}

std::vector<Event> Server::poll()
{
    std::vector<Event> events;
    const auto now = Clock::now();
    while (auto datagram = impl_->socket.receive()) {
        WirePacket packet{};
        if (!decode(datagram->payload, packet))
            continue;

        auto peer = std::find_if(impl_->peers.begin(), impl_->peers.end(),
                                 [&](const Impl::Peer& candidate) {
                                     return candidate.endpoint == datagram->sender;
                                 });
        if (packet.type == PacketType::Hello && packet.session == 0) {
            PacketReader hello(packet.payload);
            std::string protocol;
            if (!hello.readString(protocol) || hello.remaining() != 0)
                continue;
            if (protocol != impl_->protocol) {
                sendPacket(impl_->socket, datagram->sender, PacketType::Reject, 0,
                           packet.sequence);
                continue;
            }

            if (peer != impl_->peers.end()) {
                if (peer->nonce == packet.sequence) {
                    peer->lastSeen = now;
                    impl_->welcome(*peer);
                } else {
                    sendPacket(impl_->socket, datagram->sender, PacketType::Reject,
                               0, packet.sequence);
                }
                continue;
            }
            if (impl_->peers.size() >= impl_->maxPeers) {
                sendPacket(impl_->socket, datagram->sender, PacketType::Reject, 0,
                           packet.sequence);
                continue;
            }

            std::uint64_t session = randomNonzero();
            while (std::any_of(impl_->peers.begin(), impl_->peers.end(),
                               [session](const Impl::Peer& item) {
                                   return item.session == session;
                               }))
                session = randomNonzero();

            std::uint32_t peerId = impl_->nextPeerId++;
            if (peerId == 0)
                peerId = impl_->nextPeerId++;
            impl_->peers.push_back(
                Impl::Peer{peerId, session, packet.sequence, datagram->sender, {},
                           now, now});
            impl_->welcome(impl_->peers.back());
            events.push_back(makeEvent(EventType::Connected, peerId));
            continue;
        }

        if (peer == impl_->peers.end() || packet.session != peer->session)
            continue;
        peer->lastSeen = now;

        if (packet.type == PacketType::Disconnect) {
            events.push_back(makeEvent(EventType::Disconnected, peer->id));
            impl_->peers.erase(peer);
            continue;
        }
        if (packet.type == PacketType::KeepAlive)
            continue;

        const auto peerId = peer->id;
        peer->transport.receive(
            impl_->socket, peer->endpoint, peer->session, packet,
            [&](Delivery delivery, const std::vector<std::uint8_t>& message) {
                events.push_back(makeEvent(EventType::Message, peerId, delivery,
                                           message));
            });
    }

    for (auto peer = impl_->peers.begin(); peer != impl_->peers.end();) {
        if (now - peer->lastSeen >= connection_timeout) {
            events.push_back(makeEvent(EventType::Disconnected, peer->id));
            peer = impl_->peers.erase(peer);
            continue;
        }
        if (now - peer->lastKeepAlive >= keepalive_interval) {
            sendPacket(impl_->socket, peer->endpoint, PacketType::KeepAlive,
                       peer->session, 0);
            peer->lastKeepAlive = now;
        }
        peer->transport.update(impl_->socket, peer->endpoint, now);
        ++peer;
    }
    return events;
}

bool Server::send(std::uint32_t peerId, Delivery delivery,
                  const std::vector<std::uint8_t>& message)
{
    auto peer = std::find_if(impl_->peers.begin(), impl_->peers.end(),
                             [peerId](const Impl::Peer& candidate) {
                                 return candidate.id == peerId;
                             });
    if (peer == impl_->peers.end())
        return false;
    return peer->transport.send(impl_->socket, peer->endpoint, peer->session,
                                delivery, message, Clock::now());
}

bool Server::sendReliable(std::uint32_t peerId, const PacketWriter& message)
{
    return send(peerId, Delivery::ReliableOrdered, message.data());
}

bool Server::sendUnreliable(std::uint32_t peerId, const PacketWriter& message)
{
    return send(peerId, Delivery::UnreliableOrdered, message.data());
}

void Server::disconnect(std::uint32_t peerId)
{
    auto peer = std::find_if(impl_->peers.begin(), impl_->peers.end(),
                             [peerId](const Impl::Peer& candidate) {
                                 return candidate.id == peerId;
                             });
    if (peer == impl_->peers.end())
        return;
    sendPacket(impl_->socket, peer->endpoint, PacketType::Disconnect,
               peer->session, 0);
    impl_->peers.erase(peer);
}

struct Client::Impl {
    explicit Impl(std::string protocolName) : protocol(std::move(protocolName))
    {
        if (protocol.empty() || protocol.size() > 64)
            throw std::invalid_argument("Protocol name must contain 1 to 64 bytes");
    }

    void sendHello()
    {
        PacketWriter payload;
        payload.writeString(protocol);
        sendPacket(socket, *server, PacketType::Hello, 0, nonce, payload.data());
        lastHello = Clock::now();
    }

    void resetConnection()
    {
        session = 0;
        id = 0;
        transport = Transport{};
    }

    UdpSocket socket;
    std::string protocol;
    std::optional<Endpoint> server;
    std::uint32_t nonce = 0;
    std::uint64_t session = 0;
    std::uint32_t id = 0;
    Transport transport;
    Clock::time_point connectStarted{};
    Clock::time_point lastHello{};
    Clock::time_point lastSeen{};
    Clock::time_point lastKeepAlive{};
};

Client::Client(std::string protocol)
    : impl_(std::make_unique<Impl>(std::move(protocol)))
{
}

Client::~Client() = default;
Client::Client(Client&&) noexcept = default;
Client& Client::operator=(Client&&) noexcept = default;

void Client::connect(const Endpoint& server)
{
    if (impl_->server)
        throw std::logic_error("Client is already connecting or connected");
    impl_->server = server;
    impl_->nonce = randomNonce();
    impl_->resetConnection();
    impl_->connectStarted = Clock::now();
    impl_->sendHello();
}

std::vector<Event> Client::poll()
{
    std::vector<Event> events;
    const auto now = Clock::now();
    if (!impl_->server)
        return events;

    while (auto datagram = impl_->socket.receive()) {
        if (!(datagram->sender == *impl_->server))
            continue;
        WirePacket packet{};
        if (!decode(datagram->payload, packet))
            continue;

        if (packet.type == PacketType::Reject && packet.session == 0 &&
            packet.sequence == impl_->nonce) {
            events.push_back(makeEvent(EventType::Disconnected, 0));
            impl_->resetConnection();
            impl_->server.reset();
            return events;
        }
        if (packet.type == PacketType::Welcome && packet.sequence == impl_->nonce) {
            if (packet.session == 0 ||
                (impl_->session != 0 && packet.session != impl_->session))
                continue;
            PacketReader payload(packet.payload);
            if (!payload.readU32(impl_->id) || payload.remaining() != 0)
                continue;
            if (impl_->session == 0) {
                impl_->session = packet.session;
                impl_->lastSeen = now;
                impl_->lastKeepAlive = now;
                events.push_back(makeEvent(EventType::Connected, impl_->id));
            }
            continue;
        }

        if (impl_->session == 0 || packet.session != impl_->session)
            continue;
        impl_->lastSeen = now;
        if (packet.type == PacketType::Disconnect || packet.type == PacketType::Reject) {
            events.push_back(makeEvent(EventType::Disconnected, impl_->id));
            impl_->resetConnection();
            impl_->server.reset();
            return events;
        }
        if (packet.type == PacketType::KeepAlive)
            continue;

        const auto id = impl_->id;
        impl_->transport.receive(
            impl_->socket, *impl_->server, impl_->session, packet,
            [&](Delivery delivery, const std::vector<std::uint8_t>& message) {
                events.push_back(makeEvent(EventType::Message, id, delivery,
                                           message));
            });
    }

    if (!impl_->server)
        return events;

    if (impl_->session == 0) {
        if (now - impl_->connectStarted >= connection_timeout) {
            events.push_back(makeEvent(EventType::Disconnected, 0));
            impl_->server.reset();
        } else if (now - impl_->lastHello >= handshake_interval) {
            impl_->sendHello();
        }
    } else if (now - impl_->lastSeen >= connection_timeout) {
        events.push_back(makeEvent(EventType::Disconnected, impl_->id));
        impl_->resetConnection();
        impl_->server.reset();
    } else {
        if (now - impl_->lastKeepAlive >= keepalive_interval) {
            sendPacket(impl_->socket, *impl_->server, PacketType::KeepAlive,
                       impl_->session, 0);
            impl_->lastKeepAlive = now;
        }
        impl_->transport.update(impl_->socket, *impl_->server, now);
    }
    return events;
}

bool Client::connected() const noexcept { return impl_->session != 0; }
std::uint32_t Client::peerId() const noexcept { return impl_->id; }

bool Client::send(Delivery delivery, const std::vector<std::uint8_t>& message)
{
    if (!connected())
        return false;
    return impl_->transport.send(impl_->socket, *impl_->server, impl_->session,
                                 delivery, message, Clock::now());
}

bool Client::sendReliable(const PacketWriter& message)
{
    return send(Delivery::ReliableOrdered, message.data());
}

bool Client::sendUnreliable(const PacketWriter& message)
{
    return send(Delivery::UnreliableOrdered, message.data());
}

void Client::disconnect()
{
    if (!connected())
        return;
    sendPacket(impl_->socket, *impl_->server, PacketType::Disconnect,
               impl_->session, 0);
    impl_->resetConnection();
    impl_->server.reset();
}

} // namespace nbnetv2
