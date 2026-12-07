//! Port of `src/ecs/systems/DeadSystem.hpp`.

use std::cell::RefCell;
use std::rc::Rc;

use raylib::ffi::{self, Rectangle, Shader, Texture2D, Vector2};
use sigma_ecs::{Entity, Registry};

use crate::components::{Dead, Rigidbody, Transform2D, WHITE};
use crate::core::system::System;
use crate::render::shader_manager::ShaderManager;
use crate::scene::camera::SceneCamera;

/// Maximum lifetime of a blood trail (seconds).
pub const BLOOD_TRAIL_MAX_LIFE: f32 = 12.5;
pub const BLOOD_TRAIL_QUAD_SIZE: f32 = 420.0;
pub const DEAD_PUSH_DURATION: f32 = 0.15;
pub const DEAD_PUSH_SPEED: f32 = 1250.0;

/// Draws the blood trail of dead entities, pushes them briefly, then destroys them.
pub struct DeadSystem
{
    #[allow(dead_code)]
    camera: Rc<RefCell<SceneCamera>>,
    shader: Shader,
    white:  Texture2D,
}

impl DeadSystem
{
    pub fn new(camera: Rc<RefCell<SceneCamera>>) -> Self
    {
        unsafe {
            let shader =
                ffi::LoadShader(std::ptr::null(), c"assets/shaders/blood_trail.fs".as_ptr());
            if shader.id == 0
            {
                ffi::TraceLog(
                    ffi::TraceLogLevel::LOG_ERROR as i32,
                    c"Could not load assets/shaders/blood_trail.fs".as_ptr(),
                );
            }
            let img = ffi::GenImageColor(1, 1, WHITE);
            let white = ffi::LoadTextureFromImage(img);
            ffi::UnloadImage(img);
            Self
            {
                camera,
                shader,
                white,
            }
        }
    }
}

impl Drop for DeadSystem
{
    fn drop(&mut self)
    {
        unsafe {
            if self.shader.id != 0
            {
                ffi::UnloadShader(self.shader);
            }
            if self.white.id != 0
            {
                ffi::UnloadTexture(self.white);
            }
        }
    }
}

impl System for DeadSystem
{
    fn draw(&mut self, r: &mut Registry)
    {
        if self.shader.id == 0
        {
            return;
        }
        let shader = self.shader;
        let white = self.white;

        // Don't write to the depth buffer to avoid z-fighting with entities at z=0.
        unsafe { ffi::rlDisableDepthMask() };

        for e in r.entities_with::<Dead>()
        {
            let bt = r.get_untracked::<Dead>(e).blood_trail;
            let seed = e as f32;

            ShaderManager::set_float(
                &shader,
                ShaderManager::location(&shader, "uIntensity"),
                bt.intensity,
            );
            ShaderManager::set_float(&shader, ShaderManager::location(&shader, "uTime"), bt.age);
            ShaderManager::set_float(&shader, ShaderManager::location(&shader, "uSeed"), seed);
            ShaderManager::set_vec2(
                &shader,
                ShaderManager::location(&shader, "uDirection"),
                [bt.direction.x, bt.direction.y],
            );

            unsafe {
                ffi::BeginShaderMode(shader);
                // World quad centred on the impact position.
                ffi::DrawTexturePro(
                    white,
                    Rectangle
                    {
                        x:      0.0,
                        y:      0.0,
                        width:  1.0,
                        height: 1.0,
                    },
                    Rectangle
                    {
                        x:      bt.world_position.x,
                        y:      bt.world_position.y,
                        width:  BLOOD_TRAIL_QUAD_SIZE,
                        height: BLOOD_TRAIL_QUAD_SIZE,
                    },
                    Vector2
                    {
                        x: BLOOD_TRAIL_QUAD_SIZE * 0.5,
                        y: BLOOD_TRAIL_QUAD_SIZE * 0.5,
                    },
                    0.0,
                    WHITE,
                );
                ffi::EndShaderMode();
            }
        }

        unsafe { ffi::rlEnableDepthMask() };
    }

    fn fixed_update(&mut self, r: &mut Registry, dt: f32)
    {
        let mut to_destroy: Vec<Entity> = Vec::new();

        for e in r.entities_with::<Dead>()
        {
            let bt = r.get::<Dead>(e).blood_trail;

            // Slightly push the entity along the splash direction at the start of its death.
            if bt.age < DEAD_PUSH_DURATION
            {
                let t = 1.0 - bt.age / DEAD_PUSH_DURATION;
                let speed = DEAD_PUSH_SPEED * t;
                if r.has::<Rigidbody>(e)
                {
                    let rb = r.get::<Rigidbody>(e);
                    rb.vx = bt.direction.x * speed;
                    rb.vy = bt.direction.y * speed;
                }
                else if r.has::<Transform2D>(e)
                {
                    let tr = r.get::<Transform2D>(e);
                    tr.x += bt.direction.x * speed * dt;
                    tr.y += bt.direction.y * speed * dt;
                }
            }
            else if r.has::<Rigidbody>(e)
            {
                let rb = r.get::<Rigidbody>(e);
                rb.vx = 0.0;
                rb.vy = 0.0;
            }

            let dead = r.get::<Dead>(e);
            dead.blood_trail.age += dt;
            if dead.blood_trail.age >= BLOOD_TRAIL_MAX_LIFE
            {
                to_destroy.push(e);
            }
        }

        for e in to_destroy
        {
            r.destroy(e);
        }
    }
}
