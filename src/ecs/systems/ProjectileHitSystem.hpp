#pragma once
#include "raylib.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/ecs/systems/CollisionSystem.hpp>

struct ProjectileHitSystem : System {
    static constexpr float KNOCKBACK_FORCE = 80.f;
    static constexpr float KNOCKBACK_DURATION = 0.2f;

    explicit ProjectileHitSystem(std::shared_ptr<CollisionSystem> collisions)
        : m_collisions(collisions) {}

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

                // Knockback only when enemy dies (health reaches 0)
                if (enemy.health <= 0) 
                {
                    r.destroy(target);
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
};
