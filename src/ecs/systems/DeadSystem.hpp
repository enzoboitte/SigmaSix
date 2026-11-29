#pragma once
#include "raylib.h"
#include "raymath.h"
#include "rlgl.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/scene/Camera.hpp>
#include <SigmaSix/ecs/systems/InterpolationSystem.hpp>

// Durée maximale d'un blood trail (secondes)
static constexpr float BLOOD_TRAIL_MAX_LIFE = 12.5f;
static constexpr float BLOOD_TRAIL_QUAD_SIZE = 420.f;
static constexpr float DEAD_PUSH_DURATION = 0.15f;
static constexpr float DEAD_PUSH_SPEED = 1250.f;

struct DeadSystem : System
{
    DeadSystem(std::shared_ptr<SceneCamera> camera)
        : m_camera(std::move(camera)),
          m_shader(LoadShader(nullptr, "assets/shaders/blood_trail.fs"))
    {
        if (m_shader.id == 0)
            TraceLog(LOG_ERROR, "Could not load assets/shaders/blood_trail.fs");

        Image img = GenImageColor(1, 1, WHITE);
        m_white = LoadTextureFromImage(img);
        UnloadImage(img);
    }

    ~DeadSystem()
    {
        if (m_shader.id != 0) UnloadShader(m_shader);
        if (m_white.id != 0) UnloadTexture(m_white);
    }

    void draw(Registry& r) override
    {
        if (m_shader.id == 0) return;

        // Ne pas écrire dans le depth buffer pour éviter tout z-fighting avec les entités à z=0
        rlDisableDepthMask();

        r.each<Dead>([&](Entity e, Dead& dead) {
            auto& bt = dead.bloodTrail;

            const Vector2 dir = bt.direction;
            const float intensity = bt.intensity;
            const float seed = static_cast<float>(e);

            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uIntensity"), &intensity, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uTime"), &bt.age, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uSeed"), &seed, SHADER_UNIFORM_FLOAT);
            SetShaderValue(m_shader, GetShaderLocation(m_shader, "uDirection"), &dir, SHADER_UNIFORM_VEC2);

            BeginShaderMode(m_shader);
            // Quad monde centré sur la position de l'impact dans la scène 3D
            DrawTexturePro(
                m_white,
                {0.f, 0.f, 1.f, 1.f},
                {bt.worldPosition.x, bt.worldPosition.y, BLOOD_TRAIL_QUAD_SIZE, BLOOD_TRAIL_QUAD_SIZE},
                {BLOOD_TRAIL_QUAD_SIZE * 0.5f, BLOOD_TRAIL_QUAD_SIZE * 0.5f},
                0.f,
                WHITE
            );
            EndShaderMode();
        });

        rlEnableDepthMask();
    }

    void fixedUpdate(Registry& r, float deltaTime) override
    {
        std::vector<Entity> to_destroy;

        r.each<Dead>([&](Entity e, Dead& dead) {
            auto& bt = dead.bloodTrail;

            // Pousse légèrement l'entité dans la direction du splash au début de sa mort
            if (bt.age < DEAD_PUSH_DURATION) {
                const float t = 1.f - (bt.age / DEAD_PUSH_DURATION);
                const float speed = DEAD_PUSH_SPEED * t;
                if (r.has<Rigidbody>(e)) {
                    auto& rb = r.get<Rigidbody>(e);
                    rb.vx = bt.direction.x * speed;
                    rb.vy = bt.direction.y * speed;
                } else if (r.has<Transform2D>(e)) {
                    auto& tr = r.get<Transform2D>(e);
                    tr.x += bt.direction.x * speed * deltaTime;
                    tr.y += bt.direction.y * speed * deltaTime;
                }
            } else if (r.has<Rigidbody>(e)) {
                auto& rb = r.get<Rigidbody>(e);
                rb.vx = 0.f;
                rb.vy = 0.f;
            }

            // Mettre à jour l'âge du blood trail
            bt.age += deltaTime;

            // Si le trail a expiré, marquer pour destruction
            if (bt.age >= BLOOD_TRAIL_MAX_LIFE) {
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
    Texture2D m_white{};
};