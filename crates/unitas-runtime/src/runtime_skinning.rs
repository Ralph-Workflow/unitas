use unitas_asset::cooked_skinned::CookedSkinnedMesh;
use unitas_core::EntityId;
use unitas_render::{Mat4, Vec3};

use super::Runtime;
use crate::presenter::transform_to_mat4;

/// A skinned mesh the runtime deforms from the world transforms of its bones.
#[derive(Debug)]
pub struct SkinnedMeshInstance {
    pub mesh: CookedSkinnedMesh,
    pub entity: EntityId,
    /// The renderer that draws the skinned mesh, so a caller that owns the
    /// mesh reaches the renderer that belongs to it.
    pub renderer: u64,
    pub bones: Vec<Option<EntityId>>,
    pub bone_versions: Vec<u64>,
    pub updates: u64,
}

impl Runtime {
    /// Materializes a cooked skinned mesh: the bones are bound by their scene
    /// path, the bind pose geometry becomes a render mesh, and the entity
    /// draws it.
    pub fn create_skinned_mesh(&mut self, entity: EntityId, cooked: CookedSkinnedMesh) -> u64 {
        let bones: Vec<Option<EntityId>> = cooked
            .bone_paths
            .iter()
            .map(|path| self.resolve_bone_path(path))
            .collect();
        // A version no transform carries, so the first frame that reaches the
        // mesh skins it: a mesh is never drawn with its raw bind geometry.
        let bone_versions = vec![u64::MAX; bones.len()];
        let positions = cooked.positions.iter().map(to_vec3).collect();
        let normals = cooked.normals.iter().map(to_vec3).collect();
        let render_mesh = self.create_render_mesh_with_uvs(
            positions,
            normals,
            cooked.indices.clone(),
            cooked.uvs.clone(),
        );
        let material = self.create_render_material();
        let renderer = self.create_render_renderer(Some(entity), Some(render_mesh), Some(material));
        self.render.skinned_meshes.insert(
            render_mesh,
            SkinnedMeshInstance {
                mesh: cooked,
                entity,
                renderer,
                bones,
                bone_versions,
                updates: 0,
            },
        );
        render_mesh
    }

    /// The entity a bone path names, the path being the names of the bone and
    /// of its ancestors, separated by slashes.
    fn resolve_bone_path(&self, path: &str) -> Option<EntityId> {
        let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        let root = segments.first()?;
        for scene in &self.scenes {
            let Some(mut current) = scene.graph.iter_breadth_first().find(|entity| {
                scene
                    .graph
                    .entity(*entity)
                    .is_some_and(|node| node.name == *root)
            }) else {
                continue;
            };
            let mut found = true;
            for segment in &segments[1..] {
                let Some(child) = scene
                    .graph
                    .children_of(current)
                    .iter()
                    .copied()
                    .find(|entity| {
                        scene
                            .graph
                            .entity(*entity)
                            .is_some_and(|node| node.name == *segment)
                    })
                else {
                    found = false;
                    break;
                };
                current = child;
            }
            if found {
                return Some(current);
            }
        }
        None
    }

    /// Deforms every skinned mesh whose bones moved since the last update.
    /// A mesh whose bones stood still keeps the geometry it has.
    pub fn update_skinned_meshes(&mut self) {
        let handles: Vec<u64> = self.render.skinned_meshes.keys().copied().collect();
        for handle in handles {
            let Some(instance) = self.render.skinned_meshes.get(&handle) else {
                continue;
            };
            let mut matrices = Vec::with_capacity(instance.bones.len());
            let mut versions = Vec::with_capacity(instance.bones.len());
            let mut changed = false;
            for (index, bone) in instance.bones.iter().enumerate() {
                let (version, matrix) = match bone {
                    Some(entity) => (
                        self.world_transform_version(*entity),
                        self.bone_matrix(*entity),
                    ),
                    None => (0, Mat4::identity()),
                };
                changed |= version != instance.bone_versions[index];
                versions.push(version);
                matrices.push(matrix);
            }
            if !changed {
                continue;
            }
            let mesh_matrix = self
                .entity_transform(instance.entity)
                .map_or_else(Mat4::identity, |transform| transform_to_mat4(&transform));
            let (positions, normals) = skin_mesh(&instance.mesh, &matrices, &mesh_matrix);
            self.update_render_mesh_positions_normals(handle, positions, normals);
            if let Some(instance) = self.render.skinned_meshes.get_mut(&handle) {
                instance.bone_versions = versions;
                instance.updates += 1;
            }
        }
    }

