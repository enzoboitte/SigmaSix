//! Port of `src/ecs/systems/player/PlayerControlSystem.hpp`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use raylib::ffi::{self, Color, KeyboardKey};
use sigma_ecs::{Entity, Registry};

use crate::components::{
    Inventory, LocalPlayer, Magazine, MatchPlayer, Player, Projectile, Rigidbody, Transform2D, Weapon,
    WeaponState,
};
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

/// Directions of the projectiles of one shot, in degrees: evenly spread over a
/// `spread`-degree cone centred on `aim` (just `aim` for a single projectile).
fn pellet_angles(aim: f32, pellets: i32, spread: f32) -> impl Iterator<Item = f32>
{
    let n = pellets.max(1);
    (0..n).map(move |i| {
        if n == 1
        { aim }
        else
        { aim - spread / 2.0 + spread * i as f32 / (n - 1) as f32 }
    })
}

/// Advances the weapon by one physics step and returns true when a shot must be fired.
/// A press starts a burst of `burst_size` shots, `1 / fire_rate` apart, that keeps going
/// even if the trigger is released; the next burst can start `burst_delay` after it ends.
fn tick_weapon(w: &Weapon, s: &mut WeaponState, dt: f32, fire: bool, ammo: i32) -> bool
{
    s.cooldown = (s.cooldown - dt).max(0.0);
    if ammo <= 0
    {
        s.burst_left = 0;
        return false;
    }
    if s.burst_left == 0 && fire && s.cooldown <= 0.0
    { s.burst_left = w.burst_size.max(1); }
    if s.burst_left == 0 || s.cooldown > 0.0
    { return false; }

    s.burst_left -= 1;
    s.cooldown = if s.burst_left > 0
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
    /// Local player's (active slot, rounds) at the previous draw, to detect its shots.
    last_rounds:    Option<(usize, i32)>,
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
            // Game keys (rebindable in the settings, see core::keybinds).
            let dx   = (down(KeyboardKey::KEY_D) as i32 - down(KeyboardKey::KEY_A) as i32) as f32;
            let dy   = (down(KeyboardKey::KEY_S) as i32 - down(KeyboardKey::KEY_W) as i32) as f32;
            let fire = self.fire_requested.remove(&e);
            if !r.has::<Rigidbody>(e) || !r.has::<Transform2D>(e)
            { continue; }

            let speed = if r.try_get_untracked::<sigma_blueprint::Stats>(e).is_some_and(|s| s.movement_locked)
            { 0.0 } else { r.get::<Player>(e).speed };
            let rb    = r.get::<Rigidbody>(e);
            rb.vx     = dx * speed;
            rb.vy     = dy * speed;

            let mouse = self.mouse_world(r, e);
            let tr    = r.get::<Transform2D>(e);
            tr.angle  = (mouse.y - tr.y).atan2(mouse.x - tr.x).to_degrees();

            // Unarmed entities still move and aim, they just cannot fire.
            if !r.has::<Weapon>(e) || !r.has::<Magazine>(e) || !r.has::<WeaponState>(e)
            { continue; }
            // Spectators walk around but never shoot.
            if r.try_get_untracked::<MatchPlayer>(e).is_some_and(|m| m.ghost)
            { continue; }

            // Untracked reads: `get` marks the component changed and would resend it.
            let weapon = *r.get_untracked::<Weapon>(e);
            let mag    = *r.get_untracked::<Magazine>(e);
            // No shot while reloading (seen by tick_weapon as an empty magazine), except
            // per-round weapons, which fire the rounds already loaded.
            let ammo   = if mag.reloading && !weapon.reload_per_round
            { 0 }
            else
            { mag.current };
            // WeaponState is not replicated, so a tracked write costs no traffic.
            let shoot = tick_weapon(&weapon, r.get::<WeaponState>(e), dt, fire, ammo);

            if shoot
            {
                const PROJECTILE_SPEED: f32 = 600.0;

                let src  = *r.get::<Transform2D>(e);
                let size = weapon.projectile_size;
                for angle in pellet_angles(src.angle, weapon.pellets, weapon.spread)
                {
                    let p = make_projectile(r, src.x, src.y, size, size, YELLOW);
                    r.add(
                        p,
                        Transform2D
                        {
                            x: src.x,
                            y: src.y,
                            angle,
                            z: layers::PROJECTILE,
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
                }

                // One round per shot, whatever the pellet count; firing stops a reload.
                let mag       = r.get::<Magazine>(e);
                mag.current  -= 1;
                mag.reloading = false;
                r.get::<WeaponState>(e).reload_left = 0.0;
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
            // A shot = fewer rounds with the same weapon in hand (switching is not a shot).
            let slot   = r.try_get_untracked::<Inventory>(e).map_or(0, |i| i.active_slot);
            let rounds = r.try_get_untracked::<Magazine>(e).map(|m| (slot, m.current));
            if let (Some((slot, now)), Some((prev_slot, before))) = (rounds, self.last_rounds)
            {
                if slot == prev_slot && now < before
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
        let w = Weapon
        {
            fire_rate: 10.0,
            burst_size: 3,
            burst_delay: 1.0,
            ..Weapon::default()
        };
        let mut s = WeaponState::default();
        // dt = 0.1: shots 0.1 s apart inside a burst, then 1 s of pause.
        let fired: Vec<usize> = (0..14)
            .filter(|_| tick_weapon(&w, &mut s, 0.1, true, 100))
            .collect();
        assert_eq!(fired, vec![0, 1, 2, 12, 13]);
    }

    #[test]
    fn burst_finishes_after_trigger_release()
    {
        let w = Weapon
        {
            fire_rate: 10.0,
            burst_size: 3,
            ..Weapon::default()
        };
        let mut s = WeaponState::default();
        assert!(tick_weapon(&w, &mut s, 0.1, true, 100));
        assert!(tick_weapon(&w, &mut s, 0.1, false, 100));
        assert!(tick_weapon(&w, &mut s, 0.1, false, 100));
        assert!(!tick_weapon(&w, &mut s, 0.1, false, 100));
    }

    #[test]
    fn pellets_spread_evenly_around_aim()
    {
        let a: Vec<f32> = pellet_angles(90.0, 5, 40.0).collect();
        assert_eq!(a, vec![70.0, 80.0, 90.0, 100.0, 110.0]);
        assert_eq!(pellet_angles(90.0, 1, 40.0).collect::<Vec<_>>(), vec![90.0]);
        assert_eq!(pellet_angles(90.0, 0, 40.0).count(), 1);
    }

    #[test]
    fn no_shot_without_ammo()
    {
        let mut s = WeaponState::default();
        assert!(!tick_weapon(&Weapon::default(), &mut s, 0.1, true, 0));
        assert_eq!(s.burst_left, 0);
    }
}
