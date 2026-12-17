#version 330

// Minimap: the map texture cut into a disc. uSrc = drawn part of the texture in UV (x, y, w, h),
// so `local` goes 0..1 across the drawn square whatever the zoom.
in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform vec4 uSrc;

out vec4 finalColor;

void main() {
    vec2 local = (fragTexCoord - uSrc.xy) / uSrc.zw;
    float disc = 1.0 - smoothstep(0.49, 0.5, distance(local, vec2(0.5)));
    // Outside the map: nothing (the dark disc below shows through).
    float inside = step(0.0, fragTexCoord.x) * step(fragTexCoord.x, 1.0)
                 * step(0.0, fragTexCoord.y) * step(fragTexCoord.y, 1.0);
    vec4 c = texture(texture0, fragTexCoord) * colDiffuse * fragColor;
    finalColor = vec4(c.rgb, c.a * disc * inside);
}
