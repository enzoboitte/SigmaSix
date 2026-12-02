//! ECS systems ported from the C++ `src/ecs/systems/` directory.
//!
//! Each system lives in its own submodule (`ecs/systems/<name>.rs`).
pub mod interpolation;
pub mod collision;
pub mod physics;
pub mod projectile;
pub mod projectile_hit;
pub mod follow;
pub mod render;
pub mod player;
pub mod dead;
pub mod fog_of_war;
pub mod wall_shadow;
pub mod blood_vignette;
