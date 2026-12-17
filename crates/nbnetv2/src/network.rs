//! Connection-oriented client/server layer over UDP (port of `Network.hpp` /
//! `Network.cpp`).
//!
//! Wire header (16 bytes, little-endian): magic `u16`, version `u8`, packet
//! type `u8`, session `u64`, sequence `u32`, followed by the payload.
//!
//! Handshake: `Hello` (protocol, client key) -> `Challenge` (cookie) -> `Hello` (protocol,
//! client key, cookie) -> `Welcome` (peer id, server key). The cookie stops spoofed
//! addresses from taking player slots. After it, every payload is encrypted (see `crypto`).
//!
//! Errors raised as exceptions in C++ (invalid arguments, socket failures)
//! are returned as `io::Error`.

use std::collections::hash_map::RandomState;
use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use x25519_dalek::EphemeralSecret;

use crate::crypto::{self, Cipher, Key, KEY_SIZE};
use crate::packet::{PacketReader, PacketWriter, MAX_DATAGRAM_SIZE};
use crate::udp_socket::{Endpoint, UdpSocket};

/// Largest message payload accepted by [`Server::send`] / [`Client::send`].
pub const MAX_MESSAGE_SIZE: usize = MAX_DATAGRAM_SIZE - WIRE_HEADER_SIZE - crypto::OVERHEAD;

const WIRE_MAGIC: u16               = 0x4E32;
const WIRE_VERSION: u8              = 2;
const WIRE_HEADER_SIZE: usize       = 16;
const MAX_PENDING_RELIABLE: usize   = 256;
const RELIABLE_RECEIVE_WINDOW: u32  = 256;
const RETRANSMIT_INTERVAL: Duration = Duration::from_millis(100);
const KEEPALIVE_INTERVAL: Duration  = Duration::from_secs(1);
const CONNECTION_TIMEOUT: Duration  = Duration::from_secs(10);
const HANDSHAKE_INTERVAL: Duration  = Duration::from_millis(250);
/// A cookie is valid for its period and the next one.
const COOKIE_PERIOD_SECS: u64       = 10;
/// Datagrams read per poll; a flood waits in the socket buffer instead of freezing the frame.
const MAX_DATAGRAMS_PER_POLL: usize = 1024;
/// Packets per second accepted from one connected peer (also the burst size). A client
/// sends about 4 per frame at 60 FPS, retransmissions included.
const PEER_PACKET_RATE: f32         = 600.0;
/// Connections from one IP address. Not 1: players behind the same box (home, LAN)
/// share an address.
const MAX_PEERS_PER_ADDRESS: usize  = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Delivery
{
    ReliableOrdered = 1,
    UnreliableOrdered = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventType
{
    Connected,
    Disconnected,
    Message,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event
{
    pub event_type: EventType,
    pub peer_id:    u32,
    pub delivery:   Delivery,
    pub data:       Vec<u8>,
}

impl Event
{
    fn new(event_type: EventType, peer_id: u32) -> Self
    {
        Self
        {
            event_type,
            peer_id,
            delivery: Delivery::ReliableOrdered,
            data: Vec::new(),
        }
    }

    fn message(peer_id: u32, delivery: Delivery, data: Vec<u8>) -> Self
    {
        Self
        {
            event_type: EventType::Message,
            peer_id,
            delivery,
            data,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum PacketType
{
    Hello = 1,
    Welcome,
    Reject,
    Reliable,
    Unreliable,
    Acknowledge,
    KeepAlive,
    Disconnect,
    /// Server status request, answered without connecting (server list).
    Ping,
    Pong,
    /// Server -> client: cookie to send back in the next `Hello`.
    Challenge,
}

impl PacketType
{
    fn from_u8(value: u8) -> Option<Self>
    {
        Some(match value
        {
            1 => Self::Hello,
            2 => Self::Welcome,
            3 => Self::Reject,
            4 => Self::Reliable,
            5 => Self::Unreliable,
            6 => Self::Acknowledge,
            7 => Self::KeepAlive,
            8 => Self::Disconnect,
            9 => Self::Ping,
            10 => Self::Pong,
            11 => Self::Challenge,
            _ => return None,
        })
    }
}

struct WirePacket
{
    packet_type: PacketType,
    session:     u64,
    sequence:    u32,
    payload:     Vec<u8>,
}

fn encode(packet_type: PacketType, session: u64, sequence: u32, payload: &[u8]) -> Option<Vec<u8>>
{
    let mut writer = PacketWriter::new();
    let ok         = writer.write_u16(WIRE_MAGIC)
        && writer.write_u8(WIRE_VERSION)
        && writer.write_u8(packet_type as u8)
        && writer.write_u64(session)
        && writer.write_u32(sequence)
        && writer.write_bytes(payload);
    ok.then(|| writer.into_bytes())
}

fn decode(input: &[u8]) -> Option<WirePacket>
{
    if input.len() < WIRE_HEADER_SIZE || input.len() > MAX_DATAGRAM_SIZE
    { return None; }
    let mut reader  = PacketReader::new(input);
    let magic       = reader.read_u16()?;
    let version     = reader.read_u8()?;
    let packet_type = reader.read_u8()?;
    let session     = reader.read_u64()?;
    let sequence    = reader.read_u32()?;
    if magic != WIRE_MAGIC || version != WIRE_VERSION
    { return None; }
    let packet_type = PacketType::from_u8(packet_type)?;
    let mut payload = vec![0u8; reader.remaining()];
    if !reader.read_bytes(&mut payload)
    { return None; }
    Some(WirePacket
    {
        packet_type,
        session,
        sequence,
        payload,
    })
}

fn is_newer(lhs: u32, rhs: u32) -> bool
{
    let distance = lhs.wrapping_sub(rhs);
    distance != 0 && distance < 0x8000_0000
}

fn random_u64() -> u64
{
    let mut hasher = RandomState::new().build_hasher();
    let nanos      = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.write_u128(nanos);
    hasher.finish()
}

fn random_nonzero() -> u64
{
    loop
    {
        let value = random_u64();
        if value != 0
        { return value; }
    }
}

fn random_nonce() -> u32
{
    loop
    {
        let value = random_u64() as u32;
        if value != 0
        { return value; }
    }
}

fn send_packet(
    socket: &mut UdpSocket,
    target: Endpoint,
    packet_type: PacketType,
    session: u64,
    sequence: u32,
    payload: &[u8],
) -> io::Result<()>
{
    let bytes = encode(packet_type, session, sequence, payload).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "nbnetv2 packet exceeds the UDP datagram limit",
        )
    })?;
    socket.send_to(target, &bytes)?;
    Ok(())
}

fn validate_protocol(protocol: &str) -> io::Result<()>
{
    if protocol.is_empty() || protocol.len() > 64
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Protocol name must contain 1 to 64 bytes",
        ));
    }
    Ok(())
}

