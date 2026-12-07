//! Port of `src/ecs/systems/player/PlayerUISystem.hpp`.

use raylib::ffi;
use sigma_ecs::Registry;

use crate::components::Player;
use crate::core::system::System;
use crate::net::local_player;
use crate::prefabs::{GRAY, RED};

/// Draws the health bar of the player controlled on this machine.
#[derive(Default)]
pub struct PlayerUISystem;

impl System for PlayerUISystem
{
    fn draw_ui(&mut self, r: &mut Registry)
    {
        let Some(player) = local_player(r).and_then(|e| r.try_get_untracked::<Player>(e))
        else
        { return; };
        let pct = player.health as f32 / player.max_health as f32;
        unsafe {
            ffi::DrawRectangle(30, 30, 200, 20, GRAY);
            ffi::DrawRectangle(30, 30, (200.0 * pct) as i32, 20, RED);
        }
    }
}
