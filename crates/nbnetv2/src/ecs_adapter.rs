//! ECS adapter (port of `nbnetv2/EcsAdapter.hpp`), bound to [`sigma_ecs::Registry`].
//!
//! Bridges network events to a registry: player spawn/removal per peer,
//! component snapshot serialization, entity replication and input relaying.
//! Errors that the C++ code threw are returned as [`io::Error`].

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io;
use std::rc::{Rc, Weak};

use sigma_ecs::{Entity, InputQuery, InputValue, Registry};

use crate::network::{Client, Delivery, Event, EventType, Server, MAX_MESSAGE_SIZE};
use crate::packet::{PacketReader, PacketWriter};
use crate::udp_socket::Endpoint;

fn invalid_input(message: &str) -> io::Error
{ io::Error::new(io::ErrorKind::InvalidInput, message.to_string()) }

fn length_error(message: &str) -> io::Error
{ io::Error::new(io::ErrorKind::InvalidData, message.to_string()) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum InputDevice
{
    Keyboard = 1,
    MouseButton,
    GamepadButton,
    Mouse,
    GamepadAxis,
    Touch,
}

impl InputDevice
{
    pub fn from_u8(value: u8) -> Option<Self>
    {
        Some(match value
        {
            1 => Self::Keyboard,
            2 => Self::MouseButton,
            3 => Self::GamepadButton,
            4 => Self::Mouse,
            5 => Self::GamepadAxis,
            6 => Self::Touch,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum InputAction
{
    Pressed = 1,
    Down,
    Released,
    Up,
    Vector2,
    Scalar,
    ScalarEvent,
    PressedRepeat,
}

impl InputAction
{
    pub fn from_u8(value: u8) -> Option<Self>
    {
        Some(match value
        {
            1 => Self::Pressed,
            2 => Self::Down,
            3 => Self::Released,
            4 => Self::Up,
            5 => Self::Vector2,
            6 => Self::Scalar,
            7 => Self::ScalarEvent,
            8 => Self::PressedRepeat,
            _ => return None,
        })
    }
}

/// Serializes a single component payload.
#[derive(Debug, Clone, Default)]
pub struct ComponentWriter
{
    writer: PacketWriter,
}

impl ComponentWriter
{
    pub fn new() -> Self
    { Self::default() }
    pub fn write_u8(&mut self, value: u8) -> bool
    { self.writer.write_u8(value) }
    pub fn write_u16(&mut self, value: u16) -> bool
    { self.writer.write_u16(value) }
    pub fn write_u32(&mut self, value: u32) -> bool
    { self.writer.write_u32(value) }
    pub fn write_u64(&mut self, value: u64) -> bool
    { self.writer.write_u64(value) }
    pub fn write_f32(&mut self, value: f32) -> bool
    { self.writer.write_f32(value) }
    pub fn write_string(&mut self, value: &str) -> bool
    { self.writer.write_string(value) }
    pub fn write_bytes(&mut self, data: &[u8]) -> bool
    { self.writer.write_bytes(data) }
    pub fn data(&self) -> &[u8]
    { self.writer.data() }
}

/// Deserializes a single component payload.
pub struct ComponentReader<'a>
{
    reader: PacketReader<'a>,
}

impl<'a> ComponentReader<'a>
{
    pub fn new(data: &'a [u8]) -> Self
    {
        Self
        {
            reader: PacketReader::new(data),
        }
    }
    pub fn read_u8(&mut self) -> Option<u8>
    { self.reader.read_u8() }
    pub fn read_u16(&mut self) -> Option<u16>
    { self.reader.read_u16() }
    pub fn read_u32(&mut self) -> Option<u32>
    { self.reader.read_u32() }
    pub fn read_u64(&mut self) -> Option<u64>
    { self.reader.read_u64() }
    pub fn read_f32(&mut self) -> Option<f32>
    { self.reader.read_f32() }
    pub fn read_string(&mut self) -> Option<String>
    { self.reader.read_string() }
    pub fn read_bytes(&mut self, destination: &mut [u8]) -> bool
    { self.reader.read_bytes(destination) }
    pub fn remaining(&self) -> usize
    { self.reader.remaining() }
}

pub type SpawnPlayer = Box<dyn FnMut(&mut Registry, u32) -> Entity>;
pub type HandleCommand = Box<dyn FnMut(&mut Registry, Entity, &Event)>;
pub type RemovePlayer = Box<dyn FnMut(&mut Registry, Entity)>;

type PeerEntities = Rc<RefCell<HashMap<u32, Entity>>>;

/// Optional server system run once per poll after peer creation/removal.
/// The input mask is reset on every poll and applies to the replication relay.
pub trait ServerSystem
{
    fn update(
        &mut self,
        registry: &mut Registry,
        peers: &HashMap<u32, Entity>,
        network: &mut Server,
        blocked_inputs: &mut HashSet<Entity>,
    ) -> io::Result<()>;
}

/// Server side: one player entity per connected peer.
pub struct ServerEcsAdapter
{
    server:         Server,
    spawn_player:   SpawnPlayer,
    handle_command: HandleCommand,
    remove_player:  RemovePlayer,
    peer_entities:  PeerEntities,
    system:         Option<Box<dyn ServerSystem>>,
    blocked_inputs: Rc<RefCell<HashSet<Entity>>>,
}

impl ServerEcsAdapter
{
    pub fn new(
        port: u16,
        protocol: impl Into<String>,
        spawn_player: impl FnMut(&mut Registry, u32) -> Entity + 'static,
        handle_command: impl FnMut(&mut Registry, Entity, &Event) + 'static,
        remove_player: impl FnMut(&mut Registry, Entity) + 'static,
        max_peers: usize,
    ) -> io::Result<Self>
    {
        Self::bind(
            Endpoint::new([0, 0, 0, 0], port),
            protocol,
            spawn_player,
            handle_command,
            remove_player,
            max_peers,
        )
    }

    /// Same as [`ServerEcsAdapter::new`], listening on one local address.
    pub fn bind(
        address: Endpoint,
        protocol: impl Into<String>,
        spawn_player: impl FnMut(&mut Registry, u32) -> Entity + 'static,
        handle_command: impl FnMut(&mut Registry, Entity, &Event) + 'static,
        remove_player: impl FnMut(&mut Registry, Entity) + 'static,
        max_peers: usize,
    ) -> io::Result<Self>
    {
        Ok(Self
        {
            server:         Server::bind(address, protocol, max_peers)?,
            spawn_player:   Box::new(spawn_player),
            handle_command: Box::new(handle_command),
            remove_player:  Box::new(remove_player),
            peer_entities:  Rc::default(),
            system:         None,
            blocked_inputs: Rc::default(),
        })
    }

    /// Same as [`ServerEcsAdapter::new`] with the C++ default of 16 peers.
    pub fn with_default_peers(
        port: u16,
        protocol: impl Into<String>,
        spawn_player: impl FnMut(&mut Registry, u32) -> Entity + 'static,
        handle_command: impl FnMut(&mut Registry, Entity, &Event) + 'static,
        remove_player: impl FnMut(&mut Registry, Entity) + 'static,
    ) -> io::Result<Self>
    {
        Self::new(
            port,
            protocol,
            spawn_player,
            handle_command,
            remove_player,
            16,
        )
    }

    /// Installs the authoritative system once, before the first poll.
    pub fn install_system(&mut self, capacity: usize, system: impl ServerSystem + 'static) -> io::Result<()>
    {
        if self.system.is_some() || !self.peer_entities.borrow().is_empty()
        { return Err(invalid_input("install one server system before accepting peers")); }
        self.server.set_capacity(capacity)?;
        self.system = Some(Box::new(system));
        Ok(())
    }

    pub fn local_port(&self) -> io::Result<u16>
    { self.server.local_port() }

    pub fn poll(&mut self, registry: &mut Registry) -> io::Result<Vec<Event>>
    { self.poll_with_intercept(registry, |_| false) }

    /// Polls the server; messages for which `intercept` returns `true` are not
    /// forwarded to the command handler.
    pub fn poll_with_intercept(
        &mut self,
        registry: &mut Registry,
        mut intercept: impl FnMut(&Event) -> bool,
    ) -> io::Result<Vec<Event>>
    {
        let events = self.server.poll()?;
        for event in &events
        {
            match event.event_type
            {
                EventType::Connected =>
                {
                    let player = (self.spawn_player)(registry, event.peer_id);
                    self.peer_entities
                        .borrow_mut()
                        .insert(event.peer_id, player);
                }
                EventType::Disconnected => self.remove_peer(registry, event.peer_id),
                EventType::Message =>
                {
                    if intercept(event)
                    { continue; }
                    if let Some(player) = self.entity_for_peer(event.peer_id)
                    { (self.handle_command)(registry, player, event); }
                }
            }
        }
        if let Some(system) = self.system.as_mut()
        {
            let peers = self.peer_entities.borrow().clone();
            let mut blocked = HashSet::new();
            system.update(registry, &peers, &mut self.server, &mut blocked)?;
            self.blocked_inputs.replace(blocked);
        }
        Ok(events)
    }

    pub fn entity_for_peer(&self, peer_id: u32) -> Option<Entity>
    { self.peer_entities.borrow().get(&peer_id).copied() }

    pub fn peer_for_entity(&self, entity: Entity) -> Option<u32>
    { peer_for_entity(&self.peer_entities.borrow(), entity) }

    pub fn connected_peer_ids(&self) -> Vec<u32>
    { self.peer_entities.borrow().keys().copied().collect() }

    pub fn send_snapshot(&mut self, peer_id: u32, snapshot: &PacketWriter) -> io::Result<bool>
    { self.server.send_unreliable(peer_id, snapshot) }

    pub fn send_reliable(&mut self, peer_id: u32, message: &PacketWriter) -> io::Result<bool>
    { self.server.send_reliable(peer_id, message) }

    pub fn broadcast_snapshot(&mut self, snapshot: &PacketWriter) -> io::Result<usize>
    {
        let mut sent = 0;
        for peer in self.connected_peer_ids()
        {
            if self.server.send_unreliable(peer, snapshot)?
            { sent += 1; }
        }
        Ok(sent)
    }

    pub fn disconnect(&mut self, registry: &mut Registry, peer_id: u32) -> io::Result<()>
    {
        self.server.disconnect(peer_id)?;
        self.remove_peer(registry, peer_id);
        Ok(())
    }

    fn remove_peer(&mut self, registry: &mut Registry, peer_id: u32)
    {
        let Some(entity) = self.entity_for_peer(peer_id)
        else
        { return; };
        (self.remove_player)(registry, entity);
        self.peer_entities.borrow_mut().remove(&peer_id);
    }
}

fn peer_for_entity(peers: &HashMap<u32, Entity>, entity: Entity) -> Option<u32>
{
    peers
        .iter()
        .find(|(_, &e)| e == entity)
        .map(|(&peer, _)| peer)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcsEntitySnapshot
{
    pub id:    u32,
    pub state: Vec<u8>,
}

struct EncodedComponent
{
    id:    u8,
    bytes: Vec<u8>,
}

type Collector =
    Box<dyn Fn(&mut Registry, &mut HashMap<u32, Vec<EncodedComponent>>) -> io::Result<()>>;
type Decoder = Box<dyn Fn(&mut Registry, Entity, &[u8]) -> bool>;
type Remover = Box<dyn Fn(&mut Registry, Entity)>;

const STATE_VERSION: u8                = 1;
const REPLICATION_ENVELOPE_SIZE: usize = 11;

/// Encodes/decodes registered components of an entity into a state blob.
#[derive(Default)]
pub struct EcsRegistrySnapshotSerializer
{
    collectors: Vec<Collector>,
    decoders:   HashMap<u8, Decoder>,
    removers:   Vec<(u8, Remover)>,
}

impl EcsRegistrySnapshotSerializer
{
    pub fn new() -> Self
    { Self::default() }

    pub fn register_component<T: Default + 'static>(
        &mut self,
        component_id: u8,
        encode: impl Fn(&T, &mut ComponentWriter) -> bool + 'static,
        decode: impl Fn(&mut ComponentReader<'_>, &mut T) -> bool + 'static,
    ) -> io::Result<()>
    {
        if component_id == 0
        { return Err(invalid_input("ECS component codec is invalid")); }
        if self.decoders.contains_key(&component_id)
        { return Err(invalid_input("ECS component ID is already registered")); }

        self.collectors.push(Box::new(move |registry, entities| {
            let mut failed = false;
            registry.each::<T, _>(|entity, component| {
                if failed
                { return; }
                let mut payload = ComponentWriter::new();
                if !encode(component, &mut payload)
                {
                    failed = true;
                    return;
                }
                entities.entry(entity).or_default().push(EncodedComponent
                {
                    id:    component_id,
                    bytes: payload.data().to_vec(),
                });
            });
            if failed
            { return Err(io::Error::other("Failed to encode ECS component")); }
            Ok(())
        }));
        self.decoders.insert(
            component_id,
            Box::new(move |registry, entity, bytes| {
                let mut reader    = ComponentReader::new(bytes);
                let mut component = T::default();
                if !decode(&mut reader, &mut component) || reader.remaining() != 0
                { return false; }
                registry.add::<T>(entity, component);
                true
            }),
        );
        self.removers.push((
            component_id,
            Box::new(|registry, entity| { registry.remove::<T>(entity); }),
        ));
        Ok(())
    }

    pub fn collect(&self, registry: &mut Registry) -> io::Result<Vec<EcsEntitySnapshot>>
    {
        let _suppress                                         = registry.suppress_changes();
        let mut entities: HashMap<u32, Vec<EncodedComponent>> = HashMap::new();
        for collect_component in &self.collectors
        { collect_component(registry, &mut entities)?; }

        let mut snapshots = Vec::with_capacity(entities.len());
        for (id, components) in entities
        {
            if id == 0
            { return Err(invalid_input("Replicated entity IDs must be non-zero")); }
            if components.len() > 255
            { return Err(length_error("Too many replicated components on entity")); }

            let mut state = PacketWriter::new();
            if !state.write_u8(STATE_VERSION) || !state.write_u8(components.len() as u8)
            { return Err(length_error("Failed to encode ECS entity state")); }
            for component in &components
            {
                if component.bytes.len() > u16::MAX as usize
                    || !state.write_u8(component.id)
                    || !state.write_u16(component.bytes.len() as u16)
                    || !state.write_bytes(&component.bytes)
                { return Err(length_error("ECS entity state exceeds packet limit")); }
            }
            if state.size() > MAX_MESSAGE_SIZE - REPLICATION_ENVELOPE_SIZE
            { return Err(length_error("ECS entity state exceeds message limit")); }
            snapshots.push(EcsEntitySnapshot
            {
                id,
                state: state.into_bytes(),
            });
        }
        Ok(snapshots)
    }

    pub fn apply(&self, registry: &mut Registry, entity: Entity, bytes: &[u8]) -> bool
    {
        let mut reader = PacketReader::new(bytes);
        if reader.read_u8() != Some(STATE_VERSION)
        { return false; }
        let Some(component_count) = reader.read_u8()
        else
        { return false; };

        let mut components = Vec::with_capacity(component_count as usize);
        for _ in 0..component_count
        {
            let (Some(id), Some(size)) = (reader.read_u8(), reader.read_u16())
            else
            { return false; };
            if size as usize > reader.remaining() || !self.decoders.contains_key(&id)
            { return false; }
            let mut payload = vec![0u8; size as usize];
            if !reader.read_bytes(&mut payload)
            { return false; }
            components.push(EncodedComponent { id, bytes: payload });
        }
        if reader.remaining() != 0
        { return false; }

        let _suppress = registry.suppress_changes();
        if !components
            .iter()
            .all(|component| (self.decoders[&component.id])(registry, entity, &component.bytes))
        { return false; }
        // The state is complete: registered components it doesn't carry were removed.
        for (id, remove) in &self.removers
        {
            if !components.iter().any(|c| c.id == *id)
            { remove(registry, entity); }
        }
        true
    }
}

const REPLICATION_MAGIC: u8   = 0xE7;
const REPLICATION_VERSION: u8 = 1;
const CREATE_KIND: u8         = 1;
const UPDATE_KIND: u8         = 2;
const DESTROY_KIND: u8        = 3;
const MAX_STATE_SIZE: usize   = MAX_MESSAGE_SIZE - REPLICATION_ENVELOPE_SIZE;

/// Default number of `publish` calls between two full (unchanged included) updates.
pub const DEFAULT_RESYNC_INTERVAL: u32 = 60;

/// Sends create (reliable), update (unreliable) and destroy (reliable)
/// messages so each peer mirrors the published entity set.
///
/// Updates are only sent for entities whose state changed since the last
/// message to that peer; every `resync_interval` publishes, all entities are
/// re-sent to recover from lost unreliable updates.
#[derive(Debug)]
pub struct EcsReplicationServer
{
    /// Per peer: replicated entity id -> last state sent.
    peer_entities:   HashMap<u32, HashMap<u32, Vec<u8>>>,
    resync_interval: u32,
    publishes:       u32,
}

impl Default for EcsReplicationServer
{
    fn default() -> Self
    { Self::with_resync_interval(DEFAULT_RESYNC_INTERVAL) }
}

impl EcsReplicationServer
{
    pub fn new() -> Self
    { Self::default() }

    /// `interval == 1` sends every entity on every publish.
    pub fn with_resync_interval(interval: u32) -> Self
    {
        Self
        {
            peer_entities:   HashMap::new(),
            resync_interval: interval.max(1),
            publishes:       0,
        }
    }

    pub fn publish(
        &mut self,
        server: &mut ServerEcsAdapter,
        snapshots: &[EcsEntitySnapshot],
        server_tick: u32,
    ) -> io::Result<()>
    {
        let mut current: HashSet<u32> = HashSet::with_capacity(snapshots.len());
        for snapshot in snapshots
        {
            if snapshot.id == 0
            { return Err(invalid_input("Replicated entity IDs must be non-zero")); }
            if snapshot.state.len() > MAX_STATE_SIZE
            {
                return Err(length_error(
                    "Replicated entity state exceeds the message limit",
                ));
            }
            if !current.insert(snapshot.id)
            { return Err(invalid_input("Duplicate replicated entity ID")); }
        }

        let connected                   = server.connected_peer_ids();
        let connected_set: HashSet<u32> = connected.iter().copied().collect();
        self.peer_entities
            .retain(|peer, _| connected_set.contains(peer));
        let resync     = self.publishes % self.resync_interval == 0;
        self.publishes = self.publishes.wrapping_add(1);

        for peer_id in connected
        {
            let known = self.peer_entities.entry(peer_id).or_default();
            for snapshot in snapshots
            {
                match known.get_mut(&snapshot.id)
                {
                    None =>
                    {
                        let message =
                            encode(CREATE_KIND, snapshot.id, server_tick, &snapshot.state)?;
                        if server.send_reliable(peer_id, &message)?
                        { known.insert(snapshot.id, snapshot.state.clone()); }
                    }
                    Some(last) if resync || *last != snapshot.state =>
                    {
                        let message =
                            encode(UPDATE_KIND, snapshot.id, server_tick, &snapshot.state)?;
                        server.send_snapshot(peer_id, &message)?;
                        last.clone_from(&snapshot.state);
                    }
                    Some(_) =>
                    {}
                }
            }

            let stale: Vec<u32> = known
                .keys()
                .copied()
                .filter(|id| !current.contains(id))
                .collect();
            for entity in stale
            {
                let message = encode(DESTROY_KIND, entity, server_tick, &[])?;
                if server.send_reliable(peer_id, &message)?
                { known.remove(&entity); }
            }
        }
        Ok(())
    }
}

fn encode(kind: u8, id: u32, server_tick: u32, state: &[u8]) -> io::Result<PacketWriter>
{
    let mut message = PacketWriter::new();
    if !message.write_u8(REPLICATION_MAGIC)
        || !message.write_u8(REPLICATION_VERSION)
        || !message.write_u8(kind)
        || !message.write_u32(id)
        || !message.write_u32(server_tick)
        || !message.write_bytes(state)
    { return Err(length_error("Failed to encode ECS replication message")); }
    Ok(message)
}

pub type CreateEntity = Box<dyn FnMut(&mut Registry, u32) -> Entity>;
pub type ApplyState = Box<dyn FnMut(&mut Registry, Entity, &[u8])>;

/// Mirrors server-replicated entities into a local registry.
pub struct EcsReplicationClient
{
    create_entity:    CreateEntity,
    apply_state:      Option<ApplyState>,
    entities:         HashMap<u32, Entity>,
    last_server_tick: u32,
}

impl EcsReplicationClient
{
    pub fn new(
        create_entity: impl FnMut(&mut Registry, u32) -> Entity + 'static,
        apply_state: impl FnMut(&mut Registry, Entity, &[u8]) + 'static,
    ) -> Self
    {
        Self
        {
            create_entity:    Box::new(create_entity),
            apply_state:      Some(Box::new(apply_state)),
            entities:         HashMap::new(),
            last_server_tick: 0,
        }
    }

    pub fn apply(&mut self, registry: &mut Registry, event: &Event) -> bool
    {
        let mut apply_state = self.apply_state.take();
        let handled         = self.apply_with(registry, event, |r, e, s| {
            if let Some(apply_state) = apply_state.as_mut()
            { apply_state(r, e, s); }
        });
        self.apply_state = apply_state;
        handled
    }

    fn apply_with(
        &mut self,
        registry: &mut Registry,
        event: &Event,
        mut apply_state: impl FnMut(&mut Registry, Entity, &[u8]),
    ) -> bool
    {
        let mut message = PacketReader::new(&event.data);
        if message.read_u8() != Some(REPLICATION_MAGIC)
            || message.read_u8() != Some(REPLICATION_VERSION)
        { return false; }
        let Some(kind) = message.read_u8()
        else
        { return false; };
        if !(CREATE_KIND..=DESTROY_KIND).contains(&kind)
        { return false; }
        let Some(id) = message.read_u32()
        else
        { return false; };
        if id == 0
        { return false; }
        let Some(server_tick) = message.read_u32()
        else
        { return false; };

        if kind == DESTROY_KIND
        {
            if event.delivery != Delivery::ReliableOrdered || message.remaining() != 0
            { return false; }
            if let Some(entity) = self.entities.remove(&id)
            { registry.destroy(entity); }
            self.last_server_tick = server_tick;
            return true;
        }

        if kind == CREATE_KIND && event.delivery != Delivery::ReliableOrdered
        { return false; }
        if kind == UPDATE_KIND && event.delivery != Delivery::UnreliableOrdered
        { return false; }

        let mut state = vec![0u8; message.remaining()];
        if !message.read_bytes(&mut state)
        { return false; }

        let entity = match self.entities.get(&id)
        {
            Some(&entity) => entity,
            None =>
            {
                if kind == UPDATE_KIND
                {
                    self.last_server_tick = server_tick;
                    return true;
                }
                let created = (self.create_entity)(registry, id);
                self.entities.insert(id, created);
                created
            }
        };
        apply_state(registry, entity, &state);
        self.last_server_tick = server_tick;
        true
    }

    pub fn clear(&mut self, registry: &mut Registry)
    {
        for (_, entity) in self.entities.drain()
        { registry.destroy(entity); }
    }

    pub fn entity_for(&self, network_id: u32) -> Option<Entity>
    { self.entities.get(&network_id).copied() }

    pub fn last_server_tick(&self) -> u32
    { self.last_server_tick }
}

pub mod detail
{
    use super::*;
    use std::collections::BTreeMap;

    const INPUT_MAGIC: u32 = 0x3150_4E49;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
    pub struct InputKey
    {
        pub device: u8,
        pub action: u8,
        pub code:   i32,
    }

    impl From<&InputQuery> for InputKey
    {
        fn from(query: &InputQuery) -> Self
        {
            Self
            {
                device: query.device,
                action: query.action,
                code:   query.code,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct InputRecord
    {
        pub key:    InputKey,
        pub button: bool,
        pub x:      f32,
        pub y:      f32,
    }

    pub fn encode_input_packet(records: &[InputRecord], packet: &mut PacketWriter) -> bool
    {
        if records.len() > 255
            || !packet.write_u32(INPUT_MAGIC)
            || !packet.write_u8(1)
            || !packet.write_u8(records.len() as u8)
        { return false; }

        for record in records
        {
            if !packet.write_u8(record.key.device)
                || !packet.write_u8(record.key.action)
                || !packet.write_u32(record.key.code as u32)
            { return false; }
            let action = record.key.action;
            let ok     = if action == InputAction::Vector2 as u8
            { packet.write_f32(record.x) && packet.write_f32(record.y) }
            else if action == InputAction::Scalar as u8
                || action == InputAction::ScalarEvent as u8
            { packet.write_f32(record.x) }
            else
            { packet.write_u8(record.button as u8) };
            if !ok
            { return false; }
        }
        true
    }

    pub fn decode_input_packet(event: &Event, records: &mut Vec<InputRecord>) -> bool
    {
        let mut reader = PacketReader::new(&event.data);
        if reader.read_u32() != Some(INPUT_MAGIC) || reader.read_u8() != Some(1)
        { return false; }
        let Some(count) = reader.read_u8()
        else
        { return false; };

        records.clear();
        records.reserve(count as usize);
        for _ in 0..count
        {
            let mut record = InputRecord::default();
            let (Some(device), Some(action), Some(code)) =
                (reader.read_u8(), reader.read_u8(), reader.read_u32())
            else
            { return false; };
            record.key = InputKey
            {
                device,
                action,
                code: code as i32,
            };
            if InputDevice::from_u8(device).is_none()
            { return false; }
            let Some(action) = InputAction::from_u8(action)
            else
            { return false; };
            match action
            {
                InputAction::Vector2 =>
                {
                    let (Some(x), Some(y)) = (reader.read_f32(), reader.read_f32())
                    else
                    { return false; };
                    if !x.is_finite() || !y.is_finite()
                    { return false; }
                    record.x = x;
                    record.y = y;
                }
                InputAction::Scalar | InputAction::ScalarEvent =>
                {
                    let Some(x) = reader.read_f32()
                    else
                    { return false; };
                    if !x.is_finite()
                    { return false; }
                    record.x = x;
                }
                InputAction::Pressed
                | InputAction::Down
                | InputAction::Released
                | InputAction::Up
                | InputAction::PressedRepeat => match reader.read_u8()
                {
                    Some(value @ 0..=1) => record.button = value != 0,
                    _ => return false,
                },
            }

            if is_edge(action) != (event.delivery == Delivery::ReliableOrdered)
            { return false; }
            records.push(record);
        }
        reader.remaining() == 0
    }

    fn is_edge(action: InputAction) -> bool
    {
        matches!(
            action,
            InputAction::Pressed
                | InputAction::Released
                | InputAction::PressedRepeat
                | InputAction::ScalarEvent
        )
    }

    /// Captures local input queries and forwards them to the server.
    #[derive(Debug, Default)]
    pub struct ClientInputRelay
    {
        edges:       BTreeMap<InputKey, InputRecord>,
        edge_events: Vec<InputRecord>,
        states:      BTreeMap<InputKey, InputRecord>,
    }

    impl ClientInputRelay
    {
        pub fn query(
            &mut self,
            query: &InputQuery,
            local_value: &InputValue,
            connected: bool,
        ) -> Option<InputValue>
        {
            if !connected
            { return None; }
            let key    = InputKey::from(query);
            let record = |button| InputRecord
            {
                key,
                button,
                x: local_value.x,
                y: local_value.y,
            };
            let action = InputAction::from_u8(query.action);
            match action
            {
                Some(InputAction::Pressed | InputAction::Released | InputAction::PressedRepeat) =>
                {
                    if local_value.button || local_value.x != 0.0
                    { self.edges.insert(key, record(true)); }
                }
                Some(InputAction::ScalarEvent) =>
                {
                    if local_value.x != 0.0
                    { self.edge_events.push(record(true)); }
                }
                _ =>
                { self.states.insert(key, record(local_value.button)); }
            }
            if action == Some(InputAction::Vector2)
            { Some(*local_value) }
            else
            { Some(InputValue::default()) }
        }

        pub fn flush(&mut self, client: &mut ClientEcsAdapter) -> io::Result<()>
        {
            if !client.connected()
            {
                self.edges.clear();
                self.edge_events.clear();
                self.states.clear();
                return Ok(());
            }
            let mut edge_records: Vec<InputRecord> = self.edges.values().copied().collect();
            edge_records.extend(self.edge_events.iter().copied());
            self.edges.clear();
            self.edge_events.clear();
            Self::send(client, &edge_records, true)?;
            let state_records: Vec<InputRecord> = self.states.values().copied().collect();
            self.states.clear();
            Self::send(client, &state_records, false)
        }

        fn send(
            client: &mut ClientEcsAdapter,
            records: &[InputRecord],
            reliable: bool,
        ) -> io::Result<()>
        {
            if records.is_empty()
            { return Ok(()); }
            let mut packet = PacketWriter::new();
            if !encode_input_packet(records, &mut packet)
            { return Err(length_error("Input frame exceeds the packet limit")); }
            let sent = if reliable
            { client.send_command(&packet)? }
            else
            { client.send_input(&packet)? };
            if !sent
            { return Err(io::Error::other("Failed to send network input frame")); }
            Ok(())
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    struct PeerInputKey
    {
        peer: u32,
        key:  InputKey,
    }

    const TIMEOUT_FRAMES: u64 = 10;

    /// Receives client input frames and answers registry input queries.
    #[derive(Debug, Default)]
    pub struct ServerInputRelay
    {
        frame:         u64,
        states:        BTreeMap<PeerInputKey, InputValue>,
        event_queues:  BTreeMap<PeerInputKey, Vec<InputValue>>,
        event_offsets: BTreeMap<PeerInputKey, usize>,
        last_frame:    HashMap<u32, u64>,
    }

    impl ServerInputRelay
    {
        pub fn begin_frame(&mut self)
        {
            self.frame += 1;
            self.event_queues.clear();
            self.event_offsets.clear();
            let frame      = self.frame;
            let last_frame = &self.last_frame;
            self.states.retain(|key, _| {
                let edge = matches!(
                    InputAction::from_u8(key.key.action),
                    Some(InputAction::Pressed | InputAction::Released | InputAction::PressedRepeat)
                );
                let last = last_frame.get(&key.peer).copied().unwrap_or(0);
                !edge && frame - last <= TIMEOUT_FRAMES
            });
        }

        /// Returns `true` when the event is an input frame (consumed, even if malformed).
        pub fn receive(&mut self, event: &Event) -> bool
        {
            if !event.data.starts_with(b"INP1")
            { return false; }
            let mut records = Vec::new();
            if !decode_input_packet(event, &mut records)
            { return true; }
            self.last_frame.insert(event.peer_id, self.frame);
            if event.delivery == Delivery::UnreliableOrdered
            {
                // A state frame lists every held input: it replaces the previous one, so a
                // client sending ever new key codes cannot grow this map without bound.
                let peer = event.peer_id;
                self.states.retain(|key, _| {
                    key.peer != peer
                        || matches!(
                            InputAction::from_u8(key.key.action),
                            Some(InputAction::Pressed | InputAction::Released | InputAction::PressedRepeat)
                        )
                });
            }
            for record in records
            {
                let key = PeerInputKey
                {
                    peer: event.peer_id,
                    key:  record.key,
                };
                let value = InputValue
                {
                    button: record.button,
                    x:      record.x,
                    y:      record.y,
                };
                if record.key.action == InputAction::ScalarEvent as u8
                { self.event_queues.entry(key).or_default().push(value); }
                else
                { self.states.insert(key, value); }
            }
            true
        }

        /// `peer` is the peer owning the queried entity, if any.
        pub fn query(
            &mut self,
            peer: Option<u32>,
            query: &InputQuery,
            _local_value: &InputValue,
        ) -> Option<InputValue>
        {
            let peer = peer?;
            let key  = PeerInputKey
            {
                peer,
                key: InputKey::from(query),
            };
            if query.action == InputAction::ScalarEvent as u8
            {
                let offset = self.event_offsets.entry(key).or_insert(0);
                return Some(match self.event_queues.get(&key)
                {
                    Some(events) if *offset < events.len() =>
                    {
                        *offset += 1;
                        events[*offset - 1]
                    }
                    _ => InputValue::default(),
                });
            }
            Some(self.states.get(&key).copied().unwrap_or_default())
        }

        pub fn retain_peers(&mut self, peers: &[u32])
        {
            let connected: HashSet<u32> = peers.iter().copied().collect();
            self.states.retain(|key, _| connected.contains(&key.peer));
            self.event_queues
                .retain(|key, _| connected.contains(&key.peer));
            self.event_offsets
                .retain(|key, _| connected.contains(&key.peer));
            self.last_frame.retain(|peer, _| connected.contains(peer));
        }
    }
}

/// Server-side registry replication with networked input.
///
/// Installs an input provider on the polled registry; the provider becomes
/// inert (returns `None`) when this object is dropped or polls another registry.
#[derive(Default)]
pub struct EcsRegistryReplicationServer
{
    serializer:    EcsRegistrySnapshotSerializer,
    replication:   EcsReplicationServer,
    input_relay:   Rc<RefCell<detail::ServerInputRelay>>,
    input_binding: Rc<()>,
}

impl EcsRegistryReplicationServer
{
    pub fn new() -> Self
    { Self::default() }

    pub fn poll(
        &mut self,
        server: &mut ServerEcsAdapter,
        registry: &mut Registry,
    ) -> io::Result<Vec<Event>>
    {
        self.input_binding  = Rc::new(());
        let alive: Weak<()> = Rc::downgrade(&self.input_binding);
        self.input_relay.borrow_mut().begin_frame();
        let relay = Rc::clone(&self.input_relay);
        let peers = Rc::clone(&server.peer_entities);
        let blocked = Rc::clone(&server.blocked_inputs);
        registry.set_input_provider(move |entity, query, local| {
            alive.upgrade()?;
            if blocked.borrow().contains(&entity)
            { return Some(InputValue::default()); }
            let peer = peer_for_entity(&peers.borrow(), entity);
            relay.borrow_mut().query(peer, query, local)
        });
        let relay = Rc::clone(&self.input_relay);
        let events =
            server.poll_with_intercept(registry, |event| relay.borrow_mut().receive(event))?;
        self.input_relay
            .borrow_mut()
            .retain_peers(&server.connected_peer_ids());
        Ok(events)
    }

    pub fn register_component<T: Default + 'static>(
        &mut self,
        component_id: u8,
        encode: impl Fn(&T, &mut ComponentWriter) -> bool + 'static,
        decode: impl Fn(&mut ComponentReader<'_>, &mut T) -> bool + 'static,
    ) -> io::Result<()>
    {
        self.serializer
            .register_component(component_id, encode, decode)
    }

    pub fn publish(
        &mut self,
        server: &mut ServerEcsAdapter,
        registry: &mut Registry,
        server_tick: u32,
    ) -> io::Result<()>
    {
        let snapshots = self.serializer.collect(registry)?;
        self.replication.publish(server, &snapshots, server_tick)
    }
}

/// Client-side registry replication with networked input.
///
/// Installs an input provider on the polled registry; the provider becomes
/// inert (returns `None`) when this object is dropped or polls another registry.
pub struct EcsRegistryReplicationClient
{
    serializer:    EcsRegistrySnapshotSerializer,
    replication:   EcsReplicationClient,
    input_relay:   Rc<RefCell<detail::ClientInputRelay>>,
    input_binding: Rc<()>,
}

impl EcsRegistryReplicationClient
{
    pub fn new(create_entity: impl FnMut(&mut Registry, u32) -> Entity + 'static) -> Self
    {
        Self
        {
            serializer:    EcsRegistrySnapshotSerializer::new(),
            replication:   EcsReplicationClient
            {
                create_entity:    Box::new(create_entity),
                apply_state:      None,
                entities:         HashMap::new(),
                last_server_tick: 0,
            },
            input_relay:   Rc::default(),
            input_binding: Rc::new(()),
        }
    }

    pub fn register_component<T: Default + 'static>(
        &mut self,
        component_id: u8,
        encode: impl Fn(&T, &mut ComponentWriter) -> bool + 'static,
        decode: impl Fn(&mut ComponentReader<'_>, &mut T) -> bool + 'static,
    ) -> io::Result<()>
    {
        self.serializer
            .register_component(component_id, encode, decode)
    }

    pub fn apply(&mut self, registry: &mut Registry, event: &Event) -> bool
    {
        let _suppress         = registry.suppress_changes();
        let serializer        = &self.serializer;
        let mut state_applied = true;
        let handled           = self
            .replication
            .apply_with(registry, event, |r, entity, state| { state_applied = serializer.apply(r, entity, state); });
        handled && state_applied
    }

    pub fn poll(
        &mut self,
        client: &mut ClientEcsAdapter,
        registry: &mut Registry,
    ) -> io::Result<Vec<Event>>
    {
        self.input_binding  = Rc::new(());
        let alive: Weak<()> = Rc::downgrade(&self.input_binding);
        let relay           = Rc::clone(&self.input_relay);
        let connected       = Rc::clone(&client.connected_flag);
        registry.set_input_provider(move |_, query, local| {
            alive.upgrade()?;
            relay.borrow_mut().query(query, local, connected.get())
        });
        self.input_relay.borrow_mut().flush(client)?;
        let events = client.poll(registry, |r, event| { self.apply(r, event); })?;
        if events
            .iter()
            .any(|e| e.event_type == EventType::Disconnected)
        { self.clear(registry); }
        Ok(events)
    }

    pub fn clear(&mut self, registry: &mut Registry)
    {
        let _suppress = registry.suppress_changes();
        self.replication.clear(registry);
    }

    pub fn entity_for(&self, id: u32) -> Option<Entity>
    { self.replication.entity_for(id) }

    pub fn last_server_tick(&self) -> u32
    { self.replication.last_server_tick() }
}

/// Client side: connects to a server and feeds received messages to the registry.
pub struct ClientEcsAdapter
{
    client:         Client,
    connected_flag: Rc<Cell<bool>>,
}

impl ClientEcsAdapter
{
    pub fn new(server: Endpoint, protocol: impl Into<String>) -> io::Result<Self>
    {
        let mut client = Client::new(protocol)?;
        client.connect(server)?;
        let connected_flag = Rc::new(Cell::new(client.connected()));
        Ok(Self
        {
            client,
            connected_flag,
        })
    }

    pub fn poll(
        &mut self,
        registry: &mut Registry,
        mut apply_snapshot: impl FnMut(&mut Registry, &Event),
    ) -> io::Result<Vec<Event>>
    {
        let events = self.client.poll();
        self.connected_flag.set(self.client.connected());
        let events = events?;
        for event in &events
        {
            if event.event_type == EventType::Message
            { apply_snapshot(registry, event); }
        }
        Ok(events)
    }

    pub fn connected(&self) -> bool
    { self.client.connected() }

    pub fn peer_id(&self) -> u32
    { self.client.peer_id() }

    pub fn send_input(&mut self, input: &PacketWriter) -> io::Result<bool>
    { self.client.send_unreliable(input) }

    pub fn send_command(&mut self, command: &PacketWriter) -> io::Result<bool>
    { self.client.send_reliable(command) }

    pub fn disconnect(&mut self) -> io::Result<()>
    {
        let result = self.client.disconnect();
        self.connected_flag.set(self.client.connected());
        result
    }
}

#[cfg(test)]
mod tests
{
    use super::detail::*;
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Pos(u32);

    fn register(serializer: &mut EcsRegistrySnapshotSerializer)
    {
        serializer
            .register_component::<Pos>(
                1,
                |p, w| w.write_u32(p.0),
                |r, p| r.read_u32().map(|v| p.0 = v).is_some(),
            )
            .unwrap();
    }

    #[test]
    fn serializer_round_trip()
    {
        let mut serializer = EcsRegistrySnapshotSerializer::new();
        register(&mut serializer);
        let codec_err = serializer.register_component::<Pos>(1, |_, _| true, |_, _| true);
        assert!(codec_err.is_err());

        let mut source = Registry::new();
        let e          = source.create();
        source.add(e, Pos(42));
        let snapshots = serializer.collect(&mut source).unwrap();
        assert_eq!(snapshots.len(), 1);

        let mut target = Registry::new();
        let t          = target.create();
        assert!(serializer.apply(&mut target, t, &snapshots[0].state));
        assert_eq!(*target.get_untracked::<Pos>(t), Pos(42));
        assert!(!serializer.apply(&mut target, t, &[2, 0]));
    }

    #[test]
    fn input_packet_round_trip_checks_delivery()
    {
        let records = [InputRecord
        {
            key: InputKey
            {
                device: 1,
                action: InputAction::Pressed as u8,
                code:   -3,
            },
            button: true,
            ..Default::default()
        }];
        let mut packet = PacketWriter::new();
        assert!(encode_input_packet(&records, &mut packet));
        let mut event = Event
        {
            event_type: EventType::Message,
            peer_id:    1,
            delivery:   Delivery::ReliableOrdered,
            data:       packet.data().to_vec(),
        };
        let mut decoded = Vec::new();
        assert!(decode_input_packet(&event, &mut decoded));
        assert_eq!(decoded, records);
        event.delivery = Delivery::UnreliableOrdered;
        assert!(!decode_input_packet(&event, &mut decoded));
    }

    #[test]
    fn state_frames_replace_each_other()
    {
        let mut relay = ServerInputRelay::default();
        relay.begin_frame();
        for code in 0..50
        {
            let record = InputRecord
            {
                key: InputKey
                {
                    device: 1,
                    action: InputAction::Down as u8,
                    code,
                },
                button: true,
                ..Default::default()
            };
            let mut packet = PacketWriter::new();
            assert!(encode_input_packet(&[record], &mut packet));
            assert!(relay.receive(&Event
            {
                event_type: EventType::Message,
                peer_id:    1,
                delivery:   Delivery::UnreliableOrdered,
                data:       packet.data().to_vec(),
            }));
        }
        let held = (0..50)
            .filter(|&code| {
                let query = InputQuery
                {
                    device: 1,
                    action: InputAction::Down as u8,
                    code,
                };
                relay.query(Some(1), &query, &InputValue::default()).unwrap().button
            })
            .collect::<Vec<_>>();
        assert_eq!(held, [49], "only the last frame's inputs are kept");
    }

    #[test]
    fn localhost_replication_and_input()
    {
        let mut server_registry = Registry::new();
        let mut server          = ServerEcsAdapter::with_default_peers(
            0,
            "ecs-test",
            |r, _| {
                let e = r.create();
                r.add(e, Pos(7));
                e
            },
            |_, _, _| {},
            |r, e| r.destroy(e),
        )
        .unwrap();
        let port                   = server.local_port().unwrap();
        let mut replication_server = EcsRegistryReplicationServer::new();
        register(&mut replication_server.serializer);

        let mut client_registry = Registry::new();
        let mut client =
            ClientEcsAdapter::new(Endpoint::new([127, 0, 0, 1], port), "ecs-test").unwrap();
        let mut replication_client = EcsRegistryReplicationClient::new(|r, _| r.create());
        register(&mut replication_client.serializer);

        let jump = InputQuery
        {
            device: 1,
            action: InputAction::Pressed as u8,
            code:   32,
        };
        let mut replicated = None;
        let mut jumped     = false;
        for tick in 0..400
        {
            replication_server
                .poll(&mut server, &mut server_registry)
                .unwrap();
            if let Some(player) = server.entity_for_peer(client.peer_id())
            {
                let value = server_registry.query_input(player, &jump, &InputValue::default());
                jumped |= value.is_some_and(|v| v.button);
            }
            replication_server
                .publish(&mut server, &mut server_registry, tick)
                .unwrap();

            replication_client
                .poll(&mut client, &mut client_registry)
                .unwrap();
            if client.connected()
            {
                let pressed = InputValue
                {
                    button: true,
                    ..Default::default()
                };
                client_registry.query_input(sigma_ecs::NULL_ENTITY, &jump, &pressed);
            }
            if replicated.is_none()
            {
                replicated = replication_client
                    .replication
                    .entities
                    .values()
                    .copied()
                    .next();
            }
            if replicated.is_some() && jumped
            { break; }
            sleep(Duration::from_millis(5));
        }
        let entity = replicated.expect("entity replicated");
        assert_eq!(*client_registry.get_untracked::<Pos>(entity), Pos(7));
        assert!(jumped, "server received client input");
    }

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Hp(u32);

    #[test]
    fn localhost_delta_updates_and_component_removal()
    {
        fn register_all(serializer: &mut EcsRegistrySnapshotSerializer)
        {
            register(serializer);
            serializer
                .register_component::<Hp>(
                    2,
                    |p, w| w.write_u32(p.0),
                    |r, p| r.read_u32().map(|v| p.0 = v).is_some(),
                )
                .unwrap();
        }

        let mut server_registry = Registry::new();
        let mut server          = ServerEcsAdapter::with_default_peers(
            0,
            "ecs-delta",
            |r, _| {
                let e = r.create();
                r.add(e, Pos(1));
                r.add(e, Hp(10));
                e
            },
            |_, _, _| {},
            |r, e| r.destroy(e),
        )
        .unwrap();
        let port                   = server.local_port().unwrap();
        let mut replication_server = EcsRegistryReplicationServer::new();
        // No periodic resync: every update reaching the client comes from a change.
        replication_server.replication = EcsReplicationServer::with_resync_interval(u32::MAX);
        register_all(&mut replication_server.serializer);

        let mut client_registry = Registry::new();
        let mut client =
            ClientEcsAdapter::new(Endpoint::new([127, 0, 0, 1], port), "ecs-delta").unwrap();
        let mut replication_client = EcsRegistryReplicationClient::new(|r, _| r.create());
        register_all(&mut replication_client.serializer);

        let mut changed = false;
        let mut done    = false;
        for tick in 0..400
        {
            replication_server
                .poll(&mut server, &mut server_registry)
                .unwrap();
            let replicated = replication_client
                .replication
                .entities
                .values()
                .copied()
                .next();
            if let (false, Some(_), Some(player)) = (
                changed,
                replicated,
                server.entity_for_peer(client.peer_id()),
            )
            {
                *server_registry.get_mut::<Pos>(player) = Pos(2);
                server_registry.remove::<Hp>(player);
                changed = true;
            }
            replication_server
                .publish(&mut server, &mut server_registry, tick)
                .unwrap();
            replication_client
                .poll(&mut client, &mut client_registry)
                .unwrap();
            if let (true, Some(e)) = (changed, replicated)
            {
                if client_registry
                    .try_get_untracked::<Pos>(e)
                    .is_some_and(|p| *p == Pos(2))
                {
                    assert!(
                        !client_registry.has::<Hp>(e),
                        "removed component replicated"
                    );
                    done = true;
                    break;
                }
            }
            sleep(Duration::from_millis(5));
        }
        assert!(done, "changed state reached the client");
    }
}
