#include "raylib.h"
#include <SigmaSix/core/System.hpp>
#include <SigmaSix/components/Components.hpp>
#include <SigmaSix/prefabs/Prefabs.hpp>

struct PlayerUISystem : System 
{
    void drawUI(Registry& r) override 
    {
        r.each<Player>([&](Entity e, Player& player)
        {
            if (!r.has<Tag>(e)) return;
            
            // draw health bar
            float healthPercentage = static_cast<float>(player.health) / player.maxHealth;
            DrawRectangle(30, 30, 200, 20, GRAY);
            DrawRectangle(30, 30, 200 * healthPercentage, 20, RED);
        });
    }
};