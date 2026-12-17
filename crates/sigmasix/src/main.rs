#[allow(dead_code)]
mod components;
#[allow(dead_code)]
mod core;
#[allow(dead_code)]
mod ecs;

mod menu;
#[allow(dead_code)]
mod net;
#[allow(dead_code)]
mod prefabs;
#[allow(dead_code)]
mod render;
#[allow(dead_code)]
mod scene;

use std::cell::RefCell;
use std::ffi::CString;
use std::rc::Rc;

use raylib::ffi;
use sigma_ecs::{Entity, Registry, NULL_ENTITY};
use sigma_ui::Screen;

use crate::components::{
    Collider, Dead, Enemy, FogOfWar, Inventory, Magazine, MatchResult, MinimapMarker, Player, Projectile,
    ShaderComponent,
    Sprite, Tag, Transform2D, Wall, Weapon,
};
use crate::core::config_file::{ConfigFile, SigmaConfig};
use crate::core::system::System;
use crate::ecs::systems::blood_vignette::BloodVignetteSystem;
use crate::ecs::systems::collision::CollisionSystem;
use crate::ecs::systems::dead::DeadSystem;
use crate::ecs::systems::enemie::enemy_system::EnemySystem;
use crate::ecs::systems::fog_of_war::FogOfWarSystem;
use crate::ecs::systems::follow::FollowSystem;
use crate::ecs::systems::interpolation::InterpolationSystem;
use crate::ecs::systems::minimap::MinimapSystem;
use crate::ecs::systems::physics::PhysicsSystem;
use crate::ecs::systems::player::inventory::InventorySystem;
use crate::ecs::systems::player::player_control::PlayerControlSystem;
use crate::ecs::systems::player::player_ui::PlayerUISystem;
use crate::ecs::systems::player_under_tree::PlayerUnderTree;
use crate::ecs::systems::projectile::ProjectileSystem;
use crate::ecs::systems::projectile_hit::ProjectileHitSystem;
use crate::ecs::systems::render::RenderSystem;
use crate::ecs::systems::wall_shadow::WallShadowSystem;
use crate::ecs::systems::match_result::MatchResultSystem;
use crate::menu::{Choice, Menu, PauseMenu, ResultScreen};
use crate::net::{Client, EcsAdapter, Local, NetBackend, Role, Server, DEFAULT_PORT};
use crate::prefabs::{make_camera, make_enemy, make_player, make_wall};
use crate::render::layers;
use crate::scene::camera::SceneCamera;

/// World position of the map's top-left corner: centres the 2560×1792 map on the spawn (400, 300).
const MAP_ORIGIN: ffi::Vector2 = ffi::Vector2
{
    x: 400.0 - 1280.0,
    y: 300.0 - 896.0,
};

type SystemList = Vec<(Role, Rc<RefCell<dyn System>>)>;

struct Systems
{
    systems:        SystemList,
    shaders_bottom: SystemList,
    shaders:        SystemList,
    shaders_top:    SystemList,
}

impl Systems
{
    /// Lists in the order the C++ iterates them for fixed_update / update,
    /// keeping only the systems this machine runs.
    fn update_order<'a, B: NetBackend>(
        &'a self,
        net: &'a EcsAdapter<B>,
    ) -> impl Iterator<Item = &'a Rc<RefCell<dyn System>>>
    {
        self.systems
            .iter()
            .chain(&self.shaders)
            .chain(&self.shaders_top)
            .chain(&self.shaders_bottom)
            .filter(|(role, _)| net.runs(*role))
            .map(|(_, sys)| sys)
    }
}

fn each(list: &SystemList) -> impl Iterator<Item = &Rc<RefCell<dyn System>>>
{ list.iter().map(|(_, sys)| sys) }

