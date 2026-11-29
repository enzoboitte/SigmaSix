#pragma once
#include "raylib.h"
#include "raymath.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/scene/Camera.hpp>
#include <SigmaSix/ecs/systems/InterpolationSystem.hpp>

// Durée maximale d'un blood trail (secondes)
static constexpr float BLOOD_TRAIL_MAX_LIFE = 13.5f;

struct DeadSystem : System
{
    DeadSystem(std::shared_ptr<SceneCamera> camera)
        : m_camera(std::move(camera)),
          m_shader(LoadShader(nullptr, "assets/shaders/blood_trail.fs"))
    {
        if (m_shader.id == 0)
            TraceLog(LOG_ERROR, "Could not load assets/shaders/blood_trail.fs");
    }

    ~DeadSystem()
    {
        if (m_shader.id != 0) UnloadShader(m_shader);
    }

    void draw(Registry& r) override
    {
        if (m_shader.id == 0) return;

        const float resolution[2] = {
            static_cast<float>(GetScreenWidth()),
            static_cast<float>(GetScreenHeight())
        };

        r.each<Dead>([&](Entity e, Dead& dead) {
            auto& bt = dead.bloodTrail;

            // Recalcule la position écran à chaque frame pour suivre la caméra
            // worldToScreen renvoie des coords Raylib (Y=0 en haut),
            // mais gl_FragCoord utilise la convention OpenGL (Y=0 en bas) : on flippe Y.
            Vector2 screenPos = m_camera->worldToScreen(bt.worldPosition);
            screenPos.y = static_cast<float>(GetScreenHeight()) - screenPos.y;

            // Direction
            const Vector2 dir = bt.direction;
            // Intensity
            const float intensity = bt.intensity;
            // Seed (unique par entité)
            const float seed = static_cast<float>(e);

            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uResolution"), resolution, SHADER_UNIFORM_VEC2);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uIntensity"), &intensity, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uTime"), &bt.age, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uSeed"), &seed, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uDirection"), &dir, SHADER_UNIFORM_VEC2);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uPosition"), &screenPos, SHADER_UNIFORM_VEC2);

            BeginShaderMode(m_shader);
            // Dessine un rectangle plein écran pour couvrir tout l'écran (le shader discard les fragments inutiles)
            DrawRectangle(0, 0, GetScreenWidth(), GetScreenHeight(), WHITE);
            EndShaderMode();
        });
    }

    void fixedUpdate(Registry& r, float deltaTime) override
    {
        std::vector<Entity> to_destroy;

        r.each<Dead>([&](Entity e, Dead& dead) {
            // Mettre à jour l'âge du blood trail
            dead.bloodTrail.age += deltaTime;

            // Si le trail a expiré, marquer pour destruction
            if (dead.bloodTrail.age >= BLOOD_TRAIL_MAX_LIFE) {
                to_destroy.push_back(e);
            }
        });

        // Destruction après l'itération pour éviter de modifier le registry pendant l'each
        for (Entity e : to_destroy)
            r.destroy(e);
    }

private:
    std::shared_ptr<SceneCamera> m_camera = nullptr;
    Shader m_shader{};
};