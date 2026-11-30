#pragma once

#include <SigmaSix/ecs/Registry.hpp>
#include <nbnetv2/EcsAdapter.hpp>
#include <raylib.h>

#include <cstdint>

namespace SigmaUtils::Input {

inline Registry::InputValue queryButton(
    Registry& registry, Entity entity, nbnetv2::InputDevice device,
    nbnetv2::InputAction action, std::int32_t code, bool localValue)
{
    const Registry::InputQuery query{
        static_cast<std::uint8_t>(device),
        static_cast<std::uint8_t>(action),
        code};
    const Registry::InputValue local{localValue, 0.f, 0.f};
    const auto remote = registry.queryInput(entity, query, local);
    return remote ? *remote : local;
}

inline Registry::InputValue queryValue(
    Registry& registry, Entity entity, nbnetv2::InputDevice device,
    nbnetv2::InputAction action, std::int32_t code,
    Registry::InputValue local)
{
    const Registry::InputQuery query{
        static_cast<std::uint8_t>(device),
        static_cast<std::uint8_t>(action),
        code};
    const auto remote = registry.queryInput(entity, query, local);
    return remote ? *remote : local;
}

inline bool IsKeyPressed(Registry& r, Entity e, int key)
{
    return queryButton(r, e, nbnetv2::InputDevice::Keyboard,
                       nbnetv2::InputAction::Pressed, key,
                       ::IsKeyPressed(key)).button;
}

inline bool IsKeyPressedRepeat(Registry& r, Entity e, int key)
{
    return queryButton(r, e, nbnetv2::InputDevice::Keyboard,
                       nbnetv2::InputAction::PressedRepeat, key,
                       ::IsKeyPressedRepeat(key)).button;
}

inline bool IsKeyDown(Registry& r, Entity e, int key)
{
    return queryButton(r, e, nbnetv2::InputDevice::Keyboard,
                       nbnetv2::InputAction::Down, key,
                       ::IsKeyDown(key)).button;
}

inline bool IsKeyReleased(Registry& r, Entity e, int key)
{
    return queryButton(r, e, nbnetv2::InputDevice::Keyboard,
                       nbnetv2::InputAction::Released, key,
                       ::IsKeyReleased(key)).button;
}

inline bool IsKeyUp(Registry& r, Entity e, int key)
{
    return queryButton(r, e, nbnetv2::InputDevice::Keyboard,
                       nbnetv2::InputAction::Up, key,
                       ::IsKeyUp(key)).button;
}

inline int GetKeyPressed(Registry& r, Entity e)
{
    const int local = ::GetKeyPressed();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Keyboard,
        nbnetv2::InputAction::ScalarEvent, 0,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline int GetCharPressed(Registry& r, Entity e)
{
    const int local = ::GetCharPressed();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Keyboard,
        nbnetv2::InputAction::ScalarEvent, 1,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline bool IsMouseButtonPressed(Registry& r, Entity e, int button)
{
    return queryButton(r, e, nbnetv2::InputDevice::MouseButton,
                       nbnetv2::InputAction::Pressed, button,
                       ::IsMouseButtonPressed(button)).button;
}

inline bool IsMouseButtonDown(Registry& r, Entity e, int button)
{
    return queryButton(r, e, nbnetv2::InputDevice::MouseButton,
                       nbnetv2::InputAction::Down, button,
                       ::IsMouseButtonDown(button)).button;
}

inline bool IsMouseButtonReleased(Registry& r, Entity e, int button)
{
    return queryButton(r, e, nbnetv2::InputDevice::MouseButton,
                       nbnetv2::InputAction::Released, button,
                       ::IsMouseButtonReleased(button)).button;
}

inline bool IsMouseButtonUp(Registry& r, Entity e, int button)
{
    return queryButton(r, e, nbnetv2::InputDevice::MouseButton,
                       nbnetv2::InputAction::Up, button,
                       ::IsMouseButtonUp(button)).button;
}

inline bool IsCursorOnScreen(Registry& r, Entity e)
{
    return queryButton(r, e, nbnetv2::InputDevice::Mouse,
                       nbnetv2::InputAction::Down, 2,
                       ::IsCursorOnScreen()).button;
}

inline bool IsGamepadButtonPressed(Registry& r, Entity e, int gamepad,
                                   int button)
{
    const int code = ((gamepad & 0xFFFF) << 16) | (button & 0xFFFF);
    return queryButton(r, e, nbnetv2::InputDevice::GamepadButton,
                       nbnetv2::InputAction::Pressed, code,
                       ::IsGamepadButtonPressed(gamepad, button)).button;
}

inline bool IsGamepadButtonDown(Registry& r, Entity e, int gamepad, int button)
{
    const int code = ((gamepad & 0xFFFF) << 16) | (button & 0xFFFF);
    return queryButton(r, e, nbnetv2::InputDevice::GamepadButton,
                       nbnetv2::InputAction::Down, code,
                       ::IsGamepadButtonDown(gamepad, button)).button;
}

inline bool IsGamepadButtonReleased(Registry& r, Entity e, int gamepad,
                                    int button)
{
    const int code = ((gamepad & 0xFFFF) << 16) | (button & 0xFFFF);
    return queryButton(r, e, nbnetv2::InputDevice::GamepadButton,
                       nbnetv2::InputAction::Released, code,
                       ::IsGamepadButtonReleased(gamepad, button)).button;
}

inline bool IsGamepadButtonUp(Registry& r, Entity e, int gamepad, int button)
{
    const int code = ((gamepad & 0xFFFF) << 16) | (button & 0xFFFF);
    return queryButton(r, e, nbnetv2::InputDevice::GamepadButton,
                       nbnetv2::InputAction::Up, code,
                       ::IsGamepadButtonUp(gamepad, button)).button;
}

inline bool IsGamepadAvailable(Registry& r, Entity e, int gamepad)
{
    const int code = ((gamepad & 0xFFFF) << 16) | 0xFFFF;
    return queryButton(r, e, nbnetv2::InputDevice::GamepadButton,
                       nbnetv2::InputAction::Down, code,
                       ::IsGamepadAvailable(gamepad)).button;
}

inline int GetGamepadButtonPressed(Registry& r, Entity e)
{
    const int local = ::GetGamepadButtonPressed();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::GamepadButton,
        nbnetv2::InputAction::ScalarEvent, 0x7FFFFFFF,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline int GetGamepadAxisCount(Registry& r, Entity e, int gamepad)
{
    const int local = ::GetGamepadAxisCount(gamepad);
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::GamepadAxis,
        nbnetv2::InputAction::Scalar, ((gamepad & 0xFFFF) << 16) | 0xFFFF,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline Vector2 GetMousePosition(Registry& r, Entity e)
{
    const Vector2 localPosition = ::GetMousePosition();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Mouse, nbnetv2::InputAction::Vector2, 0,
        {false, localPosition.x, localPosition.y});
    return {value.x, value.y};
}

inline int GetMouseX(Registry& r, Entity e)
{
    return static_cast<int>(GetMousePosition(r, e).x);
}

inline int GetMouseY(Registry& r, Entity e)
{
    return static_cast<int>(GetMousePosition(r, e).y);
}

inline Vector2 GetMouseDelta(Registry& r, Entity e)
{
    const Vector2 localDelta = ::GetMouseDelta();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Mouse, nbnetv2::InputAction::Vector2, 1,
        {false, localDelta.x, localDelta.y});
    return {value.x, value.y};
}

inline float GetMouseWheelMove(Registry& r, Entity e)
{
    const float local = ::GetMouseWheelMove();
    return queryValue(r, e, nbnetv2::InputDevice::Mouse,
                      nbnetv2::InputAction::Scalar, 0, {false, local, 0.f})
        .x;
}

inline Vector2 GetMouseWheelMoveV(Registry& r, Entity e)
{
    const Vector2 local = ::GetMouseWheelMoveV();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Mouse, nbnetv2::InputAction::Vector2, 2,
        {false, local.x, local.y});
    return {value.x, value.y};
}

inline float GetGamepadAxisMovement(Registry& r, Entity e, int gamepad,
                                    int axis)
{
    const int code = ((gamepad & 0xFFFF) << 16) | (axis & 0xFFFF);
    const float local = ::GetGamepadAxisMovement(gamepad, axis);
    return queryValue(r, e, nbnetv2::InputDevice::GamepadAxis,
                      nbnetv2::InputAction::Scalar, code, {false, local, 0.f})
        .x;
}

inline Vector2 GetTouchPosition(Registry& r, Entity e, int index)
{
    const Vector2 localPosition = ::GetTouchPosition(index);
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch, nbnetv2::InputAction::Vector2, index,
        {false, localPosition.x, localPosition.y});
    return {value.x, value.y};
}

inline int GetTouchX(Registry& r, Entity e)
{
    return static_cast<int>(GetTouchPosition(r, e, 0).x);
}

inline int GetTouchY(Registry& r, Entity e)
{
    return static_cast<int>(GetTouchPosition(r, e, 0).y);
}

inline int GetTouchPointCount(Registry& r, Entity e)
{
    const int local = ::GetTouchPointCount();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch, nbnetv2::InputAction::Scalar,
        0x7FFFFFFF,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline int GetTouchPointId(Registry& r, Entity e, int index)
{
    const int local = ::GetTouchPointId(index);
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch, nbnetv2::InputAction::Scalar, index,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline int GetGestureDetected(Registry& r, Entity e)
{
    const int local = ::GetGestureDetected();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch,
        nbnetv2::InputAction::ScalarEvent, 0x7FFFFFFE,
        {false, static_cast<float>(local), 0.f});
    return static_cast<int>(value.x);
}

inline bool IsGestureDetected(Registry& r, Entity e, unsigned int gesture)
{
    return queryButton(r, e, nbnetv2::InputDevice::Touch,
                       nbnetv2::InputAction::Pressed,
                       static_cast<std::int32_t>(gesture),
                       ::IsGestureDetected(gesture)).button;
}

inline float GetGestureHoldDuration(Registry& r, Entity e)
{
    const float local = ::GetGestureHoldDuration();
    return queryValue(r, e, nbnetv2::InputDevice::Touch,
                      nbnetv2::InputAction::Scalar, 0x7FFFFFFD,
                      {false, local, 0.f})
        .x;
}

inline Vector2 GetGestureDragVector(Registry& r, Entity e)
{
    const Vector2 local = ::GetGestureDragVector();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch, nbnetv2::InputAction::Vector2, 3,
        {false, local.x, local.y});
    return {value.x, value.y};
}

inline float GetGestureDragAngle(Registry& r, Entity e)
{
    const float local = ::GetGestureDragAngle();
    return queryValue(r, e, nbnetv2::InputDevice::Touch,
                      nbnetv2::InputAction::Scalar, 0x7FFFFFFC,
                      {false, local, 0.f})
        .x;
}

inline Vector2 GetGesturePinchVector(Registry& r, Entity e)
{
    const Vector2 local = ::GetGesturePinchVector();
    const auto value = queryValue(
        r, e, nbnetv2::InputDevice::Touch, nbnetv2::InputAction::Vector2, 4,
        {false, local.x, local.y});
    return {value.x, value.y};
}

inline float GetGesturePinchAngle(Registry& r, Entity e)
{
    const float local = ::GetGesturePinchAngle();
    return queryValue(r, e, nbnetv2::InputDevice::Touch,
                      nbnetv2::InputAction::Scalar, 0x7FFFFFFB,
                      {false, local, 0.f})
        .x;
}

} // namespace SigmaUtils::Input
