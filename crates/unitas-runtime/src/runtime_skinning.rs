use unitas_asset::cooked_skinned::CookedSkinnedMesh;
use unitas_core::EntityId;
use unitas_render::{Mat4, Vec3};

use super::Runtime;
use crate::presenter::transform_to_mat4;

/// The number of blend shapes a mesh that declares none still takes a weight
/// for: the runtime keeps a weight for every index the caller names, so the
/// count stays bounded.
const UNDECLARED_BLEND_SHAPE_LIMIT: usize = 256;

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
    pub root_bone: Option<EntityId>,
    pub update_when_offscreen: bool,
    pub shared_mesh_handle: u64,
    pub blend_shape_weights: Vec<f32>,
    /// Whether the mesh needs a new skin, because its bones or the geometry it
    /// draws changed since the last update.
    pub deform_dirty: bool,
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
        // The renderer draws the plain material of the runtime, so the mesh
        // needs no material of its own to be freed with it.
        let renderer = self.create_render_renderer(Some(entity), Some(render_mesh), None);
        let blend_shape_weights = vec![0.0; cooked.blend_shape_names.len()];
        self.render.skinned_meshes.insert(
            render_mesh,
            SkinnedMeshInstance {
                mesh: cooked,
                entity,
                renderer,
                bones,
                bone_versions,
                updates: 0,
                root_bone: None,
                update_when_offscreen: false,
                shared_mesh_handle: render_mesh,
                blend_shape_weights,
                deform_dirty: false,
            },
        );
        render_mesh
    }

    /// Creates an empty skinned mesh instance for `entity` if it does not already have one,
    /// returning the render mesh handle.
    pub fn create_empty_skinned_mesh(&mut self, entity: EntityId) -> u64 {
        if let Some(handle) = self.skinned_mesh_handle_for_entity(entity) {
            return handle;
        }
        let cooked = CookedSkinnedMesh {
            name: String::new(),
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            bone_paths: Vec::new(),
            inverse_bind_matrices: Vec::new(),
            influences: Vec::new(),
            blend_shape_names: Vec::new(),
            blend_shape_deltas: Vec::new(),
        };
        self.create_skinned_mesh(entity, cooked)
    }

    /// Removes the skinned mesh instance associated with `entity`, if any,
    /// together with the renderer and the render mesh it drew through.
    pub fn destroy_skinned_mesh(&mut self, entity: EntityId) -> bool {
        let Some(handle) = self.skinned_mesh_handle_for_entity(entity) else {
            return false;
        };
        let Some(instance) = self.render.skinned_meshes.remove(&handle) else {
            return false;
        };
        let _ = self.destroy_render_renderer(instance.renderer);
        let _ = self.destroy_render_mesh(handle);
        true
    }

    /// Finds the skinned mesh handle for `entity`.
    pub fn skinned_mesh_handle_for_entity(&self, entity: EntityId) -> Option<u64> {
        self.render
            .skinned_meshes
            .iter()
            .find_map(|(&handle, inst)| (inst.entity == entity).then_some(handle))
    }

    /// Returns a reference to the skinned mesh instance for `entity`.
    pub fn skinned_mesh_for_entity(&self, entity: EntityId) -> Option<&SkinnedMeshInstance> {
        let handle = self.skinned_mesh_handle_for_entity(entity)?;
        self.render.skinned_meshes.get(&handle)
    }

    /// The mesh the renderer of `entity`'s skinned mesh draws, so a caller can
    /// tell a renderer that draws no mesh from one that draws a mesh.
    pub fn skinned_mesh_renderer_mesh(&self, entity: EntityId) -> Option<u64> {
        let instance = self.skinned_mesh_for_entity(entity)?;
        self.render_renderer_mesh(instance.renderer)
    }

    /// Returns a mutable reference to the skinned mesh instance for `entity`.
    pub fn skinned_mesh_for_entity_mut(
        &mut self,
        entity: EntityId,
    ) -> Option<&mut SkinnedMeshInstance> {
        let handle = self.skinned_mesh_handle_for_entity(entity)?;
        self.render.skinned_meshes.get_mut(&handle)
    }

    /// Sets the shared mesh handle for `entity`'s skinned mesh instance. The
    /// renderer of the instance keeps drawing the mesh of the instance itself,
    /// so a mesh the caller names is copied into it and the shared mesh stays
    /// untouched; a cleared mesh leaves the renderer drawing nothing.
    pub fn set_skinned_mesh_shared_mesh(&mut self, entity: EntityId, mesh_handle: u64) -> bool {
        let Some(handle) = self.skinned_mesh_handle_for_entity(entity) else {
            return false;
        };
        let Some(previous_renderer) = self
            .render
            .skinned_meshes
            .get(&handle)
            .map(|instance| instance.renderer)
        else {
            return false;
        };
        if mesh_handle != 0
            && mesh_handle != handle
            && let Some(geometry) = self.copy_render_mesh_geometry(mesh_handle, handle)
            && let Some(instance) = self.render.skinned_meshes.get_mut(&handle)
        {
            instance.mesh.positions = geometry.positions;
            instance.mesh.normals = geometry.normals;
            instance.mesh.uvs = geometry.uvs;
            instance.mesh.indices = geometry.indices;
        }
        // The renderer draws the mesh of the instance itself, so the skinning
        // always reaches the mesh that is drawn, and a cleared mesh leaves the
        // renderer with no mesh at all.
        let drawn_mesh = (mesh_handle != 0).then_some(handle);
        let renderer = if self.render_renderer_mesh(previous_renderer) == drawn_mesh {
            previous_renderer
        } else {
            let renderer = self.create_render_renderer(Some(entity), drawn_mesh, None);
            let _ = self.destroy_render_renderer(previous_renderer);
            renderer
        };
        if let Some(instance) = self.render.skinned_meshes.get_mut(&handle) {
            instance.renderer = renderer;
            instance.shared_mesh_handle = mesh_handle;
            // The mesh keeps the pose it had, so the next update skins it
            // again with the bones and the geometry that are set now.
            instance.deform_dirty = true;
        }
        true
    }

    /// Sets the root bone for `entity`'s skinned mesh instance.
    pub fn set_skinned_mesh_root_bone(
        &mut self,
        entity: EntityId,
        root_bone: Option<EntityId>,
    ) -> bool {
        let Some(inst) = self.skinned_mesh_for_entity_mut(entity) else {
            return false;
        };
        inst.root_bone = root_bone;
        true
    }

    /// Sets the bones list for `entity`'s skinned mesh instance.
    pub fn set_skinned_mesh_bones(
        &mut self,
        entity: EntityId,
        bones: Vec<Option<EntityId>>,
    ) -> bool {
        let Some(inst) = self.skinned_mesh_for_entity_mut(entity) else {
            return false;
        };
        inst.bone_versions = vec![u64::MAX; bones.len()];
        inst.bones = bones;
        // The mesh keeps the pose of the bones it had, so a change of the
        // bones skins the mesh again on the next update.
        inst.deform_dirty = true;
        true
    }

    /// Sets `update_when_offscreen` for `entity`'s skinned mesh instance.
    pub fn set_skinned_mesh_update_when_offscreen(
        &mut self,
        entity: EntityId,
        update_when_offscreen: bool,
    ) -> bool {
        let Some(inst) = self.skinned_mesh_for_entity_mut(entity) else {
            return false;
        };
        inst.update_when_offscreen = update_when_offscreen;
        true
    }

    /// Sets the blend shape weight at `index` for `entity`'s skinned mesh
    /// instance. A weight that is not a number and an index beyond the blend
    /// shapes of the mesh are refused.
    pub fn set_skinned_mesh_blend_shape_weight(
        &mut self,
        entity: EntityId,
        index: usize,
        weight: f32,
    ) -> bool {
        let Some(inst) = self.skinned_mesh_for_entity_mut(entity) else {
            return false;
        };
        if !weight.is_finite() {
            return false;
        }
        let declared = inst.mesh.blend_shape_names.len();
        let limit = if declared == 0 {
            UNDECLARED_BLEND_SHAPE_LIMIT
        } else {
            declared
        };
        if index >= limit {
            return false;
        }
        if index >= inst.blend_shape_weights.len() {
            inst.blend_shape_weights.resize(index + 1, 0.0);
        }
        inst.blend_shape_weights[index] = weight;
        inst.deform_dirty = true;
        true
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
            // A cleared shared mesh leaves the renderer drawing nothing, so
            // there is no geometry to upload.
            if instance.shared_mesh_handle == 0 {
                continue;
            }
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
            if !changed && !instance.deform_dirty {
                continue;
            }
            let mesh_matrix = self
                .entity_transform(instance.entity)
                .map_or_else(Mat4::identity, |transform| transform_to_mat4(&transform));
            let (positions, normals) = skin_mesh(
                &instance.mesh,
                &matrices,
                &mesh_matrix,
                &instance.blend_shape_weights,
            );
            self.update_render_mesh_positions_normals(handle, positions, normals);
            if let Some(instance) = self.render.skinned_meshes.get_mut(&handle) {
                instance.bone_versions = versions;
                instance.deform_dirty = false;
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
/// placed by the weighted sum of the skinning matrices of its bones, after
/// applying any active blend shape deltas.
fn skin_mesh(
    cooked: &CookedSkinnedMesh,
    bone_matrices: &[Mat4],
    mesh_matrix: &Mat4,
    blend_shape_weights: &[f32],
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
        let mut point = to_vec3(position);
        for (shape_idx, &weight) in blend_shape_weights.iter().enumerate() {
            if weight.abs() <= 1e-6 {
                continue;
            }
            if let Some(delta) = cooked
                .blend_shape_deltas
                .get(shape_idx)
                .and_then(|deltas| deltas.get(index))
            {
                // The weight is a percentage, so the delta moves the vertex by
                // that share of it.
                point = point + to_vec3(delta).scale(weight / 100.0);
            }
        }
        let normal = cooked.normals.get(index).map_or(Vec3::ZERO, to_vec3);
        let mut skinned_point = Vec3::ZERO;
        let mut skinned_normal = Vec3::ZERO;
        let mut bone_weight = 0.0;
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
                bone_weight += weight;
            }
        }
        if bone_weight <= 0.0 {
            // A vertex no bone moves keeps the position and the normal it has.
            skinned_point = point;
            skinned_normal = normal;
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