struct PendingPacket
{
    bytes:     Vec<u8>,
    last_sent: Instant,
}

#[derive(Default)]
struct ReliableChannel
{
    next_outgoing:     u32,
    expected_incoming: u32,
    pending:           BTreeMap<u32, PendingPacket>,
    reordered:         BTreeMap<u32, Vec<u8>>,
}

#[derive(Default)]
struct Transport
{
    /// Set at the handshake; nothing is sent or accepted without it.
    cipher:          Option<Cipher>,
    reliable:        ReliableChannel,
    next_unreliable: u32,
    last_unreliable: u32,
    has_unreliable:  bool,
}

impl Transport
{
    fn with_cipher(cipher: Cipher) -> Self
    {
        Self
        {
            cipher: Some(cipher),
            ..Self::default()
        }
    }

    /// Clear header + encrypted payload. The header is authenticated with the payload.
    fn seal(&mut self, packet_type: PacketType, session: u64, sequence: u32, payload: &[u8]) -> Option<Vec<u8>>
    {
        let mut bytes = encode(packet_type, session, sequence, &[])?;
        let sealed    = self.cipher.as_mut()?.seal(&bytes, payload)?;
        if bytes.len() + sealed.len() > MAX_DATAGRAM_SIZE
        { return None; }
        bytes.extend(sealed);
        Some(bytes)
    }

    /// Sends an empty encrypted packet (ack, keep-alive, disconnect).
    fn send_control(
        &mut self,
        socket: &mut UdpSocket,
        target: Endpoint,
        packet_type: PacketType,
        session: u64,
        sequence: u32,
    ) -> io::Result<()>
    {
        let bytes = self
            .seal(packet_type, session, sequence, &[])
            .ok_or_else(|| io::Error::other("nbnetv2: no session key"))?;
        socket.send_to(target, &bytes)?;
        Ok(())
    }

    /// Replaces the payload with its decrypted content; `false` for a forged or altered packet.
    fn open(&self, datagram: &[u8], packet: &mut WirePacket) -> bool
    {
        let plain = self
            .cipher
            .as_ref()
            .and_then(|c| c.open(&datagram[..WIRE_HEADER_SIZE], &packet.payload));
        match plain
        {
            Some(plain) =>
            {
                packet.payload = plain;
                true
            }
            None => false,
        }
    }

    fn send(
        &mut self,
        socket: &mut UdpSocket,
        target: Endpoint,
        session: u64,
        delivery: Delivery,
        message: &[u8],
        now: Instant,
    ) -> io::Result<bool>
    {
        if message.len() > MAX_MESSAGE_SIZE
        { return Ok(false); }
        let use_reliable = delivery == Delivery::ReliableOrdered;
        if use_reliable && self.reliable.pending.len() >= MAX_PENDING_RELIABLE
        { return Ok(false); }
        let (sequence, packet_type) = if use_reliable
        { (self.reliable.next_outgoing, PacketType::Reliable) }
        else
        { (self.next_unreliable, PacketType::Unreliable) };
        let Some(bytes) = self.seal(packet_type, session, sequence, message)
        else
        { return Ok(false); };
        socket.send_to(target, &bytes)?;

        if use_reliable
        {
            self.reliable.pending.insert(
                sequence,
                PendingPacket
                {
                    bytes,
                    last_sent: now,
                },
            );
            self.reliable.next_outgoing = self.reliable.next_outgoing.wrapping_add(1);
        }
        else
        { self.next_unreliable = self.next_unreliable.wrapping_add(1); }
        Ok(true)
    }

