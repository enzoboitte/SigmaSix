use raylib::ffi::Vector2;

/// Returns the unit vector pointing from `p1` to `p2`.
pub fn get_normalized_direction(p1: Vector2, p2: Vector2) -> Vector2
{
    let mut direction = Vector2
    {
        x: p2.x - p1.x,
        y: p2.y - p1.y,
    };
    let length = (direction.x * direction.x + direction.y * direction.y).sqrt();
    if length > f32::EPSILON
    {
        direction.x /= length;
        direction.y /= length;
    }
    direction
}

/// Returns the angle in radians from `p1` to `p2`, relative to the X axis.
pub fn get_angle_between(p1: Vector2, p2: Vector2) -> f32
{
    (p2.y - p1.y).atan2(p2.x - p1.x)
}
