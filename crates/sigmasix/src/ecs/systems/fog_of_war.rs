//! Port of `src/ecs/systems/FogOfWarSystem.hpp`.

use std::cell::RefCell;
use std::rc::Rc;

use raylib::ffi::{self, Shader, Vector3};
use sigma_ecs::{Entity, Registry};

use crate::components::{FogOfWar, Transform2D, WHITE};
use crate::core::system::System;
use crate::ecs::systems::interpolation::render_position;
use crate::render::shader_manager::ShaderManager;
use crate::scene::camera::SceneCamera;

/// Full-screen fog shader centred on the player's screen position.
pub struct FogOfWarSystem
{
    player: Entity,
    camera: Rc<RefCell<SceneCamera>>,
    shader: Shader,
}

impl FogOfWarSystem
{
    pub fn new(player: Entity, camera: Rc<RefCell<SceneCamera>>) -> Self
    {
        let shader =
            unsafe { ffi::LoadShader(std::ptr::null(), c"assets/shaders/fog_of_war.fs".as_ptr()) };
        if shader.id == 0
        {
            unsafe {
                ffi::TraceLog(
                    ffi::TraceLogLevel::LOG_ERROR as i32,
                    c"Could not load assets/shaders/fog_of_war.fs".as_ptr(),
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

impl Drop for FogOfWarSystem
{
    fn drop(&mut self)
    {
        if self.shader.id != 0
        {
            unsafe { ffi::UnloadShader(self.shader) };
        }
    }
}

impl System for FogOfWarSystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        if self.shader.id == 0
            || !r.has::<Transform2D>(self.player)
            || !r.has::<FogOfWar>(self.player)
        {
            return;
        }

        let p = render_position(r, self.player);
        let fog = *r.get_untracked::<FogOfWar>(self.player);
        let screen = self.camera.borrow().world_to_screen(Vector3
        {
            x: p.x,
            y: p.y,
            z: 0.0,
        });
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
            [screen.x, screen.y],
        );
        ShaderManager::set_float(
            shader,
            ShaderManager::location(shader, "uVisibilityRadius"),
            fog.visibility_radius,
        );
        ShaderManager::set_float(
            shader,
            ShaderManager::location(shader, "uFeather"),
            fog.feather,
        );
        ShaderManager::set_vec4(
            shader,
            ShaderManager::location(shader, "uFogColor"),
            [fog.color.x, fog.color.y, fog.color.z, fog.color.w],
        );

        unsafe {
            ffi::BeginShaderMode(self.shader);
            ffi::DrawRectangle(0, 0, w, h, WHITE);
            ffi::EndShaderMode();
        }
    }
}
