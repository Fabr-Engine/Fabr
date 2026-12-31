#version 330 core
uniform vec4 u_base_color;
in vec3 v_world_pos;
in vec3 v_normal;
in vec2 v_uv;
out vec4 out_color;
void main() {
    out_color = vec4(u_base_color.rgb, 1.0);
}
