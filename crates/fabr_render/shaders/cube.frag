#version 450
layout(push_constant) uniform Push {
    mat4 mvp;
    vec4 color;
    vec4 light;
} pc;
layout(location = 0) in vec3 v_normal;
layout(location = 0) out vec4 out_color;
void main() {
    vec3 n = normalize(v_normal);
    float d = max(dot(n, normalize(pc.light.xyz)), 0.0);
    float sky = 0.5 + 0.5 * n.y;
    vec3 lit = pc.color.rgb * (0.16 + 0.72 * d + 0.08 * sky);
    out_color = vec4(lit, 1.0);
}
