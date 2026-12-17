//! Prefabs = functions that assemble components onto an entity.

pub mod weapons;

use std::collections::BTreeMap;

use rand::Rng;
use raylib::ffi::Color;
use sigma_ecs::{Entity, Registry};

use crate::components::{
    AmmoType, Collider, Enemy, FogOfWar, FollowTarget, Inventory, MinimapMarker, Player, Rigidbody,
    ShaderComponent, ShaderUniform, Sprite, Tag, Transform2D, Wall, WeaponState,
};
use crate::render::layers;

pub const GREEN: Color = Color
{
    r: 0,
    g: 228,
    b: 48,
    a: 255,
};
pub const RED: Color = Color
{
    r: 230,
    g: 41,
    b: 55,
    a: 255,
};
pub const GRAY: Color = Color
{
    r: 130,
    g: 130,
    b: 130,
    a: 255,
};

/// Simplified UUID v4: "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx", optionally prefixed by `prefix-`.
pub fn generate_uuid(prefix: &str) -> String
{
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut rng          = rand::thread_rng();
    let mut u            = [b'-'; 36];
    for (i, c) in u.iter_mut().enumerate()
    {
        if matches!(i, 8 | 13 | 18 | 23)
        { continue; }
        *c = HEX[rng.gen_range(0..16)];
    }
    u[14] = b'4';
    u[19] = HEX[rng.gen_range(8..=11)];
    let u = String::from_utf8(u.to_vec()).expect("ascii");
    if prefix.is_empty()
    { u }
    else
    { format!("{prefix}-{u}") }
}

/// `z`: draw layer (`render::layers`), ignored by collisions.
pub fn make_body(r: &mut Registry, x: f32, y: f32, w: f32, h: f32, c: Color, z: i32) -> Entity
{
    let e = r.create();
    r.add(
        e,
        Transform2D
        {
            x,
            y,
            angle: 0.0,
            z,
        },
    );
    r.add(e, Sprite { color: c, w, h });
    r.add(e, Rigidbody::default());
    r.add(
        e,
        Collider
        {
            w,
            h,
            ..Default::default()
        },
    );
    e
}

pub fn make_player(r: &mut Registry, x: f32, y: f32) -> Entity
{
    let e = make_body(r, x, y, 32.0, 32.0, GREEN, layers::UNIT);
    r.add(
        e,
        Tag
        {
            uuid: generate_uuid("player"),
        },
    );
    r.add(e, Player::default());
    let mut uniforms = BTreeMap::new();
    uniforms.insert("thickness".to_string(), ShaderUniform::Float(3.0));
    r.add(
        e,
        ShaderComponent
        {
            name: "outline".to_string(),
            uniforms,
        },
    );
    r.add(e, FogOfWar::default());
    // Other players are green on the minimap; the local one is drawn as an arrow instead.
    r.add(e, MinimapMarker { color: 0x6fcf6fff, size: 3.0, edge: false });
    
    // Starts with a rifle in hand, a pistol in slot 2 and a shotgun in slot 3.
    let mut inventory = Inventory::default();
    weapons::give_weapon(&mut inventory, AmmoType::Rifle);
    weapons::give_weapon(&mut inventory, AmmoType::Pistol);
    weapons::give_weapon(&mut inventory, AmmoType::Shotgun);
    inventory.reserve[AmmoType::Rifle as usize] = 90;
    inventory.reserve[AmmoType::Pistol as usize] = 36;
    inventory.reserve[AmmoType::Shotgun as usize] = 24;
    if let Some((weapon, magazine)) = inventory.slots[inventory.active_slot]
    {
        r.add(e, weapon);
        r.add(e, magazine);
        r.add(e, WeaponState::default());
    }
    r.add(e, inventory);
    e
}

pub fn make_enemy(r: &mut Registry, x: f32, y: f32) -> Entity
{
    let e = make_body(r, x, y, 32.0, 32.0, RED, layers::UNIT);
    r.add(
        e,
        Tag
        {
            uuid: generate_uuid("enemy"),
        },
    );
    r.get::<Collider>(e).is_trigger = true;
    r.add(e, Enemy { health: 100 });
    e
}

/// A point on the minimap at (x, y), e.g. an airstrike target or a chest seen from afar.
/// `color` is 0xRRGGBBAA, `size` a radius in minimap pixels; `edge` keeps it on the border when far.
#[allow(dead_code)] // first users: airstrike and chests
pub fn make_marker(r: &mut Registry, x: f32, y: f32, color: u32, size: f32, edge: bool) -> Entity
{
    let e = r.create();
    r.add(e, Transform2D { x, y, ..Default::default() });
    r.add(e, MinimapMarker { color, size, edge });
    e
}

pub fn make_wall(r: &mut Registry, x: f32, y: f32, w: f32, h: f32) -> Entity
{
    let e = make_body(r, x, y, w, h, GRAY, layers::WALL);
    r.add(
        e,
        Tag
        {
            uuid: generate_uuid("wall"),
        },
    );
    r.get::<Rigidbody>(e).is_kinematic = true;
    r.add(e, Wall);
    e
}

pub fn make_camera(r: &mut Registry, x: f32, y: f32, target: Entity) -> Entity
{
    let e = r.create();
    r.add(
        e,
        Tag
        {
            uuid: generate_uuid("camera"),
        },
    );
    r.add(
        e,
        Transform2D
        {
            x,
            y,
            angle: 0.0,
            z: 0,
        },
    );
    r.add(
        e,
        FollowTarget
        {
            target,
            smoothing: 0.0,
        },
    );
    e
}

pub fn make_projectile(r: &mut Registry, x: f32, y: f32, w: f32, h: f32, c: Color) -> Entity
{
    let e = make_body(r, x, y, w, h, c, layers::PROJECTILE);
    r.add(
        e,
        Tag
        {
            uuid: generate_uuid("projectile"),
        },
    );
    r.get::<Collider>(e).is_trigger = true;
    e
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn uuid_format()
    {
        let u = generate_uuid("");
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!("89ab".contains(&u[19..20]));
        assert!(generate_uuid("player").starts_with("player-"));
    }
}
