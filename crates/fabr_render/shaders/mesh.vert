#version 450
layout(location = 0) in vec3 pos;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
layout(push_constant) uniform Push {
    mat4 mvp;
    mat4 model;
} pc;
layout(location = 0) out vec3 v_world_pos;
layout(location = 1) out vec3 v_normal;
layout(location = 2) out vec2 v_uv;
void main() {
    vec4 world = pc.model * vec4(pos, 1.0);
    v_world_pos = world.xyz;
    v_normal = mat3(pc.model) * normal;
    v_uv = uv;
    gl_Position = pc.mvp * vec4(pos, 1.0);
}
