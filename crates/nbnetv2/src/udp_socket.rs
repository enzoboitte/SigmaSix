//! Non-blocking IPv4 UDP socket (port of `UdpSocket.hpp` / `UdpSocket.cpp`).

use std::fmt;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket as StdUdpSocket};

use crate::packet::MAX_DATAGRAM_SIZE;

/// IPv4 address + port.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Endpoint
{
    pub address: [u8; 4],
    pub port:    u16,
}

impl Endpoint
{
    pub fn new(address: [u8; 4], port: u16) -> Self
    {
        Self { address, port }
    }

    /// Parses a dotted IPv4 address (e.g. `"127.0.0.1"`).
    pub fn from_ipv4(address: &str, port: u16) -> io::Result<Self>
    {
        let ip: Ipv4Addr = address.parse().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid IPv4 address: {address}"),
            )
        })?;
        Ok(Self
        {
            address: ip.octets(),
            port,
        })
    }

    fn to_socket_addr(self) -> SocketAddr
    {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::from(self.address), self.port))
    }

    fn from_socket_addr(addr: SocketAddr) -> Self
    {
        match addr
        {
            SocketAddr::V4(v4) => Self
            {
                address: v4.ip().octets(),
                port:    v4.port(),
            },
            SocketAddr::V6(v6) => Self
            {
                address: v6
                    .ip()
                    .to_ipv4_mapped()
                    .map(|ip| ip.octets())
                    .unwrap_or_default(),
                port:    v6.port(),
            },
        }
    }
}

impl fmt::Display for Endpoint
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        write!(f, "{}:{}", Ipv4Addr::from(self.address), self.port)
    }
}

/// A received datagram.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Datagram
{
    pub sender:  Endpoint,
    pub payload: Vec<u8>,
}

/// Non-blocking UDP socket. Like the C++ version, it can be used before
/// `bind`: the first send implicitly binds to an ephemeral port.
#[derive(Debug, Default)]
pub struct UdpSocket
{
    socket: Option<StdUdpSocket>,
}

impl UdpSocket
{
    pub fn new() -> Self
    {
        Self { socket: None }
    }

    fn open(endpoint: Endpoint) -> io::Result<StdUdpSocket>
    {
        let socket = StdUdpSocket::bind(endpoint.to_socket_addr())?;
        socket.set_nonblocking(true)?;
        Ok(socket)
    }

    fn ensure_open(&mut self) -> io::Result<&StdUdpSocket>
    {
        if self.socket.is_none()
        {
            self.socket = Some(Self::open(Endpoint::default())?);
        }
        Ok(self.socket.as_ref().expect("socket opened"))
    }

    pub fn bind(&mut self, endpoint: Endpoint) -> io::Result<()>
    {
        if self.socket.is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "bind: socket is already bound",
            ));
        }
        self.socket = Some(Self::open(endpoint)?);
        Ok(())
    }

    /// Local port, or 0 if the socket is not bound yet.
    pub fn local_port(&self) -> io::Result<u16>
    {
        match &self.socket
        {
            Some(socket) => Ok(socket.local_addr()?.port()),
            None => Ok(0),
        }
    }

    pub fn send_to(&mut self, destination: Endpoint, data: &[u8]) -> io::Result<usize>
    {
        if data.len() > MAX_DATAGRAM_SIZE
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "UDP payload exceeds the configured datagram limit",
            ));
        }
        self.ensure_open()?
            .send_to(data, destination.to_socket_addr())
    }

    /// Returns `Ok(None)` when no datagram is pending or when the datagram
    /// exceeds `MAX_DATAGRAM_SIZE` (it is dropped).
    pub fn receive(&mut self) -> io::Result<Option<Datagram>>
    {
        let Some(socket) = &self.socket
        else
        {
            return Ok(None);
        };
        let mut buffer = [0u8; MAX_DATAGRAM_SIZE + 1];
        let (received, sender) = match socket.recv_from(&mut buffer)
        {
            Ok(result) => result,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(10040) => return Ok(None), // WSAEMSGSIZE
            Err(e) => return Err(e),
        };
        if received > MAX_DATAGRAM_SIZE
        {
            return Ok(None);
        }
        Ok(Some(Datagram
        {
            sender:  Endpoint::from_socket_addr(sender),
            payload: buffer[..received].to_vec(),
        }))
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn endpoint_parse_and_display()
    {
        let e = Endpoint::from_ipv4("127.0.0.1", 4242).unwrap();
        assert_eq!(e.address, [127, 0, 0, 1]);
        assert_eq!(e.to_string(), "127.0.0.1:4242");
        assert!(Endpoint::from_ipv4("nope", 1).is_err());
    }

    #[test]
    fn loopback_roundtrip_and_limits()
    {
        let mut server = UdpSocket::new();
        server
            .bind(Endpoint::from_ipv4("127.0.0.1", 0).unwrap())
            .unwrap();
        let port = server.local_port().unwrap();
        assert_ne!(port, 0);
        assert!(server.receive().unwrap().is_none());

        let mut client = UdpSocket::new();
        let target = Endpoint::new([127, 0, 0, 1], port);
        assert_eq!(client.send_to(target, b"hello").unwrap(), 5);
        assert!(client.send_to(target, &[0; MAX_DATAGRAM_SIZE + 1]).is_err());

        let mut got = None;
        for _ in 0..200
        {
            if let Some(d) = server.receive().unwrap()
            {
                got = Some(d);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let d = got.expect("datagram received");
        assert_eq!(d.payload, b"hello");
        assert_eq!(d.sender.port, client.local_port().unwrap());
    }
}
