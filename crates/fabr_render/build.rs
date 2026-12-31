use std::process::Command;

fn main() {
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let shaders = [
        ("shaders/ui.vert", "ui.vert.spv"),
        ("shaders/ui.frag", "ui.frag.spv"),
        ("shaders/mesh.vert", "mesh.vert.spv"),
        ("shaders/pbr.frag", "pbr.frag.spv"),
        ("shaders/unlit.frag", "unlit.frag.spv"),
        ("shaders/shadow.frag", "shadow.frag.spv"),
        ("shaders/sprite.frag", "sprite.frag.spv"),
        ("shaders/post.vert", "post.vert.spv"),
        ("shaders/post.frag", "post.frag.spv"),
    ];
    for (src, dst) in shaders {
        println!("cargo:rerun-if-changed={src}");
        let dst = format!("{out}/{dst}");
        let status = Command::new("glslc")
            .arg("-O")
            .arg(src)
            .arg("-o")
            .arg(&dst)
            .status()
            .unwrap_or_else(|e| panic!("failed to run glslc for {src}: {e}"));
        assert!(status.success(), "glslc failed on {src}");
    }
}