fn draw_frame(
    reg: &mut Registry,
    camera: &Rc<RefCell<SceneCamera>>,
    s: &Systems,
    pause: &mut PauseMenu,
    result: &mut ResultScreen,
    map: &RefCell<Screen>,
    cfg: &SigmaConfig,
) -> Option<End>
{
    unsafe {
        ffi::BeginDrawing();
        ffi::ClearBackground(ffi::Color
        {
            r: 30,
            g: 30,
            b: 40,
            a: 255,
        });
    }

    let mut map = map.borrow_mut();
    camera.borrow_mut().begin();
    // Order described in `render::layers` (no depth test: later = on top).
    map.draw_world_layers(MAP_ORIGIN, 1.0, ..layers::BLOOD);
    for sys in each(&s.shaders_bottom)
    { sys.borrow_mut().draw(reg); }
    map.draw_world_layers(MAP_ORIGIN, 1.0, layers::BLOOD..layers::CORPSE);
    for sys in each(&s.systems)
    { sys.borrow_mut().draw(reg); }
    map.draw_world_layers(MAP_ORIGIN, 1.0, layers::CORPSE..layers::OVERLAY);
    for sys in each(&s.systems)
    { sys.borrow_mut().draw_overlay(reg); }
    map.draw_world_layers(MAP_ORIGIN, 1.0, layers::OVERLAY..);
    camera.borrow().end();

    for sys in each(&s.shaders)
    { sys.borrow_mut().draw(reg); }
    for sys in each(&s.systems)
    { sys.borrow_mut().draw_ui(reg); }
    for sys in each(&s.shaders_top)
    { sys.borrow_mut().draw(reg); }

    let end = result.draw().or(pause.draw().then_some(End::Menu));

    unsafe {
        if cfg.debug.show_fps
        { ffi::DrawFPS(10, 10); }
        ffi::EndDrawing();
    }
    end
}

#[allow(clippy::too_many_arguments)]
fn update_loop<B: NetBackend>(
    reg: &mut Registry,
    net: &mut EcsAdapter<B>,
    camera: &Rc<RefCell<SceneCamera>>,
    cam: Entity,
    pause: &mut PauseMenu,
    result: &mut ResultScreen,
    map: &RefCell<Screen>,
    cfg: &SigmaConfig,
    step: f32,
    acc: &mut f32,
    interpolation: &Rc<RefCell<InterpolationSystem>>,
    s: &Systems,
) -> Option<End>
{
    // Network in: server state (client) / remote inputs (server)
    net.begin_frame(reg);

    // Input
    if net.renders()
    {
        // The result screen replaces the pause menu once the match is over.
        if result.input(reg)
        { pause.open = false; }
        else
        { pause.input(); }
    }

    // Only a solo game stops: a server keeps running for the others.
    let dt = if pause.open && net.simulates()
    { 0.0 }
    else
    { unsafe { ffi::GetFrameTime() }.min(0.25) };

    // Fixed update
    *acc += dt;
    while *acc >= step
    {
        for sys in s.update_order(net)
        { sys.borrow_mut().fixed_update(reg, step); }
        *acc -= step;
    }
    interpolation.borrow_mut().alpha = *acc / step;

    // Update
    for sys in s.update_order(net)
    { sys.borrow_mut().update(reg, dt); }

    // Network out: changed state to every client (server)
    net.end_frame(reg);

    if !net.renders()
    {
        // Headless: raylib still needs a frame to keep its timing and events going.
        unsafe {
            ffi::BeginDrawing();
            ffi::EndDrawing();
        }
        return None;
    }

    // Camera follow
    if let Some(t) = reg.try_get::<Transform2D>(cam)
    {
        let (x, y) = (t.x, t.y);
        camera.borrow_mut().look_at(x, y);
    }

    // Draw
    draw_frame(reg, camera, s, pause, result, map, cfg)
}

/// How a game ended.
#[derive(PartialEq)]
enum End
{
    /// Pause menu "Quit", result screen "Main menu", lost connection: back to the main menu.
    Menu,
    /// Result screen "Replay": the same game mode starts again.
    Replay,
    /// Window closed.
    Exit,
}

