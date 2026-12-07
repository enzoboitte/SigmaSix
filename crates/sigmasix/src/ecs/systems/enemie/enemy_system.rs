use raylib::ffi::{self, Color, KeyboardKey};
use sigma_ecs::{Entity, Registry};

use crate::components::Enemy;
use crate::core::system::System;

#[derive(Default)]
pub struct EnemySystem;

impl System for EnemySystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<Enemy>()
        {
            unsafe {
                // Draw a red rectangle at the position of each enemy for de health bar
                ffi::DrawRectangle(100, 100, 50, 10, Color::RED);
            }
        }
    }
}
