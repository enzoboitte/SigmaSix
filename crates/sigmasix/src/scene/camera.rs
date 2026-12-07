//! Scene camera built on `Camera3D` (port of `src/scene/Camera.hpp`).

use rand::Rng;
use raylib::ffi::{self, Camera3D, CameraProjection, Vector2, Vector3};

#[derive(Debug, Clone, Copy)]
pub struct SceneCamera
{
    /// Looked-at point (world).
    pub x:           f32,
    pub y:           f32,
    /// Looked-at layer.
    pub z:           f32,
    /// Camera -> target distance.
    pub distance:    f32,
    /// Ortho: zoom; perspective: ignored.
    pub zoom:        f32,
    /// Perspective: vertical field of view (degrees).
    pub fov:         f32,
    /// true = perspective, false = orthographic.
    pub perspective: bool,

    shake_time:    f32,
    shake_max:     f32,
    /// Camera of the current frame (with shake).
    active_camera: Camera3D,
}

impl Default for SceneCamera
{
    fn default() -> Self
    {
        Self
        {
            x:             0.0,
            y:             0.0,
            z:             0.0,
            distance:      500.0,
            zoom:          1.0,
            fov:           60.0,
            perspective:   false,
            shake_time:    0.0,
            shake_max:     0.0,
            active_camera: zero_camera(),
        }
    }
}

fn zero_camera() -> Camera3D
{
    let v = Vector3
    {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    Camera3D
    {
        position:   v,
        target:     v,
        up:         v,
        fovy:       0.0,
        projection: 0,
    }
}

impl SceneCamera
{
    pub fn new() -> Self
    { Self::default() }

    pub fn look_at(&mut self, px: f32, py: f32)
    {
        self.x = px;
        self.y = py;
    }

    /// Builds the base 3D camera.
    pub fn base_camera_3d(&self) -> Camera3D
    {
        let fovy = if self.perspective
        { self.fov }
        else
        { screen_height() / self.zoom };
        Camera3D
        {
            position: Vector3
            {
                x: self.x,
                y: self.y,
                z: -self.z - self.distance,
            },
            target: Vector3
            {
                x: self.x,
                y: self.y,
                z: -self.z,
            },
            up: Vector3
            {
                x: 0.0,
                y: -1.0,
                z: 0.0,
            },
            fovy,
            projection: if self.perspective
            { CameraProjection::CAMERA_PERSPECTIVE as i32 }
            else
            { CameraProjection::CAMERA_ORTHOGRAPHIC as i32 },
        }
    }

    /// Call instead of `BeginMode2D`.
    pub fn begin(&mut self)
    {
        let mut cam = self.base_camera_3d();

        if self.shake_time > 0.0
        {
            let intensity = (self.shake_time / self.shake_max) * 5.0;
            let mut rng   = rand::thread_rng();
            let ox        = (rng.gen_range(-100..100) as f32 / 100.0) * intensity * self.shake_max;
            let oy        = (rng.gen_range(-100..100) as f32 / 100.0) * intensity * self.shake_max;
            cam.position.x += ox;
            cam.position.y += oy;
            cam.target.x += ox;
            cam.target.y += oy;

            self.shake_time -= 1.0 / 60.0;
            if self.shake_time < 0.0
            { self.shake_time = 0.0; }
        }

        self.active_camera = cam;
        unsafe {
            ffi::BeginMode3D(cam);
            // Every 2D draw gets its own depth from rlgl, reset at each batch flush: with the depth
            // test on, what shows depended on flushes (shaders...). Order = `render::layers`.
            ffi::rlDisableDepthTest();
        }
    }

    pub fn end(&self)
    { unsafe { ffi::EndMode3D() }; }

    /// World -> screen projection, including the current frame's shake.
    pub fn world_to_screen(&self, position: Vector3) -> Vector2
    { unsafe { ffi::GetWorldToScreen(position, self.active_camera) } }

    /// Screen -> world position (layer z=0, ortho only).
    pub fn screen_to_world(&self, s: Vector2) -> Vector2
    {
        let sw = screen_width();
        let sh = screen_height();
        self.screen_to_world_with(s, sw, sh)
    }

    fn screen_to_world_with(&self, s: Vector2, sw: f32, sh: f32) -> Vector2
    {
        let view_h = sh / self.zoom;
        let view_w = sw / self.zoom;
        Vector2
        {
            x: self.x + (s.x - sw / 2.0) * (view_w / sw),
            y: self.y + (s.y - sh / 2.0) * (view_h / sh),
        }
    }

    /// Layer z -> GPU depth (bigger z = closer to the camera).
    pub fn depth(layer: f32) -> f32
    { -layer }

    pub fn add_shake(&mut self, intensity: f32)
    {
        if intensity <= 0.0
        { return; }
        self.shake_max  = intensity;
        self.shake_time = intensity;
    }
}

fn screen_width() -> f32
{ unsafe { ffi::GetScreenWidth() as f32 } }

fn screen_height() -> f32
{ unsafe { ffi::GetScreenHeight() as f32 } }

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn screen_to_world_centre_and_zoom()
    {
        let mut c = SceneCamera::new();
        c.look_at(10.0, 20.0);
        c.zoom = 2.0;
        let p  = c.screen_to_world_with(Vector2 { x: 400.0, y: 300.0 }, 800.0, 600.0);
        assert_eq!((p.x, p.y), (10.0, 20.0));
        let p = c.screen_to_world_with(Vector2 { x: 800.0, y: 600.0 }, 800.0, 600.0);
        assert_eq!((p.x, p.y), (210.0, 170.0));
    }
}
