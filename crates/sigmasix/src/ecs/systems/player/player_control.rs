//! Port of `src/ecs/systems/player/PlayerControlSystem.hpp`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use raylib::ffi::{self, Color, KeyboardKey};
use sigma_ecs::{Entity, Registry};

use crate::components::{Player, Projectile, Rigidbody, Transform2D};
use crate::core::input;
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::prefabs::{make_projectile, RED};
use crate::scene::camera::SceneCamera;

const YELLOW: Color = Color
{
    r: 253,
    g: 249,
    b: 0,
    a: 255,
};

fn key(k: KeyboardKey) -> i32
{
    k as i32
}

/// Player movement (arrows / WASD) -> Rigidbody velocity, mouse aiming and firing.
#[derive(Default)]
pub struct PlayerControlSystem
{
    pub camera:     Option<Rc<RefCell<SceneCamera>>>,
    fire_requested: HashSet<Entity>,
}

impl PlayerControlSystem
{
    fn mouse_world(&self, r: &Registry, e: Entity) -> ffi::Vector2
    {
        let mouse = input::get_mouse_position(r, e);
        match &self.camera
        {
            Some(cam) => cam.borrow().screen_to_world(mouse),
            None => mouse,
        }
    }
}

impl System for PlayerControlSystem
{
    // One-shot presses are read every frame, then consumed at the next physics step.
    fn update(&mut self, r: &mut Registry, _dt: f32)
    {
        for e in r.entities_with::<Player>()
        {
            if input::is_key_pressed(r, e, key(KeyboardKey::KEY_SPACE))
            {
                self.fire_requested.insert(e);
            }
            let delta = if input::is_key_pressed(r, e, key(KeyboardKey::KEY_H))
            {
                10
            }
            else if input::is_key_pressed(r, e, key(KeyboardKey::KEY_J))
            {
                -10
            }
            else
            {
                0
            };
            let player = r.get::<Player>(e);
            player.health = (player.health + delta).clamp(0, 100);
        }
    }

    fn fixed_update(&mut self, r: &mut Registry, _dt: f32)
    {
        for e in r.entities_with::<Player>()
        {
            let down = |k: KeyboardKey| input::is_key_down(r, e, key(k));
            let dx = ((down(KeyboardKey::KEY_RIGHT) || down(KeyboardKey::KEY_D)) as i32
                - (down(KeyboardKey::KEY_LEFT) || down(KeyboardKey::KEY_A)) as i32)
                as f32;
            let dy = ((down(KeyboardKey::KEY_DOWN) || down(KeyboardKey::KEY_S)) as i32
                - (down(KeyboardKey::KEY_UP) || down(KeyboardKey::KEY_W)) as i32)
                as f32;
            let fire = self.fire_requested.remove(&e);
            if !r.has::<Rigidbody>(e) || !r.has::<Transform2D>(e)
            {
                continue;
            }

            let speed = r.get::<Player>(e).speed;
            let rb = r.get::<Rigidbody>(e);
            rb.vx = dx * speed;
            rb.vy = dy * speed;

            let mouse = self.mouse_world(r, e);
            let tr = r.get::<Transform2D>(e);
            tr.angle = (mouse.y - tr.y).atan2(mouse.x - tr.x).to_degrees();

            if fire
            {
                let src = *r.get::<Transform2D>(e);
                let p = make_projectile(r, src.x, src.y, 8.0, 8.0, YELLOW);
                r.add(
                    p,
                    Transform2D
                    {
                        x:     src.x,
                        y:     src.y,
                        angle: src.angle,
                        z:     0,
                    },
                );
                r.add(
                    p,
                    Projectile
                    {
                        speed: 400.0,
                        life:  2.0,
                        owner: e,
                    },
                );

                if let Some(cam) = &self.camera
                {
                    cam.borrow_mut().add_shake(0.5);
                }
            }
        }
    }

    // Aim line towards the mouse.
    fn draw(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<Player>()
        {
            if r.try_get_untracked::<Transform2D>(e).is_none()
            {
                continue;
            }
            let pos = render_position(r, e);
            let mouse = self.mouse_world(r, e);
            unsafe {
                ffi::DrawLine(
                    pos.x as i32,
                    pos.y as i32,
                    mouse.x as i32,
                    mouse.y as i32,
                    RED,
                );
            }
        }
    }
}
