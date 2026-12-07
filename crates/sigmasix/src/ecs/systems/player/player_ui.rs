//! Port of `src/ecs/systems/player/PlayerUISystem.hpp`.

use raylib::ffi;
use sigma_ecs::Registry;

use crate::components::{Player, Tag};
use crate::core::system::System;
use crate::prefabs::{GRAY, RED};

/// Draws the health bar of every tagged player.
#[derive(Default)]
pub struct PlayerUISystem;

impl System for PlayerUISystem
{
    fn draw_ui(&mut self, r: &mut Registry)
    {
        for e in r.entities_with::<Player>()
        {
            if !r.has::<Tag>(e)
            {
                continue;
            }
            let player = r.get::<Player>(e);
            let pct = player.health as f32 / player.max_health as f32;
            unsafe {
                ffi::DrawRectangle(30, 30, 200, 20, GRAY);
                ffi::DrawRectangle(30, 30, (200.0 * pct) as i32, 20, RED);
            }
        }
    }
}