/// `game` (menu) | `game solo` | `game host [ip] [port] [rules.yml]` | `game join <ip> [port]`
fn main()
{
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port              = |i: usize| {
        args.get(i)
            .map(|p| p.parse().expect("invalid port"))
            .unwrap_or(DEFAULT_PORT)
    };
    let config = ConfigFile::new("assets/config.yml");
    let cfg    = &config.data;
    match args.first().map(String::as_str)
    {
        None =>
        {
            open_window(cfg, true);
            let mut menu = Menu::boot();
            loop
            {
                let end = match menu.run()
                {
                    Choice::Campaign => play_again(|| Local, cfg),
                    Choice::Join(endpoint) => play_again(|| Client::new(endpoint), cfg),
                    Choice::Quit => break,
                };
                if end == End::Exit
                { break; }
            }
        }
        Some("solo") =>
        {
            open_window(cfg, true);
            menu::load_settings();
            play(Local, cfg);
        }
        Some("host") =>
        {
            // Any order: `.yml`/`.yaml` = Blueprint rules, an IPv4 = listen address, else the port.
            let (mut ip, mut port, mut rules) = ("0.0.0.0", DEFAULT_PORT, None);
            for arg in &args[1..]
            {
                if arg.ends_with(".yml") || arg.ends_with(".yaml")
                { rules = Some(arg.clone()); }
                else if arg.parse::<std::net::Ipv4Addr>().is_ok()
                { ip = arg; }
                else
                { port = arg.parse().expect("invalid port"); }
            }
            let address = nbnetv2::Endpoint::from_ipv4(ip, port).expect("invalid IPv4 address");
            open_window(cfg, false);
            play(Server::new(address, rules), cfg);
        }
        Some("join") =>
        {
            let ip       = args.get(1).map_or("127.0.0.1", String::as_str);
            let endpoint = nbnetv2::Endpoint::from_ipv4(ip, port(2)).expect("invalid IPv4 address");
            open_window(cfg, true);
            menu::load_settings();
            play_again(|| Client::new(endpoint), cfg);
        }
        Some(other) =>
        {
            eprintln!(
                "unknown mode `{other}`\nusage: game [solo | host [ip] [port] [rules.yml] | join <ip> [port]]"
            );
            std::process::exit(2);
        }
    }
    unsafe {
        ffi::CloseAudioDevice();
        ffi::CloseWindow();
    }
}

fn load_styles()
{
    if let Err(e) = sigma_ui::load_styles("assets/ui/styles.yml")
    { eprintln!("UI styles: {e}"); }
}

fn open_window(cfg: &SigmaConfig, renders: bool)
{
    let title = CString::new(cfg.window.title.clone()).unwrap_or_default();
    unsafe {
        // The server keeps a (hidden) window: shaders and raylib timing need a GL context.
        ffi::SetConfigFlags(if renders
        { ffi::ConfigFlags::FLAG_WINDOW_RESIZABLE as u32 }
        else
        { ffi::ConfigFlags::FLAG_WINDOW_HIDDEN as u32 });
        ffi::InitWindow(cfg.window.width, cfg.window.height, title.as_ptr());
        ffi::SetWindowMinSize(640, 360);
        // Esc goes back in the menus (and can be a bound key): it must not close the game.
        ffi::SetExitKey(0);
        ffi::SetTargetFPS(60);
        ffi::InitAudioDevice();
        ffi::SetMasterVolume(cfg.audio.volume as f32 / 100.0);
        ffi::SetTraceLogLevel(ffi::TraceLogLevel::LOG_ALL as i32);
    }
    load_styles();
}

/// Plays, and plays again with a new backend as long as the player picks "Replay".
fn play_again<B: NetBackend>(backend: impl Fn() -> B, cfg: &SigmaConfig) -> End
{
    loop
    {
        let end = play(backend(), cfg);
        if end != End::Replay
        { return end; }
    }
}

