#pragma once
#include "raylib.h"
#include "raymath.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/core/Input.hpp>
#include <SigmaSix/scene/Camera.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/prefabs/Prefabs.hpp>
#include <SigmaSix/ecs/systems/InterpolationSystem.hpp>
#include <memory>
#include <unordered_set>

// Déplacement du joueur (flèches / ZQSD) -> vitesse du Rigidbody.
struct PlayerControlSystem : System 
{
    std::shared_ptr<SceneCamera> camera = nullptr;

    // Les appuis ponctuels sont lus à chaque frame, puis consommés au pas physique suivant.
    void update(Registry& r, float) override
    {
        r.each<Player>([&](Entity entity, Player& player) {
            if (SigmaUtils::Input::IsKeyPressed(r, entity, KEY_SPACE))
                m_fireRequested.insert(entity);

            player.health +=
                (SigmaUtils::Input::IsKeyPressed(r, entity, KEY_H)
                     ? 10
                     : (SigmaUtils::Input::IsKeyPressed(r, entity, KEY_J) ? -10
                                                                           : 0));
            if (player.health < 0) player.health = 0;
            if (player.health > 100) player.health = 100;
        });
    }
    
    void fixedUpdate(Registry& r, float) override 
    {   
        r.each<Player>([&](Entity e, Player& player) {
            const float dx =
                (SigmaUtils::Input::IsKeyDown(r, e, KEY_RIGHT) ||
                 SigmaUtils::Input::IsKeyDown(r, e, KEY_D)) -
                (SigmaUtils::Input::IsKeyDown(r, e, KEY_LEFT) ||
                 SigmaUtils::Input::IsKeyDown(r, e, KEY_A));
            const float dy =
                (SigmaUtils::Input::IsKeyDown(r, e, KEY_DOWN) ||
                 SigmaUtils::Input::IsKeyDown(r, e, KEY_S)) -
                (SigmaUtils::Input::IsKeyDown(r, e, KEY_UP) ||
                 SigmaUtils::Input::IsKeyDown(r, e, KEY_W));
            const bool fire = m_fireRequested.erase(e) != 0;
            if (!r.has<Rigidbody>(e) || !r.has<Transform2D>(e)) return;

            auto& rb = r.get<Rigidbody>(e);
            rb.vx = dx * player.speed;
            rb.vy = dy * player.speed;
            
            auto& tr = r.get<Transform2D>(e);
            Vector2 mouse =
                camera->screenToWorld(SigmaUtils::Input::GetMousePosition(r, e));
            tr.angle = atan2f(mouse.y - tr.y, mouse.x - tr.x) * RAD2DEG;
            
            if (fire)
            {
                // spawn projectile
                auto& src = r.get<Transform2D>(e);
                Entity p  = makeProjectile(r, src.x, src.y, 8, 8, YELLOW);
                r.add<Transform2D>(p, Transform2D{src.x, src.y, src.angle, 0});
                r.add<Projectile>(p, Projectile{400.f, 2.f, e});

                camera->addShake(.5f);
            }
        });
    }

    // Ligne de visée vers la souris (le dessin doit être fait dans draw).
    void draw(Registry& r) override 
    {
        r.each<Player>([&](Entity e, Player&) 
        {
            if (!r.has<Transform2D>(e)) return;
            const Vector2 pos = renderPosition(r, e);
            Vector2 mouse =
                camera->screenToWorld(SigmaUtils::Input::GetMousePosition(r, e));
            DrawLine((int)pos.x, (int)pos.y, (int)mouse.x, (int)mouse.y, RED);
        });
    }

private:
    std::unordered_set<Entity> m_fireRequested;
};
