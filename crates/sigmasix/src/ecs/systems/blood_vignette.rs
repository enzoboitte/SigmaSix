//! Port of `src/ecs/systems/BloodVignetteSystem.hpp`.

use std::cell::RefCell;
use std::rc::Rc;

use raylib::ffi::{self, Shader};
use sigma_ecs::{Entity, Registry};

use crate::components::{Player, Transform2D, WHITE};
use crate::core::system::System;
use crate::render::shader_manager::ShaderManager;
use crate::scene::camera::SceneCamera;

const MAX_INTENSITY: f32 = 0.3;

/// Full-screen red vignette whose intensity grows as the player loses health.
pub struct BloodVignetteSystem
{
    player:    Entity,
    #[allow(dead_code)]
    camera:    Rc<RefCell<SceneCamera>>,
    shader:    Shader,
    elapsed:   f32,
    intensity: f32,
}

impl BloodVignetteSystem
{
    pub fn new(player: Entity, camera: Rc<RefCell<SceneCamera>>) -> Self
    {
        let shader = unsafe {
            ffi::LoadShader(
                std::ptr::null(),
                c"assets/shaders/blood_vignette.fs".as_ptr(),
            )
        };
        if shader.id == 0
        {
            unsafe {
                ffi::TraceLog(
                    ffi::TraceLogLevel::LOG_ERROR as i32,
                    c"Could not load assets/shaders/blood_vignette.fs".as_ptr(),
                );
            }
        }
        Self
        {
            player,
            camera,
            shader,
            elapsed: 0.0,
            intensity: 0.0,
        }
    }
}

impl Drop for BloodVignetteSystem
{
    fn drop(&mut self)
    {
        if self.shader.id != 0
        {
            unsafe { ffi::UnloadShader(self.shader) };
        }
    }
}

impl System for BloodVignetteSystem
{
    fn update(&mut self, _r: &mut Registry, dt: f32)
    {
        self.elapsed += dt;
    }

    fn fixed_update(&mut self, r: &mut Registry, _dt: f32)
    {
        let mut intensity = self.intensity;
        r.each::<Player, _>(|_, p| {
            let val = p.health as f32 / p.max_health as f32;
            intensity = MAX_INTENSITY * (1.0 - val);
        });
        self.intensity = intensity;
    }

    fn draw(&mut self, r: &mut Registry)
    {
        if self.shader.id == 0 || !r.has::<Transform2D>(self.player)
        {
            return;
        }

        let (w, h) = unsafe { (ffi::GetScreenWidth(), ffi::GetScreenHeight()) };
        let shader = &self.shader;

        ShaderManager::set_vec2(
            shader,
            ShaderManager::location(shader, "uResolution"),
            [w as f32, h as f32],
        );
        ShaderManager::set_pixel_scale(shader);
        ShaderManager::set_float(
            shader,
            ShaderManager::location(shader, "uIntensity"),
            self.intensity,
        );
        ShaderManager::set_float(
            shader,
            ShaderManager::location(shader, "uTime"),
            self.elapsed,
        );

        unsafe {
            ffi::BeginShaderMode(self.shader);
            ffi::DrawRectangle(0, 0, w, h, WHITE);
            ffi::EndShaderMode();
        }
    }
}