fn play<B: NetBackend>(backend: B, cfg: &SigmaConfig) -> End
{
    let mut net = EcsAdapter::new(backend);

    // ── 2. UI ───────────────────────────────────────────────────────────────
    let mut pause = PauseMenu::new(if net.simulates()
    { "QUITTER LA PARTIE" }
    else
    { "QUITTER LE SERVEUR" });

    let mut result = ResultScreen::new();

    let map = Rc::new(RefCell::new(Screen::new("assets/ui/combat_map.yml")));

    // ── 3. Network ──────────────────────────────────────────────────────────
    let camera = Rc::new(RefCell::new(SceneCamera::new()));

    // Components sent from the server to the clients (same order everywhere).
    net.replicate::<Tag>()
        .replicate::<Transform2D>()
        .replicate::<Sprite>()
        .replicate::<Collider>()
        .replicate::<Player>()
        .replicate::<Enemy>()
        .replicate::<Wall>()
        .replicate::<Dead>()
        .replicate::<Projectile>()
        .replicate::<ShaderComponent>()
        .replicate::<FogOfWar>()
        .replicate::<Magazine>()
        .replicate::<Weapon>()
        .replicate::<Inventory>()
        .replicate::<MinimapMarker>()
        .replicate::<MatchResult>()
        .spawn_player(|r, peer| make_player(r, 400.0 + 40.0 * peer as f32, 300.0))
        .camera(camera.clone());

    // ── 4. World & Entities ─────────────────────────────────────────────────
    let mut reg = Registry::new();
    if let Err(e) = net.start(&mut reg)
    {
        eprintln!("[net] {e}");
        return End::Menu;
    }

    // The world is built where it's simulated; clients receive it.
    if net.simulates()
    {
        for _ in 0..8
        {
            let x = unsafe { ffi::GetRandomValue(100, 700) };
            let y = unsafe { ffi::GetRandomValue(100, 500) };
            make_enemy(&mut reg, x as f32, y as f32);
        }
        make_wall(&mut reg, 400.0, 580.0, 800.0, 20.0);
    }
    // The camera is local to each screen and follows the local player.
    let cam = if net.renders()
    { make_camera(&mut reg, 400.0, 300.0, NULL_ENTITY) }
    else
    { NULL_ENTITY };

    // ── 5. Systems ──────────────────────────────────────────────────────────
    use Role::{Presentation, Simulation};

    let player_control = Rc::new(RefCell::new(PlayerControlSystem::default()));
    let collisions     = Rc::new(RefCell::new(CollisionSystem::new()));
    let interpolation  = Rc::new(RefCell::new(InterpolationSystem::default()));

    player_control.borrow_mut().camera = Some(camera.clone());

    let systems: SystemList = vec![
        (
            Simulation,
            Rc::new(RefCell::new(InventorySystem::default())),
        ),
        (Simulation, player_control),
        (
            Simulation,
            Rc::new(RefCell::new(MatchResultSystem)),
        ),
        (
            Simulation,
            Rc::new(RefCell::new(ProjectileSystem::default())),
        ),
        (
            Simulation,
            Rc::new(RefCell::new(PhysicsSystem::new(collisions.clone()))),
        ),
        (Simulation, collisions.clone()),
        (
            Simulation,
            Rc::new(RefCell::new(ProjectileHitSystem::new(
                collisions.clone(),
                camera.clone(),
            ))),
        ),
        (Presentation, interpolation.clone()),
        (Presentation, Rc::new(RefCell::new(FollowSystem::default()))),
        (Presentation, Rc::new(RefCell::new(RenderSystem::default()))),
        (
            Presentation,
            Rc::new(RefCell::new(PlayerUISystem::new("assets/ui/hud.yml"))),
        ),
        (
            Presentation,
            Rc::new(RefCell::new(MinimapSystem::new(map.clone(), MAP_ORIGIN))),
        ),
        (Presentation, Rc::new(RefCell::new(EnemySystem::default()))),
        (
            Presentation,
            Rc::new(RefCell::new(PlayerUnderTree::new(map.clone()))),
        ),
    ];

    let s = Systems
    {
        systems,
        shaders_bottom: vec![(
            Simulation,
            Rc::new(RefCell::new(DeadSystem::new(camera.clone()))),
        )],
        shaders: vec![
            (
                Presentation,
                Rc::new(RefCell::new(FogOfWarSystem::new(camera.clone()))),
            ),
            (
                Presentation,
                Rc::new(RefCell::new(WallShadowSystem::new(camera.clone()))),
            ),
        ],
        shaders_top: vec![(
            Presentation,
            Rc::new(RefCell::new(BloodVignetteSystem::new(camera.clone()))),
        )],
    };

    // ── 6. Game loop ────────────────────────────────────────────────────────
    let step    = 1.0_f32 / 50.0;
    let mut acc = 0.0_f32;

    let end = loop
    {
        if unsafe { ffi::WindowShouldClose() }
        { break End::Exit; }
        if net.lost()
        { break End::Menu; }
        let quit = update_loop(
            &mut reg,
            &mut net,
            &camera,
            cam,
            &mut pause,
            &mut result,
            &map,
            cfg,
            step,
            &mut acc,
            &interpolation,
            &s,
        );
        if let Some(end) = quit
        { break end; }
    };

    // ── 7. Cleanup ──────────────────────────────────────────────────────────
    // Free GPU resources (shaders, UI textures) while the GL context is alive.
    drop(s);
    drop(pause);
    drop(result);
    drop(map);
    end
}
