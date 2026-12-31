//! `fabr_build <scene> <out_dir> [--no-player]`: cook a scene into a game package and
//! build/copy a player binary with only the runtimes the scene uses.

use std::path::{Path, PathBuf};
use std::process::Command;

use fabr_build::{cook, player_binary_name, player_features};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut scene: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut build_player = true;
    for arg in args.by_ref() {
        match arg.as_str() {
            "--no-player" => build_player = false,
            other => {
                if scene.is_none() {
                    scene = Some(PathBuf::from(other));
                } else if out.is_none() {
                    out = Some(PathBuf::from(other));
                } else {
                    eprintln!("unexpected argument {other}");
                    std::process::exit(2);
                }
            }
        }
    }
    let (Some(scene), Some(out)) = (scene, out) else {
        eprintln!("usage: fabr_build <scene> <out_dir> [--no-player]");
        std::process::exit(2);
    };
    let cwd = std::env::current_dir().expect("cwd");
    if let Err(err) = run(&cwd, &scene, &out, build_player) {
        eprintln!("export failed: {err}");
        std::process::exit(1);
    }
}

fn run(cwd: &Path, scene: &Path, out: &Path, build_player: bool) -> Result<(), String> {
    let report = cook(cwd, scene, out)?;
    println!("cooked scene: {}", report.scene);
    for file in &report.files {
        println!("  {:>9}  {}", file.bytes, file.path);
    }
    let runtimes: Vec<&str> = report.runtimes.iter().map(|r| r.name()).collect();
    println!(
        "package: {} files, {} bytes, runtimes: [{}]",
        report.files.len(),
        report.total_bytes,
        runtimes.join(", ")
    );
    if !build_player {
        return Ok(());
    }
    let features = player_features(&report.runtimes);
    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("-p")
        .arg("fabr_player")
        .arg("--release")
        .arg("--no-default-features");
    if !features.is_empty() {
        cmd.arg("--features").arg(features.join(","));
    }
    cmd.current_dir(cwd);
    let status = cmd.status().map_err(|e| format!("run cargo build: {e}"))?;
    if !status.success() {
        return Err("cargo build -p fabr_player failed".to_owned());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| cwd.join("target"));
    let built = target.join("release").join(player_binary_name());
    let dest = out.join(player_binary_name());
    std::fs::copy(&built, &dest)
        .map_err(|e| format!("copy {} to {}: {e}", built.display(), dest.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dest)
            .map_err(|e| format!("stat {}: {e}", dest.display()))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dest, perms)
            .map_err(|e| format!("chmod {}: {e}", dest.display()))?;
    }
    let size = std::fs::metadata(&dest)
        .map_err(|e| format!("stat {}: {e}", dest.display()))?
        .len();
    println!(
        "player: {} ({} bytes, features: [{}])",
        dest.display(),
        size,
        features.join(", ")
    );
    Ok(())
}
