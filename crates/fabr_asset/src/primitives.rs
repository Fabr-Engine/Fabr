//! Built-in primitive meshes: cube, sphere and plane.

use crate::mesh::{MeshData, MeshVertex};

type Face = ([f32; 3], [[f32; 3]; 4], [[f32; 2]; 4]);

pub fn cube() -> MeshData {
    let faces: [Face; 6] = [
        (
            [1.0, 0.0, 0.0],
            [
                [0.5, -0.5, -0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [0.5, 0.5, -0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [-0.5, 0.5, 0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
        (
            [0.0, 0.0, 1.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        ),
    ];
    let mut mesh = MeshData {
        vertices: Vec::with_capacity(24),
        indices: Vec::with_capacity(36),
    };
    for (normal, corners, uvs) in faces {
        let base = mesh.vertices.len() as u32;
        for (corner, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(MeshVertex {
                pos: corner,
                normal,
                uv,
            });
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

/// Unit quad on the XY plane facing +Z with UVs; used by 2D sprites.
pub fn quad() -> MeshData {
    let normal = [0.0, 0.0, 1.0];
    MeshData {
        vertices: vec![
            MeshVertex {
                pos: [-0.5, -0.5, 0.0],
                normal,
                uv: [0.0, 1.0],
            },
            MeshVertex {
                pos: [-0.5, 0.5, 0.0],
                normal,
                uv: [0.0, 0.0],
            },
            MeshVertex {
                pos: [0.5, 0.5, 0.0],
                normal,
                uv: [1.0, 0.0],
            },
            MeshVertex {
                pos: [0.5, -0.5, 0.0],
                normal,
                uv: [1.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

pub fn plane(size: f32) -> MeshData {
    let h = size * 0.5;
    let normal = [0.0, 1.0, 0.0];
    MeshData {
        vertices: vec![
            MeshVertex {
                pos: [-h, 0.0, -h],
                normal,
                uv: [0.0, 0.0],
            },
            MeshVertex {
                pos: [-h, 0.0, h],
                normal,
                uv: [0.0, 1.0],
            },
            MeshVertex {
                pos: [h, 0.0, h],
                normal,
                uv: [1.0, 1.0],
            },
            MeshVertex {
                pos: [h, 0.0, -h],
                normal,
                uv: [1.0, 0.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

pub fn sphere(slices: u32, stacks: u32) -> MeshData {
    let radius = 0.5;
    let mut vertices = Vec::new();
    for stack in 0..=stacks {
        let phi = std::f32::consts::PI * (stack as f32 / stacks as f32);
        let y = phi.cos();
        let ring = phi.sin();
        for slice in 0..=slices {
            let theta = std::f32::consts::TAU * (slice as f32 / slices as f32);
            let normal = [ring * theta.cos(), y, ring * theta.sin()];
            vertices.push(MeshVertex {
                pos: [normal[0] * radius, normal[1] * radius, normal[2] * radius],
                normal,
                uv: [
                    slice as f32 / slices as f32,
                    1.0 - stack as f32 / stacks as f32,
                ],
            });
        }
    }
    let mut indices = Vec::new();
    let stride = slices + 1;
    for stack in 0..stacks {
        for slice in 0..slices {
            let a = stack * stride + slice;
            let b = a + stride;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    MeshData { vertices, indices }
}