    /// Returns `Ok(false)` when the packet is not valid for this transport.
    fn receive(
        &mut self,
        socket: &mut UdpSocket,
        target: Endpoint,
        session: u64,
        packet: WirePacket,
        mut emit: impl FnMut(Delivery, Vec<u8>),
    ) -> io::Result<bool>
    {
        match packet.packet_type
        {
            PacketType::Acknowledge =>
            {
                if !packet.payload.is_empty()
                { return Ok(false); }
                self.reliable.pending.remove(&packet.sequence);
                Ok(true)
            }
            PacketType::Reliable =>
            {
                let channel  = &mut self.reliable;
                let distance = packet.sequence.wrapping_sub(channel.expected_incoming);
                if distance < RELIABLE_RECEIVE_WINDOW
                {
                    if packet.sequence != channel.expected_incoming
                    {
                        channel
                            .reordered
                            .entry(packet.sequence)
                            .or_insert(packet.payload);
                    }
                    else
                    {
                        emit(Delivery::ReliableOrdered, packet.payload);
                        channel.expected_incoming = channel.expected_incoming.wrapping_add(1);
                        while let Some(next) = channel.reordered.remove(&channel.expected_incoming)
                        {
                            emit(Delivery::ReliableOrdered, next);
                            channel.expected_incoming = channel.expected_incoming.wrapping_add(1);
                        }
                    }
                }
                else if is_newer(channel.expected_incoming, packet.sequence)
                {
                    // A duplicate already delivered is still acknowledged.
                }
                else
                { return Ok(false); }
                self.send_control(
                    socket,
                    target,
                    PacketType::Acknowledge,
                    session,
                    packet.sequence,
                )?;
                Ok(true)
            }
            PacketType::Unreliable =>
            {
                if !self.has_unreliable || is_newer(packet.sequence, self.last_unreliable)
                {
                    self.has_unreliable  = true;
                    self.last_unreliable = packet.sequence;
                    emit(Delivery::UnreliableOrdered, packet.payload);
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn update(&mut self, socket: &mut UdpSocket, target: Endpoint, now: Instant) -> io::Result<()>
    {
        for pending in self.reliable.pending.values_mut()
        {
            if now.duration_since(pending.last_sent) < RETRANSMIT_INTERVAL
            { continue; }
            socket.send_to(target, &pending.bytes)?;
            pending.last_sent = now;
        }
        Ok(())
    }
}

struct Peer
{
    id:              u32,
    session:         u64,
    nonce:           u32,
    endpoint:        Endpoint,
    /// Server public key of this connection, resent if the `Welcome` is lost.
    public:          Key,
    transport:       Transport,
    last_seen:       Instant,
    last_keep_alive: Instant,
    /// Rate limit: packets still allowed, refilled at `PEER_PACKET_RATE` per second.
    budget:          f32,
    budget_at:       Instant,
}

impl Peer
{
    fn allow_packet(&mut self, now: Instant) -> bool
    {
        let refill     = now.duration_since(self.budget_at).as_secs_f32() * PEER_PACKET_RATE;
        self.budget    = (self.budget + refill).min(PEER_PACKET_RATE);
        self.budget_at = now;
        if self.budget < 1.0
        { return false; }
        self.budget -= 1.0;
        true
    }
}

fn same_bytes(a: &[u8], b: &[u8]) -> bool
{ a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0 }

/// Accepts connections from [`Client`]s speaking the same protocol string.
pub struct Server
{
    socket:       UdpSocket,
    protocol:     String,
    max_peers:    usize,
    next_peer_id: u32,
    peers:        Vec<Peer>,
    /// Signs the connection cookies.
    secret:       Key,
    started:      Instant,
}

impl Server
{
    /// Changes admission capacity without evicting connected peers.
    pub(crate) fn set_capacity(&mut self, limit: usize) -> io::Result<()>
    {
        if limit == 0 || limit < self.peers.len()
        { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid peer capacity")); }
        self.max_peers = limit;
        Ok(())
    }

    /// Binds to `0.0.0.0:port` (every interface; 0 = ephemeral port).
    pub fn new(port: u16, protocol: impl Into<String>, max_peers: usize) -> io::Result<Self>
    { Self::bind(Endpoint::new([0, 0, 0, 0], port), protocol, max_peers) }

    /// Binds to one local address (`0.0.0.0` = every interface).
    pub fn bind(address: Endpoint, protocol: impl Into<String>, max_peers: usize) -> io::Result<Self>
    {
        let protocol = protocol.into();
        validate_protocol(&protocol)?;
        if max_peers == 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Server must allow at least one peer",
            ));
        }
        let mut socket = UdpSocket::new();
        socket.bind(address)?;
        Ok(Self
        {
            socket,
            protocol,
            max_peers,
            next_peer_id: 1,
            peers: Vec::new(),
            secret: crypto::random_key(),
            started: Instant::now(),
        })
    }

    /// Same as `new(port, protocol, 16)` (the C++ default peer limit).
    pub fn with_default_peers(port: u16, protocol: impl Into<String>) -> io::Result<Self>
    { Self::new(port, protocol, 16) }

    pub fn local_port(&self) -> io::Result<u16>
    { self.socket.local_port() }

    fn welcome(socket: &mut UdpSocket, peer: &Peer) -> io::Result<()>
    {
        let mut payload = PacketWriter::new();
        payload.write_u32(peer.id);
        payload.write_bytes(&peer.public);
        send_packet(
            socket,
            peer.endpoint,
            PacketType::Welcome,
            peer.session,
            peer.nonce,
            payload.data(),
        )
    }

    pub fn poll(&mut self) -> io::Result<Vec<Event>>
    {
        let mut events = Vec::new();
        let now        = Instant::now();
        for _ in 0..MAX_DATAGRAMS_PER_POLL
        {
            let Some(datagram) = self.socket.receive()?
            else
            { break; };
            let Some(mut packet) = decode(&datagram.payload)
            else
            { continue; };
            let sender     = datagram.sender;
            let peer_index = self.peers.iter().position(|p| p.endpoint == sender);

            // Status for server lists: no peer is created. Payload: players, max players.
            if packet.packet_type == PacketType::Ping && packet.session == 0
            {
                let mut ping = PacketReader::new(&packet.payload);
                if ping.read_string().as_deref() == Some(self.protocol.as_str())
                {
                    let mut status = PacketWriter::new();
                    status.write_u32(self.peers.len() as u32);
                    status.write_u32(self.max_peers as u32);
                    // A failed reply only means "offline" to the pinger: never fail the poll for it.
                    let _ = send_packet(
                        &mut self.socket,
                        sender,
                        PacketType::Pong,
                        0,
                        packet.sequence,
                        status.data(),
                    );
                }
                continue;
            }

            if packet.packet_type == PacketType::Hello && packet.session == 0
            {
                let mut hello      = PacketReader::new(&packet.payload);
                let mut client_key = [0u8; KEY_SIZE];
                let mut token      = [0u8; KEY_SIZE];
                let Some(protocol) = hello.read_string()
                else
                { continue; };
                if !hello.read_bytes(&mut client_key)
                { continue; }
                let has_token = match hello.remaining()
                {
                    0 => false,
                    KEY_SIZE => hello.read_bytes(&mut token),
                    _ => continue,
                };
                if protocol != self.protocol
                {
                    send_packet(
                        &mut self.socket,
                        sender,
                        PacketType::Reject,
                        0,
                        packet.sequence,
                        &[],
                    )?;
                    continue;
                }
                if let Some(index) = peer_index
                {
                    let peer = &mut self.peers[index];
                    if peer.nonce == packet.sequence
                    {
                        peer.last_seen = now;
                        Self::welcome(&mut self.socket, peer)?;
                    }
                    else
                    {
                        send_packet(
                            &mut self.socket,
                            sender,
                            PacketType::Reject,
                            0,
                            packet.sequence,
                            &[],
                        )?;
                    }
                    continue;
                }

                // Stateless cookie: only a client receiving at `sender` can answer it.
                let epoch   = now.duration_since(self.started).as_secs() / COOKIE_PERIOD_SECS;
                let mut address = sender.address.to_vec();
                address.extend(sender.port.to_le_bytes());
                let cookie  = |epoch| crypto::cookie(&self.secret, &address, packet.sequence, &client_key, epoch);
                let valid   = has_token
                    && (same_bytes(&token, &cookie(epoch))
                        || (epoch > 0 && same_bytes(&token, &cookie(epoch - 1))));
                if !valid
                {
                    send_packet(
                        &mut self.socket,
                        sender,
                        PacketType::Challenge,
                        0,
                        packet.sequence,
                        &cookie(epoch),
                    )?;
                    continue;
                }
                let same_address = self
                    .peers
                    .iter()
                    .filter(|p| p.endpoint.address == sender.address)
                    .count();
                if self.peers.len() >= self.max_peers || same_address >= MAX_PEERS_PER_ADDRESS
                {
                    send_packet(
                        &mut self.socket,
                        sender,
                        PacketType::Reject,
                        0,
                        packet.sequence,
                        &[],
                    )?;
                    continue;
                }

                let mut session = random_nonzero();
                while self.peers.iter().any(|p| p.session == session)
                { session = random_nonzero(); }
                let mut peer_id   = self.next_peer_id;
                self.next_peer_id = self.next_peer_id.wrapping_add(1);
                if peer_id == 0
                {
                    peer_id           = self.next_peer_id;
                    self.next_peer_id = self.next_peer_id.wrapping_add(1);
                }
                let Some((cipher, public)) = Cipher::server(&client_key)
                else
                { continue; };
                let peer = Peer
                {
                    id: peer_id,
                    session,
                    nonce: packet.sequence,
                    endpoint: sender,
                    public,
                    transport: Transport::with_cipher(cipher),
                    last_seen: now,
                    last_keep_alive: now,
                    budget: PEER_PACKET_RATE,
                    budget_at: now,
                };
                Self::welcome(&mut self.socket, &peer)?;
                self.peers.push(peer);
                events.push(Event::new(EventType::Connected, peer_id));
                continue;
            }

            let Some(index) = peer_index
            else
            { continue; };
            let peer = &mut self.peers[index];
            if packet.session != peer.session
                || !peer.allow_packet(now)
                || !peer.transport.open(&datagram.payload, &mut packet)
            { continue; }
            peer.last_seen = now;

            match packet.packet_type
            {
                PacketType::Disconnect =>
                {
                    events.push(Event::new(EventType::Disconnected, self.peers[index].id));
                    self.peers.remove(index);
                    continue;
                }
                PacketType::KeepAlive => continue,
                _ =>
                {}
            }

            let peer    = &mut self.peers[index];
            let peer_id = peer.id;
            peer.transport.receive(
                &mut self.socket,
                peer.endpoint,
                peer.session,
                packet,
                |delivery, data| { events.push(Event::message(peer_id, delivery, data)); },
            )?;
        }

        let mut index = 0;
        while index < self.peers.len()
        {
            let peer = &mut self.peers[index];
            if now.duration_since(peer.last_seen) >= CONNECTION_TIMEOUT
            {
                events.push(Event::new(EventType::Disconnected, peer.id));
                self.peers.remove(index);
                continue;
            }
            if now.duration_since(peer.last_keep_alive) >= KEEPALIVE_INTERVAL
            {
                peer.transport.send_control(
                    &mut self.socket,
                    peer.endpoint,
                    PacketType::KeepAlive,
                    peer.session,
                    0,
                )?;
                peer.last_keep_alive = now;
            }
            peer.transport
                .update(&mut self.socket, peer.endpoint, now)?;
            index += 1;
        }
        Ok(events)
    }

    /// Returns `Ok(false)` for an unknown peer, an oversized message or a full
    /// reliable send queue.
    pub fn send(&mut self, peer_id: u32, delivery: Delivery, message: &[u8]) -> io::Result<bool>
    {
        let Some(peer) = self.peers.iter_mut().find(|p| p.id == peer_id)
        else
        { return Ok(false); };
        peer.transport.send(
            &mut self.socket,
            peer.endpoint,
            peer.session,
            delivery,
            message,
            Instant::now(),
        )
    }

    pub fn send_reliable(&mut self, peer_id: u32, message: &PacketWriter) -> io::Result<bool>
    { self.send(peer_id, Delivery::ReliableOrdered, message.data()) }

    pub fn send_unreliable(&mut self, peer_id: u32, message: &PacketWriter) -> io::Result<bool>
    { self.send(peer_id, Delivery::UnreliableOrdered, message.data()) }

    pub fn disconnect(&mut self, peer_id: u32) -> io::Result<()>
    {
        let Some(index) = self.peers.iter().position(|p| p.id == peer_id)
        else
        { return Ok(()); };
        let mut peer = self.peers.remove(index);
        peer.transport.send_control(
            &mut self.socket,
            peer.endpoint,
            PacketType::Disconnect,
            peer.session,
            0,
        )
    }
}

/// Connects to a [`Server`] speaking the same protocol string.
pub struct Client
{
    socket:          UdpSocket,
    protocol:        String,
    server:          Option<Endpoint>,
    nonce:           u32,
    session:         u64,
    id:              u32,
    /// Key exchange in progress: secret until the `Welcome`, public key, server cookie.
    secret:          Option<EphemeralSecret>,
    public:          Key,
    cookie:          Option<Key>,
    transport:       Transport,
    connect_started: Instant,
    last_hello:      Instant,
    last_seen:       Instant,
    last_keep_alive: Instant,
}

impl Client
{
    pub fn new(protocol: impl Into<String>) -> io::Result<Self>
    {
        let protocol = protocol.into();
        validate_protocol(&protocol)?;
        let now = Instant::now();
        Ok(Self
        {
            socket: UdpSocket::new(),
            protocol,
            server: None,
            nonce: 0,
            session: 0,
            id: 0,
            secret: None,
            public: [0; KEY_SIZE],
            cookie: None,
            transport: Transport::default(),
            connect_started: now,
            last_hello: now,
            last_seen: now,
            last_keep_alive: now,
        })
    }

    fn send_hello(&mut self, server: Endpoint) -> io::Result<()>
    {
        let mut payload = PacketWriter::new();
        payload.write_string(&self.protocol);
        payload.write_bytes(&self.public);
        if let Some(cookie) = &self.cookie
        { payload.write_bytes(cookie); }
        send_packet(
            &mut self.socket,
            server,
            PacketType::Hello,
            0,
            self.nonce,
            payload.data(),
        )?;
        self.last_hello = Instant::now();
        Ok(())
    }

    fn reset_connection(&mut self)
    {
        self.session   = 0;
        self.id        = 0;
        self.transport = Transport::default();
    }

    /// Starts the handshake; fails if already connecting or connected.
    pub fn connect(&mut self, server: Endpoint) -> io::Result<()>
    {
        if self.server.is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Client is already connecting or connected",
            ));
        }
        self.server = Some(server);
        self.nonce  = random_nonce();
        self.reset_connection();
        let (secret, public) = crypto::key_pair();
        self.secret = Some(secret);
        self.public = public;
        self.cookie = None;
        self.connect_started = Instant::now();
        self.send_hello(server)
    }

    pub fn poll(&mut self) -> io::Result<Vec<Event>>
    {
        let mut events   = Vec::new();
        let now          = Instant::now();
        let Some(server) = self.server
        else
        { return Ok(events); };

        for _ in 0..MAX_DATAGRAMS_PER_POLL
        {
            let Some(datagram) = self.socket.receive()?
            else
            { break; };
            if datagram.sender != server
            { continue; }
            let Some(mut packet) = decode(&datagram.payload)
            else
            { continue; };

            if packet.packet_type == PacketType::Challenge
                && packet.session == 0
                && packet.sequence == self.nonce
                && self.session == 0
            {
                let mut cookie = [0u8; KEY_SIZE];
                if packet.payload.len() == KEY_SIZE
                {
                    cookie.copy_from_slice(&packet.payload);
                    self.cookie = Some(cookie);
                    self.send_hello(server)?;
                }
                continue;
            }

            if packet.packet_type == PacketType::Reject
                && packet.session == 0
                && packet.sequence == self.nonce
            {
                events.push(Event::new(EventType::Disconnected, 0));
                self.reset_connection();
                self.server = None;
                return Ok(events);
            }
            if packet.packet_type == PacketType::Welcome && packet.sequence == self.nonce
            {
                if packet.session == 0 || (self.session != 0 && packet.session != self.session)
                { continue; }
                let mut payload    = PacketReader::new(&packet.payload);
                let mut server_key = [0u8; KEY_SIZE];
                let id             = match payload.read_u32()
                {
                    Some(id) if payload.read_bytes(&mut server_key) && payload.remaining() == 0 => id,
                    _ => continue,
                };
                if self.session == 0
                {
                    let Some(cipher) = self
                        .secret
                        .take()
                        .and_then(|secret| Cipher::client(secret, &self.public, &server_key))
                    else
                    { continue; };
                    self.transport       = Transport::with_cipher(cipher);
                    self.id              = id;
                    self.session         = packet.session;
                    self.last_seen       = now;
                    self.last_keep_alive = now;
                    events.push(Event::new(EventType::Connected, self.id));
                }
                continue;
            }

            if self.session == 0
                || packet.session != self.session
                || !self.transport.open(&datagram.payload, &mut packet)
            { continue; }
            self.last_seen = now;
            match packet.packet_type
            {
                PacketType::Disconnect | PacketType::Reject =>
                {
                    events.push(Event::new(EventType::Disconnected, self.id));
                    self.reset_connection();
                    self.server = None;
                    return Ok(events);
                }
                PacketType::KeepAlive => continue,
                _ =>
                {}
            }

            let id      = self.id;
            let session = self.session;
            self.transport.receive(
                &mut self.socket,
                server,
                session,
                packet,
                |delivery, data| { events.push(Event::message(id, delivery, data)); },
            )?;
        }

        if self.session == 0
        {
            if now.duration_since(self.connect_started) >= CONNECTION_TIMEOUT
            {
                events.push(Event::new(EventType::Disconnected, 0));
                self.server = None;
            }
            else if now.duration_since(self.last_hello) >= HANDSHAKE_INTERVAL
            { self.send_hello(server)?; }
        }
        else if now.duration_since(self.last_seen) >= CONNECTION_TIMEOUT
        {
            events.push(Event::new(EventType::Disconnected, self.id));
            self.reset_connection();
            self.server = None;
        }
        else
        {
            if now.duration_since(self.last_keep_alive) >= KEEPALIVE_INTERVAL
            {
                self.transport.send_control(
                    &mut self.socket,
                    server,
                    PacketType::KeepAlive,
                    self.session,
                    0,
                )?;
                self.last_keep_alive = now;
            }
            self.transport.update(&mut self.socket, server, now)?;
        }
        Ok(events)
    }

    pub fn connected(&self) -> bool
    { self.session != 0 }

    pub fn peer_id(&self) -> u32
    { self.id }

    /// Returns `Ok(false)` when not connected, the message is oversized or
    /// the reliable send queue is full.
    pub fn send(&mut self, delivery: Delivery, message: &[u8]) -> io::Result<bool>
    {
        let (true, Some(server)) = (self.connected(), self.server)
        else
        { return Ok(false); };
        let session = self.session;
        self.transport.send(
            &mut self.socket,
            server,
            session,
            delivery,
            message,
            Instant::now(),
        )
    }

    pub fn send_reliable(&mut self, message: &PacketWriter) -> io::Result<bool>
    { self.send(Delivery::ReliableOrdered, message.data()) }

    pub fn send_unreliable(&mut self, message: &PacketWriter) -> io::Result<bool>
    { self.send(Delivery::UnreliableOrdered, message.data()) }

    pub fn disconnect(&mut self) -> io::Result<()>
    {
        let (true, Some(server)) = (self.connected(), self.server)
        else
        { return Ok(()); };
        let session = self.session;
        let bytes   = self.transport.seal(PacketType::Disconnect, session, 0, &[]);
        self.reset_connection();
        self.server = None;
        if let Some(bytes) = bytes
        { self.socket.send_to(server, &bytes)?; }
        Ok(())
    }
}