    /// The world matrix of a bone.
    fn bone_matrix(&self, entity: EntityId) -> Mat4 {
        self.entity_transform(entity)
            .map_or_else(Mat4::identity, |transform| transform_to_mat4(&transform))
    }

    /// The number of times the skinned meshes were deformed.
    pub fn skinned_mesh_update_count(&self) -> u64 {
        self.render
            .skinned_meshes
            .values()
            .map(|instance| instance.updates)
            .sum()
    }
}

/// The deformed positions and normals of a skinned mesh: every vertex is
/// placed by the weighted sum of the skinning matrices of its bones.
fn skin_mesh(
    cooked: &CookedSkinnedMesh,
    bone_matrices: &[Mat4],
    mesh_matrix: &Mat4,
) -> (Vec<Vec3>, Vec<Vec3>) {
    let mesh_inverse = mesh_matrix.inverse().unwrap_or_else(Mat4::identity);
    let skinning: Vec<Mat4> = bone_matrices
        .iter()
        .enumerate()
        .map(|(index, matrix)| {
            let bind = cooked
                .inverse_bind_matrices
                .get(index)
                .map_or_else(Mat4::identity, bind_matrix);
            mesh_inverse
                .mul_mat4(matrix)
                .mul_mat4(&bind)
                .mul_mat4(mesh_matrix)
        })
        .collect();
    let mut positions = Vec::with_capacity(cooked.positions.len());
    let mut normals = Vec::with_capacity(cooked.normals.len());
    for (index, position) in cooked.positions.iter().enumerate() {
        let point = to_vec3(position);
        let normal = cooked.normals.get(index).map_or(Vec3::ZERO, to_vec3);
        let mut skinned_point = Vec3::ZERO;
        let mut skinned_normal = Vec3::ZERO;
        if let Some(influence) = cooked.influences.get(index) {
            for slot in 0..4 {
                let weight = influence.weights[slot];
                if weight <= 0.0 {
                    continue;
                }
                let Some(matrix) = skinning.get(influence.bone_indices[slot] as usize) else {
                    continue;
                };
                skinned_point = skinned_point + matrix.project_point(point).scale(weight);
                skinned_normal = skinned_normal + rotate_vector(matrix, normal).scale(weight);
            }
        }
        positions.push(skinned_point);
        normals.push(skinned_normal.normalize());
    }
    (positions, normals)
}

/// The matrix of a bind pose bone, read from the column major values the
/// cooked record carries.
fn bind_matrix(values: &[[f32; 4]; 4]) -> Mat4 {
    let mut data = [0.0f32; 16];
    for column in 0..4 {
        for row in 0..4 {
            data[column * 4 + row] = values[column][row];
        }
    }
    Mat4::from_cols_array(data)
}

/// The direction a vector takes under the rotation of a matrix, without the
/// translation of the matrix.
fn rotate_vector(matrix: &Mat4, vector: Vec3) -> Vec3 {
    Vec3::new(
        matrix.get(0, 0) * vector.x + matrix.get(1, 0) * vector.y + matrix.get(2, 0) * vector.z,
        matrix.get(0, 1) * vector.x + matrix.get(1, 1) * vector.y + matrix.get(2, 1) * vector.z,
        matrix.get(0, 2) * vector.x + matrix.get(1, 2) * vector.y + matrix.get(2, 2) * vector.z,
    )
}

fn to_vec3(values: &[f32; 3]) -> Vec3 {
    Vec3::new(values[0], values[1], values[2])
}
