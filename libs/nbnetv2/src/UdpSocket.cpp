#include "nbnetv2/UdpSocket.hpp"

#include "nbnetv2/Packet.hpp"

#include <cerrno>
#include <cstring>
#include <stdexcept>
#include <system_error>
#include <utility>

#if defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

namespace nbnetv2 {
namespace {

#if defined(_WIN32)
using SocketHandle = SOCKET;
constexpr SocketHandle invalid_platform_socket = INVALID_SOCKET;
constexpr int socket_error = SOCKET_ERROR;

class SocketRuntime {
public:
    SocketRuntime()
    {
        WSADATA data{};
        const int result = WSAStartup(MAKEWORD(2, 2), &data);
        if (result != 0)
            throw std::system_error(result, std::system_category(), "WSAStartup");
    }
    ~SocketRuntime() { WSACleanup(); }
};

void ensureSocketRuntime()
{
    static SocketRuntime runtime;
    (void)runtime;
}

void throwSocketError(const char* operation)
{
    throw std::system_error(WSAGetLastError(), std::system_category(), operation);
}

void closeSocket(SocketHandle socket) noexcept { closesocket(socket); }
#else
using SocketHandle = int;
constexpr SocketHandle invalid_platform_socket = -1;
constexpr int socket_error = -1;

void ensureSocketRuntime() {}

void throwSocketError(const char* operation)
{
    throw std::system_error(errno, std::generic_category(), operation);
}

void closeSocket(SocketHandle socket) noexcept { ::close(socket); }
#endif

sockaddr_in toSockaddr(const Endpoint& endpoint)
{
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_port = htons(endpoint.port);
    std::memcpy(&address.sin_addr.s_addr, endpoint.address.data(), endpoint.address.size());
    return address;
}

Endpoint fromSockaddr(const sockaddr_in& address)
{
    Endpoint endpoint;
    std::memcpy(endpoint.address.data(), &address.sin_addr.s_addr, endpoint.address.size());
    endpoint.port = ntohs(address.sin_port);
    return endpoint;
}

} // namespace

Endpoint Endpoint::fromIPv4(const std::string& address, std::uint16_t port)
{
    Endpoint endpoint;
    endpoint.port = port;
    if (inet_pton(AF_INET, address.c_str(), endpoint.address.data()) != 1)
        throw std::invalid_argument("Invalid IPv4 address: " + address);
    return endpoint;
}

std::string Endpoint::toString() const
{
    char buffer[INET_ADDRSTRLEN]{};
    in_addr value{};
    std::memcpy(&value.s_addr, address.data(), address.size());
    if (inet_ntop(AF_INET, &value, buffer, sizeof(buffer)) == nullptr)
        throwSocketError("inet_ntop");
    return std::string(buffer) + ":" + std::to_string(port);
}

UdpSocket::UdpSocket()
{
    ensureSocketRuntime();
    const SocketHandle handle = ::socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if (handle == invalid_platform_socket)
        throwSocketError("socket");
    socket_ = static_cast<NativeSocket>(handle);

#if defined(_WIN32)
    u_long nonblocking = 1;
    if (ioctlsocket(handle, FIONBIO, &nonblocking) == SOCKET_ERROR) {
        close();
        throwSocketError("ioctlsocket");
    }
#else
    const int flags = fcntl(handle, F_GETFL, 0);
    if (flags == -1 || fcntl(handle, F_SETFL, flags | O_NONBLOCK) == -1) {
        close();
        throwSocketError("fcntl");
    }
#endif
}

UdpSocket::~UdpSocket() { close(); }

UdpSocket::UdpSocket(UdpSocket&& other) noexcept
    : socket_(std::exchange(other.socket_, invalid_socket))
{
}

UdpSocket& UdpSocket::operator=(UdpSocket&& other) noexcept
{
    if (this != &other) {
        close();
        socket_ = std::exchange(other.socket_, invalid_socket);
    }
    return *this;
}

void UdpSocket::bind(const Endpoint& endpoint)
{
    const sockaddr_in address = toSockaddr(endpoint);
    if (::bind(static_cast<SocketHandle>(socket_),
               reinterpret_cast<const sockaddr*>(&address), sizeof(address)) ==
        socket_error)
        throwSocketError("bind");
}

std::uint16_t UdpSocket::localPort() const
{
    sockaddr_in address{};
#if defined(_WIN32)
    int length = sizeof(address);
#else
    socklen_t length = sizeof(address);
#endif
    if (getsockname(static_cast<SocketHandle>(socket_),
                    reinterpret_cast<sockaddr*>(&address), &length) == socket_error)
        throwSocketError("getsockname");
    return ntohs(address.sin_port);
}

std::size_t UdpSocket::sendTo(const Endpoint& destination, const std::uint8_t* data,
                              std::size_t size) const
{
    if (size > max_datagram_size || (size != 0 && data == nullptr))
        throw std::invalid_argument("UDP payload exceeds the configured datagram limit");

    const sockaddr_in address = toSockaddr(destination);
#if defined(_WIN32)
    const int sent = ::sendto(static_cast<SocketHandle>(socket_),
                              reinterpret_cast<const char*>(data),
                              static_cast<int>(size), 0,
                              reinterpret_cast<const sockaddr*>(&address),
                              sizeof(address));
#else
    const ssize_t sent = ::sendto(static_cast<SocketHandle>(socket_), data, size, 0,
                                  reinterpret_cast<const sockaddr*>(&address),
                                  sizeof(address));
#endif
    if (sent == socket_error)
        throwSocketError("sendto");
    return static_cast<std::size_t>(sent);
}

std::optional<Datagram> UdpSocket::receive()
{
    std::uint8_t buffer[max_datagram_size + 1]{};
    sockaddr_in sender{};
#if defined(_WIN32)
    int sender_length = sizeof(sender);
    const int received = ::recvfrom(static_cast<SocketHandle>(socket_),
                                    reinterpret_cast<char*>(buffer),
                                    static_cast<int>(sizeof(buffer)), 0,
                                    reinterpret_cast<sockaddr*>(&sender),
                                    &sender_length);
    if (received == SOCKET_ERROR) {
        const int error = WSAGetLastError();
        if (error == WSAEWOULDBLOCK)
            return std::nullopt;
        if (error == WSAEMSGSIZE)
            return std::nullopt;
        throw std::system_error(error, std::system_category(), "recvfrom");
    }
#else
    socklen_t sender_length = sizeof(sender);
    const ssize_t received = ::recvfrom(static_cast<SocketHandle>(socket_), buffer,
                                        sizeof(buffer), 0,
                                        reinterpret_cast<sockaddr*>(&sender),
                                        &sender_length);
    if (received == -1) {
        if (errno == EAGAIN || errno == EWOULDBLOCK)
            return std::nullopt;
        throwSocketError("recvfrom");
    }
#endif
    if (static_cast<std::size_t>(received) > max_datagram_size)
        return std::nullopt;

    Datagram datagram;
    datagram.sender = fromSockaddr(sender);
    datagram.payload.assign(buffer, buffer + received);
    return datagram;
}

void UdpSocket::close() noexcept
{
    if (socket_ == invalid_socket)
        return;
    closeSocket(static_cast<SocketHandle>(socket_));
    socket_ = invalid_socket;
}

} // namespace nbnetv2
