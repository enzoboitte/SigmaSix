//! Port of `libs/nbnetv2/tests/PacketTests.cpp`.
//!
//! The C++ ECS section used a mock `TestRegistry`; the Rust adapter is bound to
//! `sigma_ecs::Registry`, so the mock counters live in a shared [`Counters`]
//! captured by the callbacks, and entity removals are observed via the
//! registry change listener.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use std::thread::sleep;
use std::time::Duration;

use nbnetv2::*;
use sigma_ecs::{ChangeKind, Entity, InputQuery, InputValue, Registry};

#[derive(Default)]
struct TrackedComponent
{
    value: i32,
}

fn tick()
{
    sleep(Duration::from_millis(1));
}

fn localhost(port: u16) -> Endpoint
{
    Endpoint::from_ipv4("127.0.0.1", port).unwrap()
}

fn encode_tracked(component: &TrackedComponent, packet: &mut ComponentWriter) -> bool
{
    packet.write_u32(component.value as u32)
}

fn decode_tracked(packet: &mut ComponentReader<'_>, component: &mut TrackedComponent) -> bool
{
    match packet.read_u32()
    {
        Some(value) =>
        {
            component.value = value as i32;
            true
        }
        None => false,
    }
}

#[test]
fn registry_change_tracking()
{
    let mut registry = Registry::new();
    let changes: Rc<RefCell<Vec<(ChangeKind, i32)>>> = Rc::default();
    let sink = Rc::clone(&changes);
    registry.set_change_listener(move |change| {
        let value = change
            .component_as::<TrackedComponent>()
            .map_or(0, |c| c.value);
        sink.borrow_mut().push((change.kind, value));
    });
    let len = || changes.borrow().len();
    let last = || *changes.borrow().last().unwrap();

    let entity = registry.create();
    assert_eq!(len(), 1);
    assert_eq!(last().0, ChangeKind::EntityCreated);
    registry.add(entity, TrackedComponent { value: 1 });
    assert_eq!(len(), 2);
    assert_eq!(last().1, 1);
    registry.get::<TrackedComponent>(entity).value = 2;
    assert_eq!(len(), 2);
    registry.flush_changes();
    assert_eq!(len(), 3);
    assert_eq!(last().1, 2);
    registry.each::<TrackedComponent, _>(|_, component| component.value = 3);
    assert_eq!(len(), 4);
    assert_eq!(last().1, 3);
    {
        let _suppress = registry.suppress_changes();
        registry.add(entity, TrackedComponent { value: 4 });
    }
    assert_eq!(len(), 4);
    registry.destroy(entity);
    assert_eq!(len(), 5);
    assert_eq!(last().0, ChangeKind::EntityDestroyed);
}

#[test]
fn registry_snapshot_serializer_and_replication_smoke()
{
    let mut serializer = EcsRegistrySnapshotSerializer::new();
    serializer
        .register_component::<TrackedComponent>(1, encode_tracked, decode_tracked)
        .unwrap();
    let mut source = Registry::new();
    let mut target = Registry::new();
    let source_entity = source.create();
    source.add(source_entity, TrackedComponent { value: 17 });
    let snapshots = serializer.collect(&mut source).unwrap();
    assert_eq!(snapshots.len(), 1);
    let target_entity = target.create();
    assert!(serializer.apply(&mut target, target_entity, &snapshots[0].state));
    assert_eq!(
        target
            .get_untracked::<TrackedComponent>(target_entity)
            .value,
        17
    );
    source.get::<TrackedComponent>(source_entity).value = 23;
    let updated = serializer.collect(&mut source).unwrap();
    assert!(serializer.apply(&mut target, target_entity, &updated[0].state));
    assert_eq!(
        target
            .get_untracked::<TrackedComponent>(target_entity)
            .value,
        23
    );

    let mut replication_server = EcsRegistryReplicationServer::new();
    let mut replication_client = EcsRegistryReplicationClient::new(|r, _| r.create());
    replication_server
        .register_component::<TrackedComponent>(1, encode_tracked, decode_tracked)
        .unwrap();
    replication_client
        .register_component::<TrackedComponent>(1, encode_tracked, decode_tracked)
        .unwrap();
    let mut server = ServerEcsAdapter::with_default_peers(
        0,
        "registry-replication-test",
        |r, _| r.create(),
        |_, _, _| {},
        |r, e| r.destroy(e),
    )
    .unwrap();
    replication_server.poll(&mut server, &mut source).unwrap();
    replication_server
        .publish(&mut server, &mut source, 1)
        .unwrap();
    let mut client = ClientEcsAdapter::new(localhost(1), "registry-replication-test").unwrap();
    replication_client.poll(&mut client, &mut target).unwrap();
    client.disconnect().unwrap();
}

fn sample_writer() -> PacketWriter
{
    let mut writer = PacketWriter::new();
    assert!(writer.write_u8(0xAB));
    assert!(writer.write_u16(0x1234));
    assert!(writer.write_u32(0x1234_5678));
    assert!(writer.write_f32(1.5));
    assert!(writer.write_string("SigmaSix"));
    writer
}

#[test]
fn packet_round_trip_and_bounds()
{
    let writer = sample_writer();
    let mut reader = PacketReader::new(writer.data());
    assert_eq!(reader.read_u8(), Some(0xAB));
    assert_eq!(reader.read_u16(), Some(0x1234));
    assert_eq!(reader.read_u32(), Some(0x1234_5678));
    assert_eq!(reader.read_f32(), Some(1.5));
    assert_eq!(reader.read_string().as_deref(), Some("SigmaSix"));
    assert_eq!(reader.remaining(), 0);
    assert_eq!(reader.read_u8(), None);

    let mut bounded = PacketWriter::new();
    let too_large = vec![0u8; MAX_DATAGRAM_SIZE + 1];
    assert!(!bounded.write_bytes(&too_large));
}

#[test]
fn udp_socket_send_receive()
{
    let writer = sample_writer();
    let mut receiver = UdpSocket::new();
    receiver.bind(localhost(0)).unwrap();
    let mut sender = UdpSocket::new();
    let destination = localhost(receiver.local_port().unwrap());
    assert_eq!(
        sender.send_to(destination, writer.data()).unwrap(),
        writer.size()
    );

    let mut datagram = receiver.receive().unwrap();
    for _ in 0..100
    {
        if datagram.is_some()
        {
            break;
        }
        tick();
        datagram = receiver.receive().unwrap();
    }
    let datagram = datagram.expect("datagram received");
    assert_eq!(datagram.payload, writer.data());
    assert_ne!(datagram.sender.port, 0);
}

struct Relay
{
    socket:                 UdpSocket,
    server:                 Endpoint,
    client:                 Option<Endpoint>,
    dropped_first_reliable: bool,
}

impl Relay
{
    fn pump(&mut self)
    {
        while let Some(packet) = self.socket.receive().unwrap()
        {
            if packet.sender == self.server
            {
                if let Some(client) = self.client
                {
                    let _ = self.socket.send_to(client, &packet.payload);
                }
                continue;
            }
            self.client = Some(packet.sender);
            let p = &packet.payload;
            if !self.dropped_first_reliable
                && p.len() >= 16
                && p[3] == 4
                && p[12..16] == [0, 0, 0, 0]
            {
                self.dropped_first_reliable = true;
                continue;
            }
            let _ = self.socket.send_to(self.server, &packet.payload);
        }
    }
}

#[test]
fn client_server_through_lossy_relay()
{
    let writer = sample_writer();
    let mut server = Server::with_default_peers(0, "sigmasix-test").unwrap();
    let mut socket = UdpSocket::new();
    socket.bind(localhost(0)).unwrap();
    let relay_endpoint = localhost(socket.local_port().unwrap());
    let mut relay = Relay
    {
        socket,
        server: localhost(server.local_port().unwrap()),
        client: None,
        dropped_first_reliable: false,
    };

    let mut client = Client::new("sigmasix-test").unwrap();
    client.connect(relay_endpoint).unwrap();

    let mut connected = false;
    let mut server_peer = 0;
    for _ in 0..1000
    {
        if connected
        {
            break;
        }
        relay.pump();
        for event in server.poll().unwrap()
        {
            if event.event_type == EventType::Connected
            {
                server_peer = event.peer_id;
            }
        }
        relay.pump();
        connected |= client
            .poll()
            .unwrap()
            .iter()
            .any(|e| e.event_type == EventType::Connected);
        relay.pump();
        if !connected
        {
            tick();
        }
    }
    assert!(connected);
    assert_ne!(server_peer, 0);

    let mut first_writer = PacketWriter::new();
    let mut second_writer = PacketWriter::new();
    assert!(first_writer.write_u8(b'a'));
    assert!(second_writer.write_u8(b'b'));
    assert!(client.send_reliable(&first_writer).unwrap());
    assert!(client.send_reliable(&second_writer).unwrap());
    assert!(client.send_unreliable(&writer).unwrap());

    let mut reliable_messages: Vec<Vec<u8>> = Vec::new();
    let mut got_unreliable = false;
    for _ in 0..1000
    {
        if reliable_messages.len() >= 2 && got_unreliable
        {
            break;
        }
        relay.pump();
        for event in server.poll().unwrap()
        {
            if event.event_type != EventType::Message
            {
                continue;
            }
            match event.delivery
            {
                Delivery::ReliableOrdered => reliable_messages.push(event.data),
                Delivery::UnreliableOrdered => got_unreliable = event.data == writer.data(),
            }
        }
        relay.pump();
        client.poll().unwrap();
        relay.pump();
        if reliable_messages.len() < 2 || !got_unreliable
        {
            tick();
        }
    }
    assert_eq!(reliable_messages.len(), 2);
    assert_eq!(reliable_messages[0], first_writer.data());
    assert_eq!(reliable_messages[1], second_writer.data());
    assert!(got_unreliable);
    assert!(relay.dropped_first_reliable);

    let mut response_writer = PacketWriter::new();
    assert!(response_writer.write_string("ok"));
    assert!(server.send_reliable(server_peer, &response_writer).unwrap());
    let mut received_response = false;
    for _ in 0..1000
    {
        if received_response
        {
            break;
        }
        relay.pump();
        received_response |= client.poll().unwrap().iter().any(|e| {
            e.event_type == EventType::Message
                && e.delivery == Delivery::ReliableOrdered
                && e.data == response_writer.data()
        });
        server.poll().unwrap();
        relay.pump();
        if !received_response
        {
            tick();
        }
    }
    assert!(received_response);
    client.disconnect().unwrap();
    relay.pump();
    server.poll().unwrap();
    relay.pump();

    client.connect(relay_endpoint).unwrap();
    let mut reconnected = false;
    for _ in 0..1000
    {
        if reconnected
        {
            break;
        }
        relay.pump();
        server.poll().unwrap();
        relay.pump();
        reconnected |= client
            .poll()
            .unwrap()
            .iter()
            .any(|e| e.event_type == EventType::Connected);
        relay.pump();
        if !reconnected
        {
            tick();
        }
    }
    assert!(reconnected);
    client.disconnect().unwrap();
    relay.pump();
    server.poll().unwrap();

    let mut rejected = Client::new("wrong-protocol").unwrap();
    rejected.connect(relay_endpoint).unwrap();
    let mut got_rejected = false;
    for _ in 0..1000
    {
        if got_rejected
        {
            break;
        }
        relay.pump();
        server.poll().unwrap();
        relay.pump();
        got_rejected |= rejected
            .poll()
            .unwrap()
            .iter()
            .any(|e| e.event_type == EventType::Disconnected);
        relay.pump();
        if !got_rejected
        {
            tick();
        }
    }
    assert!(got_rejected);
}

/// Stand-in for the C++ `TestRegistry` counters.
#[derive(Default)]
struct Counters
{
    spawned:           Cell<i32>,
    removed:           Cell<i32>,
    received_commands: Cell<i32>,
    applied_snapshots: Cell<i32>,
    replica_states:    RefCell<HashMap<Entity, Vec<u8>>>,
}

fn counted_registry() -> (Registry, Rc<Counters>)
{
    let counters = Rc::new(Counters::default());
    let mut registry = Registry::new();
    let sink = Rc::clone(&counters);
    registry.set_change_listener(move |change| {
        if change.kind == ChangeKind::EntityDestroyed
        {
            sink.removed.set(sink.removed.get() + 1);
        }
    });
    (registry, counters)
}

fn replica_client(counters: &Rc<Counters>) -> EcsReplicationClient
{
    let counters = Rc::clone(counters);
    EcsReplicationClient::new(
        |r, _| r.create(),
        move |_, entity, state| {
            counters
                .replica_states
                .borrow_mut()
                .insert(entity, state.to_vec());
        },
    )
}

fn keyboard(action: InputAction, code: i32) -> InputQuery
{
    InputQuery
    {
        device: InputDevice::Keyboard as u8,
        action: action as u8,
        code,
    }
}

fn wait_until(mut step: impl FnMut() -> bool) -> bool
{
    for _ in 0..1000
    {
        if step()
        {
            return true;
        }
        tick();
    }
    false
}

#[test]
fn ecs_adapters_inputs_and_replication()
{
    let (mut server_registry, server_counters) = counted_registry();
    let (mut client_registry, client_counters) = counted_registry();
    let spawned = Rc::clone(&server_counters);
    let commands = Rc::clone(&server_counters);
    let mut ecs_server = ServerEcsAdapter::with_default_peers(
        0,
        "ecs-test",
        move |r, _| {
            spawned.spawned.set(spawned.spawned.get() + 1);
            r.create()
        },
        move |_, _, event| {
            if PacketReader::new(&event.data).read_u8() == Some(9)
            {
                commands
                    .received_commands
                    .set(commands.received_commands.get() + 1);
            }
        },
        |r, e| r.destroy(e),
    )
    .unwrap();
    let server_port = ecs_server.local_port().unwrap();
    let mut ecs_client = ClientEcsAdapter::new(localhost(server_port), "ecs-test").unwrap();

    assert!(wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client
            .poll(&mut client_registry, |_, _| {})
            .unwrap()
            .iter()
            .any(|e| e.event_type == EventType::Connected)
    }));
    assert_eq!(server_counters.spawned.get(), 1);

    let mut command = PacketWriter::new();
    assert!(command.write_u8(9));
    assert!(ecs_client.send_input(&command).unwrap());
    wait_until(|| {
        if server_counters.received_commands.get() != 0
        {
            return true;
        }
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client.poll(&mut client_registry, |_, _| {}).unwrap();
        server_counters.received_commands.get() != 0
    });
    assert_eq!(server_counters.received_commands.get(), 1);

    let mut snapshot = PacketWriter::new();
    assert!(snapshot.write_u32(42));
    assert_eq!(ecs_server.broadcast_snapshot(&snapshot).unwrap(), 1);
    let mut snapshot_applied = false;
    wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client
            .poll(&mut client_registry, |_, event| {
                if PacketReader::new(&event.data).read_u32() == Some(42)
                {
                    client_counters
                        .applied_snapshots
                        .set(client_counters.applied_snapshots.get() + 1);
                    snapshot_applied = true;
                }
            })
            .unwrap();
        snapshot_applied
    });
    assert!(snapshot_applied);
    assert_eq!(client_counters.applied_snapshots.get(), 1);

    // Networked input relays.
    let mut input_server = EcsRegistryReplicationServer::new();
    let mut input_client = EcsRegistryReplicationClient::new(|r, _| r.create());
    let player_entity = ecs_server
        .entity_for_peer(ecs_client.peer_id())
        .expect("player entity");
    input_client
        .poll(&mut ecs_client, &mut client_registry)
        .unwrap();

    let local = |button: bool, x: f32| InputValue { button, x, y: 0.0 };
    let pressed_query = keyboard(InputAction::Pressed, 32);
    let client_pressed = client_registry.query_input(1, &pressed_query, &local(true, 0.0));
    assert!(client_pressed.is_some_and(|v| !v.button));
    input_client
        .poll(&mut ecs_client, &mut client_registry)
        .unwrap();
    assert!(wait_until(|| {
        input_server
            .poll(&mut ecs_server, &mut server_registry)
            .unwrap();
        input_client
            .poll(&mut ecs_client, &mut client_registry)
            .unwrap();
        server_registry
            .query_input(player_entity, &pressed_query, &InputValue::default())
            .is_some_and(|v| v.button)
    }));

    let down_query = keyboard(InputAction::Down, 68);
    let client_down = client_registry.query_input(1, &down_query, &local(true, 0.0));
    assert!(client_down.is_some_and(|v| !v.button));
    input_client
        .poll(&mut ecs_client, &mut client_registry)
        .unwrap();
    assert!(wait_until(|| {
        input_server
            .poll(&mut ecs_server, &mut server_registry)
            .unwrap();
        input_client
            .poll(&mut ecs_client, &mut client_registry)
            .unwrap();
        server_registry
            .query_input(player_entity, &down_query, &InputValue::default())
            .is_some_and(|v| v.button)
    }));

    let key_event_query = keyboard(InputAction::ScalarEvent, 0);
    let first = client_registry.query_input(1, &key_event_query, &local(false, 65.0));
    assert!(first.is_some_and(|v| v.x == 0.0));
    let second = client_registry.query_input(1, &key_event_query, &local(false, 66.0));
    assert!(second.is_some_and(|v| v.x == 0.0));
    input_client
        .poll(&mut ecs_client, &mut client_registry)
        .unwrap();
    let mut second_key_event = 0.0;
    assert!(wait_until(|| {
        input_server
            .poll(&mut ecs_server, &mut server_registry)
            .unwrap();
        input_client
            .poll(&mut ecs_client, &mut client_registry)
            .unwrap();
        let value =
            server_registry.query_input(player_entity, &key_event_query, &InputValue::default());
        if value.is_some_and(|v| v.x == 65.0)
        {
            let next = server_registry.query_input(
                player_entity,
                &key_event_query,
                &InputValue::default(),
            );
            second_key_event = next.map_or(0.0, |v| v.x);
            return true;
        }
        false
    }));
    assert_eq!(second_key_event, 66.0);

    // Raw entity replication.
    let mut replication_server = EcsReplicationServer::new();
    let mut replication_client = replica_client(&client_counters);
    let initial = vec![
        EcsEntitySnapshot {
            id:    100,
            state: vec![1, 2],
        },
        EcsEntitySnapshot {
            id:    101,
            state: vec![3],
        },
    ];
    replication_server
        .publish(&mut ecs_server, &initial, 1)
        .unwrap();
    wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client
            .poll(&mut client_registry, |r, e| {
                replication_client.apply(r, e);
            })
            .unwrap();
        replication_client.entity_for(100).is_some() && replication_client.entity_for(101).is_some()
    });
    assert!(replication_client.entity_for(100).is_some());
    assert!(replication_client.entity_for(101).is_some());
    assert_eq!(replication_client.last_server_tick(), 1);

    let updated = vec![EcsEntitySnapshot {
        id:    100,
        state: vec![4, 5],
    }];
    replication_server
        .publish(&mut ecs_server, &updated, 2)
        .unwrap();
    let state_of = |client: &EcsReplicationClient, counters: &Counters| {
        client
            .entity_for(100)
            .and_then(|e| counters.replica_states.borrow().get(&e).cloned())
    };
    wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client
            .poll(&mut client_registry, |r, e| {
                replication_client.apply(r, e);
            })
            .unwrap();
        replication_client.entity_for(101).is_none()
            && state_of(&replication_client, &client_counters) == Some(vec![4, 5])
    });
    assert!(replication_client.entity_for(101).is_none());
    assert!(replication_client.entity_for(100).is_some());
    assert_eq!(
        state_of(&replication_client, &client_counters),
        Some(vec![4, 5])
    );
    assert_eq!(replication_client.last_server_tick(), 2);
    assert_eq!(client_counters.removed.get(), 1);

    let oversized = vec![EcsEntitySnapshot {
        id:    102,
        state: vec![0; MAX_MESSAGE_SIZE - 6],
    }];
    let error = replication_server
        .publish(&mut ecs_server, &oversized, 0)
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);

    replication_client.clear(&mut client_registry);
    assert_eq!(client_counters.removed.get(), 2);

    // A late-joining client receives the current entity set.
    let (mut second_registry, second_counters) = counted_registry();
    let mut second_client = ClientEcsAdapter::new(localhost(server_port), "ecs-test").unwrap();
    assert!(wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        second_client
            .poll(&mut second_registry, |_, _| {})
            .unwrap()
            .iter()
            .any(|e| e.event_type == EventType::Connected)
    }));
    assert_eq!(server_counters.spawned.get(), 2);

    let mut second_replication = replica_client(&second_counters);
    replication_server
        .publish(&mut ecs_server, &updated, 3)
        .unwrap();
    wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        ecs_client
            .poll(&mut client_registry, |r, e| {
                replication_client.apply(r, e);
            })
            .unwrap();
        second_client
            .poll(&mut second_registry, |r, e| {
                second_replication.apply(r, e);
            })
            .unwrap();
        second_replication.entity_for(100).is_some()
    });
    assert!(second_replication.entity_for(100).is_some());
    assert_eq!(
        state_of(&second_replication, &second_counters),
        Some(vec![4, 5])
    );
    assert_eq!(second_replication.last_server_tick(), 3);

    ecs_client.disconnect().unwrap();
    second_client.disconnect().unwrap();
    wait_until(|| {
        ecs_server.poll(&mut server_registry).unwrap();
        server_counters.removed.get() >= 2
    });
    assert_eq!(server_counters.removed.get(), 2);
}
