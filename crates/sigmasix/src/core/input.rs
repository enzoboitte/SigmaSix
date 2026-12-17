//! Network-aware input helpers (port of `SigmaUtils::Input`).
//!
//! Each function first asks the registry's input provider (fed by nbnetv2) for a
//! remote value for the given entity, and falls back to the local raylib value.

use nbnetv2::{InputAction, InputDevice};
use raylib::ffi;
use sigma_ecs::{Entity, InputQuery, InputValue, Registry};

use crate::core::keybinds;
use crate::scene::camera::SceneCamera;

fn gamepad_code(gamepad: i32, low: i32) -> i32
{ ((gamepad & 0xFFFF) << 16) | (low & 0xFFFF) }

pub fn query_button(
    registry: &Registry,
    entity: Entity,
    device: InputDevice,
    action: InputAction,
    code: i32,
    local_value: bool,
) -> InputValue
{
    let local = InputValue
    {
        button: local_value,
        x:      0.0,
        y:      0.0,
    };
    query_value(registry, entity, device, action, code, local)
}

pub fn query_value(
    registry: &Registry,
    entity: Entity,
    device: InputDevice,
    action: InputAction,
    code: i32,
    local: InputValue,
) -> InputValue
{
    let query = InputQuery
    {
        device: device as u8,
        action: action as u8,
        code,
    };
    registry
        .query_input(entity, &query, &local)
        .unwrap_or(local)
}

fn scalar(v: f32) -> InputValue
{
    InputValue
    {
        button: false,
        x:      v,
        y:      0.0,
    }
}

fn vec2(v: ffi::Vector2) -> InputValue
{
    InputValue
    {
        button: false,
        x:      v.x,
        y:      v.y,
    }
}

fn to_vec2(v: InputValue) -> ffi::Vector2
{ ffi::Vector2 { x: v.x, y: v.y } }

// ---- Keyboard ----

pub fn is_key_pressed(r: &Registry, e: Entity, key: i32) -> bool
{
    let local = unsafe { ffi::IsKeyPressed(keybinds::physical_key(key)) };
    query_button(
        r,
        e,
        InputDevice::Keyboard,
        InputAction::Pressed,
        key,
        local,
    )
    .button
}

pub fn is_key_pressed_repeat(r: &Registry, e: Entity, key: i32) -> bool
{
    let local = unsafe { ffi::IsKeyPressedRepeat(keybinds::physical_key(key)) };
    query_button(
        r,
        e,
        InputDevice::Keyboard,
        InputAction::PressedRepeat,
        key,
        local,
    )
    .button
}

pub fn is_key_down(r: &Registry, e: Entity, key: i32) -> bool
{
    let local = unsafe { ffi::IsKeyDown(keybinds::physical_key(key)) };
    query_button(r, e, InputDevice::Keyboard, InputAction::Down, key, local).button
}

pub fn is_key_released(r: &Registry, e: Entity, key: i32) -> bool
{
    let local = unsafe { ffi::IsKeyReleased(keybinds::physical_key(key)) };
    query_button(
        r,
        e,
        InputDevice::Keyboard,
        InputAction::Released,
        key,
        local,
    )
    .button
}

pub fn is_key_up(r: &Registry, e: Entity, key: i32) -> bool
{
    let local = unsafe { ffi::IsKeyUp(keybinds::physical_key(key)) };
    query_button(r, e, InputDevice::Keyboard, InputAction::Up, key, local).button
}

pub fn get_key_pressed(r: &Registry, e: Entity) -> i32
{
    let local = unsafe { ffi::GetKeyPressed() };
    query_value(
        r,
        e,
        InputDevice::Keyboard,
        InputAction::ScalarEvent,
        0,
        scalar(local as f32),
    )
    .x as i32
}

pub fn get_char_pressed(r: &Registry, e: Entity) -> i32
{
    let local = unsafe { ffi::GetCharPressed() };
    query_value(
        r,
        e,
        InputDevice::Keyboard,
        InputAction::ScalarEvent,
        1,
        scalar(local as f32),
    )
    .x as i32
}

// ---- Mouse buttons ----

pub fn is_mouse_button_pressed(r: &Registry, e: Entity, button: i32) -> bool
{
    let local = unsafe { ffi::IsMouseButtonPressed(button) };
    query_button(
        r,
        e,
        InputDevice::MouseButton,
        InputAction::Pressed,
        button,
        local,
    )
    .button
}

