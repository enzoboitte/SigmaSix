//! Port of `src/ecs/systems/player/PlayerControlSystem.hpp`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use raylib::ffi::{self, Color, KeyboardKey};
use sigma_ecs::{Entity, Registry};

use crate::components::{LocalPlayer, Magazine, Player, Projectile, Rigidbody, Transform2D, Weapon};
use crate::core::input;
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::prefabs::{make_projectile, RED};
use crate::render::layers;
use crate::scene::camera::SceneCamera;

const YELLOW: Color = Color
{
    r: 253,
    g: 249,
    b: 0,
    a: 255,
};

fn key(k: KeyboardKey) -> i32
{ k as i32 }

/// Advances the weapon by one physics step and returns true when a shot must be fired.
/// A press starts a burst of `burst_size` shots, `1 / fire_rate` apart, that keeps going
/// even if the trigger is released; the next burst can start `burst_delay` after it ends.
fn tick_weapon(w: &mut Weapon, dt: f32, fire: bool, ammo: i32) -> bool
{
    w.cooldown = (w.cooldown - dt).max(0.0);
    if ammo <= 0
    {
        w.burst_left = 0;
        return false;
    }
    if w.burst_left == 0 && fire && w.cooldown <= 0.0
    { w.burst_left = w.burst_size.max(1); }
    if w.burst_left == 0 || w.cooldown > 0.0
    { return false; }

    w.burst_left -= 1;
    w.cooldown = if w.burst_left > 0
    {
        // fire_rate <= 0 means no delay between the shots of a burst.
        if w.fire_rate > 0.0
        { 1.0 / w.fire_rate }
        else
        { 0.0 }
    }
    else
    { w.burst_delay };
    true
}

/// Player movement (arrows / WASD) -> Rigidbody velocity, mouse aiming and firing.
#[derive(Default)]
pub struct PlayerControlSystem
{
    pub camera:     Option<Rc<RefCell<SceneCamera>>>,
    fire_requested: HashSet<Entity>,
    /// Local player's rounds at the previous draw, to detect its shots.
    last_rounds:    Option<i32>,
}

impl PlayerControlSystem
{
    fn mouse_world(&self, r: &Registry, e: Entity) -> ffi::Vector2
    {
        let camera = self.camera.as_ref().map(|c| c.borrow());
        input::get_mouse_world_position(r, e, camera.as_deref())
    }
}

impl System for PlayerControlSystem
{
    // Fire input is read every frame, then consumed at the next physics step.
    fn update(&mut self, r: &mut Registry, _dt: f32)
    {
        for e in r.entities_with::<Player>()
        {
            if input::is_key_down(r, e, key(KeyboardKey::KEY_SPACE))
            { self.fire_requested.insert(e); }
            let delta = if input::is_key_pressed(r, e, key(KeyboardKey::KEY_H))
            { 10 }
            else if input::is_key_pressed(r, e, key(KeyboardKey::KEY_J))
            { -10 }
            else
            { 0 };
            let player    = r.get::<Player>(e);
            player.health = (player.health + delta).clamp(0, 100);
        }
    }

