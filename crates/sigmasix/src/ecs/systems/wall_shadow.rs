//! Port of `src/ecs/systems/WallShadowSystem.hpp`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use raylib::ffi::{self, Shader, ShaderUniformDataType, Vector3};
use sigma_ecs::{Entity, Registry};

use crate::components::{Collider, Transform2D, Wall, WHITE};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::render::shader_manager::ShaderManager;
use crate::scene::camera::SceneCamera;

pub const MAX_WALLS: usize = 64;

/// Full-screen shader casting shadows from walls relative to the player.
pub struct WallShadowSystem
{
    player: Entity,
    camera: Rc<RefCell<SceneCamera>>,
    shader: Shader,
}

impl WallShadowSystem
{
    pub fn new(player: Entity, camera: Rc<RefCell<SceneCamera>>) -> Self
    {
        let shader = unsafe {
            ffi::LoadShader(std::ptr::null(), c"assets/shaders/wall_shadows.fs".as_ptr())
        };
        if shader.id == 0
        {
            unsafe {
                ffi::TraceLog(
                    ffi::TraceLogLevel::LOG_ERROR as i32,
                    c"Could not load assets/shaders/wall_shadows.fs".as_ptr(),
                );
            }
        }
        Self
        {
            player,
            camera,
            shader,
        }
    }
}

impl Drop for WallShadowSystem
{
    fn drop(&mut self)
    {
        if self.shader.id != 0
        {
            unsafe { ffi::UnloadShader(self.shader) };
        }
    }
}

impl System for WallShadowSystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        if self.shader.id == 0 || !r.has::<Transform2D>(self.player)
        {
            return;
        }

        let camera = self.camera.borrow();
        let p = render_position(r, self.player);
        let player_screen = camera.world_to_screen(Vector3
        {
            x: p.x,
            y: p.y,
            z: 0.0,
        });

        let mut entities = Vec::new();
        r.each::<Wall, _>(|e, _| entities.push(e));

        let mut walls = [0.0f32; MAX_WALLS * 4];
        let mut angles = [0.0f32; MAX_WALLS];
        let mut count = 0usize;
        for e in entities
        {
            if count >= MAX_WALLS
            {
                break;
            }
            if !r.has::<Transform2D>(e) || !r.has::<Collider>(e)
            {
                continue;
            }
            let angle = r.get_untracked::<Transform2D>(e).angle;
            let c = *r.get_untracked::<Collider>(e);
            let pos = render_position(r, e);
            let screen = camera.world_to_screen(Vector3
            {
                x: pos.x + c.offset_x,
                y: pos.y + c.offset_y,
                z: 0.0,
            });

            walls[count * 4] = screen.x;
            walls[count * 4 + 1] = screen.y;
            walls[count * 4 + 2] = c.w * 0.5 * camera.zoom;
            walls[count * 4 + 3] = c.h * 0.5 * camera.zoom;
            angles[count] = angle.to_radians();
            count += 1;
        }

        let (w, h) = unsafe { (ffi::GetScreenWidth(), ffi::GetScreenHeight()) };
        let shader = &self.shader;

        ShaderManager::set_vec2(
            shader,
            ShaderManager::location(shader, "uResolution"),
            [w as f32, h as f32],
        );
        ShaderManager::set_pixel_scale(shader);
        ShaderManager::set_vec2(
            shader,
            ShaderManager::location(shader, "uPlayerScreenPosition"),
            [player_screen.x, player_screen.y],
        );
        ShaderManager::set_vec4(
            shader,
            ShaderManager::location(shader, "uShadowColor"),
            [0.0, 0.0, 0.0, 1.0],
        );
        ShaderManager::set_int(
            shader,
            ShaderManager::location(shader, "uWallCount"),
            count as i32,
        );
        if count > 0
        {
            unsafe {
                ffi::SetShaderValueV(
                    *shader,
                    ShaderManager::location(shader, "uWalls"),
                    walls.as_ptr() as *const c_void,
                    ShaderUniformDataType::SHADER_UNIFORM_VEC4 as i32,
                    count as i32,
                );
                ffi::SetShaderValueV(
                    *shader,
                    ShaderManager::location(shader, "uWallAngles"),
                    angles.as_ptr() as *const c_void,
                    ShaderUniformDataType::SHADER_UNIFORM_FLOAT as i32,
                    count as i32,
                );
            }
        }

        unsafe {
            ffi::BeginShaderMode(self.shader);
            ffi::DrawRectangle(0, 0, w, h, WHITE);
            ffi::EndShaderMode();
        }
    }
}
