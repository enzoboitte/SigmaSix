#pragma once
#include "raylib.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/core/Utils.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/ecs/systems/CollisionSystem.hpp>
#include <SigmaSix/scene/Camera.hpp>

struct ProjectileHitSystem : System {
    static constexpr float KNOCKBACK_FORCE = 80.f;
    static constexpr float KNOCKBACK_DURATION = 0.2f;

    ProjectileHitSystem(std::shared_ptr<CollisionSystem> collisions, std::shared_ptr<SceneCamera> camera)
        : m_collisions(collisions), m_camera(std::move(camera)) 
    {}

    void fixedUpdate(Registry& r, float) override {
        std::vector<Entity> projectilesToDestroy;

        for (const CollisionEvent& event : m_collisions->events()) {
            if (!event.began) continue;

            Entity projectile = NULL_ENTITY;
            Entity target = NULL_ENTITY;
            if (r.has<Projectile>(event.a)) {
                projectile = event.a;
                target = event.b;
            } else if (r.has<Projectile>(event.b)) {
                projectile = event.b;
                target = event.a;
            }

            if (projectile == NULL_ENTITY) continue;
            if (r.get<Projectile>(projectile).owner == target) continue;

            if (r.has<Enemy>(target)) {
                auto& enemy = r.get<Enemy>(target);
                auto& tag   = r.get<Tag>(target);
                enemy.health = std::max(0, enemy.health - 10);

                TraceLog(LOG_DEBUG, "Hit enemy, uuid: %s, health: %d", tag.uuid.c_str(), enemy.health);

                if (enemy.health <= 0) 
                {
                    Dead dead = {};
                    auto& tTarget = r.get<Transform2D>(target);
                    auto& tOwner = r.get<Transform2D>(r.get<Projectile>(projectile).owner);
                    
                    Vector3 worldPos = { tTarget.x, tTarget.y, 0.f };
                    dead.bloodTrail.screenPosition = m_camera->worldToScreen(worldPos);
                    dead.bloodTrail.intensity     = 1.0f;
                    dead.bloodTrail.direction     = SigmaUtils::getNormalizedDirection(Vector2 { tOwner.x, tOwner.y }, Vector2 { tTarget.x, tTarget.y });
                    dead.owner                    = r.get<Projectile>(projectile).owner;
                    dead.target                   = target;
                    
                    this->m_camera->addShake(1.5f);
                    
                    r.add<Dead>(target, dead);
                    // Ne pas détruire l'ennemi ici : le DeadSystem gère la destruction après l'animation du blood trail
                    // Ne pas détruire le projectile : il est consommé par la mort de l'ennemi
                    continue;
                }
            }

            projectilesToDestroy.push_back(projectile);
        }

        for (Entity projectile : projectilesToDestroy) 
        {
            if (r.has<Projectile>(projectile)) r.destroy(projectile);
        }
    }

private:
    std::shared_ptr<CollisionSystem> m_collisions;
    std::shared_ptr<SceneCamera>     m_camera;
};
