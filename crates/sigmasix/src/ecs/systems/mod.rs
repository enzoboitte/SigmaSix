//! ECS systems ported from the C++ `src/ecs/systems/` directory.
//!
//! Each system lives in its own submodule (`ecs/systems/<name>.rs`).
pub mod blood_vignette;
pub mod collision;
pub mod dead;
pub mod enemie;
pub mod fog_of_war;
pub mod follow;
pub mod interpolation;
pub mod match_result;
pub mod minimap;
pub mod physics;
pub mod player;
pub mod player_under_tree;
pub mod projectile;
pub mod projectile_hit;
pub mod render;
pub mod wall_shadow;
