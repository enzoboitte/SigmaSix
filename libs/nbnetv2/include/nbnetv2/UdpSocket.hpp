#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace nbnetv2 {

struct Endpoint {
    std::array<std::uint8_t, 4> address{};
    std::uint16_t port = 0;

    static Endpoint fromIPv4(const std::string& address, std::uint16_t port);
    std::string toString() const;

    friend bool operator==(const Endpoint& lhs, const Endpoint& rhs) noexcept
    {
        return lhs.address == rhs.address && lhs.port == rhs.port;
    }
};

struct Datagram {
    Endpoint sender;
    std::vector<std::uint8_t> payload;
};

class UdpSocket {
public:
    UdpSocket();
    ~UdpSocket();

    UdpSocket(const UdpSocket&) = delete;
    UdpSocket& operator=(const UdpSocket&) = delete;
    UdpSocket(UdpSocket&& other) noexcept;
    UdpSocket& operator=(UdpSocket&& other) noexcept;

    void bind(const Endpoint& endpoint);
    std::uint16_t localPort() const;
    std::size_t sendTo(const Endpoint& destination, const std::uint8_t* data,
                       std::size_t size) const;
    std::size_t sendTo(const Endpoint& destination,
                       const std::vector<std::uint8_t>& data) const
    {
        return sendTo(destination, data.data(), data.size());
    }
    std::optional<Datagram> receive();

private:
    using NativeSocket = std::intptr_t;
    static constexpr NativeSocket invalid_socket = static_cast<NativeSocket>(-1);

    void close() noexcept;
    NativeSocket socket_ = invalid_socket;
};

} // namespace nbnetv2
