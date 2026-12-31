#version 450
layout(location = 0) in vec3 pos;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec4 m0;
layout(location = 4) in vec4 m1;
layout(location = 5) in vec4 m2;
layout(location = 6) in vec4 m3;
layout(push_constant) uniform Push {
    mat4 view_proj;
} pc;
layout(location = 0) out vec3 v_world_pos;
layout(location = 1) out vec3 v_normal;
layout(location = 2) out vec2 v_uv;
void main() {
    mat4 model = mat4(m0, m1, m2, m3);
    vec4 world = model * vec4(pos, 1.0);
    v_world_pos = world.xyz;
    v_normal = mat3(model) * normal;
    v_uv = uv;
    gl_Position = pc.view_proj * world;
}
