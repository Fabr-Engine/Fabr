#version 450
layout(push_constant) uniform Push {
    mat4 mvp;
    vec4 light;
} pc;
layout(location = 0) in vec3 v_normal;
layout(location = 0) out vec4 out_color;
void main() {
    vec3 n = normalize(v_normal);
    float d = max(dot(n, normalize(pc.light.xyz)), 0.0);
    float l = 0.20 + 0.72 * d;
    vec3 base = vec3(0.88, 0.86, 0.82);
    out_color = vec4(base * l, 1.0);
}
