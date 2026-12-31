#version 450
layout(location = 0) in vec3 pos;
layout(location = 1) in vec3 normal;
layout(push_constant) uniform Push {
    mat4 mvp;
    vec4 color;
    vec4 light;
} pc;
layout(location = 0) out vec3 v_normal;
void main() {
    gl_Position = pc.mvp * vec4(pos, 1.0);
    v_normal = normal;
}
