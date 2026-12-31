//! glTF / GLB import: bakes node transforms and merges primitives into one [`MeshData`].

use std::path::Path;

use fabr_math::{Mat4, Vec3};

use crate::mesh::{MeshData, MeshVertex};

pub fn load_model(path: &Path) -> Result<MeshData, String> {
    let (document, buffers, _images) =
        gltf::import(path).map_err(|e| format!("gltf {}: {e}", path.display()))?;
    let mut out = MeshData::default();
    let mut primitives = 0;
    for node in document.nodes() {
        let Some(node_mesh) = node.mesh() else {
            continue;
        };
        let matrix = Mat4::from_cols_array_2d(&node.transform().matrix());
        for primitive in node_mesh.primitives() {
            let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = positions.collect();
            let mut normals: Vec<[f32; 3]> = Vec::new();
            if let Some(iter) = reader.read_normals() {
                normals.extend(iter);
            }
            let mut uvs: Vec<[f32; 2]> = Vec::new();
            if let Some(iter) = reader.read_tex_coords(0) {
                uvs.extend(iter.into_f32());
            }
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let mut part = MeshData::default();
            let has_normals = normals.len() == positions.len();
            for (i, pos) in positions.into_iter().enumerate() {
                part.vertices.push(MeshVertex {
                    pos,
                    normal: if has_normals {
                        normals[i]
                    } else {
                        [0.0, 1.0, 0.0]
                    },
                    uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                });
            }
            part.indices = indices;
            if !has_normals {
                compute_normals(&mut part);
            }
            part.apply_matrix(matrix);
            out.merge(&part);
            primitives += 1;
        }
    }
    if primitives == 0 || out.vertices.is_empty() {
        return Err(format!("gltf {}: no mesh primitives", path.display()));
    }
    Ok(out)
}

fn compute_normals(mesh: &mut MeshData) {
    let mut accum = vec![Vec3::ZERO; mesh.vertices.len()];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= accum.len() || b >= accum.len() || c >= accum.len() {
            continue;
        }
        let pa = Vec3::from_array(mesh.vertices[a].pos);
        let pb = Vec3::from_array(mesh.vertices[b].pos);
        let pc = Vec3::from_array(mesh.vertices[c].pos);
        let n = (pb - pa).cross(pc - pa);
        accum[a] += n;
        accum[b] += n;
        accum[c] += n;
    }
    for (vertex, n) in mesh.vertices.iter_mut().zip(accum) {
        vertex.normal = n.normalize_or_zero().to_array();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_repo_glb_with_normals_and_uvs() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/crate.glb");
        let mesh = load_model(&path).expect("crate.glb loads");
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        let (min, max) = mesh.bounds().unwrap();
        assert!(
            (max - min - fabr_math::Vec3::ONE).length() < 1e-4,
            "crate should be unit sized"
        );
        assert!(mesh.vertices.iter().any(|v| v.uv == [1.0, 1.0]));
        assert!(mesh.vertices.iter().any(|v| v.uv == [0.0, 0.0]));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(load_model(Path::new("/nonexistent/fabr.glb")).is_err());
    }
}
