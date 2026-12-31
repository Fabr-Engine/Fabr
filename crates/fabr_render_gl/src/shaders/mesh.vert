#version 330 core
layout(location = 0) in vec3 pos;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec4 model0;
layout(location = 4) in vec4 model1;
layout(location = 5) in vec4 model2;
layout(location = 6) in vec4 model3;
uniform mat4 u_view_proj;
out vec3 v_world_pos;
out vec3 v_normal;
out vec2 v_uv;
void main() {
    mat4 model = mat4(model0, model1, model2, model3);
    vec4 world = model * vec4(pos, 1.0);
    v_world_pos = world.xyz;
    v_normal = mat3(model) * normal;
    v_uv = uv;
    gl_Position = u_view_proj * world;
}
