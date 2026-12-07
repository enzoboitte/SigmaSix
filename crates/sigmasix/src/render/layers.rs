//! World draw order, defined in one place.
//!
//! The world camera has the depth test off: drawings are stacked in the order they are issued
//! (painter's algorithm), the higher the layer, the more on top. Entities use `Transform2D::z`,
//! the combat map uses the `Z:` key of each element (default 0) on the same axis.
//! Gameplay (collisions, projectiles) ignores this axis: x and y only.
//!
//! Frame order (`draw_frame`):
//! 1. map elements with `Z < BLOOD` (ground, tile layers, decor)
//! 2. blood trails
//! 3. map elements with `BLOOD <= Z < CORPSE`
//! 4. entities sorted by z (corpses, projectiles, units, walls)
//! 5. map elements with `CORPSE <= Z < OVERLAY` (tree canopies, roofs: above entities)
//! 6. world overlays (aim line, health bars)
//! 7. map elements with `Z >= OVERLAY`

/// Default `Z` of the map elements.
pub const MAP_GROUND:   i32 = 0;
/// Blood trails of dead entities.
pub const BLOOD:        i32 = 100;
/// Dead entities, under the living ones.
pub const CORPSE:       i32 = 200;
pub const PROJECTILE:   i32 = 300;
/// Players and enemies.
pub const UNIT:         i32 = 400;
pub const WALL:         i32 = 500;
/// Map elements drawn above every entity (tree canopies, roofs).
pub const MAP_OVERHEAD: i32 = 600;
/// Aim line, health bars.
pub const OVERLAY:      i32 = 700;