    fn fixed_update(&mut self, r: &mut Registry, dt: f32)
    {
        for e in r.entities_with::<Player>()
        {
            let down = |k: KeyboardKey| input::is_key_down(r, e, key(k));
            let dx   = ((down(KeyboardKey::KEY_RIGHT) || down(KeyboardKey::KEY_D)) as i32
                - (down(KeyboardKey::KEY_LEFT) || down(KeyboardKey::KEY_A)) as i32)
                as f32;
            let dy = ((down(KeyboardKey::KEY_DOWN) || down(KeyboardKey::KEY_S)) as i32
                - (down(KeyboardKey::KEY_UP) || down(KeyboardKey::KEY_W)) as i32)
                as f32;
            let fire = self.fire_requested.remove(&e);
            if !r.has::<Rigidbody>(e) || !r.has::<Transform2D>(e)
            { continue; }

            let speed = r.get::<Player>(e).speed;
            let rb    = r.get::<Rigidbody>(e);
            rb.vx     = dx * speed;
            rb.vy     = dy * speed;

            let mouse = self.mouse_world(r, e);
            let tr    = r.get::<Transform2D>(e);
            tr.angle  = (mouse.y - tr.y).atan2(mouse.x - tr.x).to_degrees();

            // Unarmed entities still move and aim, they just cannot fire.
            if !r.has::<Weapon>(e) || !r.has::<Magazine>(e)
            { continue; }

            // Untracked reads: `get` marks the component changed and would resend it every tick.
            let ammo = r.get_untracked::<Magazine>(e).current;
            let idle = {
                let w = r.get_untracked::<Weapon>(e);
                w.cooldown <= 0.0 && w.burst_left == 0
            };
            if idle && !fire
            { continue; }

            let (shoot, weapon) = {
                let w = r.get::<Weapon>(e);
                (tick_weapon(w, dt, fire, ammo), *w)
            };

            if shoot
            {
                const PROJECTILE_SPEED: f32 = 600.0;

                let src = *r.get::<Transform2D>(e);
                let p   = make_projectile(r, src.x, src.y, 8.0, 8.0, YELLOW);
                r.add(
                    p,
                    Transform2D
                    {
                        x:     src.x,
                        y:     src.y,
                        angle: src.angle,
                        z:     layers::PROJECTILE,
                    },
                );
                r.add(
                    p,
                    Projectile
                    {
                        speed:  PROJECTILE_SPEED,
                        life:   weapon.range / PROJECTILE_SPEED,
                        owner:  e,
                        damage: weapon.damage,
                    },
                );

                r.get::<Magazine>(e).current -= 1;
            }
        }
    }

    // Shot feedback and aim line, for the player controlled on this machine.
    fn draw_overlay(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<LocalPlayer>()
        {
            // Draw runs only where the game is displayed (client or solo), unlike
            // fixed_update which runs on the server: shake here so the shooter sees it.
            // shortcut: any drop of rounds counts as a shot, revisit when weapon switching lands.
            let rounds = r.try_get_untracked::<Magazine>(e).map(|m| m.current);
            if let (Some(now), Some(before)) = (rounds, self.last_rounds)
            {
                if now < before
                {
                    if let Some(cam) = &self.camera
                    { cam.borrow_mut().add_shake(0.5); }
                }
            }
            self.last_rounds = rounds;

            if r.try_get_untracked::<Transform2D>(e).is_none()
            { continue; }
            let pos   = render_position(r, e);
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

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn burst_fires_burst_size_shots_then_waits_burst_delay()
    {
        let mut w = Weapon
        {
            fire_rate: 10.0,
            burst_size: 3,
            burst_delay: 1.0,
            ..Weapon::default()
        };
        // dt = 0.1: shots 0.1 s apart inside a burst, then 1 s of pause.
        let fired: Vec<usize> = (0..14).filter(|_| tick_weapon(&mut w, 0.1, true, 100)).collect();
        assert_eq!(fired, vec![0, 1, 2, 12, 13]);
    }

    #[test]
    fn burst_finishes_after_trigger_release()
    {
        let mut w = Weapon
        {
            fire_rate: 10.0,
            burst_size: 3,
            ..Weapon::default()
        };
        assert!(tick_weapon(&mut w, 0.1, true, 100));
        assert!(tick_weapon(&mut w, 0.1, false, 100));
        assert!(tick_weapon(&mut w, 0.1, false, 100));
        assert!(!tick_weapon(&mut w, 0.1, false, 100));
    }

    #[test]
    fn no_shot_without_ammo()
    {
        let mut w = Weapon::default();
        assert!(!tick_weapon(&mut w, 0.1, true, 0));
        assert_eq!(w.burst_left, 0);
    }
}