pub fn is_mouse_button_down(r: &Registry, e: Entity, button: i32) -> bool
{
    let local = unsafe { ffi::IsMouseButtonDown(button) };
    query_button(
        r,
        e,
        InputDevice::MouseButton,
        InputAction::Down,
        button,
        local,
    )
    .button
}

pub fn is_mouse_button_released(r: &Registry, e: Entity, button: i32) -> bool
{
    let local = unsafe { ffi::IsMouseButtonReleased(button) };
    query_button(
        r,
        e,
        InputDevice::MouseButton,
        InputAction::Released,
        button,
        local,
    )
    .button
}

pub fn is_mouse_button_up(r: &Registry, e: Entity, button: i32) -> bool
{
    let local = unsafe { ffi::IsMouseButtonUp(button) };
    query_button(
        r,
        e,
        InputDevice::MouseButton,
        InputAction::Up,
        button,
        local,
    )
    .button
}

pub fn is_cursor_on_screen(r: &Registry, e: Entity) -> bool
{
    let local = unsafe { ffi::IsCursorOnScreen() };
    query_button(r, e, InputDevice::Mouse, InputAction::Down, 2, local).button
}

// ---- Gamepad ----

pub fn is_gamepad_button_pressed(r: &Registry, e: Entity, gamepad: i32, button: i32) -> bool
{
    let local = unsafe { ffi::IsGamepadButtonPressed(gamepad, button) };
    let code  = gamepad_code(gamepad, button);
    query_button(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::Pressed,
        code,
        local,
    )
    .button
}

pub fn is_gamepad_button_down(r: &Registry, e: Entity, gamepad: i32, button: i32) -> bool
{
    let local = unsafe { ffi::IsGamepadButtonDown(gamepad, button) };
    let code  = gamepad_code(gamepad, button);
    query_button(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::Down,
        code,
        local,
    )
    .button
}

pub fn is_gamepad_button_released(r: &Registry, e: Entity, gamepad: i32, button: i32) -> bool
{
    let local = unsafe { ffi::IsGamepadButtonReleased(gamepad, button) };
    let code  = gamepad_code(gamepad, button);
    query_button(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::Released,
        code,
        local,
    )
    .button
}

pub fn is_gamepad_button_up(r: &Registry, e: Entity, gamepad: i32, button: i32) -> bool
{
    let local = unsafe { ffi::IsGamepadButtonUp(gamepad, button) };
    let code  = gamepad_code(gamepad, button);
    query_button(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::Up,
        code,
        local,
    )
    .button
}

pub fn is_gamepad_available(r: &Registry, e: Entity, gamepad: i32) -> bool
{
    let local = unsafe { ffi::IsGamepadAvailable(gamepad) };
    let code  = gamepad_code(gamepad, 0xFFFF);
    query_button(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::Down,
        code,
        local,
    )
    .button
}

pub fn get_gamepad_button_pressed(r: &Registry, e: Entity) -> i32
{
    let local = unsafe { ffi::GetGamepadButtonPressed() };
    query_value(
        r,
        e,
        InputDevice::GamepadButton,
        InputAction::ScalarEvent,
        0x7FFF_FFFF,
        scalar(local as f32),
    )
    .x as i32
}

pub fn get_gamepad_axis_count(r: &Registry, e: Entity, gamepad: i32) -> i32
{
    let local = unsafe { ffi::GetGamepadAxisCount(gamepad) };
    let code  = gamepad_code(gamepad, 0xFFFF);
    query_value(
        r,
        e,
        InputDevice::GamepadAxis,
        InputAction::Scalar,
        code,
        scalar(local as f32),
    )
    .x as i32
}

pub fn get_gamepad_axis_movement(r: &Registry, e: Entity, gamepad: i32, axis: i32) -> f32
{
    let local = unsafe { ffi::GetGamepadAxisMovement(gamepad, axis) };
    let code  = gamepad_code(gamepad, axis);
    query_value(
        r,
        e,
        InputDevice::GamepadAxis,
        InputAction::Scalar,
        code,
        scalar(local),
    )
    .x
}

// ---- Mouse position / wheel ----

pub fn get_mouse_position(r: &Registry, e: Entity) -> ffi::Vector2
{
    let local = unsafe { ffi::GetMousePosition() };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Mouse,
        InputAction::Vector2,
        0,
        vec2(local),
    ))
}

