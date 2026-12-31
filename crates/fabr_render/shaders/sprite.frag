#version 450
layout(set = 0, binding = 0) uniform Material {
    vec4 base_color;
    vec4 params;
} mat;
layout(set = 0, binding = 1) uniform sampler2D base_map;
layout(location = 0) in vec3 v_world_pos;
layout(location = 1) in vec3 v_normal;
layout(location = 2) in vec2 v_uv;
layout(location = 0) out vec4 out_color;
void main() {
    vec4 tex = texture(base_map, v_uv);
    out_color = vec4(mat.base_color.rgb * tex.rgb, mat.base_color.a * tex.a);
}
