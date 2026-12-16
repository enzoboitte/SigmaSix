//! Components = pure data, no logic.

use std::collections::BTreeMap;

use raylib::ffi::{Color, Vector2, Vector3, Vector4};
use sigma_ecs::{Entity, NULL_ENTITY};

pub const WHITE: Color = Color
{
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

#[derive(Debug, Clone, Default)]
pub struct Tag
{
    pub uuid: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Transform2D
{
    pub x:     f32,
    pub y:     f32,
    pub angle: f32,
    pub z:     i32,
}

/// Position at the previous physics step.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreviousTransform2D
{
    pub x: f32,
    pub y: f32,
}

/// Interpolated position used for rendering.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderTransform2D
{
    pub x:     f32,
    pub y:     f32,
    pub angle: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Sprite
{
    pub color: Color,
    pub w:     f32,
    pub h:     f32,
}

impl Default for Sprite
{
    fn default() -> Self
    {
        Self
        {
            color: WHITE,
            w:     32.0,
            h:     32.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Rigidbody
{
    pub vx:            f32,
    pub vy:            f32,
    pub mass:          f32,
    pub gravity_scale: f32,
    pub drag:          f32,
    pub is_kinematic:  bool,
}

impl Default for Rigidbody
{
    fn default() -> Self
    {
        Self
        {
            vx:            0.0,
            vy:            0.0,
            mass:          1.0,
            gravity_scale: 0.0,
            drag:          0.0,
            is_kinematic:  false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Collider
{
    pub w:          f32,
    pub h:          f32,
    pub offset_x:   f32,
    pub offset_y:   f32,
    pub is_trigger: bool,
}

impl Default for Collider
{
    fn default() -> Self
    {
        Self
        {
            w:          32.0,
            h:          32.0,
            offset_x:   0.0,
            offset_y:   0.0,
            is_trigger: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Player
{
    pub max_health: i32,
    pub health:     i32,
    pub speed:      f32,
}

impl Default for Player
{
    fn default() -> Self
    {
        Self
        {
            max_health: 100,
            health:     90,
            speed:      200.0,
        }
    }
}

/// `smoothing == 0` means glued to the target.
#[derive(Debug, Clone, Copy)]
pub struct FollowTarget
{
    pub target:    Entity,
    pub smoothing: f32,
}

impl Default for FollowTarget
{
    fn default() -> Self
    {
        Self
        {
            target:    NULL_ENTITY,
            smoothing: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Projectile
{
    pub speed: f32,
    pub life:  f32,
    pub owner:  Entity,
    pub damage: i32,
}

impl Default for Projectile
{
    fn default() -> Self
    {
        Self
        {
            speed:  400.0,
            life:   2.0,
            owner:  NULL_ENTITY,
            damage: 0,
        }
    }
}

/// Kind of ammunition a weapon uses; also indexes `Inventory::reserve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AmmoType
{
    #[default]
    Pistol,
    Rifle,
    Shotgun,
}

pub const AMMO_TYPE_COUNT: usize = 3;

#[derive(Debug, Clone, Copy)]
pub struct Weapon
{
    pub ammo_type:   AmmoType,
    pub damage:      i32,
    /// Distance travelled by a projectile before it disappears, in world units.
    pub range:       f32,
    /// Shots per second inside a burst.
    pub fire_rate:   f32,
    /// Seconds left before the next shot.
    pub cooldown:    f32,
    /// Seconds between the end of a burst and the next one.
    pub burst_delay: f32,
    /// Number of shots in a burst (1 = automatic weapon).
    pub burst_size:  i32,
    /// Shots remaining in the current burst.
    pub burst_left:  i32,
}

impl Default for Weapon
{
    fn default() -> Self
    {
        Self
        {
            ammo_type:   AmmoType::Pistol,
            damage:      10,
            range:       800.0,
            fire_rate:   5.0,
            cooldown:    0.0,
            burst_delay: 0.2,
            burst_size:  1,
            burst_left:  0,
        }
    }
}

/// Magazine of the weapon in hand: rounds left and capacity.
#[derive(Debug, Clone, Copy, Default)]
pub struct Magazine
{
    pub current: i32,
    pub max:     i32,
}

/// Weapons carried by a player. The weapon in hand lives in the entity's
/// `Weapon` and `Magazine` components; its slot is only written back on switch.
#[derive(Debug, Clone, Default)]
pub struct Inventory
{
    pub active_slot: usize,
    pub slots:       [Option<(Weapon, Magazine)>; 3],
    /// Spare rounds, indexed by `AmmoType as usize`.
    pub reserve:     [i32; AMMO_TYPE_COUNT],
}

#[derive(Debug, Clone, Copy)]
pub struct FogOfWar
{
    pub visibility_radius: f32,
    pub feather:           f32,
    pub color:             Vector4,
}

impl Default for FogOfWar
{
    fn default() -> Self
    {
        Self
        {
            visibility_radius: 250.0,
            feather:           70.0,
            color:             Vector4
            {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                w: 0.9,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ShaderUniform
{
    Float(f32),
    Vec2(Vector2),
    Vec4(Vector4),
}

#[derive(Debug, Clone, Default)]
pub struct ShaderComponent
{
    pub name:     String,
    pub uniforms: BTreeMap<String, ShaderUniform>,
}

#[derive(Debug, Clone, Copy)]
pub struct ShaderBloodTrail
{
    pub world_position: Vector3,
    pub intensity:      f32,
    pub seed:           f32,
    pub age:            f32,
    pub direction:      Vector2,
}

impl Default for ShaderBloodTrail
{
    fn default() -> Self
    {
        Self
        {
            world_position: Vector3
            {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            intensity:      0.0,
            seed:           0.0,
            age:            0.0,
            direction:      Vector2 { x: 0.0, y: 0.0 },
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Wall;

#[derive(Debug, Clone, Copy, Default)]
pub struct Tree
{
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Enemy
{
    pub health: i32,
}

impl Default for Enemy
{
    fn default() -> Self
    { Self { health: 100 } }
}

#[derive(Debug, Clone, Copy)]
pub struct Dead
{
    pub blood_trail: ShaderBloodTrail,
    pub target:      Entity,
    pub owner:       Entity,
    pub is_launch:   bool,
}

impl Default for Dead
{
    fn default() -> Self
    {
        Self
        {
            blood_trail: ShaderBloodTrail::default(),
            target:      NULL_ENTITY,
            owner:       NULL_ENTITY,
            is_launch:   false,
        }
    }
}

/// Peer that owns (controls) this entity. `0` = local player of a solo game.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetOwner
{
    pub peer: u32,
}

/// Marks the player controlled on this machine (camera, HUD, fog...). Never replicated.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalPlayer;

// ── Network codecs (see `net::codec`) ──────────────────────────────────────
use crate::net::codec::Net;
use crate::net_struct;

net_struct!(NetOwner { peer });
net_struct!(Tag { uuid });
net_struct!(Transform2D { x, y, angle, z });
net_struct!(Sprite { color, w, h });
net_struct!(Collider {
    w,
    h,
    offset_x,
    offset_y,
    is_trigger
});
net_struct!(Player {
    max_health,
    health,
    speed
});
net_struct!(Enemy { health });
net_struct!(Wall {});
net_struct!(Tree { opacity });
net_struct!(FogOfWar {
    visibility_radius,
    feather,
    color
});
net_struct!(ShaderComponent { name, uniforms });
net_struct!(ShaderBloodTrail {
    world_position,
    intensity,
    seed,
    age,
    direction
});
net_struct!(Dead {
    blood_trail,
    target,
    owner,
    is_launch
});
net_struct!(Projectile {
    speed,
    life,
    owner,
    damage
});
net_struct!(Magazine { current, max });
net_struct!(Weapon {
    ammo_type,
    damage,
    range,
    fire_rate,
    cooldown,
    burst_delay,
    burst_size,
    burst_left
});
net_struct!(Inventory {
    active_slot,
    slots,
    reserve
});

impl Net for AmmoType
{
    fn write(&self, w: &mut nbnetv2::ComponentWriter) -> bool
    { w.write_u8(*self as u8) }

    fn read(r: &mut nbnetv2::ComponentReader<'_>) -> Option<Self>
    {
        Some(match r.read_u8()?
        {
            0 => Self::Pistol,
            1 => Self::Rifle,
            2 => Self::Shotgun,
            _ => return None,
        })
    }
}

impl Net for ShaderUniform
{
    fn write(&self, w: &mut nbnetv2::ComponentWriter) -> bool
    {
        match self
        {
            Self::Float(v) => w.write_u8(0) && v.write(w),
            Self::Vec2(v) => w.write_u8(1) && v.write(w),
            Self::Vec4(v) => w.write_u8(2) && v.write(w),
        }
    }

    fn read(r: &mut nbnetv2::ComponentReader<'_>) -> Option<Self>
    {
        Some(match r.read_u8()?
        {
            0 => Self::Float(f32::read(r)?),
            1 => Self::Vec2(Vector2::read(r)?),
            2 => Self::Vec4(Vector4::read(r)?),
            _ => return None,
        })
    }
}
