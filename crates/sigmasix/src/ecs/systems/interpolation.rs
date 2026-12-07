use raylib::prelude::Vector2;
use sigma_ecs::{Entity, Registry};

use crate::components::{PreviousTransform2D, RenderTransform2D, Transform2D};
use crate::core::system::System;

/// Interpolated render position if available, otherwise the physics position.
pub fn render_position(reg: &Registry, e: Entity) -> Vector2
{
    if let Some(rt) = reg.try_get_untracked::<RenderTransform2D>(e)
    {
        return Vector2::new(rt.x, rt.y);
    }
    let t = reg.get_untracked::<Transform2D>(e);
    Vector2::new(t.x, t.y)
}

/// Smooths rendering between two physics steps (50 Hz physics, 60 FPS render).
/// `alpha = acc / step`, provided by the main loop.
pub struct InterpolationSystem
{
    pub alpha: f32,
}

impl Default for InterpolationSystem
{
    fn default() -> Self
    {
        Self { alpha: 1.0 }
    }
}

impl System for InterpolationSystem
{
    fn update(&mut self, reg: &mut Registry, _dt: f32)
    {
        let alpha = self.alpha;
        for e in reg.entities_with::<Transform2D>()
        {
            let t = *reg.get_untracked::<Transform2D>(e);
            let mut rt = RenderTransform2D
            {
                x:     t.x,
                y:     t.y,
                angle: t.angle,
            };
            if let Some(p) = reg.try_get_untracked::<PreviousTransform2D>(e)
            {
                rt.x = p.x + (t.x - p.x) * alpha;
                rt.y = p.y + (t.y - p.y) * alpha;
            }
            reg.add(e, rt);
        }
    }
}
