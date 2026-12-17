use nbnetv2::{
    Client, EcsRegistryReplicationServer, Endpoint, EventType, PacketReader, ServerEcsAdapter,
};
use sigma_blueprint::{State, Stats};
use sigma_ecs::{Entity, Registry};
use std::time::{Duration, Instant};

// Same fields as the private game components, without opening a raylib window.
mod components
{
    pub struct Player
    {
        pub health:     i32,
        pub max_health: i32,
    }
    pub struct Transform2D
    {
        pub x: f32,
        pub y: f32,
    }
    pub struct Collider
    {
        pub w:        f32,
        pub h:        f32,
        pub offset_x: f32,
        pub offset_y: f32,
    }
    pub struct Projectile
    {
        pub owner:  u32,
        pub damage: i32,
    }
}
use components::*;

fn spawn(r: &mut Registry, peer: u32) -> Entity
{
    let e = r.create();
    r.add(
        e,
        Player {
            health:     90,
            max_health: 100,
        },
    );
    r.add(
        e,
        Transform2D {
            x: peer as f32 * 40.,
            y: 100.,
        },
    );
    r.add(
        e,
        Collider {
            w:        32.,
            h:        32.,
            offset_x: 0.,
            offset_y: 0.,
        },
    );
    e
}
#[test]
fn automatic_match_on_real_server() -> std::io::Result<()>
{
    let mut server = ServerEcsAdapter::with_default_peers(
        0,
        "duel",
        spawn,
        |_, _, _| {},
        |r, id| r.destroy(id),
    )?;
    sigma_blueprint::sigmasix!(&mut server, "tests/fixtures/duel.yml")?;
    let mut r = Registry::new();
    let mut relay = EcsRegistryReplicationServer::new();
    let ep = Endpoint::new([127, 0, 0, 1], server.local_port()?);
    let mut clients = [Client::new("duel")?, Client::new("duel")?];
    for client in &mut clients
    {
        client.connect(ep)?;
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut hud = [String::new(), String::new()];
    let mut announcement = false;
    while hud.iter().any(String::is_empty) || !announcement
    {
        assert!(
            Instant::now() < deadline,
            "UDP handshake or display timeout"
        );
        relay.poll(&mut server, &mut r)?;
        for (i, c) in clients.iter_mut().enumerate()
        {
            for event in c.poll()?
            {
                if event.event_type != EventType::Message
                {
                    continue;
                }
                assert!(event.data.starts_with(b"SBP1"));
                let mut packet = PacketReader::new(&event.data[4..]);
                let kind = packet.read_u8().unwrap();
                let file = packet.read_string().unwrap();
                let id = packet.read_string().unwrap();
                let text = packet.read_string().unwrap();
                if kind == 1
                {
                    assert_eq!((file.as_str(), id.as_str()), ("match.yml", "status"));
                    hud[i] = text;
                }
                else
                {
                    announcement |= text == "En jeu · 2 joueurs";
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    hud.sort();
    assert_eq!(hud, ["J1 · 2", "J2 · 2"]);
    let state = r.entities_with::<State>()[0];
    assert_eq!(r.get_untracked::<State>(state).phase, "playing");
    let a = server.entity_for_peer(clients[0].peer_id()).unwrap();
    let b = server.entity_for_peer(clients[1].peer_id()).unwrap();
    // A full two-player duel must still admit a third connection.
    let mut observer = Client::new("duel")?;
    observer.connect(ep)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let ghost = loop
    {
        assert!(Instant::now() < deadline, "spectator connection timed out");
        relay.poll(&mut server, &mut r)?;
        for event in observer.poll()?
        {
            assert_ne!(event.event_type, EventType::Message);
        }
        if let Some(id) = server.entity_for_peer(observer.peer_id())
        {
            break id;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(r.get_untracked::<State>(state).spectators, [ghost]);
    assert!(!r.has::<Stats>(ghost));
    let ghost_x = r.get_untracked::<Transform2D>(ghost).x;
    let stray = r.create();
    r.add(
        stray,
        Transform2D {
            x: ghost_x,
            y: 100.,
        },
    );
    r.add(
        stray,
        Collider {
            w:        2.,
            h:        2.,
            offset_x: 0.,
            offset_y: 0.,
        },
    );
    r.add(
        stray,
        Projectile {
            owner:  a,
            damage: 100,
        },
    );
    relay.poll(&mut server, &mut r)?;
    assert!(r.has::<Projectile>(stray));
    assert_eq!(r.get_untracked::<Player>(ghost).health, 90);
    let shot = r.create();
    let x = r.get_untracked::<Transform2D>(b).x;
    r.add(shot, Transform2D { x, y: 100. });
    r.add(
        shot,
        Collider {
            w:        2.,
            h:        2.,
            offset_x: 0.,
            offset_y: 0.,
        },
    );
    r.add(
        shot,
        Projectile {
            owner:  a,
            damage: 100,
        },
    );
    relay.poll(&mut server, &mut r)?;
    assert!(!r.has::<Projectile>(shot));
    assert_eq!(r.get_untracked::<Player>(b).health, 0);
    assert_eq!(r.get_untracked::<Stats>(a).kills, 1);
    assert_eq!(r.get_untracked::<State>(state).phase, "finished");
    assert_eq!(
        r.query_input(b, &Default::default(), &Default::default()),
        Some(Default::default())
    );
    Ok(())
}
