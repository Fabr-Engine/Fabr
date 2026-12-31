#version 330 core
uniform vec4 u_base_color;
uniform sampler2D u_base_map;
in vec3 v_world_pos;
in vec3 v_normal;
in vec2 v_uv;
out vec4 out_color;
void main() {
    vec4 tex = texture(u_base_map, v_uv);
    out_color = vec4(u_base_color.rgb * tex.rgb, u_base_color.a * tex.a);
}
