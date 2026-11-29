#include <cmath>
#include <raylib.h>
#include <limits>

namespace SigmaUtils
{
    // Retourne le vecteur unitaire orienté de p1 vers p2
    Vector2 getNormalizedDirection(Vector2 p1, Vector2 p2)
    {
        Vector2 direction = {p2.x - p1.x, p2.y - p1.y};
        float length = std::sqrt(direction.x * direction.x + direction.y * direction.y);
        if (length > std::numeric_limits<float>::epsilon())
        {
            direction.x /= length;
            direction.y /= length;
        }
        return direction;
    }

    // Retourne l'angle en radians entre p1 et p2 (par rapport à l'axe des X)
    float getAngleBetween(Vector2 p1, Vector2 p2)
    {
        Vector2 direction = {p2.x - p1.x, p2.y - p1.y};
        return std::atan2(direction.y, direction.x);
    }
}