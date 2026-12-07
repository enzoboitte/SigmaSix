#[allow(dead_code)]
mod components;
#[allow(dead_code)]
mod core;
#[allow(dead_code)]
mod ecs;
#[allow(dead_code)]
mod prefabs;
#[allow(dead_code)]
mod render;
#[allow(dead_code)]
mod scene;

use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::rc::Rc;

use raylib::ffi;
use sigma_ecs::{Entity, Registry};
use sigma_ui::Screen;

use crate::components::Transform2D;
use crate::core::config_file::{ConfigFile, SigmaConfig};
use crate::core::system::System;
use crate::ecs::systems::blood_vignette::BloodVignetteSystem;
use crate::ecs::systems::collision::CollisionSystem;
use crate::ecs::systems::dead::DeadSystem;
use crate::ecs::systems::enemie::enemy_system::EnemySystem;
use crate::ecs::systems::fog_of_war::FogOfWarSystem;
use crate::ecs::systems::follow::FollowSystem;
use crate::ecs::systems::interpolation::InterpolationSystem;
use crate::ecs::systems::physics::PhysicsSystem;
use crate::ecs::systems::player::player_control::PlayerControlSystem;
use crate::ecs::systems::player::player_ui::PlayerUISystem;
use crate::ecs::systems::projectile::ProjectileSystem;
use crate::ecs::systems::projectile_hit::ProjectileHitSystem;
use crate::ecs::systems::render::RenderSystem;
use crate::ecs::systems::wall_shadow::WallShadowSystem;
use crate::prefabs::{make_camera, make_enemy, make_player, make_wall};
use crate::scene::camera::SceneCamera;

/// World position of the map's top-left corner: centres the 2560×1792 map on the spawn (400, 300).
const MAP_ORIGIN: ffi::Vector2 = ffi::Vector2
{
    x: 400.0 - 1280.0,
    y: 300.0 - 896.0,
};

type SystemList = Vec<Rc<RefCell<dyn System>>>;

struct Systems
{
    systems:        SystemList,
    shaders_bottom: SystemList,
    shaders:        SystemList,
    shaders_top:    SystemList,
}

impl Systems
{
    /// Lists in the order the C++ iterates them for fixed_update / update.
    fn update_order(&self) -> impl Iterator<Item = &Rc<RefCell<dyn System>>>
    {
        self.systems
            .iter()
            .chain(&self.shaders)
            .chain(&self.shaders_top)
            .chain(&self.shaders_bottom)
    }
}

fn draw_frame(
    reg: &mut Registry,
    camera: &Rc<RefCell<SceneCamera>>,
    s: &Systems,
    pause: &mut Screen,
    map: &mut Screen,
    cfg: &SigmaConfig,
)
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

    camera.borrow_mut().begin();
    map.draw_world(MAP_ORIGIN, 1.0);
    for sys in &s.shaders_bottom
    { sys.borrow_mut().draw(reg); }
    for sys in &s.systems
    { sys.borrow_mut().draw(reg); }
    camera.borrow().end();

    for sys in &s.shaders
    { sys.borrow_mut().draw(reg); }
    for sys in &s.systems
    { sys.borrow_mut().draw_ui(reg); }
    for sys in &s.shaders_top
    { sys.borrow_mut().draw(reg); }

    if pause.visible
    { pause.draw(); }

    unsafe {
        if cfg.debug.show_fps
        { ffi::DrawFPS(10, 10); }
        ffi::EndDrawing();
    }
}

#[allow(clippy::too_many_arguments)]
fn update_loop(
    reg: &mut Registry,
    camera: &Rc<RefCell<SceneCamera>>,
    cam: Entity,
    pause: &mut Screen,
    map: &mut Screen,
    cfg: &SigmaConfig,
    step: f32,
    acc: &mut f32,
    interpolation: &Rc<RefCell<InterpolationSystem>>,
    s: &Systems,
)
{
    // Input
    if unsafe { ffi::IsKeyPressed(ffi::KeyboardKey::KEY_P as i32) }
    { pause.visible = !pause.visible; }

    let dt = if pause.visible
    { 0.0 }
    else
    { unsafe { ffi::GetFrameTime() }.min(0.25) };

    // Fixed update
    *acc += dt;
    while *acc >= step
    {
        for sys in s.update_order()
        { sys.borrow_mut().fixed_update(reg, step); }
        *acc -= step;
    }
    interpolation.borrow_mut().alpha = *acc / step;

    // Update
    for sys in s.update_order()
    { sys.borrow_mut().update(reg, dt); }

    // Camera follow
    if let Some(t) = reg.try_get::<Transform2D>(cam)
    {
        let (x, y) = (t.x, t.y);
        camera.borrow_mut().look_at(x, y);
    }

    // Draw
    draw_frame(reg, camera, s, pause, map, cfg);
}

