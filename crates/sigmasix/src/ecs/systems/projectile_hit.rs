use std::cell::RefCell;
use std::ffi::CString;
use std::rc::Rc;

use raylib::ffi::{Vector2, Vector3};
use sigma_ecs::{Entity, Registry, NULL_ENTITY};

use crate::components::{Dead, Enemy, Projectile, Tag, Transform2D, Wall};
use crate::core::system::System;
use crate::core::utils::get_normalized_direction;
use crate::ecs::systems::collision::{CollisionEvent, CollisionSystem};
use crate::scene::camera::SceneCamera;

/// Applies projectile damage to enemies on collision begin and destroys the projectile.
pub struct ProjectileHitSystem
{
    collisions: Rc<RefCell<CollisionSystem>>,
    camera:     Rc<RefCell<SceneCamera>>,
}

impl ProjectileHitSystem
{
    #[allow(dead_code)]
    pub const KNOCKBACK_FORCE: f32 = 80.0;
    #[allow(dead_code)]
    pub const KNOCKBACK_DURATION: f32 = 0.2;

    pub fn new(collisions: Rc<RefCell<CollisionSystem>>, camera: Rc<RefCell<SceneCamera>>) -> Self
    { Self { collisions, camera } }
}

fn trace_debug(msg: String)
{
    if let Ok(msg) = CString::new(msg)
    {
        unsafe {
            raylib::ffi::TraceLog(
                raylib::ffi::TraceLogLevel::LOG_DEBUG as i32,
                c"%s".as_ptr(),
                msg.as_ptr(),
            );
        }
    }
}

impl System for ProjectileHitSystem
{
    fn fixed_update(&mut self, r: &mut Registry, _dt: f32)
    {
        let events: Vec<CollisionEvent>             = self.collisions.borrow().events().to_vec();
        let mut projectiles_to_destroy: Vec<Entity> = Vec::new();

        for event in events
        {
            if !event.began
            { continue; }

            let (projectile, target) = if r.has::<Projectile>(event.a)
            { (event.a, event.b) }
            else if r.has::<Projectile>(event.b)
            { (event.b, event.a) }
            else
            { (NULL_ENTITY, NULL_ENTITY) };

            if r.has::<Dead>(target)
            { continue; }
            if projectile == NULL_ENTITY
            { continue; }
            let (owner, damage) = {
                let p = r.get::<Projectile>(projectile);
                (p.owner, p.damage)
            };
            if owner == target
            { continue; }

            if r.has::<Enemy>(target)
            {
                let health = {
                    let enemy    = r.get::<Enemy>(target);
                    enemy.health = (enemy.health - damage).max(0);
                    enemy.health
                };
                let uuid = r.get::<Tag>(target).uuid.clone();
                trace_debug(format!("Hit enemy, uuid: {uuid}, health: {health}"));

                if health <= 0
                {
                    let t_target = r.get_mut::<Transform2D>(target);
                    let t_owner  = r.get_mut::<Transform2D>(owner);

                    let mut dead = Dead::default();
                    dead.blood_trail.world_position = Vector3
                    {
                        x: t_target.x,
                        y: t_target.y,
                        z: 0.0,
                    };
                    dead.blood_trail.intensity = 1.0;
                    dead.blood_trail.direction = get_normalized_direction(
                        Vector2
                        {
                            x: t_owner.x,
                            y: t_owner.y,
                        },
                        Vector2
                        {
                            x: t_target.x,
                            y: t_target.y,
                        },
                    );
                    dead.owner  = owner;
                    dead.target = target;
                    drop(t_target);
                    drop(t_owner);

                    self.camera.borrow_mut().add_shake(1.);

                    // The DeadSystem destroys the enemy after the blood trail animation.
                    r.add::<Dead>(target, dead);
                }

                projectiles_to_destroy.push(projectile);
            }
            else if r.has::<Wall>(target)
            { projectiles_to_destroy.push(projectile); }
        }

        for projectile in projectiles_to_destroy
        {
            if r.has::<Projectile>(projectile)
            { r.destroy(projectile); }
        }
    }
}
