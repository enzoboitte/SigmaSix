use raylib::ffi::{self};
use sigma_ecs::Registry;

use crate::components::{Enemy, Transform2D};
use crate::core::system::System;
use crate::prefabs::{GRAY, RED};

#[derive(Default)]
pub struct EnemySystem;

impl System for EnemySystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<Enemy>()
        {
            if !r.has::<Transform2D>(e)
            { continue; }

            let health = r.get::<Enemy>(e).health;
            let x      = r.get::<Transform2D>(e).x;
            let y      = r.get::<Transform2D>(e).y;
            let width  = 50.0 * (health as f32 / 100.0);

            unsafe {
                // ffi::TraceLog(
                //     ffi::TraceLogLevel::LOG_TRACE,
                //     format!("Enemy health: {}", health).as_ptr() as *const i8,
                // );
                raylib::ffi::TraceLog(
                    raylib::ffi::TraceLogLevel::LOG_TRACE as i32,
                    c"Enemy health: %d".as_ptr(),
                    health as std::ffi::c_int,
                );
                // Draw a red rectangle at the position of each enemy for de health bar
                ffi::DrawRectangle(x as i32 - 25, y as i32 - 40, width as i32, 5, RED);
                ffi::DrawRectangle(x as i32 - 25, y as i32 - 40, 50, 5, GRAY);
            }
        }
    }
}
