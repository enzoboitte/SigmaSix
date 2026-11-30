#include "core/ConfigFile.hpp"
#include "ecs/systems/DeadSystem.hpp"
#include <memory>
#include <raylib.h>
#include <SigmaSix/ecs/Registry.hpp>
#include <SigmaSix/scene/Camera.hpp>
#include <SigmaSix/ecs/systems/Systems.hpp>
#include <SigmaSix/prefabs/Prefabs.hpp>
#include <SigmaUi/Ui.hpp>
#include <SigmaSix/core/ConfigFile.hpp>

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOGDI   // Rectangle…
#define NOUSER  // CloseWindow, ShowCursor…
#endif

#if defined(PLATFORM_WEB)
    #include <emscripten/emscripten.h>
#endif

// ─── Forward declarations ─────────────────────────────────────────────────────
void UpdateLoop(Registry& reg,
                const std::shared_ptr<SceneCamera>& camera, 
                const Entity& cam, 
                ui::Screen& pause, 
                SigmaConfig cfg,
                const float step,
                float& acc,
                const std::shared_ptr<InterpolationSystem>& interpolation,
                std::vector<std::shared_ptr<System>>& systems, 
                std::vector<std::shared_ptr<System>>& systems_shaders, 
                std::vector<std::shared_ptr<System>>& systems_shaders_top, 
                std::vector<std::shared_ptr<System>>& systems_shaders_bottom);

// ─── Helpers ────────────────────────────────────────────────────────────────

static void drawFrame(Registry& reg, const std::shared_ptr<SceneCamera>& camera,
                      const std::vector<std::shared_ptr<System>>& systems,
                      const std::vector<std::shared_ptr<System>>& systems_shaders,
                      const std::vector<std::shared_ptr<System>>& systems_shaders_top,
                      const std::vector<std::shared_ptr<System>>& systems_shaders_bottom,
                      ui::Screen& pause,
                      SigmaConfig cfg)
{
    BeginDrawing();
    ClearBackground(Color{30, 30, 40, 255});
    camera->begin();
        for (auto& s : systems_shaders_bottom) s->draw(reg);
        for (auto& s : systems) s->draw(reg);
    camera->end();

    for (auto& s : systems_shaders) s->draw(reg);
    for (auto& s : systems) s->drawUI(reg);
    for (auto& s : systems_shaders_top) s->draw(reg);

    if (pause.visible)
        pause.draw();

    if (cfg.debug.showFps)
            DrawFPS(10, 10);
    EndDrawing();
}

// ─── Main ───────────────────────────────────────────────────────────────────

