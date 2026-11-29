#pragma once
#include <SigmaSix/ecs/Registry.hpp>
#include <SigmaSix/components/Components.hpp>
#include <random>
#include <sstream>
#include <iomanip>

// UUID v4 simplifié : "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx"
// Format hexadécimal 36 caractères, unique et standard.
static std::string generateUUID(std::string prefix = "")
{
    thread_local std::mt19937 rng(std::random_device{}());
    thread_local std::uniform_int_distribution<int> hex(0, 15);
    thread_local std::uniform_int_distribution<int> y   (8, 11); // 8,9,A,B

    const char hexdigits[] = "0123456789abcdef";
    std::string u(36, '-');

    // positions des bits y (version 4 = bit 12 fixed, variant bits = 10xx)
    //   xxxxxxxx-xxxx-4xxx-[y]xxx-xxxxxxxxxxxx
    //   01234567 9012 34 5678 9012 345678901234
    //   index:     14   16-19 20
    u[14] = '4';
    u[19] = hexdigits[y(rng)];

    for (int i = 0; i < 36; ++i) {
        if (i == 8 || i == 13 || i == 18 || i == 23) continue;
        u[i] = hexdigits[hex(rng)];
    }
    return (prefix.size() > 0 ? prefix + "-" : "") + u;
}

// Prefabs = fonctions qui assemblent des composants sur une entité.
inline Entity makeBody(Registry& r, float x, float y, float w, float h, Color c) {
    Entity e = r.create();
    r.add<Transform2D>(e, Transform2D{x, y, 0, 0});
    r.add<Sprite>(e, Sprite{c, w, h});
    r.add<Rigidbody>(e);
    r.add<Collider>(e, Collider{w, h});
    return e;
}
inline Entity makePlayer(Registry& r, float x, float y) {
    Entity e = makeBody(r, x, y, 32, 32, GREEN);
    r.add<Tag>(e, Tag{generateUUID("player")});
    r.add<Player>(e);
    r.add<ShaderComponent>(e, ShaderComponent{"outline", {{"thickness", 3.f}}});
    r.add<FogOfWar>(e);
    return e;
}
inline Entity makeEnemy(Registry& r, float x, float y) 
{ 
    Entity e = makeBody(r, x, y, 32, 32, RED);
    r.add<Tag>(e, Tag{generateUUID("enemy")});
    // Enemy is a dynamic body so it can receive knockback
    //r.get<Rigidbody>(e).isKinematic = false;
    r.get<Collider>(e).isTrigger = true;
    r.add<Enemy>(e, Enemy{ .health = 100 });
    return e;
}
inline Entity makeWall(Registry& r, float x, float y, float w, float h) {
    Entity e = makeBody(r, x, y, w, h, GRAY);
    r.add<Tag>(e, Tag{generateUUID("wall")});
    r.get<Rigidbody>(e).isKinematic = true;
    r.add<Wall>(e);
    return e;
}
inline Entity makeCamera(Registry& r, float x, float y, Entity target) {
    Entity e = r.create();
    r.add<Tag>(e, Tag{generateUUID("camera")});
    r.add<Transform2D>(e, Transform2D{x, y, 0, 0});
    r.add<FollowTarget>(e, FollowTarget{target, 0.f});
    return e;
}
inline Entity makeProjectile(Registry& r, float x, float y, float w, float h, Color c) 
{
    Entity e = makeBody(r, x, y, w, h, c);
    r.add<Tag>(e, Tag{generateUUID("projectile")});
    r.get<Collider>(e).isTrigger = true;
    return e;
}