/// Mouse position in world space. Locally it's `camera.screen_to_world(mouse)`; over the
/// network the client sends the world position it computed with its own camera.
pub fn get_mouse_world_position(
    r: &Registry,
    e: Entity,
    camera: Option<&SceneCamera>,
) -> ffi::Vector2
{
    let mouse = unsafe { ffi::GetMousePosition() };
    let local = camera.map_or(mouse, |c| c.screen_to_world(mouse));
    to_vec2(query_value(
        r,
        e,
        InputDevice::Mouse,
        InputAction::Vector2,
        MOUSE_WORLD_CODE,
        vec2(local),
    ))
}

pub const MOUSE_WORLD_CODE: i32 = 3;

pub fn get_mouse_x(r: &Registry, e: Entity) -> i32
{ get_mouse_position(r, e).x as i32 }

pub fn get_mouse_y(r: &Registry, e: Entity) -> i32
{ get_mouse_position(r, e).y as i32 }

pub fn get_mouse_delta(r: &Registry, e: Entity) -> ffi::Vector2
{
    let local = unsafe { ffi::GetMouseDelta() };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Mouse,
        InputAction::Vector2,
        1,
        vec2(local),
    ))
}

pub fn get_mouse_wheel_move(r: &Registry, e: Entity) -> f32
{
    let local = unsafe { ffi::GetMouseWheelMove() };
    query_value(
        r,
        e,
        InputDevice::Mouse,
        InputAction::Scalar,
        0,
        scalar(local),
    )
    .x
}

pub fn get_mouse_wheel_move_v(r: &Registry, e: Entity) -> ffi::Vector2
{
    let local = unsafe { ffi::GetMouseWheelMoveV() };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Mouse,
        InputAction::Vector2,
        2,
        vec2(local),
    ))
}

// ---- Touch / gestures ----

pub fn get_touch_position(r: &Registry, e: Entity, index: i32) -> ffi::Vector2
{
    let local = unsafe { ffi::GetTouchPosition(index) };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Vector2,
        index,
        vec2(local),
    ))
}

pub fn get_touch_x(r: &Registry, e: Entity) -> i32
{ get_touch_position(r, e, 0).x as i32 }

pub fn get_touch_y(r: &Registry, e: Entity) -> i32
{ get_touch_position(r, e, 0).y as i32 }

pub fn get_touch_point_count(r: &Registry, e: Entity) -> i32
{
    let local = unsafe { ffi::GetTouchPointCount() };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Scalar,
        0x7FFF_FFFF,
        scalar(local as f32),
    )
    .x as i32
}

pub fn get_touch_point_id(r: &Registry, e: Entity, index: i32) -> i32
{
    let local = unsafe { ffi::GetTouchPointId(index) };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Scalar,
        index,
        scalar(local as f32),
    )
    .x as i32
}

pub fn get_gesture_detected(r: &Registry, e: Entity) -> i32
{
    let local = unsafe { ffi::GetGestureDetected() };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::ScalarEvent,
        0x7FFF_FFFE,
        scalar(local as f32),
    )
    .x as i32
}

pub fn is_gesture_detected(r: &Registry, e: Entity, gesture: u32) -> bool
{
    let local = unsafe { ffi::IsGestureDetected(gesture as _) };
    query_button(
        r,
        e,
        InputDevice::Touch,
        InputAction::Pressed,
        gesture as i32,
        local,
    )
    .button
}

pub fn get_gesture_hold_duration(r: &Registry, e: Entity) -> f32
{
    let local = unsafe { ffi::GetGestureHoldDuration() };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Scalar,
        0x7FFF_FFFD,
        scalar(local),
    )
    .x
}

pub fn get_gesture_drag_vector(r: &Registry, e: Entity) -> ffi::Vector2
{
    let local = unsafe { ffi::GetGestureDragVector() };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Vector2,
        3,
        vec2(local),
    ))
}

pub fn get_gesture_drag_angle(r: &Registry, e: Entity) -> f32
{
    let local = unsafe { ffi::GetGestureDragAngle() };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Scalar,
        0x7FFF_FFFC,
        scalar(local),
    )
    .x
}

pub fn get_gesture_pinch_vector(r: &Registry, e: Entity) -> ffi::Vector2
{
    let local = unsafe { ffi::GetGesturePinchVector() };
    to_vec2(query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Vector2,
        4,
        vec2(local),
    ))
}

pub fn get_gesture_pinch_angle(r: &Registry, e: Entity) -> f32
{
    let local = unsafe { ffi::GetGesturePinchAngle() };
    query_value(
        r,
        e,
        InputDevice::Touch,
        InputAction::Scalar,
        0x7FFF_FFFB,
        scalar(local),
    )
    .x
}