int main()
{
    // ── 1. Configuration ────────────────────────────────────────────────────
    const ConfigFile config("assets/config.yml");
    const SigmaConfig& cfg = config.data;

    InitWindow(cfg.window.width, cfg.window.height, cfg.window.title.c_str());
    SetTargetFPS(cfg.window.fps);
    InitAudioDevice();
    SetMasterVolume(cfg.audio.volume / 100.f);
    SetTraceLogLevel(LOG_ALL);

    // ── 2. UI ───────────────────────────────────────────────────────────────
    ui::loadStyles("assets/ui/styles.yml");
    ui::Screen pause("assets/ui/pause_menu.yml");
    pause.setValue("volume", static_cast<float>(cfg.audio.volume));
    pause.visible = false;

    bool quit = false;
    pause.on("Resume", [&](ui::Element&) { pause.visible = false; })
         .on("Quit",     [&](ui::Element&) { quit = true; })
         .on("VolumeChanged", [](ui::Element& e) {
             if (IsAudioDeviceReady())
                 SetMasterVolume(e.value / 100.f);
         });

    // ── 3. World & Entities ─────────────────────────────────────────────────
    Registry reg;

    const Entity player = makePlayer(reg, 400, 300);
    
    for (int i = 0; i < 8; i++) 
    {
        // Random position for the enemy
        int x = GetRandomValue(100, 700);
        int y = GetRandomValue(100, 500);
        makeEnemy(reg, x, y);
    }
    
    makeWall(reg, 400, 580, 800, 20);
    const Entity cam    = makeCamera(reg, 400, 300, player);

    // ── 4. Systems ──────────────────────────────────────────────────────────
    std::vector<std::shared_ptr<System>> systems;
    std::vector<std::shared_ptr<System>> systems_shaders_bottom;
    std::vector<std::shared_ptr<System>> systems_shaders;
    std::vector<std::shared_ptr<System>> systems_shaders_top;

    // Core systems
    auto playerControl = std::make_shared<PlayerControlSystem>();
    auto collisions    = std::make_shared<CollisionSystem>();
    auto interpolation = std::make_shared<InterpolationSystem>();

    const auto camera = std::make_shared<SceneCamera>();
    playerControl->camera = camera;

    systems.push_back(playerControl);
    systems.push_back(std::make_shared<ProjectileSystem>());
    systems.push_back(std::make_shared<PhysicsSystem>(collisions));
    systems.push_back(collisions);
    systems.push_back(std::make_shared<ProjectileHitSystem>(collisions, camera));
    systems.push_back(interpolation);
    systems.push_back(std::make_shared<FollowSystem>());
    systems.push_back(std::make_shared<RenderSystem>());
    systems.push_back(std::make_shared<PlayerUISystem>());

    // Shader-based systems
    systems_shaders_bottom.push_back(std::make_shared<DeadSystem>(camera));
    systems_shaders.push_back(std::make_shared<FogOfWarSystem>(player, camera));
    systems_shaders.push_back(std::make_shared<WallShadowSystem>(player, camera));
    systems_shaders_top.push_back(std::make_shared<BloodVignetteSystem>(player, camera));

    // ── 5. Game loop ────────────────────────────────────────────────────────
    const float step = 1.f / 50.f;
    float acc      = 0.f;
    
    #if defined(PLATFORM_WEB)
        emscripten_set_main_loop(UpdateDrawFrame, 0, 1);
    #else
        SetTargetFPS(60);   // Set our game to run at 60 frames-per-second
        //--------------------------------------------------------------------------------------
    
        // Main game loop
        while (!WindowShouldClose() && !quit)    // Detect window close button or ESC key
        {
            UpdateLoop(reg, 
                        camera, 
                        cam, 
                        pause, 
                        cfg,
                        step, 
                        acc, 
                        interpolation, 
                        systems, 
                        systems_shaders, 
                        systems_shaders_top, 
                        systems_shaders_bottom
            );
        }
    #endif

    // ── 6. Cleanup ──────────────────────────────────────────────────────────
    CloseAudioDevice();
    CloseWindow();
}


void UpdateLoop(Registry& reg,
                const std::shared_ptr<SceneCamera>& camera, 
                const Entity& cam, 
                ui::Screen& pause, 
                SigmaConfig cfg,
                const float step,
                float& acc,
                const std::shared_ptr<InterpolationSystem>& interpolation,
                std::vector<std::shared_ptr<System>>& systems, 
                std::vector<std::shared_ptr<System>>& systems_shaders, 
                std::vector<std::shared_ptr<System>>& systems_shaders_top, 
                std::vector<std::shared_ptr<System>>& systems_shaders_bottom)
{
    // Input
    if (IsKeyPressed(KEY_P))
        pause.visible = !pause.visible;

    const float dt = pause.visible ? 0.f : std::min(GetFrameTime(), 0.25f);

    // Fixed update
    for (acc += dt; acc >= step; acc -= step) 
    {
        for (auto& s : systems)
            s->fixedUpdate(reg, step);
            
        for (auto& s : systems_shaders)
            s->fixedUpdate(reg, step);
            
        for (auto& s : systems_shaders_top)
            s->fixedUpdate(reg, step);
            
        for (auto& s : systems_shaders_bottom)
            s->fixedUpdate(reg, step);
    }
    interpolation->alpha = acc / step;

    // Update
    for (auto& s : systems)
        s->update(reg, dt);
    for (auto& s : systems_shaders)
        s->update(reg, dt);
    for (auto& s : systems_shaders_top)
        s->update(reg, dt);
    for (auto& s : systems_shaders_bottom)
        s->update(reg, dt);

    // Camera follow
    if (reg.has<Transform2D>(cam))
        camera->lookAt(reg.get<Transform2D>(cam).x, reg.get<Transform2D>(cam).y);

    // Draw
    drawFrame(reg, camera, systems, systems_shaders, systems_shaders_top, systems_shaders_bottom, pause, cfg);
}