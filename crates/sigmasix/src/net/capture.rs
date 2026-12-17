//! Client side: reads every local input once per frame so the server sees it.
//!
//! Queries go through the registry's input provider, which the nbnetv2 client
//! relay installs: each query is recorded and flushed to the server at the next poll.

use std::collections::HashMap;

use nbnetv2::{InputAction, InputDevice};
use raylib::ffi;
use sigma_ecs::{Registry, NULL_ENTITY};

use crate::core::{input, keybinds};
use crate::scene::camera::SceneCamera;

/// Highest raylib key code (KEY_KB_MENU).
const MAX_KEY: i32 = 348;
/// Highest raylib mouse button (MOUSE_BUTTON_BACK).
const MAX_MOUSE_BUTTON: i32 = 6;
/// A released key is still sent as "up" for this many frames, in case a packet is lost.
const RELEASE_FRAMES: u8 = 10;

#[derive(Default)]
pub struct InputCapture
{
    /// Recently held buttons -> frames left to report them as released.
    held: HashMap<(InputDevice, i32), u8>,
}

impl InputCapture
{
    pub fn capture(&mut self, r: &Registry, camera: Option<&SceneCamera>)
    {
        for key in 1..=MAX_KEY
        {
            // Sent under the game's key (`key`), read on the key the player bound to it.
            let physical = keybinds::physical_key(key);
            let (down, pressed, released, repeat) = unsafe {
                (
                    ffi::IsKeyDown(physical),
                    ffi::IsKeyPressed(physical),
                    ffi::IsKeyReleased(physical),
                    ffi::IsKeyPressedRepeat(physical),
                )
            };
            self.state(r, InputDevice::Keyboard, key, down);
            edge(r, InputDevice::Keyboard, InputAction::Pressed, key, pressed);
            edge(
                r,
                InputDevice::Keyboard,
                InputAction::Released,
                key,
                released,
            );
            edge(
                r,
                InputDevice::Keyboard,
                InputAction::PressedRepeat,
                key,
                repeat,
            );
        }
        for button in 0..=MAX_MOUSE_BUTTON
        {
            let (down, pressed, released) = unsafe {
                (
                    ffi::IsMouseButtonDown(button),
                    ffi::IsMouseButtonPressed(button),
                    ffi::IsMouseButtonReleased(button),
                )
            };
            self.state(r, InputDevice::MouseButton, button, down);
            edge(
                r,
                InputDevice::MouseButton,
                InputAction::Pressed,
                button,
                pressed,
            );
            edge(
                r,
                InputDevice::MouseButton,
                InputAction::Released,
                button,
                released,
            );
        }
        input::get_mouse_position(r, NULL_ENTITY);
        input::get_mouse_delta(r, NULL_ENTITY);
        input::get_mouse_wheel_move(r, NULL_ENTITY);
        input::get_mouse_world_position(r, NULL_ENTITY, camera);
    }

    /// Sends held buttons, and released ones for a few frames.
    fn state(&mut self, r: &Registry, device: InputDevice, code: i32, down: bool)
    {
        let k = (device, code);
        if down
        { self.held.insert(k, RELEASE_FRAMES); }
        else
        {
            let Some(left) = self.held.get_mut(&k)
            else
            { return; };
            *left -= 1;
            if *left == 0
            { self.held.remove(&k); }
        }
        input::query_button(r, NULL_ENTITY, device, InputAction::Down, code, down);
    }
}

fn edge(r: &Registry, device: InputDevice, action: InputAction, code: i32, on: bool)
{
    if on
    { input::query_button(r, NULL_ENTITY, device, action, code, true); }
}
