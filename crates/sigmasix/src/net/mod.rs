//! Multiplayer layer: one [`EcsAdapter`] whose backend decides how the game runs.
//!
//! - [`Local`]: solo game, no network.
//! - [`Server`]: simulates the world (no draw) and replicates every change to the clients.
//! - [`Client`]: applies the server state, draws it and sends its inputs.
//!
//! Systems are tagged with a [`Role`]; the adapter tells the loop which ones to run.

mod capture;
pub mod codec;

use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use nbnetv2::{
    ClientEcsAdapter, ComponentReader, ComponentWriter, EcsRegistryReplicationClient,
    EcsRegistryReplicationServer, Endpoint, EventType, ServerEcsAdapter,
};
use sigma_ecs::{Entity, Registry};

use crate::components::{LocalPlayer, NetOwner};
use crate::ecs::systems::match_state::MatchRules;
use crate::scene::camera::SceneCamera;
use capture::InputCapture;
use codec::Net;

pub const DEFAULT_PORT: u16 = 7777;
pub const PROTOCOL: &str    = "sigmasix";

/// Client-only entities (camera...) are numbered from here so they never collide
/// with replicated ids, which mirror the server's.
pub const CLIENT_LOCAL_IDS: Entity = 0x8000_0000;

/// What a system does, i.e. where its `fixed_update`/`update` run.
/// `draw`/`draw_ui` run wherever the game renders (local and client).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role
{
    /// Game rules: authoritative, runs on the server (or locally).
    Simulation,
    /// Visual only (camera, HUD, shaders): runs where it's drawn.
    Presentation,
}

/// First player controlled on this machine.
pub fn local_player(r: &Registry) -> Option<Entity>
{ r.entities_with::<LocalPlayer>().into_iter().next() }

