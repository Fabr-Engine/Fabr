use std::process::Command;

fn main() {
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let shaders = [
        ("shaders/ui.vert", "ui.vert.spv"),
        ("shaders/ui.frag", "ui.frag.spv"),
        ("shaders/cube.vert", "cube.vert.spv"),
        ("shaders/cube.frag", "cube.frag.spv"),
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
