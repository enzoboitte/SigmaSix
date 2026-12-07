use sigma_ecs::{Entity, Registry};

use crate::components::{Projectile, Rigidbody, Transform2D};
use crate::core::system::System;

const DEG2RAD: f32 = std::f32::consts::PI / 180.0;

/// Moves projectiles along their facing angle and destroys them when their life runs out.
#[derive(Default)]
pub struct ProjectileSystem;

impl System for ProjectileSystem
{
    fn fixed_update(&mut self, reg: &mut Registry, dt: f32)
    {
        let mut projectiles: Vec<(Entity, f32)> = Vec::new();
        reg.each::<Projectile, _>(|e, p| projectiles.push((e, p.speed)));

        let mut dead = Vec::new();
        for (e, speed) in projectiles
        {
            if !reg.has::<Transform2D>(e)
            {
                continue;
            }
            let a = reg.get::<Transform2D>(e).angle * DEG2RAD;
            if reg.has::<Rigidbody>(e)
            {
                let rb = reg.get::<Rigidbody>(e);
                rb.vx = a.cos() * speed;
                rb.vy = a.sin() * speed;
            }
            let p = reg.get::<Projectile>(e);
            p.life -= dt;
            if p.life <= 0.0
            {
                dead.push(e);
            }
        }
        for e in dead
        {
            reg.destroy(e);
        }
    }
}
