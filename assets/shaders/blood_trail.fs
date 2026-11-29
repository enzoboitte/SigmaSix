#version 330

out vec4 finalColor;

uniform vec2  uResolution;
uniform float uIntensity;   // 0..1
uniform float uTime;        // temps écoulé depuis le kill
uniform float uSeed;
uniform vec2  uDirection;   // direction de projection
uniform vec2  uPosition;    // position écran de l'impact

float hash21(vec2 p) {
    p += fract(uSeed * vec2(0.1031, 0.1123)) * 97.0;
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec2 hash22(vec2 p) {
    float n = hash21(p);
    return vec2(n, hash21(p + n * 19.37 + vec2(3.1, 7.7)));
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
        mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    mat2 rot = mat2(0.80, -0.60, 0.60, 0.80);
    for (int i = 0; i < 4; i++) {
        v += a * vnoise(p);
        p = rot * p * 2.03;
        a *= 0.5;
    }
    return v;
}

float staggeredFade(float rnd, float age, float startDelay, float endTime, float softWindow) {
    float batch = mix(rnd, floor(rnd * 6.0 + 0.5) / 6.0, 0.45);
    float fadeStart = mix(startDelay, endTime - softWindow, batch);
    return 1.0 - smoothstep(fadeStart, fadeStart + softWindow, age);
}

float scatterLayer(
    vec2 q,
    vec2 dir,
    vec2 perpDir,
    float reach,
    float age,
    float intensity,
    float gridScale,
    float rStart,
    float rEnd,
    float spreadStart,
    float spreadEnd,
    float densityBase,
    float softness,
    float layerSeed
) {
    float along = dot(q, dir);
    float perp  = dot(q, perpDir);

    if (along < -0.10 || along > reach + 0.22) return 0.0;
    if (abs(perp) > spreadEnd * 2.0) return 0.0;

    // Splash quasi instantané (~0.08s) avec léger overshoot balistique
    float trailDur = 0.085;

    float tRaw = clamp(along / max(reach, 0.0001), 0.0, 1.0);
    float asymWarp = (fbm(vec2(tRaw * 4.5 + layerSeed, uSeed * 1.9)) - 0.5) * 0.60;
    float spread = mix(spreadStart, spreadEnd, pow(tRaw, 1.25)) * max(0.35, 1.0 + asymWarp);

    vec2 uvDir = vec2(along / max(reach, 0.0001), perp / max(spread, 0.001));
    vec2 cellId = floor(uvDir * gridScale);

    float acc = 0.0;
    for (int dy = -2; dy <= 2; dy++) {
        for (int dx = -1; dx <= 1; dx++) {
            vec2 c = cellId + vec2(float(dx), float(dy));
            float rnd = hash21(c + vec2(layerSeed, layerSeed * 1.7));
            vec2 jitter = hash22(c + vec2(layerSeed * 3.1, 13.7)) - 0.5;

            float uAlong = (c.x + 0.5 + jitter.x * 1.15) / gridScale;
            float uPerp  = (c.y + 0.5 + jitter.y * 1.15) / gridScale;

            float wave = (fbm(vec2(uAlong * 3.8 + layerSeed, uSeed * 2.3)) - 0.5) * 0.45 * pow(uAlong, 0.7);
            uPerp += wave;

            if (uAlong < 0.0 || uAlong > 1.08) continue;
            if (abs(uPerp) > 1.55) continue;

            // Claque très rapide (0 -> 85 ms)
            float dropAppearTime = uAlong * trailDur;
            float dropAppear = smoothstep(dropAppearTime, dropAppearTime + 0.015, age);
            if (dropAppear <= 0.001) continue;

            float prob = densityBase * mix(0.40, 1.25, pow(uAlong, 1.15)) * (0.45 + 0.55 * intensity);
            float edgeNoise = (vnoise(vec2(uAlong * 8.0 + rnd * 5.0, uSeed)) - 0.5) * 0.75;
            float latFalloff = exp(-pow(uPerp, 2.0) * max(0.60, 1.40 + edgeNoise));
            if (rnd > prob * latFalloff) continue;

            vec2 dropPos = dir * (uAlong * reach) + perpDir * (uPerp * spread);

            float sizeCurve = mix(rStart, rEnd, pow(uAlong, 1.45));
            float sizeVar = mix(0.45, mix(1.4, 2.1, uAlong), hash21(c + vec2(41.2, layerSeed)));
            float radius = sizeCurve * sizeVar;

            vec2 d = q - dropPos;
            float dAlong = dot(d, dir);
            float dPerp  = dot(d, perpDir);
            float stretch = mix(1.15, 1.65, uAlong);
            float warp = (fbm(q * 36.0 + rnd * 25.0) - 0.5) * 0.55 * radius;
            float dist = length(vec2(dAlong / (radius * stretch), (dPerp + warp) / radius));

            float vanishRnd = hash21(c + vec2(83.7, layerSeed * 2.3));
            float fadeOut = staggeredFade(vanishRnd, age, 2.5, 12.0, 1.4);

            float dropMask = (1.0 - smoothstep(0.05, 1.0 + softness, dist)) * dropAppear * fadeOut;
            acc = max(acc, dropMask);
        }
    }

    return acc;
}

void main() {
    float intensity = clamp(uIntensity, 0.0, 1.0);
    if (intensity <= 0.001) discard;

    float maxLife = 13.5;
    if (uTime <= 0.0 || uTime >= maxLife) discard;

    vec2 pix = gl_FragCoord.xy;
    float minSide = min(uResolution.x, uResolution.y);
    vec2 screenCenter = uResolution * 0.5;
    vec2 q = ((pix - uPosition) / minSide) * 1.8;

    // +Y pointe vers le bas dans Raylib
    q.y = -q.y;

    float dirLen = length(uDirection);
    vec2 dir = (dirLen > 0.0001) ? (uDirection / dirLen) : vec2(1.0, 0.0);
    vec2 perpDir = vec2(-dir.y, dir.x);

    float reach = mix(0.14, 0.34, intensity);

    // 1. Mini-taches dès le départ
    float microDrops = scatterLayer(
        q, dir, perpDir, reach, uTime, intensity,
        13.0, 0.0015, 0.0085, 0.020, 0.12, 0.95, 0.45, 11.0
    );

    // 2. Gouttes moyennes
    float midDrops = scatterLayer(
        q, dir, perpDir, reach, uTime, intensity,
        7.5, 0.0035, 0.022, 0.030, 0.16, 0.75, 0.55, 29.0
    );

    // 3. Grosses taches
    float bigDrops = scatterLayer(
        q, dir, perpDir, reach, uTime, intensity,
        5.0, 0.006, 0.034, 0.025, 0.18, 0.55, 0.65, 53.0
    );

    // 4. Éclaboussures radiales courtes au point d'impact (effet splash sec)
    float radialBurst = 0.0;
    {
        float burstAge = smoothstep(0.0, 0.015, uTime) * (1.0 - smoothstep(0.05, 0.14, uTime));
        if (burstAge > 0.001) {
            vec2 toQ = q;
            float rDist = length(toQ);
            float ang = atan(toQ.y, toQ.x);
            float dirAlign = max(0.0, dot(normalize(toQ + vec2(1e-5)), dir));
            float rays = vnoise(vec2(ang * 14.0 + uSeed * 5.0, uSeed * 2.1));
            float maxBurstR = mix(0.05, 0.13, intensity) * (0.45 + 0.85 * dirAlign) * (0.5 + 0.9 * rays);
            float burstFade = staggeredFade(vnoise(toQ * 35.0 + uSeed), uTime, 2.5, 12.0, 1.4);
            float streak = (1.0 - smoothstep(0.0, maxBurstR, rDist)) * smoothstep(0.58, 0.85, rays) * burstFade;
            radialBurst = streak * 0.85;
        }
    }

    // 5. Mare de sang là où le personnage s'arrête : claque dès la fin du splash (~0.07s)
    vec2 poolCenter = dir * reach;
    vec2 toPool = q - poolCenter;
    float angle = atan(toPool.y, toPool.x);
    float distPool = length(toPool);

    float lobe1 = sin(angle * 3.0 + uSeed * 2.1) * 0.18;
    float lobe2 = cos(angle * 5.0 - uSeed * 1.4) * 0.13;
    float noisePool = (fbm(q * 22.0 + vec2(uSeed * 7.3, 19.1)) - 0.5) * 0.50;
    float poolRadius = mix(0.055, 0.125, intensity) * (1.0 + lobe1 + lobe2 + noisePool);

    float forwardBias = max(dot(normalize(toPool + vec2(1e-5)), dir), 0.0) * 0.18 * poolRadius;
    float poolBase = 1.0 - smoothstep(poolRadius * 0.35, poolRadius + forwardBias + 0.025, distPool);

    float satCellScale = 24.0;
    float satRnd = vnoise(q * satCellScale + vec2(uSeed * 3.7, 91.0));
    float satNoise = fbm(q * 36.0 + uSeed * 11.0);
    float satRaw = smoothstep(0.65, 0.82, satNoise) * (1.0 - smoothstep(poolRadius * 0.7, poolRadius * 2.2, distPool)) * 0.8;
    float satFade = staggeredFade(satRnd, uTime, 2.8, 12.2, 1.5);
    float satMask = satRaw * satFade;

    float poolAppear = smoothstep(0.05, 0.09, uTime);
    float poolFade = staggeredFade(0.85, uTime, 5.5, 13.0, 2.0);
    float poolTotal = max(poolBase * poolAppear * poolFade, satMask);

    float dropsCombined = max(max(microDrops, midDrops * 0.9), bigDrops * 0.85);
    float mask = clamp(max(max(dropsCombined, radialBurst), poolTotal), 0.0, 1.0);
    if (mask <= 0.01) discard;

    float dry = smoothstep(0.5, 11.0, uTime);
    float thick = fbm(q * 18.0 + uSeed);

    vec3 freshBlood = mix(vec3(0.42, 0.02, 0.02), vec3(0.62, 0.05, 0.03), thick);
    vec3 driedBlood = mix(vec3(0.14, 0.01, 0.012), vec3(0.26, 0.02, 0.015), thick);
    vec3 color = mix(freshBlood, driedBlood, dry);

    float wetness = (1.0 - dry) * smoothstep(0.35, 0.95, mask);
    color += vec3(0.18, 0.03, 0.02) * wetness * 0.25;

    float alpha = clamp(mask * mix(0.60, 0.88, intensity), 0.0, 0.92);

    finalColor = vec4(color, alpha);
}