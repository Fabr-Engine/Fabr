#version 450
layout(set = 0, binding = 0) uniform sampler2D scene_color;
layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 out_color;
vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}
void main() {
    vec3 hdr = texture(scene_color, v_uv).rgb;
    vec3 mapped = aces(hdr * 0.9);
    out_color = vec4(pow(mapped, vec3(1.0 / 2.2)), 1.0);
}
