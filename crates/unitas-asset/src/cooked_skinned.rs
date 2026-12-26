use serde::{Deserialize, Serialize};

/// The bone influences of one vertex, weighted for linear blend skinning.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VertexSkinInfluences {
    pub bone_indices: [u16; 4],
    pub weights: [f32; 4],
}

impl Default for VertexSkinInfluences {
    fn default() -> Self {
        Self {
            bone_indices: [0; 4],
            weights: [0.0; 4],
        }
    }
}

impl VertexSkinInfluences {
    /// Scales the weights so they sum to one.
    pub fn normalize(&mut self) {
        let sum: f32 = self.weights.iter().copied().sum();
        if sum > 1e-8 {
            for weight in &mut self.weights {
                *weight /= sum;
            }
        }
    }
}

/// A skinned mesh cooked from an FBX skin deformer: the bind pose geometry,
/// the bones that drive it, and the inverse bind matrix of every bone.
///
/// The inverse bind matrices are column major, the layout the render crate
/// matrices use: `matrix[column][row]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedSkinnedMesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// The scene path of every bone the mesh is bound to, in bone index order.
    pub bone_paths: Vec<String>,
    /// The inverse bind matrix of every bone, in bone index order.
    pub inverse_bind_matrices: Vec<[[f32; 4]; 4]>,
    /// The influences of every vertex, aligned with `positions`.
    pub influences: Vec<VertexSkinInfluences>,
    /// Optional blend shape names, in blend shape index order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blend_shape_names: Vec<String>,
    /// Optional per-blend-shape vertex position deltas, aligned with `positions`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blend_shape_deltas: Vec<Vec<[f32; 3]>>,
}

impl CookedSkinnedMesh {
    /// The number of bones the mesh is bound to.
    pub fn bone_count(&self) -> usize {
        self.bone_paths.len()
    }
}
