#pragma once

#include "nbnetv2/Packet.hpp"
#include "nbnetv2/UdpSocket.hpp"

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace nbnetv2 {

inline constexpr std::size_t max_message_size = max_datagram_size - 16;

enum class Delivery : std::uint8_t {
    ReliableOrdered = 1,
    UnreliableOrdered = 2
};

enum class EventType {
    Connected,
    Disconnected,
    Message
};

struct Event {
    EventType type;
    std::uint32_t peerId = 0;
    Delivery delivery = Delivery::ReliableOrdered;
    std::vector<std::uint8_t> data;
};

class Server {
public:
    Server(std::uint16_t port, std::string protocol, std::size_t maxPeers = 16);
    ~Server();

    Server(const Server&) = delete;
    Server& operator=(const Server&) = delete;
    Server(Server&&) noexcept;
    Server& operator=(Server&&) noexcept;

    std::uint16_t localPort() const;
    std::vector<Event> poll();
    bool send(std::uint32_t peerId, Delivery delivery,
              const std::vector<std::uint8_t>& message);
    bool sendReliable(std::uint32_t peerId, const PacketWriter& message);
    bool sendUnreliable(std::uint32_t peerId, const PacketWriter& message);
    void disconnect(std::uint32_t peerId);

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

class Client {
public:
    explicit Client(std::string protocol);
    ~Client();

    Client(const Client&) = delete;
    Client& operator=(const Client&) = delete;
    Client(Client&&) noexcept;
    Client& operator=(Client&&) noexcept;

    void connect(const Endpoint& server);
    std::vector<Event> poll();
    bool connected() const noexcept;
    std::uint32_t peerId() const noexcept;
    bool send(Delivery delivery, const std::vector<std::uint8_t>& message);
    bool sendReliable(const PacketWriter& message);
    bool sendUnreliable(const PacketWriter& message);
    void disconnect();

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace nbnetv2
