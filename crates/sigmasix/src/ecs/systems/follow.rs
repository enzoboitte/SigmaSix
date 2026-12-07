use sigma_ecs::{Entity, Registry, NULL_ENTITY};

use crate::components::{FollowTarget, Transform2D};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::net::local_player;

const MIN_SPEED: f32         = 70.0;
const MIN_EFFECT_LENGTH: f32 = 4.0;
const FRACTION_SPEED: f32    = 8.0;

/// Moves follower entities (e.g. the camera) towards their target's render position.
/// A `NULL_ENTITY` target follows the local player.
#[derive(Default)]
pub struct FollowSystem;

impl System for FollowSystem
{
    fn update(&mut self, r: &mut Registry, dt: f32)
    {
        let mut followers: Vec<(Entity, Entity)> = Vec::new();
        r.each::<FollowTarget, _>(|e, f| followers.push((e, f.target)));
        let local = local_player(r).unwrap_or(NULL_ENTITY);

        for (e, target) in followers
        {
            let target = if target == NULL_ENTITY { local } else { target };
            if !r.has::<Transform2D>(e) || !r.has::<Transform2D>(target)
            { continue; }
            let tt       = render_position(r, target);
            let t        = r.get::<Transform2D>(e);
            let (dx, dy) = (tt.x - t.x, tt.y - t.y);
            let length   = (dx * dx + dy * dy).sqrt();
            if length > MIN_EFFECT_LENGTH
            {
                let speed = (FRACTION_SPEED * length).max(MIN_SPEED);
                t.x += dx * speed * dt / length;
                t.y += dy * speed * dt / length;
            }
        }
    }
}
