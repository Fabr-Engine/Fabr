#version 450
layout(set = 0, binding = 0) uniform Material {
    vec4 base_color;
    vec4 params;
} mat;
layout(set = 0, binding = 1) uniform sampler2D base_map;
layout(set = 1, binding = 0) uniform Frame {
    vec4 light_dir;
    vec4 light_color;
    vec4 ambient;
    vec4 camera_pos;
} frame;
layout(location = 0) in vec3 v_world_pos;
layout(location = 1) in vec3 v_normal;
layout(location = 2) in vec2 v_uv;
layout(location = 0) out vec4 out_color;
const float PI = 3.14159265;
void main() {
    vec4 tex = texture(base_map, v_uv);
    vec3 albedo = mat.base_color.rgb * tex.rgb;
    float metallic = clamp(mat.params.x, 0.0, 1.0);
    float roughness = clamp(mat.params.y, 0.05, 1.0);
    vec3 n = normalize(v_normal);
    vec3 l = normalize(-frame.light_dir.xyz);
    vec3 v = normalize(frame.camera_pos.xyz - v_world_pos);
    vec3 h = normalize(v + l);
    float ndotl = max(dot(n, l), 0.0);
    float ndotv = max(dot(n, v), 1e-4);
    float ndoth = max(dot(n, h), 0.0);
    float vdoth = max(dot(v, h), 0.0);
    vec3 f0 = mix(vec3(0.04), albedo, metallic);
    float a = roughness * roughness;
    float a2 = a * a;
    float d_den = ndoth * ndoth * (a2 - 1.0) + 1.0;
    float d = a2 / (PI * d_den * d_den);
    float k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    float g = (ndotv / (ndotv * (1.0 - k) + k)) * (ndotl / (ndotl * (1.0 - k) + k));
    vec3 f = f0 + (1.0 - f0) * pow(1.0 - vdoth, 5.0);
    vec3 spec = d * g * f / max(4.0 * ndotv * ndotl, 1e-4);
    vec3 kd = (1.0 - f) * (1.0 - metallic);
    vec3 radiance = frame.light_color.rgb * ndotl;
    vec3 color = kd * albedo * radiance + spec * radiance;
    float sky = 0.5 + 0.5 * n.y;
    vec3 amb = frame.ambient.rgb * mix(0.5, 1.2, sky);
    color += albedo * (1.0 - metallic) * amb;
    float fresnel = pow(1.0 - ndotv, 3.0);
    color += mix(f0, vec3(1.0), fresnel * 0.5) * amb * mix(0.35, 1.8, 1.0 - roughness) * (0.5 + 0.5 * sky);
    out_color = vec4(color, 1.0);
}
