use raylib::ffi::{self};
use sigma_ecs::Registry;

use crate::components::{Dead, Enemy, Sprite, Transform2D};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::prefabs::{GRAY, RED};

const BAR_HEIGHT: f32 = 4.0;
const BAR_GAP: f32    = 6.0;

#[derive(Default)]
pub struct EnemySystem;

impl System for EnemySystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<Enemy>()
        {
            // A dead enemy no longer shows its health bar.
            if !r.has::<Transform2D>(e) || r.has::<Dead>(e)
            { continue; }

            let health = r.get_untracked::<Enemy>(e).health.clamp(0, 100);
            let (w, h) = r
                .try_get_untracked::<Sprite>(e)
                .map_or((32.0, 32.0), |s| (s.w, s.h));
            // Same interpolated position as the sprite, so the bar doesn't jitter.
            let pos = render_position(r, e);
            let x   = pos.x - w / 2.0;
            let y   = pos.y - h / 2.0 - BAR_GAP - BAR_HEIGHT;

            // Two non-overlapping rectangles: under the 3D camera, the second of two overlapping
            // quads at the same z is rejected by the depth test.
            let filled = w * health as f32 / 100.0;
            unsafe {
                ffi::DrawRectangleV(
                    ffi::Vector2 { x, y },
                    ffi::Vector2
                    {
                        x: filled,
                        y: BAR_HEIGHT,
                    },
                    RED,
                );
                ffi::DrawRectangleV(
                    ffi::Vector2 { x: x + filled, y },
                    ffi::Vector2
                    {
                        x: w - filled,
                        y: BAR_HEIGHT,
                    },
                    GRAY,
                );
            }
        }
    }
}