enum Sink<'a>
{
    Server(&'a mut EcsRegistryReplicationServer),
    Client(&'a mut EcsRegistryReplicationClient),
}

type Codec = Box<dyn Fn(Sink<'_>) -> io::Result<()>>;
type SpawnPlayer = Rc<dyn Fn(&mut Registry, u32) -> Entity>;

/// Settings shared with the backend.
pub struct NetConfig
{
    codecs: Vec<Codec>,
    spawn:  Option<SpawnPlayer>,
    camera: Option<Rc<RefCell<SceneCamera>>>,
}

impl NetConfig
{
    fn register_server(&self, s: &mut EcsRegistryReplicationServer) -> io::Result<()>
    { self.codecs.iter().try_for_each(|c| c(Sink::Server(s))) }

    fn register_client(&self, c: &mut EcsRegistryReplicationClient) -> io::Result<()>
    {
        self.codecs
            .iter()
            .try_for_each(|codec| codec(Sink::Client(c)))
    }

    /// Creates a player owned by `peer`.
    fn spawn(&self, r: &mut Registry, peer: u32) -> Option<Entity>
    {
        let e = (self.spawn.as_ref()?)(r, peer);
        r.add(e, NetOwner { peer });
        Some(e)
    }
}

/// How the game is connected (or not).
pub trait NetBackend
{
    /// Runs [`Role::Simulation`] updates.
    fn simulates(&self) -> bool;
    /// Draws, and runs [`Role::Presentation`] updates.
    fn renders(&self) -> bool;
    fn start(&mut self, cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>;
    /// Before the updates: receive network state / inputs.
    fn begin_frame(&mut self, _cfg: &NetConfig, _reg: &mut Registry) -> io::Result<()>
    { Ok(()) }
    /// After the updates: send state.
    fn end_frame(&mut self, _cfg: &NetConfig, _reg: &mut Registry) -> io::Result<()>
    { Ok(()) }
    /// The connection is gone for good (client: server unreachable or closed).
    fn lost(&self) -> bool
    { false }
}

pub struct EcsAdapter<B: NetBackend>
{
    backend:    B,
    cfg:        NetConfig,
    next_id:    u8,
    last_error: Option<String>,
}

impl<B: NetBackend> EcsAdapter<B>
{
    pub fn new(backend: B) -> Self
    {
        let mut adapter = Self
        {
            backend,
            cfg: NetConfig
            {
                codecs: Vec::new(),
                spawn:  None,
                camera: None,
            },
            next_id: 1,
            last_error: None,
        };
        adapter.replicate::<NetOwner>();
        adapter
    }

    /// Sends component `T` from the server to the clients. Call in the same order
    /// on every machine (ids are assigned by registration order).
    pub fn replicate<T: Net + Default + 'static>(&mut self) -> &mut Self
    {
        fn encode<T: Net>(v: &T, w: &mut ComponentWriter) -> bool
        { v.write(w) }
        fn decode<T: Net>(r: &mut ComponentReader<'_>, v: &mut T) -> bool
        { T::read(r).map(|x| *v = x).is_some() }

        let id       = self.next_id;
        self.next_id = id.checked_add(1).expect("too many replicated components");
        self.cfg.codecs.push(Box::new(move |sink| match sink
        {
            Sink::Server(s) => s.register_component::<T>(id, encode::<T>, decode::<T>),
            Sink::Client(c) => c.register_component::<T>(id, encode::<T>, decode::<T>),
        }));
        self
    }

    /// Builds a player entity; called for each connecting peer (once in solo, peer 0).
    pub fn spawn_player(&mut self, f: impl Fn(&mut Registry, u32) -> Entity + 'static)
        -> &mut Self
    {
        self.cfg.spawn = Some(Rc::new(f));
        self
    }

    /// Camera used to convert the mouse to world space before sending it.
    pub fn camera(&mut self, camera: Rc<RefCell<SceneCamera>>) -> &mut Self
    {
        self.cfg.camera = Some(camera);
        self
    }

    pub fn start(&mut self, reg: &mut Registry) -> io::Result<()>
    { self.backend.start(&self.cfg, reg) }

    pub fn simulates(&self) -> bool
    { self.backend.simulates() }

    pub fn renders(&self) -> bool
    { self.backend.renders() }

    pub fn lost(&self) -> bool
    { self.backend.lost() }

    pub fn runs(&self, role: Role) -> bool
    {
        match role
        {
            Role::Simulation => self.simulates(),
            Role::Presentation => self.renders(),
        }
    }

    pub fn begin_frame(&mut self, reg: &mut Registry)
    {
        let result = self.backend.begin_frame(&self.cfg, reg);
        self.report(result);
    }

    pub fn end_frame(&mut self, reg: &mut Registry)
    {
        let result = self.backend.end_frame(&self.cfg, reg);
        self.report(result);
    }

    /// Logs an error once until it changes, instead of every frame.
    fn report(&mut self, result: io::Result<()>)
    {
        match result
        {
            Ok(()) => self.last_error = None,
            Err(e) =>
            {
                let msg = e.to_string();
                if self.last_error.as_ref() != Some(&msg)
                { eprintln!("[net] {msg}"); }
                self.last_error = Some(msg);
            }
        }
    }
}

// ── Local ───────────────────────────────────────────────────────────────────

/// Solo game: everything runs here.
#[derive(Default)]
pub struct Local;

impl NetBackend for Local
{
    fn simulates(&self) -> bool
    { true }

    fn renders(&self) -> bool
    { true }

    fn start(&mut self, cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        if let Some(e) = cfg.spawn(reg, 0)
        { reg.add(e, LocalPlayer); }
        Ok(())
    }
}

// ── Server ──────────────────────────────────────────────────────────────────

/// Authoritative server: simulates, never draws, replicates changes to every peer.
pub struct Server
{
    /// Local address to listen on (`0.0.0.0` = every interface).
    address: Endpoint,
    /// Blueprint rules YAML (`tools/blueprint` export) installed at start.
    rules: Option<String>,
    net:   Option<(ServerEcsAdapter, EcsRegistryReplicationServer)>,
    tick:  u32,
}

impl Server
{
    pub fn new(address: Endpoint, rules: Option<String>) -> Self
    {
        Self
        {
            address,
            rules,
            net: None,
            tick: 0,
        }
    }
}

impl NetBackend for Server
{
    fn simulates(&self) -> bool
    { true }

    fn renders(&self) -> bool
    { false }

    fn start(&mut self, cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        let spawn  = cfg.spawn.clone();
        let mut server = ServerEcsAdapter::bind(
            self.address,
            PROTOCOL,
            move |r, peer| {
                let e = match &spawn
                {
                    Some(f) => f(r, peer),
                    None => r.create(),
                };
                r.add(e, NetOwner { peer });
                e
            },
            |_, _, _| {},
            |r, e| r.destroy(e),
            16,
        )?;
        if let Some(path) = &self.rules
        {
            sigma_blueprint::sigmasix!(&mut server, path).map_err(|e| {
                io::Error::new(e.kind(), format!("blueprint `{path}`: {e}"))
            })?;
            // Phase names the waiting room and result screens depend on.
            let doc   = sigma_yaml::load_file(path).map_err(io::Error::other)?;
            let rules = doc.get("rules");
            let e     = reg.create();
            reg.add(
                e,
                MatchRules
                {
                    waiting:  rules.get("waiting").as_string(),
                    starting: rules.get("starting").as_string(),
                    min:      rules.get("min").as_int_or(1).max(0) as u32,
                },
            );
            println!("[net] blueprint rules loaded from {path}");
        }
        let mut replication = EcsRegistryReplicationServer::new();
        cfg.register_server(&mut replication)?;
        println!(
            "[net] server listening on UDP {}:{}",
            std::net::Ipv4Addr::from(self.address.address),
            server.local_port()?
        );
        self.net = Some((server, replication));
        Ok(())
    }

    fn begin_frame(&mut self, _cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        let Some((server, replication)) = &mut self.net
        else
        { return Ok(()); };
        for event in replication.poll(server, reg)?
        {
            match event.event_type
            {
                EventType::Connected => println!("[net] peer {} connected", event.peer_id),
                EventType::Disconnected => println!("[net] peer {} left", event.peer_id),
                EventType::Message =>
                {}
            }
        }
        Ok(())
    }

    fn end_frame(&mut self, _cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        let Some((server, replication)) = &mut self.net
        else
        { return Ok(()); };
        self.tick = self.tick.wrapping_add(1);
        replication.publish(server, reg, self.tick)
    }
}

// ── Client ──────────────────────────────────────────────────────────────────

/// Local-only mailbox. Unlike replicated components it can arrive before LocalPlayer.
#[derive(Default)]
pub struct BlueprintInbox(pub Vec<sigma_blueprint::DisplayMessage>);

/// Displays the server's world and sends local inputs; runs no game rules.
pub struct Client
{
    server:  Endpoint,
    net:     Option<(ClientEcsAdapter, EcsRegistryReplicationClient)>,
    capture: InputCapture,
    inbox:   Option<Entity>,
    lost:    bool,
}

impl Client
{
    pub fn new(server: Endpoint) -> Self
    {
        Self
        {
            server,
            net: None,
            capture: InputCapture::default(),
            inbox: None,
            lost: false,
        }
    }
}

impl NetBackend for Client
{
    fn simulates(&self) -> bool
    { false }

    fn renders(&self) -> bool
    { true }

    fn lost(&self) -> bool
    { self.lost }

    fn start(&mut self, cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        reg.set_next_entity(CLIENT_LOCAL_IDS);
        let client          = ClientEcsAdapter::new(self.server, PROTOCOL)?;
        let mut replication = EcsRegistryReplicationClient::new(|r, id| r.create_with_id(id));
        cfg.register_client(&mut replication)?;
        println!("[net] connecting to {}", self.server);
        self.net = Some((client, replication));
        Ok(())
    }

    fn begin_frame(&mut self, cfg: &NetConfig, reg: &mut Registry) -> io::Result<()>
    {
        let Some((client, replication)) = &mut self.net
        else
        { return Ok(()); };

        // Recorded now, flushed to the server by `poll`.
        if client.connected()
        {
            let camera = cfg.camera.as_ref().map(|c| c.borrow());
            self.capture.capture(reg, camera.as_deref());
        }
        for event in replication.poll(client, reg)?
        {
            match event.event_type
            {
                EventType::Connected => println!("[net] connected as peer {}", client.peer_id()),
                EventType::Disconnected =>
                {
                    println!("[net] disconnected from server");
                    if let Some(id) = self.inbox.take()
                    { reg.destroy(id); }
                    self.lost = true;
                }
                EventType::Message =>
                {
                    if let Some(message) = sigma_blueprint::DisplayMessage::decode(&event.data)
                    {
                        let id = *self.inbox.get_or_insert_with(|| {
                            let id = reg.create();
                            reg.add(id, BlueprintInbox::default());
                            id
                        });
                        reg.get_untracked_mut::<BlueprintInbox>(id).0.push(message);
                    }
                }
            }
        }
        tag_local_player(reg, client.connected().then(|| client.peer_id()));
        Ok(())
    }
}

// Back to the menu: tell the server right away instead of letting it time out.
impl Drop for Client
{
    fn drop(&mut self)
    {
        if let Some((client, _)) = &mut self.net
        { let _ = client.disconnect(); }
    }
}

/// Puts [`LocalPlayer`] on the entity owned by `peer` only.
fn tag_local_player(reg: &mut Registry, peer: Option<u32>)
{
    let mut mine = Vec::new();
    if let Some(peer) = peer
    {
        reg.each::<NetOwner, _>(|e, o| {
            if o.peer == peer
            { mine.push(e); }
        });
    }
    for e in reg.entities_with::<LocalPlayer>()
    {
        if !mine.contains(&e)
        { reg.remove::<LocalPlayer>(e); }
    }
    for e in mine
    {
        if !reg.has::<LocalPlayer>(e)
        { reg.add(e, LocalPlayer); }
    }
}

#[cfg(test)]
mod tests
{
    use std::thread::sleep;
    use std::time::Duration;

    use super::*;
    use crate::components::{Player, Transform2D};
    use crate::core::input;

    fn adapter<B: NetBackend>(backend: B) -> EcsAdapter<B>
    {
        let mut a = EcsAdapter::new(backend);
        a.replicate::<Transform2D>()
            .replicate::<Player>()
            .spawn_player(|r, peer| {
                let e = r.create();
                r.add(
                    e,
                    Transform2D
                    {
                        x: peer as f32,
                        ..Default::default()
                    },
                );
                r.add(e, Player::default());
                e
            });
        a
    }

    #[test]
    fn local_spawns_local_player()
    {
        let mut reg = Registry::new();
        let mut a   = adapter(Local);
        a.start(&mut reg).unwrap();
        let e = local_player(&reg).expect("local player");
        assert_eq!(reg.get_untracked::<NetOwner>(e).peer, 0);
        assert!(a.runs(Role::Simulation) && a.runs(Role::Presentation));
    }

    #[test]
    fn blueprint_messages_reach_each_client_alongside_snapshots()
    {
        use sigma_blueprint::DisplayMessage;

        let mut world = Registry::new();
        let mut server = adapter(Server::new(Endpoint::new([0, 0, 0, 0], 0), Some("../sigma_blueprint/tests/fixtures/arena.yml".into())));
        server.start(&mut world).unwrap();
        let port = server.backend.net.as_ref().unwrap().0.local_port().unwrap();
        let mut clients = [(); 2].map(|_| {
            let mut r = Registry::new();
            let mut client = adapter(Client::new(Endpoint::new([127, 0, 0, 1], port)));
            client.start(&mut r).unwrap();
            (client, r)
        });
        let mut labels = Vec::new();
        for _ in 0..400
        {
            server.begin_frame(&mut world);
            server.end_frame(&mut world);
            labels.clear();
            for (client, r) in &mut clients
            {
                client.begin_frame(r);
                let Some(id) = client.backend.inbox else { continue; };
                let inbox = r.get_untracked::<BlueprintInbox>(id);
                if local_player(r).is_none() || !inbox.0.iter().any(|m| matches!(m, DisplayMessage::Announcement(_)))
                { continue; }
                let mut source = String::new();
                let mut complete = false;
                for message in &inbox.0
                {
                    if let DisplayMessage::Layout { file, chunk, last } = message
                    {
                        assert_eq!(file, "arena_screen.yml");
                        assert!(!complete);
                        if *last { assert!(!source.is_empty()); }
                        source.push_str(chunk);
                        complete = *last;
                    }
                    if let DisplayMessage::Show { file, id, text } = message
                    {
                        assert_eq!((file.as_str(), id.as_str()), ("arena_screen.yml", "status"));
                        assert!(complete);
                        assert!(sigma_ui::Screen::remote_labels(&source).unwrap().find("status").is_some());
                        labels.push(text.clone());
                    }
                }
            }
            if labels.len() == clients.len()
            { break; }
            sleep(Duration::from_millis(5));
        }
        labels.sort();
        assert_eq!(labels, ["Manche 1/3 · J1 · 0 victoires", "Manche 1/3 · J2 · 0 victoires"]);
    }

    #[test]
    fn a_player_who_quits_leaves_at_once()
    {
        let mut server_reg = Registry::new();
        let mut server     = adapter(Server::new(Endpoint::new([0, 0, 0, 0], 0), None));
        server.start(&mut server_reg).unwrap();
        let port = server.backend.net.as_ref().unwrap().0.local_port().unwrap();
        let mut client_reg = Registry::new();
        let mut client     = adapter(Client::new(Endpoint::new([127, 0, 0, 1], port)));
        client.start(&mut client_reg).unwrap();
        for _ in 0..400
        {
            server.begin_frame(&mut server_reg);
            server.end_frame(&mut server_reg);
            client.begin_frame(&mut client_reg);
            if !server_reg.entities_with::<Player>().is_empty()
            { break; }
            sleep(Duration::from_millis(5));
        }
        assert_eq!(server_reg.entities_with::<Player>().len(), 1);

        // Leaving the game (menu, window closed) drops the client.
        drop(client);
        let quit = std::time::Instant::now();
        while !server_reg.entities_with::<Player>().is_empty()
        {
            assert!(quit.elapsed() < Duration::from_millis(500), "not removed at once");
            server.begin_frame(&mut server_reg);
            sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn server_replicates_to_client_and_reads_its_input()
    {
        let mut server_reg = Registry::new();
        let mut server     = adapter(Server::new(Endpoint::new([0, 0, 0, 0], 0), None));
        server.start(&mut server_reg).unwrap();
        let port = server.backend.net.as_ref().unwrap().0.local_port().unwrap();
        assert!(!server.renders() && server.simulates());

        let mut client_reg = Registry::new();
        let mut client     = adapter(Client::new(Endpoint::new([127, 0, 0, 1], port)));
        client.start(&mut client_reg).unwrap();
        assert!(client.renders() && !client.simulates());

        let aim = sigma_ecs::InputQuery
        {
            device: nbnetv2::InputDevice::Mouse as u8,
            action: nbnetv2::InputAction::Vector2 as u8,
            code:   input::MOUSE_WORLD_CODE,
        };
        let mut done = false;
        for _ in 0..400
        {
            server.begin_frame(&mut server_reg);
            // Server-side game logic: move the remote player.
            for e in server_reg.entities_with::<Player>()
            { server_reg.get_mut::<Transform2D>(e).y += 1.0; }
            let remote_aim = server_reg
                .entities_with::<Player>()
                .first()
                .and_then(|&e| server_reg.query_input(e, &aim, &Default::default()));
            server.end_frame(&mut server_reg);

            client.begin_frame(&mut client_reg);
            if let Some(e) = local_player(&client_reg)
            {
                // Mirrored id, client-local ids in their own range.
                assert!(e < CLIENT_LOCAL_IDS);
                let y = client_reg.get_untracked::<Transform2D>(e).y;
                if y > 5.0 && remote_aim.is_some_and(|v| v.x.is_finite())
                {
                    done = true;
                    break;
                }
            }
            sleep(Duration::from_millis(5));
        }
        assert!(
            done,
            "client received the moving player and server got its input"
        );
        assert_eq!(client_reg.create(), CLIENT_LOCAL_IDS);
    }
}
