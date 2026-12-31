//! Generates the shared benchmark scene: a grid of cubes, a camera and a directional light.
//! Usage: `fabr_scene_gen <out.ember> [grid like 20x20x25] [spacing]`

use fabr_math::camera::rh::view::look_at_mat4;
use fabr_math::{Quat, Vec3};
use fabr_scene::{
    Camera, Component, Light, LightKind, Material, MeshKind, MeshRenderer, MeshSource, Scene,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(out) = args.next() else {
        eprintln!("usage: fabr_scene_gen <out.ember> [grid e.g. 20x20x25] [spacing]");
        std::process::exit(2);
    };
    let grid = args.next().unwrap_or_else(|| "20x20x25".to_owned());
    let spacing: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(1.5);
    let dims: Vec<usize> = grid.split('x').filter_map(|v| v.parse().ok()).collect();
    let [nx, ny, nz] = match dims.as_slice() {
        [x, y, z] => [*x, *y, *z],
        _ => {
            eprintln!("bad grid '{grid}', expected NxNxN");
            std::process::exit(2);
        }
    };
    let total: usize = nx * ny * nz;
    let eye = if total <= 1000 {
        Vec3::new(12.0, 10.0, 16.0)
    } else {
        Vec3::new(30.0, 24.0, 38.0)
    };

    let mut scene = Scene::new("bench");
    let view = look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
    let rotation = Quat::from_mat4(&view.inverse());
    let cam = scene.create_object("Main Camera", None);
    {
        let obj = scene.object_mut(cam).unwrap();
        obj.add_component(Component::Camera(Camera {
            field_of_view: 60.0,
            near_clip: 0.3,
            far_clip: 400.0,
            ..Camera::default()
        }));
        let t = obj.transform_mut();
        t.position = eye;
        t.rotation = rotation;
    }
    let light = scene.create_object("Directional Light", None);
    {
        let obj = scene.object_mut(light).unwrap();
        obj.add_component(Component::Light(Light {
            kind: LightKind::Directional,
            color: [1.0, 0.97, 0.92],
            intensity: 1.0,
        }));
        obj.transform_mut()
            .set_euler_degrees(Vec3::new(50.0, -30.0, 0.0));
    }
    let material = Material {
        base_color: [0.82, 0.80, 0.76, 1.0],
        metallic: 0.1,
        roughness: 0.5,
        ..Material::default()
    };
    for x in 0..nx {
        for y in 0..ny {
            for z in 0..nz {
                let id = scene.create_object(format!("Cube_{x}_{y}_{z}"), None);
                let obj = scene.object_mut(id).unwrap();
                obj.add_component(Component::MeshRenderer(MeshRenderer {
                    mesh: MeshSource::Primitive(MeshKind::Cube),
                    material: material.clone(),
                }));
                obj.transform_mut().position = Vec3::new(
                    (x as f32 - (nx as f32 - 1.0) * 0.5) * spacing,
                    (y as f32 - (ny as f32 - 1.0) * 0.5) * spacing + 0.5,
                    (z as f32 - (nz as f32 - 1.0) * 0.5) * spacing,
                );
            }
        }
    }
    if let Err(err) = scene.save(std::path::Path::new(&out)) {
        eprintln!("fabr_scene_gen: {err}");
        std::process::exit(1);
    }
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!("wrote {out}: {total} cubes, {bytes} bytes");
}