fn main()
{
    // ── 1. Configuration ────────────────────────────────────────────────────
    let config = ConfigFile::new("assets/config.yml");
    let cfg    = &config.data;

    let title = CString::new(cfg.window.title.clone()).unwrap_or_default();
    unsafe {
        ffi::InitWindow(cfg.window.width, cfg.window.height, title.as_ptr());
        ffi::SetTargetFPS(cfg.window.fps);
        ffi::InitAudioDevice();
        ffi::SetMasterVolume(cfg.audio.volume as f32 / 100.0);
        ffi::SetTraceLogLevel(ffi::TraceLogLevel::LOG_ALL as i32);
    }

    // ── 2. UI ───────────────────────────────────────────────────────────────
    if let Err(e) = sigma_ui::load_styles("assets/ui/styles.yml")
    { eprintln!("UI styles: {e}"); }
    let mut pause = Screen::new("assets/ui/pause_menu.yml");
    pause.set_value("volume", cfg.audio.volume as f32);
    pause.visible = false;

    let mut map = Screen::new("assets/ui/combat_map.yml");

    // Callbacks can't borrow `pause`, so they raise flags handled after draw.
    let quit   = Rc::new(Cell::new(false));
    let resume = Rc::new(Cell::new(false));
    {
        let resume = resume.clone();
        let quit   = quit.clone();
        pause
            .on("Resume", move |_| resume.set(true))
            .on("Quit", move |_| quit.set(true))
            .on("VolumeChanged", |e| unsafe {
                if ffi::IsAudioDeviceReady()
                { ffi::SetMasterVolume(e.value / 100.0); }
            });
    }

    // ── 3. World & Entities ─────────────────────────────────────────────────
    let mut reg = Registry::new();

    let player = make_player(&mut reg, 400.0, 300.0);

    for _ in 0..8
    {
        let x = unsafe { ffi::GetRandomValue(100, 700) };
        let y = unsafe { ffi::GetRandomValue(100, 500) };
        make_enemy(&mut reg, x as f32, y as f32);
    }

    make_wall(&mut reg, 400.0, 580.0, 800.0, 20.0);
    let cam = make_camera(&mut reg, 400.0, 300.0, player);

    // ── 4. Systems ──────────────────────────────────────────────────────────
    let player_control = Rc::new(RefCell::new(PlayerControlSystem::default()));
    let collisions     = Rc::new(RefCell::new(CollisionSystem::new()));
    let interpolation  = Rc::new(RefCell::new(InterpolationSystem::default()));

    let camera = Rc::new(RefCell::new(SceneCamera::new()));
    player_control.borrow_mut().camera = Some(camera.clone());

    let systems: SystemList = vec![
        player_control,
        Rc::new(RefCell::new(ProjectileSystem::default())),
        Rc::new(RefCell::new(PhysicsSystem::new(collisions.clone()))),
        collisions.clone(),
        Rc::new(RefCell::new(ProjectileHitSystem::new(
            collisions.clone(),
            camera.clone(),
        ))),
        interpolation.clone(),
        Rc::new(RefCell::new(FollowSystem::default())),
        Rc::new(RefCell::new(RenderSystem::default())),
        Rc::new(RefCell::new(PlayerUISystem::default())),
        Rc::new(RefCell::new(EnemySystem::default())),
    ];

    let s = Systems
    {
        systems,
        shaders_bottom: vec![Rc::new(RefCell::new(DeadSystem::new(camera.clone())))],
        shaders: vec![
            Rc::new(RefCell::new(FogOfWarSystem::new(player, camera.clone()))),
            Rc::new(RefCell::new(WallShadowSystem::new(player, camera.clone()))),
        ],
        shaders_top: vec![Rc::new(RefCell::new(BloodVignetteSystem::new(
            player,
            camera.clone(),
        )))],
    };

    // ── 5. Game loop ────────────────────────────────────────────────────────
    let step    = 1.0_f32 / 50.0;
    let mut acc = 0.0_f32;

    unsafe { ffi::SetTargetFPS(60) };

    while !unsafe { ffi::WindowShouldClose() } && !quit.get()
    {
        update_loop(
            &mut reg,
            &camera,
            cam,
            &mut pause,
            &mut map,
            cfg,
            step,
            &mut acc,
            &interpolation,
            &s,
        );
        if resume.take()
        { pause.visible = false; }
    }

    // ── 6. Cleanup ──────────────────────────────────────────────────────────
    // Free GPU resources (shaders, UI textures) while the GL context is alive.
    drop(s);
    drop(pause);
    drop(map);
    unsafe {
        ffi::CloseAudioDevice();
        ffi::CloseWindow();
    }
}