/// Status of a server, answer to a [`Pinger::ping`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pong
{
    pub server:      Endpoint,
    /// Token given to `ping`, to match the answer (and time it).
    pub token:       u32,
    pub players:     u32,
    pub max_players: u32,
}

/// Asks [`Server`]s for their status without connecting to them (server list).
pub struct Pinger
{
    socket:   UdpSocket,
    protocol: String,
}

impl Pinger
{
    pub fn new(protocol: impl Into<String>) -> io::Result<Self>
    {
        let protocol = protocol.into();
        validate_protocol(&protocol)?;
        Ok(Self
        {
            socket: UdpSocket::new(),
            protocol,
        })
    }

    /// Sends one status request; the answer, if any, comes from [`Self::poll`].
    pub fn ping(&mut self, server: Endpoint, token: u32) -> io::Result<()>
    {
        let mut payload = PacketWriter::new();
        payload.write_string(&self.protocol);
        send_packet(
            &mut self.socket,
            server,
            PacketType::Ping,
            0,
            token,
            payload.data(),
        )
    }

    /// Answers received since the last call. Unreachable servers simply never answer.
    pub fn poll(&mut self) -> Vec<Pong>
    {
        let mut pongs = Vec::new();
        // Errors (e.g. ICMP "port unreachable" on some systems) mean no answer.
        for _ in 0..MAX_DATAGRAMS_PER_POLL
        {
            let Ok(Some(datagram)) = self.socket.receive()
            else
            { break; };
            let Some(packet) = decode(&datagram.payload)
            else
            { continue; };
            if packet.packet_type != PacketType::Pong
            { continue; }
            let mut status = PacketReader::new(&packet.payload);
            if let (Some(players), Some(max_players)) = (status.read_u32(), status.read_u32())
            {
                pongs.push(Pong
                {
                    server: datagram.sender,
                    token: packet.sequence,
                    players,
                    max_players,
                });
            }
        }
        pongs
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use std::thread::sleep;

    #[test]
    fn ping_answers_status_without_connecting()
    {
        let mut server = Server::new(0, "sigma-test", 4).unwrap();
        let port       = server.local_port().unwrap();
        let local      = Endpoint::from_ipv4("127.0.0.1", port).unwrap();
        let mut pinger = Pinger::new("sigma-test").unwrap();
        let mut wrong  = Pinger::new("other-game").unwrap();
        pinger.ping(local, 42).unwrap();
        wrong.ping(local, 7).unwrap();

        let mut pongs = Vec::new();
        for _ in 0..200
        {
            assert!(server.poll().unwrap().is_empty(), "a ping is not a connection");
            pongs.extend(pinger.poll());
            if !pongs.is_empty()
            { break; }
            sleep(Duration::from_millis(5));
        }
        assert_eq!(pongs.len(), 1);
        assert_eq!((pongs[0].token, pongs[0].players, pongs[0].max_players), (42, 0, 4));
        assert_eq!(pongs[0].server.port, port);
        assert!(wrong.poll().is_empty(), "another protocol gets no answer");
        assert!(server.peers.is_empty());
    }

    fn pump(
        server: &mut Server,
        client: &mut Client,
        server_events: &mut Vec<Event>,
        client_events: &mut Vec<Event>,
        until: impl Fn(&[Event], &[Event]) -> bool,
    )
    {
        for _ in 0..400
        {
            server_events.extend(server.poll().unwrap());
            client_events.extend(client.poll().unwrap());
            if until(server_events, client_events)
            { return; }
            sleep(Duration::from_millis(5));
        }
        panic!("timed out: server={server_events:?} client={client_events:?}");
    }

    #[test]
    fn wire_roundtrip_and_validation()
    {
        let bytes = encode(PacketType::Reliable, 42, 7, b"abc").unwrap();
        assert_eq!(bytes.len(), WIRE_HEADER_SIZE + 3);
        let packet = decode(&bytes).unwrap();
        assert_eq!(packet.packet_type, PacketType::Reliable);
        assert_eq!((packet.session, packet.sequence), (42, 7));
        assert_eq!(packet.payload, b"abc");
        let mut bad = bytes.clone();
        bad[3]      = 200; // unknown packet type
        assert!(decode(&bad).is_none());
        assert!(decode(&bytes[..WIRE_HEADER_SIZE - 1]).is_none());
        assert!(is_newer(0, u32::MAX) && !is_newer(5, 5) && !is_newer(u32::MAX, 0));
        assert!(Client::new("").is_err());
        assert!(Server::new(0, "x", 0).is_err());
    }

    #[test]
    fn localhost_connect_and_reliable_exchange()
    {
        let mut server = Server::new(0, "nbnetv2-test", 4).unwrap();
        let port       = server.local_port().unwrap();
        let mut client = Client::new("nbnetv2-test").unwrap();
        client.connect(Endpoint::new([127, 0, 0, 1], port)).unwrap();
        assert!(client.connect(Endpoint::new([127, 0, 0, 1], port)).is_err());

        let (mut se, mut ce) = (Vec::new(), Vec::new());
        pump(&mut server, &mut client, &mut se, &mut ce, |s, c| {
            s.iter().any(|e| e.event_type == EventType::Connected)
                && c.iter().any(|e| e.event_type == EventType::Connected)
        });
        assert!(client.connected());
        let peer_id = se[0].peer_id;
        assert_eq!(client.peer_id(), peer_id);

        let mut msg = PacketWriter::new();
        msg.write_string("ping");
        assert!(client.send_reliable(&msg).unwrap());
        assert!(server
            .send(peer_id, Delivery::ReliableOrdered, b"pong")
            .unwrap());
        assert!(!server.send(999, Delivery::ReliableOrdered, b"x").unwrap());
        assert!(!client
            .send(Delivery::ReliableOrdered, &[0; MAX_MESSAGE_SIZE + 1])
            .unwrap());

        se.clear();
        ce.clear();
        pump(&mut server, &mut client, &mut se, &mut ce, |s, c| {
            s.iter().any(|e| e.event_type == EventType::Message)
                && c.iter().any(|e| e.event_type == EventType::Message)
        });
        let sm = se
            .iter()
            .find(|e| e.event_type == EventType::Message)
            .unwrap();
        assert_eq!(
            (sm.peer_id, sm.delivery),
            (peer_id, Delivery::ReliableOrdered)
        );
        assert_eq!(
            PacketReader::new(&sm.data).read_string().as_deref(),
            Some("ping")
        );
        let cm = ce
            .iter()
            .find(|e| e.event_type == EventType::Message)
            .unwrap();
        assert_eq!(cm.data, b"pong");

        // Acks drain the reliable queues.
        pump(&mut server, &mut client, &mut se, &mut ce, |_, _| true);
        sleep(Duration::from_millis(20));
        server.poll().unwrap();
        client.poll().unwrap();

        client.disconnect().unwrap();
        assert!(!client.connected());
        se.clear();
        ce.clear();
        pump(&mut server, &mut client, &mut se, &mut ce, |s, _| {
            s.iter()
                .any(|e| e.event_type == EventType::Disconnected && e.peer_id == peer_id)
        });
    }

    /// Raw `Hello` as a client would send it, optionally with a cookie.
    fn hello(nonce: u32, key: &Key, cookie: Option<&[u8]>) -> Vec<u8>
    {
        let mut payload = PacketWriter::new();
        payload.write_string("nbnetv2-test");
        payload.write_bytes(key);
        if let Some(cookie) = cookie
        { payload.write_bytes(cookie); }
        encode(PacketType::Hello, 0, nonce, payload.data()).unwrap()
    }

    #[test]
    fn spoofed_or_malformed_hellos_take_no_slot()
    {
        let mut server = Server::new(0, "nbnetv2-test", 1).unwrap();
        let target     = Endpoint::new([127, 0, 0, 1], server.local_port().unwrap());
        let mut raw    = UdpSocket::new();
        raw.bind(Endpoint::new([127, 0, 0, 1], 0)).unwrap();
        let (_, key) = crypto::key_pair();

        // Garbage, truncated and cookie-less or wrong-cookie hellos.
        for bytes in [
            vec![0xff; 40],
            hello(1, &key, None)[..WIRE_HEADER_SIZE + 3].to_vec(),
            hello(1, &key, None),
            hello(2, &key, Some(&[7; KEY_SIZE])),
        ]
        { raw.send_to(target, &bytes).unwrap(); }
        let mut challenges = Vec::new();
        for _ in 0..100
        {
            assert!(server.poll().unwrap().is_empty());
            while let Some(d) = raw.receive().unwrap()
            { challenges.push(decode(&d.payload).unwrap()); }
            if challenges.len() == 2
            { break; }
            sleep(Duration::from_millis(5));
        }
        assert!(server.peers.is_empty(), "no peer without a valid cookie");
        assert!(challenges.iter().all(|c| c.packet_type == PacketType::Challenge));

        // Echoing the cookie from the real address connects.
        let cookie = challenges.iter().find(|c| c.sequence == 1).unwrap().payload.clone();
        raw.send_to(target, &hello(1, &key, Some(&cookie))).unwrap();
        let mut connected = false;
        for _ in 0..100
        {
            connected |= server.poll().unwrap().iter().any(|e| e.event_type == EventType::Connected);
            if connected
            { break; }
            sleep(Duration::from_millis(5));
        }
        assert!(connected && server.peers.len() == 1);
    }

    #[test]
    fn connections_per_address_are_limited()
    {
        let mut server = Server::new(0, "nbnetv2-test", 16).unwrap();
        let port       = server.local_port().unwrap();
        let mut clients: Vec<Client> = (0..MAX_PEERS_PER_ADDRESS + 1)
            .map(|_| Client::new("nbnetv2-test").unwrap())
            .collect();
        for client in &mut clients
        { client.connect(Endpoint::new([127, 0, 0, 1], port)).unwrap(); }
        let mut rejected = 0;
        for _ in 0..200
        {
            server.poll().unwrap();
            for client in &mut clients
            {
                rejected += client
                    .poll()
                    .unwrap()
                    .iter()
                    .filter(|e| e.event_type == EventType::Disconnected)
                    .count();
            }
            if rejected == 1 && clients.iter().filter(|c| c.connected()).count() == MAX_PEERS_PER_ADDRESS
            { break; }
            sleep(Duration::from_millis(5));
        }
        assert_eq!(server.peers.len(), MAX_PEERS_PER_ADDRESS);
        assert_eq!(rejected, 1, "the extra connection from the same address is refused");
    }

    #[test]
    fn peer_packet_rate_is_limited()
    {
        let now      = Instant::now();
        let mut peer = Peer
        {
            id:              1,
            session:         1,
            nonce:           1,
            endpoint:        Endpoint::new([127, 0, 0, 1], 1),
            public:          [0; KEY_SIZE],
            transport:       Transport::default(),
            last_seen:       now,
            last_keep_alive: now,
            budget:          PEER_PACKET_RATE,
            budget_at:       now,
        };
        let allowed = (0..2000).filter(|_| peer.allow_packet(now)).count();
        assert_eq!(allowed, PEER_PACKET_RATE as usize);
        assert!(peer.allow_packet(now + Duration::from_millis(10)), "refills over time");
    }

    #[test]
    fn protocol_mismatch_is_rejected()
    {
        let mut server = Server::new(0, "proto-a", 4).unwrap();
        let port       = server.local_port().unwrap();
        let mut client = Client::new("proto-b").unwrap();
        client.connect(Endpoint::new([127, 0, 0, 1], port)).unwrap();
        let (mut se, mut ce) = (Vec::new(), Vec::new());
        pump(&mut server, &mut client, &mut se, &mut ce, |_, c| { c.iter().any(|e| e.event_type == EventType::Disconnected) });
        assert!(se.is_empty());
        assert!(!client.connected());
    }
}
