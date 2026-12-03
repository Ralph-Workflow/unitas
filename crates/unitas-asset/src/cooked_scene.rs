//! Cooked scene payloads: the versioned contract the player loads.
//!
//! A `CookedScene` carries every record the runtime needs to build the sole
//! native world: the entity graph, resolved subsystem bindings, cooked blob
//! artifacts (controllers, meshes, textures, audio, terrain), and project
//! settings. Decode validates version, lengths, counts, and references
//! before any allocation, names the offending artifact on failure, and
//! requires no source filesystem paths at runtime.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::collision::cook_collision_mesh;
use crate::cooked_project::CookedProjectSettings;
use crate::cooked_scene_physics_2d::cook_physics_2d;
use crate::meta::GuidIndex;
use crate::model::artifact::{load_or_cook_mesh, CookedMesh};
use crate::primitive::builtin_primitive_by_identity;
use crate::scene::AnimatorBinding;
use crate::scene::AssembledScene;
use crate::scene_terrain::TerrainBinding;
use crate::texture::artifact::{load_or_cook_texture, CookedTexture};
use unitas_animation::{AnimationClip, AnimatorController, PropertyCurve, StateMotion};

pub use crate::cooked_scene_physics_2d::{
    CookedCollider2D, CookedColliderShape2D, CookedEffector2D, CookedEffectorKind2D,
    CookedRigidbody2D,
};

pub const COOKED_SCENE_MAGIC: [u8; 4] = *b"UCSN";
pub const COOKED_SCENE_VERSION: u32 = 5;
const HEADER_SIZE: usize = 4 + 4 + 8 + 32;
const MAX_PAYLOAD_BYTES: usize = 512 * 1024 * 1024;
const MAX_RECORDS: usize = 1_000_000;
const MAX_BLOB_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookedSceneError {
    BadMagic,
    UnsupportedVersion(u32),
    Truncated {
        needed: usize,
        available: usize,
    },
    TooLarge {
        size: usize,
    },
    RecordCount {
        section: &'static str,
        count: usize,
    },
    Payload {
        section: &'static str,
        reason: String,
    },
    ChecksumMismatch {
        expected: u64,
        actual: u64,
    },
    Io {
        path: PathBuf,
        reason: String,
    },
}

impl fmt::Display for CookedSceneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CookedSceneError::BadMagic => {
                write!(formatter, "cooked scene payload lacks the UCSN magic")
            }
            CookedSceneError::UnsupportedVersion(version) => write!(
                formatter,
                "cooked scene payload version {version} is not supported; recook the scene"
            ),
            CookedSceneError::Truncated { needed, available } => write!(
                formatter,
                "cooked scene payload is truncated: needed {needed} bytes, {available} remain"
            ),
            CookedSceneError::TooLarge { size } => write!(
                formatter,
                "cooked scene payload of {size} bytes exceeds the load limit"
            ),
            CookedSceneError::RecordCount { section, count } => write!(
                formatter,
                "cooked scene section {section} declares {count} records beyond the load limit"
            ),
            CookedSceneError::Payload { section, reason } => {
                write!(formatter, "cooked scene section {section}: {reason}")
            }
            CookedSceneError::ChecksumMismatch { expected, actual } => write!(
                formatter,
                "cooked scene payload checksum mismatch: header names {expected}, body carries {actual}"
            ),
            CookedSceneError::Io { path, reason } => {
                write!(formatter, "cannot read {}: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for CookedSceneError {}

fn record_count(section: &'static str, len: usize) -> Result<(), CookedSceneError> {
    if len > MAX_RECORDS {
        return Err(CookedSceneError::RecordCount {
            section,
            count: len,
        });
    }
    Ok(())
}

fn bounded_blob(section: &'static str, bytes_len: usize) -> Result<(), CookedSceneError> {
    if bytes_len > MAX_BLOB_BYTES {
        return Err(CookedSceneError::Payload {
            section,
            reason: format!("embedded artifact of {bytes_len} bytes exceeds the limit"),
        });
    }
    Ok(())
}

struct Reader<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], CookedSceneError> {
        let available = self.bytes.len() - self.cursor;
        if available < count {
            return Err(CookedSceneError::Truncated {
                needed: count,
                available,
            });
        }
        let slice = &self.bytes[self.cursor..self.cursor + count];
        self.cursor += count;
        Ok(slice)
    }
}

fn checksum64(bytes: &[u8]) -> u64 {
    // FNV-1a: deterministic, allocation-free, order-stable across targets.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// FNV-1a over raw bytes; the payload checksum and cache identity.
pub fn checksum_of(bytes: &[u8]) -> u64 {
    checksum64(bytes)
}

// ---------------------------------------------------------------------------
// Wire records
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedNode {
    pub id: u64,
    pub name: String,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub parent: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedScript {
    pub entity: u64,
    pub guid: String,
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedMaterialValues {
    pub friction: f64,
    pub restitution: f64,
    pub friction_combine: u8,
    pub bounce_combine: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedPhysicsBody {
    pub entity: u64,
    pub layer: u32,
    pub rigidbody: Option<CookedRigidbody>,
    pub colliders: Vec<CookedCollider>,
    pub character_controller: Option<CookedCharacterController>,
    pub wheels: Vec<CookedWheel>,
    pub articulation: Option<CookedArticulation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedRigidbody {
    pub mass: f64,
    pub drag: f64,
    pub angular_drag: f64,
    pub use_gravity: bool,
    pub is_trigger: bool,
    pub is_kinematic: bool,
    pub interpolation: u8,
    pub collision_detection: u8,
    pub sleep_threshold: f64,
    pub sleep_angular_threshold: f64,
    pub solver_iterations: Option<u32>,
    pub solver_velocity_iterations: Option<u32>,
    pub max_angular_velocity: f64,
    pub max_depenetration_velocity: f64,
    pub include_layers: Option<u32>,
    pub exclude_layers: Option<u32>,
    pub layer_override_priority: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCollider {
    pub kind: CookedColliderKind,
    pub is_trigger: bool,
    pub material: Option<CookedMaterialValues>,
    pub material_diagnostic: Option<String>,
    pub geometry_diagnostic: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedColliderKind {
    Box {
        size: [f64; 3],
        center: [f64; 3],
    },
    Sphere {
        radius: f64,
        center: [f64; 3],
    },
    Capsule {
        radius: f64,
        height: f64,
        direction: u32,
        center: [f64; 3],
    },
    /// Geometry is resolved at cook time: the builtin primitive identity that
    /// regenerates it deterministically, or the baked triangle soup.
    Mesh {
        convex: bool,
        center: [f64; 3],
        source: CookedMeshSource,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedMeshSource {
    Builtin {
        file_id: i64,
        guid: String,
    },
    Baked {
        vertices: Vec<[f64; 3]>,
        indices: Vec<u32>,
    },
    Failed {
        diagnostic: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCharacterController {
    pub enabled: bool,
    pub radius: f64,
    pub height: f64,
    pub center: [f64; 3],
    pub slope_limit: f64,
    pub step_offset: f64,
    pub skin_width: f64,
    pub min_move_distance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedWheel {
    pub center: [f64; 3],
    pub radius: f64,
    pub mass: f64,
    pub damping: f64,
    pub suspension_distance: f64,
    pub spring: f64,
    pub damper: f64,
    pub target_position: f64,
    pub motor_torque: f64,
    pub brake_torque: f64,
    pub steer_angle: f64,
    pub forward_friction: CookedWheelFriction,
    pub sideways_friction: CookedWheelFriction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedWheelFriction {
    pub extremum_slip: f64,
    pub extremum_value: f64,
    pub asymptote_slip: f64,
    pub asymptote_value: f64,
    pub stiffness: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedArticulation {
    pub joint_type: u32,
    pub anchor: [f64; 3],
    pub axis: [f64; 3],
    pub lower_limit: f64,
    pub upper_limit: f64,
    pub drive_target: f64,
    pub drive_stiffness: f64,
    pub drive_damping: f64,
    pub mass: f64,
    pub use_gravity: bool,
    pub immovable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedAudio {
    pub entity: u64,
    pub enabled: bool,
    pub clip: CookedAudioClip,
    pub clip_guid: Option<String>,
    pub clip_diagnostic: Option<String>,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
    pub play_on_awake: bool,
    pub priority: u8,
    pub spatial_blend: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub mute: bool,
    pub filters: Vec<CookedAudioFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedAudioClip {
    Baked {
        channels: u16,
        sample_rate: u32,
        samples: Vec<i16>,
    },
    Streamed {
        artifact_path: String,
    },
    Failed {
        diagnostic: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedAudioFilter {
    pub kind: u8,
    pub enabled: bool,
    pub cutoff_hz: f32,
    pub resonance_q: f32,
    pub delay_seconds: f32,
    pub dry_db: f32,
    pub feedback_db: f32,
    pub wet_db: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCamera {
    pub entity: u64,
    pub orthographic: bool,
    pub orthographic_size: f32,
    pub field_of_view: f32,
    pub near_clip_plane: f32,
    pub far_clip_plane: f32,
    pub background_color: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedMeshRenderer {
    pub entity: u64,
    pub mesh: CookedRenderMesh,
    pub material: CookedMaterial,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedRenderMesh {
    Builtin {
        primitive: u8,
    },
    Baked {
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        indices: Vec<u32>,
    },
    Failed {
        diagnostic: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedMaterial {
    pub color: [f32; 4],
    pub metallic: Option<f32>,
    pub smoothness: Option<f32>,
    pub emission_color: Option<[f32; 4]>,
    pub albedo: Option<CookedTextureBlob>,
    pub normal: Option<CookedTextureBlob>,
    pub emission: Option<CookedTextureBlob>,
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTextureBlob {
    pub width: u32,
    pub height: u32,
    pub srgb: bool,
    pub normal_map: bool,
    pub rgba: Vec<u8>,
}

impl CookedTextureBlob {
    fn from_cooked(cooked: &CookedTexture) -> Self {
        Self {
            width: cooked.width,
            height: cooked.height,
            srgb: cooked.srgb,
            normal_map: cooked.normal_map,
            rgba: cooked.rgba.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedLight {
    pub entity: u64,
    /// The scene-side `SceneLightKind` discriminant: 0 directional,
    /// 1 point, 2 spot, 3 a kind unitas cannot render.
    pub kind: u8,
    pub color: [f32; 3],
    pub intensity: f32,
    pub direction: [f32; 3],
    pub range: f32,
    pub spot_angle_deg: f32,
    pub inner_spot_angle_deg: f32,
    pub unsupported_diagnostic: Option<String>,
}

/// The scene's authored environment: ambient light, fog, and the skybox
/// material the scene names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedSceneEnvironment {
    /// The scene-side `AmbientMode` discriminant: 0 skybox, 1 flat,
    /// 2 trilight, 3 custom.
    pub ambient_mode: u8,
    pub ambient_sky_color: [f32; 3],
    pub ambient_equator_color: [f32; 3],
    pub ambient_ground_color: [f32; 3],
    pub fog_enabled: bool,
    /// The scene-side `FogKind` discriminant: 0 linear, 1 exponential,
    /// 2 exponential squared.
    pub fog_kind: u8,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub skybox_material_guid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedSprite {
    pub entity: u64,
    pub texture: Option<CookedTextureBlob>,
    pub sprite_border: [f32; 4],
    pub color: [f32; 4],
    pub sorting_layer: i32,
    pub sorting_order: i32,
    pub draw_mode: u8,
    pub flip_x: bool,
    pub flip_y: bool,
    pub enabled: bool,
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedParticle {
    pub entity: u64,
    pub duration: f32,
    pub looping: bool,
    pub max_particles: usize,
    pub start_lifetime: f32,
    pub start_speed: f32,
    pub start_size: f32,
    pub start_color: [f32; 4],
    pub emission_rate: f32,
    pub bursts: Vec<CookedParticleBurst>,
    pub shape: crate::particle::ParticleShapeBinding,
    pub gravity_modifier: f32,
    pub velocity_over_lifetime: Option<crate::particle::ParticleCurve3Binding>,
    pub force_over_lifetime: Option<crate::particle::ParticleCurve3Binding>,
    pub color_over_lifetime: Option<crate::particle::ParticleCurve4Binding>,
    pub size_over_lifetime: Option<crate::particle::ParticleCurve1Binding>,
    pub sub_emitters: Vec<CookedParticleSubEmitter>,
    pub texture_sheet_animation: Option<crate::particle::ParticleTextureSheetBinding>,
    pub material: CookedMaterial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedParticleBurst {
    pub time: f32,
    pub count: u32,
    pub cycles: u32,
    pub interval: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedParticleSubEmitter {
    pub trigger: u8,
    pub sub_emitter: u64,
    pub emit_probability: f32,
    pub emit_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTrail {
    pub entity: u64,
    pub time: f32,
    pub width_start: f32,
    pub width_end: f32,
    pub min_vertex_distance: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
}

/// A resolved animator: the UANC controller bytes and the sprite assets its
/// object-reference curves can name, so the runtime never imports or looks
/// anything up by GUID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedAnimator {
    pub entity: u64,
    pub controller: CookedController,
    pub enabled: bool,
    pub apply_root_motion: bool,
    pub culling_mode: i32,
    pub update_mode: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedController {
    Baked {
        /// UANC v3 encoding, reused unchanged; no second controller format.
        uanc: Vec<u8>,
        /// Lowercase-GUID cooked sprite textures the controller's
        /// object-reference curves may switch to mid-play.
        sprite_assets: Vec<CookedSpriteAsset>,
    },
    Failed {
        diagnostic: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedSpriteAsset {
    pub guid: String,
    pub texture: CookedTextureBlob,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedNavAgent {
    pub entity: u64,
    pub enabled: bool,
    pub agent_type_id: i32,
    pub radius: f64,
    pub speed: f64,
    pub acceleration: f64,
    pub avoidance_priority: u32,
    pub angular_speed: f64,
    pub stopping_distance: f64,
    pub auto_traverse_off_mesh_link: bool,
    pub auto_braking: bool,
    pub auto_repath: bool,
    pub height: f64,
    pub base_offset: f64,
    pub walkable_mask: u32,
    pub obstacle_avoidance_type: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedNavObstacle {
    pub entity: u64,
    pub enabled: bool,
    pub shape: u8,
    pub center: [f64; 3],
    pub size: [f64; 3],
    pub radius: f64,
    pub height: f64,
    pub carving: bool,
    pub carve_only_stationary: bool,
    pub move_threshold: f64,
    pub time_to_stationary: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedNavLink {
    pub entity: u64,
    pub enabled: bool,
    pub start: Option<u64>,
    pub end: Option<u64>,
    pub cost_override: f64,
    pub bi_directional: bool,
    pub activated: bool,
    pub auto_update_positions: bool,
    pub area_index: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedNavSurface {
    pub entity: u64,
    pub enabled: bool,
    pub agent_type_id: i32,
    pub collect_objects: u8,
    pub size: [f64; 3],
    pub center: [f64; 3],
    pub layer_mask: u32,
    pub use_geometry: i32,
    pub default_area: u32,
    pub triangles: Vec<[[f64; 3]; 3]>,
    pub areas: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTerrainLayer {
    pub name: String,
    pub layer_guid: Option<String>,
    pub diffuse_texture_guid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTreePrototype {
    pub prefab_guid: Option<String>,
    pub bend_factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTreeInstance {
    pub prototype_index: usize,
    pub position: [f64; 3],
    pub width_scale: f64,
    pub height_scale: f64,
    pub rotation: f64,
    pub color: [f64; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedDetailPrototype {
    pub prototype_guid: Option<String>,
    pub prototype_texture_guid: Option<String>,
    pub density: f64,
    pub min_width: f64,
    pub max_width: f64,
    pub min_height: f64,
    pub max_height: f64,
    pub noise_spread: f64,
    pub healthy_color: [f64; 4],
    pub dry_color: [f64; 4],
    pub render_mode: i32,
    pub use_prototype_mesh: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedDetailPatch {
    pub center: [f64; 3],
    pub extent: [f64; 3],
    pub layer_indices: Vec<u8>,
    pub number_of_objects: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTerrain {
    pub entity: u64,
    pub enabled: bool,
    pub heightmap_resolution: usize,
    pub size: [f64; 3],
    pub heights: Vec<f64>,
    pub diagnostics: Vec<String>,
    #[serde(default)]
    pub terrain_layers: Vec<CookedTerrainLayer>,
    #[serde(default)]
    pub tree_prototypes: Vec<CookedTreePrototype>,
    #[serde(default)]
    pub tree_instances: Vec<CookedTreeInstance>,
    #[serde(default)]
    pub detail_prototypes: Vec<CookedDetailPrototype>,
    #[serde(default)]
    pub detail_patches: Vec<CookedDetailPatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCanvas {
    pub entity: u64,
    pub render_mode: u8,
    pub sorting_order: i64,
    pub scaler: Option<CookedCanvasScaler>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCanvasScaler {
    pub ui_scale_mode: u8,
    pub reference_resolution: [f32; 2],
    pub screen_match_mode: u8,
    pub match_width_or_height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedRectTransform {
    pub entity: u64,
    pub parent: Option<u64>,
    pub anchor_min: [f32; 2],
    pub anchor_max: [f32; 2],
    pub anchored_position: [f32; 2],
    pub size_delta: [f32; 2],
    pub pivot: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CookedTextBestFit {
    pub enabled: bool,
    pub min_size: f32,
    pub max_size: f32,
}

/// Unity's legacy UI `Text` honours the rich-text tags by default.
fn default_rich_text() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedUiElement {
    Image {
        entity: u64,
        color: [f32; 4],
        sprite: Option<CookedTextureBlob>,
        enabled: bool,
        draw_mode: u8,
        sprite_border: [f32; 4],
    },
    Text {
        entity: u64,
        text: String,
        color: [f32; 4],
        font_size: f32,
        enabled: bool,
        best_fit: Option<CookedTextBestFit>,
        #[serde(default = "default_rich_text")]
        rich_text: bool,
    },
    Button {
        entity: u64,
        target_graphic: Option<u64>,
        interactable: bool,
    },
    Toggle {
        entity: u64,
        is_on: bool,
        interactable: bool,
        enabled: bool,
        graphic: Option<u64>,
        group: Option<u64>,
    },
    Slider {
        entity: u64,
        value: f32,
        min_value: f32,
        max_value: f32,
        whole_numbers: bool,
        interactable: bool,
        enabled: bool,
        direction: u8,
        fill_rect: Option<u64>,
        handle_rect: Option<u64>,
    },
    ScrollRect {
        entity: u64,
        content: Option<u64>,
        viewport: Option<u64>,
        horizontal: bool,
        vertical: bool,
        scroll_sensitivity: f32,
        normalized_position: [f32; 2],
        enabled: bool,
    },
    InputField {
        entity: u64,
        text: String,
        placeholder: String,
        caret_position: usize,
        interactable: bool,
        character_limit: usize,
        color: [f32; 4],
        placeholder_color: [f32; 4],
        background_color: [f32; 4],
        font_size: f32,
        enabled: bool,
    },
    CanvasGroup {
        entity: u64,
        alpha: f32,
        interactable: bool,
        blocks_raycasts: bool,
        ignore_parent_groups: bool,
        enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedLayoutGroup {
    pub entity: u64,
    pub axis: u8,
    pub padding: CookedPadding,
    pub spacing: f32,
    pub child_alignment: u32,
    pub child_control_width: bool,
    pub child_control_height: bool,
    pub child_force_expand_width: bool,
    pub child_force_expand_height: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookedPadding {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedContentSizeFitter {
    pub entity: u64,
    pub horizontal_fit: u8,
    pub vertical_fit: u8,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTileAsset {
    pub kind: u8,
    pub name: String,
    pub sprite: Option<CookedTextureBlob>,
    pub collider_type: u8,
    pub pivot: [f32; 2],
    pub color: [f32; 4],
    pub rules: Vec<CookedTilingRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTilingRule {
    pub sprite: Option<CookedTextureBlob>,
    pub probability: f32,
    pub transform: [f32; 4],
    pub override_sprite: Option<CookedTextureBlob>,
    pub neighbors: Vec<CookedRuleNeighbor>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedRuleNeighbor {
    pub direction: String,
    pub sprite: Option<CookedTextureBlob>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedTilemap {
    pub ordinal: u64,
    pub sorting_layer: i32,
    pub sorting_order: i32,
    pub tile_anchor: [f32; 2],
    pub tiles: Vec<CookedTileAsset>,
    pub cells: Vec<CookedTileCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookedTileCell {
    pub position: [i32; 3],
    pub tile_index: i32,
}

/// UI records baked from a scene's UiBinding, grouped by registration kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedUi {
    pub canvases: Vec<CookedCanvas>,
    pub rect_transforms: Vec<CookedRectTransform>,
    pub ui_elements: Vec<CookedUiElement>,
    pub layout_groups: Vec<CookedLayoutGroup>,
    pub content_size_fitters: Vec<CookedContentSizeFitter>,
}

/// The sole scene payload the player loads: the native graph, resolved
/// bindings, baked dependencies, and project settings in one versioned
/// document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedScene {
    pub scene_name: String,
    /// Content hash of the baked graph and every resolved binding; two
    /// payloads with equal digests are interchangeable for cache reuse.
    pub digest: u64,
    pub nodes: Vec<CookedNode>,
    pub scripts: Vec<CookedScript>,
    pub bodies: Vec<CookedPhysicsBody>,
    pub colliders_2d: Vec<CookedCollider2D>,
    pub effectors_2d: Vec<CookedEffector2D>,
    #[serde(default)]
    pub rigidbodies_2d: Vec<CookedRigidbody2D>,
    pub audio: Vec<CookedAudio>,
    pub cameras: Vec<CookedCamera>,
    pub mesh_renderers: Vec<CookedMeshRenderer>,
    pub lights: Vec<CookedLight>,
    pub environment: Option<CookedSceneEnvironment>,
    pub sprites: Vec<CookedSprite>,
    pub particles: Vec<CookedParticle>,
    pub trails: Vec<CookedTrail>,
    pub animators: Vec<CookedAnimator>,
    pub nav_agents: Vec<CookedNavAgent>,
    pub nav_obstacles: Vec<CookedNavObstacle>,
    pub nav_links: Vec<CookedNavLink>,
    pub nav_surfaces: Vec<CookedNavSurface>,
    pub terrains: Vec<CookedTerrain>,
    pub canvases: Vec<CookedCanvas>,
    pub rect_transforms: Vec<CookedRectTransform>,
    pub ui_elements: Vec<CookedUiElement>,
    pub layout_groups: Vec<CookedLayoutGroup>,
    pub content_size_fitters: Vec<CookedContentSizeFitter>,
    pub tilemaps: Vec<CookedTilemap>,
    pub project_settings: CookedProjectSettings,
}

impl CookedScene {
    pub fn encode(&self) -> Result<Vec<u8>, CookedSceneError> {
        self.validate()?;
        let payload = serde_json::to_vec(&self).map_err(|error| CookedSceneError::Payload {
            section: "body",
            reason: error.to_string(),
        })?;
        let checksum = checksum64(&payload);
        let mut out = Vec::with_capacity(HEADER_SIZE + payload.len());
        out.extend_from_slice(&COOKED_SCENE_MAGIC);
        out.extend_from_slice(&COOKED_SCENE_VERSION.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        let mut digest = [0u8; 32];
        digest[..8].copy_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&digest);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CookedSceneError> {
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(CookedSceneError::TooLarge { size: bytes.len() });
        }
        if bytes.len() < HEADER_SIZE {
            return Err(CookedSceneError::Truncated {
                needed: HEADER_SIZE,
                available: bytes.len(),
            });
        }
        let mut reader = Reader { bytes, cursor: 0 };
        let magic: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| CookedSceneError::BadMagic)?;
        if magic != COOKED_SCENE_MAGIC {
            return Err(CookedSceneError::BadMagic);
        }
        let version = u32::from_le_bytes(
            reader
                .take(4)?
                .try_into()
                .map_err(|_| CookedSceneError::UnsupportedVersion(0))?,
        );
        if version != COOKED_SCENE_VERSION {
            return Err(CookedSceneError::UnsupportedVersion(version));
        }
        let payload_len = u64::from_le_bytes(reader.take(8)?.try_into().map_err(|_| {
            CookedSceneError::Truncated {
                needed: 8,
                available: 0,
            }
        })?) as usize;
        if payload_len > bytes.len() - reader.cursor - 32 {
            return Err(CookedSceneError::Truncated {
                needed: payload_len,
                available: bytes.len().saturating_sub(reader.cursor + 32),
            });
        }
        let digest_block: [u8; 32] =
            reader
                .take(32)?
                .try_into()
                .map_err(|_| CookedSceneError::Truncated {
                    needed: 32,
                    available: 0,
                })?;
        let expected = u64::from_le_bytes(digest_block[..8].try_into().map_err(|_| {
            CookedSceneError::Truncated {
                needed: 8,
                available: 0,
            }
        })?);
        let payload = &bytes[reader.cursor..reader.cursor + payload_len];
        let actual = checksum64(payload);
        if actual != expected {
            return Err(CookedSceneError::ChecksumMismatch { expected, actual });
        }
        let scene: CookedScene =
            serde_json::from_slice(payload).map_err(|error| CookedSceneError::Payload {
                section: "body",
                reason: error.to_string(),
            })?;
        scene.validate()?;
        Ok(scene)
    }

    /// Fail closed before any consumer touches the world: counts, blob
    /// bounds, node identity, and structural references.
    pub fn validate(&self) -> Result<(), CookedSceneError> {
        let mut ids = BTreeSet::new();
        for node in &self.nodes {
            ids.insert(node.id);
        }
        if ids.len() != self.nodes.len() {
            return Err(CookedSceneError::Payload {
                section: "nodes",
                reason: "duplicate entity ids".to_string(),
            });
        }
        for node in &self.nodes {
            if let Some(parent) = node.parent {
                if !ids.contains(&parent) {
                    return Err(CookedSceneError::Payload {
                        section: "nodes",
                        reason: format!("entity {} parents missing entity {}", node.id, parent),
                    });
                }
                if parent == node.id {
                    return Err(CookedSceneError::Payload {
                        section: "nodes",
                        reason: format!("entity {} parents itself", node.id),
                    });
                }
            }
        }
        record_count("scripts", self.scripts.len())?;
        for body in &self.bodies {
            if !ids.contains(&body.entity) {
                return Err(CookedSceneError::Payload {
                    section: "bodies",
                    reason: format!("body names missing entity {}", body.entity),
                });
            }
        }
        record_count("bodies", self.bodies.len())?;
        for light in &self.lights {
            if light.kind > crate::scene::SceneLightKind::Unsupported as u8 {
                return Err(CookedSceneError::Payload {
                    section: "lights",
                    reason: format!("light {} names unknown kind {}", light.entity, light.kind),
                });
            }
        }
        if let Some(environment) = &self.environment {
            if environment.ambient_mode > crate::scene::AmbientMode::Custom as u8 {
                return Err(CookedSceneError::Payload {
                    section: "environment",
                    reason: format!("unknown ambient mode {}", environment.ambient_mode),
                });
            }
            if environment.fog_kind > crate::scene::FogKind::Exp2 as u8 {
                return Err(CookedSceneError::Payload {
                    section: "environment",
                    reason: format!("unknown fog kind {}", environment.fog_kind),
                });
            }
        }
        for record in &self.colliders_2d {
            if !ids.contains(&record.entity) {
                return Err(CookedSceneError::Payload {
                    section: "colliders_2d",
                    reason: format!("record names missing entity {}", record.entity),
                });
            }
        }
        for record in &self.effectors_2d {
            if !ids.contains(&record.entity) {
                return Err(CookedSceneError::Payload {
                    section: "effectors_2d",
                    reason: format!("record names missing entity {}", record.entity),
                });
            }
        }
        for record in &self.rigidbodies_2d {
            if !ids.contains(&record.entity) {
                return Err(CookedSceneError::Payload {
                    section: "rigidbodies_2d",
                    reason: format!("record names missing entity {}", record.entity),
                });
            }
        }
        record_count("colliders_2d", self.colliders_2d.len())?;
        record_count("effectors_2d", self.effectors_2d.len())?;
        record_count("rigidbodies_2d", self.rigidbodies_2d.len())?;
        for record in &self.audio {
            if !ids.contains(&record.entity) {
                return Err(CookedSceneError::Payload {
                    section: "audio",
                    reason: format!("source names missing entity {}", record.entity),
                });
            }
            if let CookedAudioClip::Baked { samples, .. } = &record.clip {
                bounded_blob("audio", samples.len() * std::mem::size_of::<i16>())?;
            }
        }
        record_count("audio", self.audio.len())?;
        for record in &self.mesh_renderers {
            if !ids.contains(&record.entity) {
                return Err(CookedSceneError::Payload {
                    section: "mesh_renderers",
                    reason: format!("renderer names missing entity {}", record.entity),
                });
            }
            if let CookedRenderMesh::Baked {
                positions, indices, ..
            } = &record.mesh
            {
                if !indices.is_empty() {
                    let largest = indices.iter().copied().max().unwrap_or(0) as usize;
                    if largest >= positions.len() {
                        return Err(CookedSceneError::Payload {
                            section: "mesh_renderers",
                            reason: format!(
                                "mesh indexes vertex {largest} beyond {} vertices",
                                positions.len()
                            ),
                        });
                    }
                }
            }
        }
        record_count("mesh_renderers", self.mesh_renderers.len())?;
        let mut counted = 0usize;
        for id in self.binding_entity_ids() {
            if !ids.contains(&id) {
                return Err(CookedSceneError::Payload {
                    section: "bindings",
                    reason: format!("record names missing entity {id}"),
                });
            }
            counted += 1;
        }
        record_count("bindings", counted)?;
        self.validate_ui_elements(&ids)?;
        for tilemap in &self.tilemaps {
            for cell in &tilemap.cells {
                if cell.tile_index >= 0 && (cell.tile_index as usize) >= tilemap.tiles.len() {
                    return Err(CookedSceneError::Payload {
                        section: "tilemaps",
                        reason: format!(
                            "cell names tile {} beyond {} tiles",
                            cell.tile_index,
                            tilemap.tiles.len()
                        ),
                    });
                }
            }
        }
        record_count("tilemaps", self.tilemaps.len())?;
        for animator in &self.animators {
            if let CookedController::Baked { uanc, .. } = &animator.controller {
                bounded_blob("animators", uanc.len())?;
            }
        }
        for sprite in &self.sprites {
            if let Some(texture) = &sprite.texture {
                bounded_blob("sprites", texture.rgba.len())?;
            }
        }
        record_count("terrains", self.terrains.len())?;
        for terrain in &self.terrains {
            record_count("terrain_layers", terrain.terrain_layers.len())?;
            record_count("tree_prototypes", terrain.tree_prototypes.len())?;
            record_count("tree_instances", terrain.tree_instances.len())?;
            record_count("detail_prototypes", terrain.detail_prototypes.len())?;
            record_count("detail_patches", terrain.detail_patches.len())?;
            for patch in &terrain.detail_patches {
                if patch.layer_indices.len() != patch.number_of_objects.len() {
                    return Err(CookedSceneError::Payload {
                        section: "terrains",
                        reason: format!(
                            "detail patch layer_indices ({}) and number_of_objects ({}) lengths differ",
                            patch.layer_indices.len(),
                            patch.number_of_objects.len()
                        ),
                    });
                }
                record_count("detail_patch_layers", patch.layer_indices.len())?;
            }
        }
        Ok(())
    }

    /// The ui element records name entities that exist and carry known members.
    fn validate_ui_elements(&self, ids: &BTreeSet<u64>) -> Result<(), CookedSceneError> {
        for element in &self.ui_elements {
            let id = match element {
                CookedUiElement::Image { entity, .. }
                | CookedUiElement::Text { entity, .. }
                | CookedUiElement::Button { entity, .. }
                | CookedUiElement::Toggle { entity, .. }
                | CookedUiElement::Slider { entity, .. }
                | CookedUiElement::ScrollRect { entity, .. }
                | CookedUiElement::InputField { entity, .. }
                | CookedUiElement::CanvasGroup { entity, .. } => *entity,
            };
            if !ids.contains(&id) {
                return Err(CookedSceneError::Payload {
                    section: "ui_elements",
                    reason: format!("element names missing entity {id}"),
                });
            }
            if let CookedUiElement::Slider {
                entity, direction, ..
            } = element
            {
                if *direction > 3 {
                    return Err(CookedSceneError::Payload {
                        section: "ui_elements",
                        reason: format!("slider {entity} names unknown direction {direction}"),
                    });
                }
            }
        }
        record_count("ui_elements", self.ui_elements.len())?;
        Ok(())
    }

    pub fn entity_ids(&self) -> Vec<u64> {
        self.nodes.iter().map(|node| node.id).collect()
    }
}

impl CookedScene {
    /// Entity ids of every per-entity binding record, in section order.
    fn binding_entity_ids(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for record in &self.cameras {
            ids.push(record.entity);
        }
        for record in &self.lights {
            ids.push(record.entity);
        }
        for record in &self.sprites {
            ids.push(record.entity);
        }
        for record in &self.particles {
            ids.push(record.entity);
        }
        for record in &self.trails {
            ids.push(record.entity);
        }
        for record in &self.animators {
            ids.push(record.entity);
        }
        for record in &self.nav_agents {
            ids.push(record.entity);
        }
        for record in &self.nav_obstacles {
            ids.push(record.entity);
        }
        for record in &self.nav_links {
            ids.push(record.entity);
        }
        for record in &self.nav_surfaces {
            ids.push(record.entity);
        }
        for record in &self.terrains {
            ids.push(record.entity);
        }
        for record in &self.canvases {
            ids.push(record.entity);
        }
        for record in &self.rect_transforms {
            ids.push(record.entity);
        }
        for record in &self.layout_groups {
            ids.push(record.entity);
        }
        for record in &self.content_size_fitters {
            ids.push(record.entity);
        }
        ids
    }
}

// ---------------------------------------------------------------------------
// Cooker: AssembledScene plus resolved dependencies -> CookedScene
// ---------------------------------------------------------------------------

/// Resolves every dependency the assembled scene names at cook time, so the
/// payload needs no source paths, GUID lookups, or file reads at runtime.
/// Cook from an already-parsed scene stream: `AssembledScene` supplies the
/// bindings, the stream supplies the terrain documents the assembler does
/// not carry, and the project directory supplies settings and assets.
pub fn cook_scene_from_stream(
    scene_name: &str,
    stream: &crate::unity_yaml::Stream,
    assembled: &AssembledScene,
    scene_path: &Path,
    index: Option<&GuidIndex>,
) -> Result<CookedScene, CookedSceneError> {
    let terrains = crate::scene_terrain::collect_scene_terrains(stream, index);
    cook_scene(scene_name, assembled, scene_path, index, &terrains)
}

/// Cook from a scene file, parsing it once and resolving every dependency.
pub fn cook_scene_file(
    scene_path: &Path,
    index: Option<&GuidIndex>,
) -> Result<CookedScene, CookedSceneError> {
    let assembled = match index {
        Some(index) => crate::scene::assemble_scene_file_with_index(scene_path, index),
        None => crate::scene::assemble_scene_file_bundle(scene_path),
    }
    .map_err(|error| CookedSceneError::Payload {
        section: "scene",
        reason: error.to_string(),
    })?;
    let stream =
        crate::unity_yaml::parse_file(scene_path).map_err(|error| CookedSceneError::Payload {
            section: "scene",
            reason: error.to_string(),
        })?;
    let discovered = match index {
        Some(_) => None,
        None => crate::scene::guid_index_for(scene_path)
            .ok()
            .flatten()
            .or_else(|| crate::cooked_project::discover_project_index(scene_path))
            .or_else(|| {
                scene_path.parent().and_then(|parent| {
                    parent.ancestors().find_map(|ancestor| {
                        if ancestor.file_name().and_then(|name| name.to_str()) == Some("Assets") {
                            GuidIndex::build(ancestor).ok()
                        } else {
                            None
                        }
                    })
                })
            })
            // A scene outside a Unity project still resolves the assets that
            // sit beside it, which is how a single-file fixture keeps its
            // terrain data and sprites.
            .or_else(|| {
                scene_path
                    .parent()
                    .and_then(|parent| GuidIndex::build(parent).ok())
            }),
    };
    let index = index.or(discovered.as_ref());
    let terrains = crate::scene_terrain::collect_scene_terrains(&stream, index);
    let scene_name = scene_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("scene")
        .to_string();
    cook_scene(&scene_name, &assembled, scene_path, index, &terrains)
}

/// Cook from a scene file, discovering the owning project the way the scene
/// assembler does: the nearest ancestor with a `ProjectSettings` directory
/// supplies the GUID index over its `Assets` root, and a scene outside a
/// project falls back to an index over the scene's own directory. Callers
/// that load the payload directly (integration tests, proof harnesses) pass
/// the encoded bytes to the runtime's cooked-scene loader.
pub fn cook_scene_payload(scene_path: &Path) -> Result<Vec<u8>, CookedSceneError> {
    let index = match crate::cooked_project::discover_project_index(scene_path) {
        Some(index) => Some(index),
        None => scene_path
            .parent()
            .and_then(|parent| GuidIndex::build(parent).ok()),
    };
    let cooked = cook_scene_file(scene_path, index.as_ref())?;
    cooked.encode()
}

fn cook_scene(
    scene_name: &str,
    assembled: &AssembledScene,
    scene_path: &Path,
    index: Option<&GuidIndex>,
    terrains: &[TerrainBinding],
) -> Result<CookedScene, CookedSceneError> {
    let project_settings = crate::cooked_project::discover_project(scene_path);
    let nodes = cook_nodes(&assembled.graph);
    let scripts = cook_scripts(&assembled.scripts, scene_path)?;
    let bodies = cook_bodies(&assembled.physics)?;
    let (colliders_2d, effectors_2d, rigidbodies_2d) = cook_physics_2d(&assembled.physics_2d);
    let audio = cook_audio(
        &assembled.audio_bindings,
        &streamed_audio_cooked_dir(scene_path),
    )?;
    let cameras = cook_cameras(&assembled.render.cameras);
    let mesh_renderers = cook_mesh_renderers(&assembled.render.renderers)?;
    let lights = cook_lights(&assembled.render.lights);
    let environment = cook_environment(assembled.render.environment.as_ref());
    let sprites = cook_sprites(&assembled.render.sprites)?;
    let particles = cook_particles(&assembled.particles)?;
    let trails = cook_trails(&assembled.trails);
    let animators = cook_animators(&assembled.animators, index)?;
    let (nav_agents, nav_obstacles, nav_links, nav_surfaces) =
        cook_navigation(&assembled.navigation);
    let terrains = cook_terrains(terrains)?;
    let ui_records = cook_ui(&assembled.ui, index)?;
    let (canvases, rect_transforms, ui_elements, layout_groups, content_size_fitters) = (
        ui_records.canvases,
        ui_records.rect_transforms,
        ui_records.ui_elements,
        ui_records.layout_groups,
        ui_records.content_size_fitters,
    );
    let tilemaps = cook_tilemaps(scene_path, index)?;
    let mut scene = CookedScene {
        scene_name: scene_name.to_string(),
        digest: 0,
        nodes,
        scripts,
        bodies,
        colliders_2d,
        effectors_2d,
        rigidbodies_2d,
        audio,
        cameras,
        mesh_renderers,
        lights,
        environment,
        sprites,
        particles,
        trails,
        animators,
        nav_agents,
        nav_obstacles,
        nav_links,
        nav_surfaces,
        terrains,
        canvases,
        rect_transforms,
        ui_elements,
        layout_groups,
        content_size_fitters,
        tilemaps,
        project_settings,
    };
    scene.digest = scene_digest(&scene);
    Ok(scene)
}

/// The canonical whole-payload identity: FNV-1a over the deterministic
/// serde_json serialization of the scene with its own digest field zeroed,
/// so any change to any serializable cooked field changes the digest and a
/// digest never hashes itself.
pub fn scene_digest(scene: &CookedScene) -> u64 {
    let mut canonical = scene.clone();
    canonical.digest = 0;
    match serde_json::to_vec(&canonical) {
        Ok(payload) => checksum64(&payload),
        // A payload that cannot be serialized still needs a stable identity
        // distinct from the key 0: hash the failure itself.
        Err(error) => checksum64(format!("unserializable:{error}").as_bytes()),
    }
}

fn guid_path(index: Option<&GuidIndex>, guid: &str) -> Option<PathBuf> {
    let index = index?;
    index
        .get(guid)
        .or_else(|| index.get(&guid.to_ascii_lowercase()))
        .map(Path::to_path_buf)
}

fn cook_nodes(graph: &unitas_core::SceneGraph) -> Vec<CookedNode> {
    let mut nodes = Vec::new();
    for id in graph.breadth_first_order() {
        let Some(entity) = graph.entity(id) else {
            continue;
        };
        let transform = graph.transform(id).cloned().unwrap_or_default();
        nodes.push(CookedNode {
            id: id.as_u64(),
            name: entity.name.clone(),
            translation: transform.translation,
            rotation: transform.rotation,
            scale: transform.scale,
            parent: transform.parent.map(|id| id.as_u64()),
        });
    }
    nodes
}

fn cook_scripts(
    scripts: &[crate::scene::ScriptBinding],
    scene_path: &Path,
) -> Result<Vec<CookedScript>, CookedSceneError> {
    let mut cooked = Vec::with_capacity(scripts.len());
    for script in scripts {
        if !crate::meta::is_valid_script_guid(&script.guid) {
            return Err(CookedSceneError::Payload {
                section: "scripts",
                reason: format!(
                    "scene {} binds script guid {} on entity {}, which is not a 32-character \
                     hexadecimal Unity GUID",
                    scene_path.display(),
                    script.guid,
                    script.entity.as_u64()
                ),
            });
        }
        cooked.push(CookedScript {
            entity: script.entity.as_u64(),
            guid: script.guid.clone(),
            fields: script.fields.clone(),
        });
    }
    Ok(cooked)
}

fn cook_bodies(
    bindings: &[crate::scene::PhysicsBinding],
) -> Result<Vec<CookedPhysicsBody>, CookedSceneError> {
    let mut bodies = Vec::new();
    for binding in bindings {
        let mut colliders = Vec::new();
        for collider in &binding.colliders {
            colliders.push(cook_collider(collider)?);
        }
        bodies.push(CookedPhysicsBody {
            entity: binding.entity.as_u64(),
            layer: binding.layer,
            rigidbody: binding.rigidbody.as_ref().map(|rigid| CookedRigidbody {
                mass: rigid.mass,
                drag: rigid.drag,
                angular_drag: rigid.angular_drag,
                use_gravity: rigid.use_gravity,
                is_trigger: rigid.is_trigger,
                is_kinematic: rigid.is_kinematic,
                interpolation: rigid.interpolation as u8,
                collision_detection: rigid.collision_detection as u8,
                sleep_threshold: rigid.sleep_threshold,
                sleep_angular_threshold: rigid.sleep_angular_threshold,
                solver_iterations: rigid.solver_iterations,
                solver_velocity_iterations: rigid.solver_velocity_iterations,
                max_angular_velocity: rigid.max_angular_velocity,
                max_depenetration_velocity: rigid.max_depenetration_velocity,
                include_layers: rigid.include_layers,
                exclude_layers: rigid.exclude_layers,
                layer_override_priority: rigid.layer_override_priority,
            }),
            colliders,
            character_controller: binding.character_controller.as_ref().map(|controller| {
                CookedCharacterController {
                    enabled: controller.enabled,
                    radius: controller.radius,
                    height: controller.height,
                    center: controller.center,
                    slope_limit: controller.slope_limit,
                    step_offset: controller.step_offset,
                    skin_width: controller.skin_width,
                    min_move_distance: controller.min_move_distance,
                }
            }),
            wheels: binding
                .wheels
                .iter()
                .map(|wheel| CookedWheel {
                    center: wheel.center,
                    radius: wheel.radius,
                    mass: wheel.mass,
                    damping: wheel.damping,
                    suspension_distance: wheel.suspension_distance,
                    spring: wheel.spring,
                    damper: wheel.damper,
                    target_position: wheel.target_position,
                    motor_torque: wheel.motor_torque,
                    brake_torque: wheel.brake_torque,
                    steer_angle: wheel.steer_angle,
                    forward_friction: cook_wheel_friction(&wheel.forward_friction),
                    sideways_friction: cook_wheel_friction(&wheel.sideways_friction),
                })
                .collect(),
            articulation: binding
                .articulation
                .as_ref()
                .map(|body| CookedArticulation {
                    joint_type: body.joint_type,
                    anchor: body.anchor,
                    axis: body.axis,
                    lower_limit: body.lower_limit,
                    upper_limit: body.upper_limit,
                    drive_target: body.drive_target,
                    drive_stiffness: body.drive_stiffness,
                    drive_damping: body.drive_damping,
                    mass: body.mass,
                    use_gravity: body.use_gravity,
                    immovable: body.immovable,
                }),
        });
    }
    Ok(bodies)
}

fn cook_collider(
    collider: &crate::scene::ColliderComponent,
) -> Result<CookedCollider, CookedSceneError> {
    let kind = match collider {
        crate::scene::ColliderComponent::Box(component) => CookedColliderKind::Box {
            size: component.size,
            center: component.center,
        },
        crate::scene::ColliderComponent::Sphere(component) => CookedColliderKind::Sphere {
            radius: component.radius,
            center: component.center,
        },
        crate::scene::ColliderComponent::Capsule(component) => CookedColliderKind::Capsule {
            radius: component.radius,
            height: component.height,
            direction: component.direction,
            center: component.center,
        },
        crate::scene::ColliderComponent::Mesh(component) => CookedColliderKind::Mesh {
            convex: component.convex,
            center: component.center,
            source: cook_mesh_source(component)?,
        },
    };
    Ok(CookedCollider {
        kind,
        is_trigger: collider_is_trigger(collider),
        material: collider_material(collider),
        material_diagnostic: collider_material_diagnostic(collider),
        geometry_diagnostic: collider_geometry_diagnostic(collider),
    })
}

fn cook_mesh_source(
    component: &crate::scene::MeshColliderComponent,
) -> Result<CookedMeshSource, CookedSceneError> {
    if let Some(diagnostic) = &component.mesh_diagnostic {
        return Ok(CookedMeshSource::Failed {
            diagnostic: diagnostic.clone(),
        });
    }
    if let (Some(file_id), Some(guid)) = (component.mesh_file_id, component.mesh_guid.as_deref()) {
        if builtin_primitive_by_identity(file_id, guid).is_some() {
            return Ok(CookedMeshSource::Builtin {
                file_id,
                guid: guid.to_string(),
            });
        }
    }
    if let Some(path) = &component.mesh_path {
        let bytes = std::fs::read(path).map_err(|error| CookedSceneError::Io {
            path: path.clone(),
            reason: error.to_string(),
        })?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        let mesh =
            cook_collision_mesh(&bytes, &file_name, component.mesh_file_id).map_err(|error| {
                CookedSceneError::Payload {
                    section: "bodies",
                    reason: error.to_string(),
                }
            })?;
        return Ok(CookedMeshSource::Baked {
            vertices: mesh
                .vertices
                .iter()
                .map(|vertex| {
                    [
                        f64::from(vertex[0]),
                        f64::from(vertex[1]),
                        f64::from(vertex[2]),
                    ]
                })
                .collect(),
            indices: mesh.indices,
        });
    }
    Ok(CookedMeshSource::Failed {
        diagnostic: "mesh collider names no cookable geometry".to_string(),
    })
}

/// Bakes one scene audio clip through the std-only import path. Cooking is a
/// build-host job; the wasm targets never reach this function.
#[cfg(not(target_arch = "wasm32"))]
fn cook_audio_clip_from_path(
    path: &std::path::Path,
    streamed_dir: &std::path::Path,
) -> Result<CookedAudioClip, CookedSceneError> {
    // A clip whose importer meta asks for streaming cooks into a staged
    // `.uaud` artifact the bundle loads by name; every other load type stays
    // baked into the payload. A missing or unreadable meta keeps the clip
    // baked, so content that used to load still loads.
    if let Some(settings) = streamed_audio_settings(path) {
        if settings.load_type == crate::audio_import::AudioLoadType::Streaming {
            let artifact_path =
                crate::audio_import::stage_streamed_audio_artifact(path, streamed_dir).map_err(
                    |error| CookedSceneError::Payload {
                        section: "audio",
                        reason: format!("clip {}: {error}", path.display()),
                    },
                )?;
            return Ok(CookedAudioClip::Streamed { artifact_path });
        }
    }
    let bytes = std::fs::read(path).map_err(|error| CookedSceneError::Io {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let imported = crate::audio_import::import_audio(
        &bytes,
        &file_name,
        &crate::audio_import::AudioImportSettings::default(),
    )
    .map_err(|error| CookedSceneError::Payload {
        section: "audio",
        reason: format!("clip {}: {error}", path.display()),
    })?;
    let baked = crate::audio_import::CookedAudio::from_import(&imported);
    Ok(CookedAudioClip::Baked {
        channels: baked.channels,
        sample_rate: baked.sample_rate,
        samples: baked.samples,
    })
}

/// The importer settings of a clip whose meta is readable. An absent or
/// unreadable meta yields no settings, which keeps the clip baked.
#[cfg(not(target_arch = "wasm32"))]
fn streamed_audio_settings(
    path: &std::path::Path,
) -> Option<crate::audio_import::AudioImportSettings> {
    let text = std::fs::read_to_string(crate::audio_import::audio_meta_path(path)).ok()?;
    crate::audio_import::AudioImportSettings::from_meta_text(&text).ok()
}

/// The `Cooked/` directory that holds the streamed audio artifacts of the
/// project that owns the scene. The bundle stages the same content addressed
/// file into its own `Cooked/` directory, so the cooked scene names it the
/// same way in both places.
fn streamed_audio_cooked_dir(scene_path: &Path) -> PathBuf {
    let root = crate::audio_import::audio_asset_root(scene_path);
    crate::audio_import::default_audio_cache_dir(&root).join(crate::texture::COOKED_DIR_NAME)
}

fn cook_audio(
    bindings: &[(unitas_core::EntityId, crate::scene::AudioSourceComponent)],
    streamed_dir: &Path,
) -> Result<Vec<CookedAudio>, CookedSceneError> {
    // The wasm targets never stage a streamed artifact.
    #[cfg(target_arch = "wasm32")]
    let _ = streamed_dir;
    let mut cooked = Vec::new();
    for (entity, component) in bindings {
        let clip = if let Some(diagnostic) = &component.clip_diagnostic {
            CookedAudioClip::Failed {
                diagnostic: diagnostic.clone(),
            }
        } else if let Some(path) = &component.clip_path {
            // Audio baking calls the std-only import path; cooking is a build
            // host job, so the wasm targets record an explicit failure instead.
            #[cfg(target_arch = "wasm32")]
            let clip = {
                let _ = path;
                CookedAudioClip::Failed {
                    diagnostic: format!(
                        "AudioSource on entity {} bakes audio only on build hosts",
                        entity.as_u64()
                    ),
                }
            };
            #[cfg(not(target_arch = "wasm32"))]
            let clip = match cook_audio_clip_from_path(path, streamed_dir) {
                Ok(clip) => clip,
                Err(error) => CookedAudioClip::Failed {
                    diagnostic: error.to_string(),
                },
            };
            clip
        } else {
            CookedAudioClip::Failed {
                diagnostic: format!(
                    "AudioSource on entity {} names no audio clip",
                    entity.as_u64()
                ),
            }
        };
        cooked.push(CookedAudio {
            entity: entity.as_u64(),
            enabled: component.enabled,
            clip,
            clip_guid: component.clip_guid.clone(),
            clip_diagnostic: component.clip_diagnostic.clone(),
            volume: component.volume,
            pitch: component.pitch,
            looping: component.looping,
            play_on_awake: component.play_on_awake,
            priority: component.priority,
            spatial_blend: component.spatial_blend,
            min_distance: component.min_distance,
            max_distance: component.max_distance,
            mute: component.mute,
            filters: component
                .filters
                .iter()
                .map(|filter| CookedAudioFilter {
                    kind: filter.kind as u8,
                    enabled: filter.enabled,
                    cutoff_hz: filter.cutoff_hz,
                    resonance_q: filter.resonance_q,
                    delay_seconds: filter.delay_seconds,
                    dry_db: filter.dry_db,
                    feedback_db: filter.feedback_db,
                    wet_db: filter.wet_db,
                })
                .collect(),
        });
    }
    Ok(cooked)
}

fn cook_cameras(cameras: &[crate::scene::CameraComponent]) -> Vec<CookedCamera> {
    cameras
        .iter()
        .map(|camera| CookedCamera {
            entity: camera.entity.as_u64(),
            orthographic: camera.orthographic,
            orthographic_size: camera.orthographic_size,
            field_of_view: camera.field_of_view,
            near_clip_plane: camera.near_clip_plane,
            far_clip_plane: camera.far_clip_plane,
            background_color: camera.background_color,
        })
        .collect()
}

fn cook_mesh_renderers(
    renderers: &[crate::scene::MeshRendererComponent],
) -> Result<Vec<CookedMeshRenderer>, CookedSceneError> {
    let mut cooked = Vec::new();
    for renderer in renderers {
        let primitive = renderer
            .mesh_file_id
            .zip(renderer.mesh_guid.as_deref())
            .and_then(|(file_id, guid)| builtin_primitive_by_identity(file_id, guid));
        let mesh = if let Some(primitive) = primitive {
            CookedRenderMesh::Builtin {
                primitive: primitive as u8,
            }
        } else if let Some(path) = &renderer.mesh_path {
            match load_or_cook_mesh(path) {
                Some(cooked_mesh) => baked_render_mesh(&cooked_mesh),
                None => CookedRenderMesh::Failed {
                    diagnostic: format!(
                        "MeshRenderer references mesh '{}' that could not be imported",
                        path.display()
                    ),
                },
            }
        } else {
            CookedRenderMesh::Failed {
                diagnostic: renderer
                    .mesh_diagnostic
                    .clone()
                    .unwrap_or_else(|| "MeshRenderer names no mesh".to_string()),
            }
        };
        cooked.push(CookedMeshRenderer {
            entity: renderer.entity.as_u64(),
            mesh,
            material: CookedMaterial {
                color: renderer.material_color,
                metallic: renderer.metallic,
                smoothness: renderer.smoothness,
                emission_color: renderer.emission_color,
                albedo: cook_optional_texture(renderer.albedo_tex_path.as_deref())?,
                normal: cook_optional_texture(renderer.normal_tex_path.as_deref())?,
                emission: cook_optional_texture(renderer.emission_tex_path.as_deref())?,
                diagnostic: renderer.material_diagnostic.clone(),
            },
            enabled: renderer.enabled,
        });
    }
    Ok(cooked)
}

fn cook_optional_texture(
    path: Option<&Path>,
) -> Result<Option<CookedTextureBlob>, CookedSceneError> {
    let Some(path) = path else {
        return Ok(None);
    };
    Ok(load_or_cook_texture(path).map(|cooked| CookedTextureBlob::from_cooked(&cooked)))
}

fn baked_render_mesh(cooked: &CookedMesh) -> CookedRenderMesh {
    let mesh = &cooked.mesh;
    CookedRenderMesh::Baked {
        positions: mesh.positions.clone(),
        normals: mesh.normals.clone(),
        uvs: mesh.uvs.clone(),
        indices: mesh.indices.clone(),
    }
}

fn cook_lights(lights: &[crate::scene::LightComponent]) -> Vec<CookedLight> {
    lights
        .iter()
        .map(|light| CookedLight {
            entity: light.entity.as_u64(),
            kind: light.kind as u8,
            color: light.color,
            intensity: light.intensity,
            direction: light.direction,
            range: light.range,
            spot_angle_deg: light.spot_angle_deg,
            inner_spot_angle_deg: light.inner_spot_angle_deg,
            unsupported_diagnostic: light.unsupported_diagnostic.clone(),
        })
        .collect()
}

fn cook_environment(
    environment: Option<&crate::scene::SceneEnvironment>,
) -> Option<CookedSceneEnvironment> {
    environment.map(|environment| CookedSceneEnvironment {
        ambient_mode: environment.ambient_mode as u8,
        ambient_sky_color: environment.ambient_sky_color,
        ambient_equator_color: environment.ambient_equator_color,
        ambient_ground_color: environment.ambient_ground_color,
        fog_enabled: environment.fog_enabled,
        fog_kind: environment.fog_kind as u8,
        fog_color: environment.fog_color,
        fog_density: environment.fog_density,
        fog_start: environment.fog_start,
        fog_end: environment.fog_end,
        skybox_material_guid: environment.skybox_material_guid.clone(),
    })
}

fn cook_sprites(
    sprites: &[crate::scene::SpriteRendererComponent],
) -> Result<Vec<CookedSprite>, CookedSceneError> {
    let mut cooked = Vec::new();
    for sprite in sprites {
        cooked.push(CookedSprite {
            entity: sprite.entity.as_u64(),
            sprite_border: sprite_border(sprite.sprite_path.as_deref()),
            texture: cook_optional_texture(sprite.sprite_path.as_deref())?,
            color: sprite.color,
            sorting_layer: sprite.sorting_layer,
            sorting_order: sprite.sorting_order,
            draw_mode: sprite.draw_mode as u8,
            flip_x: sprite.flip_x,
            flip_y: sprite.flip_y,
            enabled: sprite.enabled,
            diagnostic: None,
        });
    }
    Ok(cooked)
}

fn cook_particles(
    particles: &[crate::scene::ParticleBinding],
) -> Result<Vec<CookedParticle>, CookedSceneError> {
    let mut cooked = Vec::new();
    for binding in particles {
        cooked.push(CookedParticle {
            entity: binding.entity.as_u64(),
            duration: binding.binding.duration,
            looping: binding.binding.looping,
            max_particles: binding.binding.max_particles,
            start_lifetime: binding.binding.start_lifetime,
            start_speed: binding.binding.start_speed,
            start_size: binding.binding.start_size,
            start_color: binding.binding.start_color,
            emission_rate: binding.binding.emission_rate,
            bursts: binding
                .binding
                .bursts
                .iter()
                .map(|burst| CookedParticleBurst {
                    time: burst.time,
                    count: burst.count,
                    cycles: burst.cycles,
                    interval: burst.interval,
                })
                .collect(),
            shape: binding.binding.shape,
            gravity_modifier: binding.binding.gravity_modifier,
            velocity_over_lifetime: binding.binding.velocity_over_lifetime,
            force_over_lifetime: binding.binding.force_over_lifetime,
            color_over_lifetime: binding.binding.color_over_lifetime,
            size_over_lifetime: binding.binding.size_over_lifetime,
            sub_emitters: binding
                .binding
                .sub_emitters
                .iter()
                .map(|sub| CookedParticleSubEmitter {
                    trigger: match sub.trigger {
                        crate::particle::ParticleSubEmitterTriggerBinding::Birth => 0,
                        crate::particle::ParticleSubEmitterTriggerBinding::Collision => 1,
                        crate::particle::ParticleSubEmitterTriggerBinding::Death => 2,
                        crate::particle::ParticleSubEmitterTriggerBinding::Trigger => 3,
                    },
                    sub_emitter: sub.sub_emitter.as_u64(),
                    emit_probability: sub.emit_probability,
                    emit_count: sub.emit_count,
                })
                .collect(),
            texture_sheet_animation: binding.binding.texture_sheet_animation,
            material: CookedMaterial {
                color: binding.material_color,
                metallic: binding.metallic,
                smoothness: binding.smoothness,
                emission_color: binding.emission_color,
                albedo: cook_optional_texture(binding.albedo_tex_path.as_deref())?,
                normal: cook_optional_texture(binding.normal_tex_path.as_deref())?,
                emission: cook_optional_texture(binding.emission_tex_path.as_deref())?,
                diagnostic: binding.material_diagnostic.clone(),
            },
        });
    }
    Ok(cooked)
}

fn cook_trails(trails: &[crate::scene::TrailBinding]) -> Vec<CookedTrail> {
    trails
        .iter()
        .map(|binding| CookedTrail {
            entity: binding.entity.as_u64(),
            time: binding.binding.time,
            width_start: binding.binding.width_start,
            width_end: binding.binding.width_end,
            min_vertex_distance: binding.binding.min_vertex_distance,
            start_color: binding.binding.start_color,
            end_color: binding.binding.end_color,
        })
        .collect()
}

fn cook_animators(
    animators: &[AnimatorBinding],
    index: Option<&GuidIndex>,
) -> Result<Vec<CookedAnimator>, CookedSceneError> {
    let mut cooked = Vec::new();
    for animator in animators {
        let controller = match animator.controller_guid.as_deref() {
            None => CookedController::Failed {
                diagnostic: format!(
                    "Animator on entity {} has no controller",
                    animator.entity.as_u64()
                ),
            },
            Some(guid) => match guid_path(index, guid) {
                Some(path) => {
                    let controller = crate::anim_import::import_animator_controller(
                        &path,
                        index.unwrap_or(&GuidIndex::default()),
                    )
                    .map_err(|error| CookedSceneError::Payload {
                        section: "animators",
                        reason: format!(
                            "Animator on entity {} names controller {guid}: {error}",
                            animator.entity.as_u64()
                        ),
                    })?;
                    let uanc = controller.encode_binary();
                    let sprite_assets = controller_sprite_assets(&controller, index);
                    CookedController::Baked {
                        uanc,
                        sprite_assets,
                    }
                }
                None => CookedController::Failed {
                    diagnostic: format!(
                        "Animator on entity {} references controller guid {guid} that could not be resolved",
                        animator.entity.as_u64()
                    ),
                },
            },
        };
        cooked.push(CookedAnimator {
            entity: animator.entity.as_u64(),
            controller,
            enabled: animator.enabled,
            apply_root_motion: animator.apply_root_motion,
            culling_mode: animator.culling_mode,
            update_mode: animator.update_mode,
        });
    }
    Ok(cooked)
}

fn controller_sprite_assets(
    controller: &AnimatorController,
    index: Option<&GuidIndex>,
) -> Vec<CookedSpriteAsset> {
    let mut guids = BTreeSet::new();
    for state in controller.states.iter().chain(
        controller
            .layers
            .iter()
            .flat_map(|layer| layer.states.iter()),
    ) {
        collect_motion_guids(&state.motion, &mut guids);
    }
    let mut assets = Vec::new();
    for guid in guids {
        let Some(path) = guid_path(index, &guid) else {
            continue;
        };
        if let Some(cooked) = load_or_cook_texture(&path) {
            assets.push(CookedSpriteAsset {
                guid,
                texture: CookedTextureBlob::from_cooked(&cooked),
            });
        }
    }
    assets
}

fn collect_motion_guids(motion: &StateMotion, guids: &mut BTreeSet<String>) {
    match motion {
        StateMotion::None => {}
        StateMotion::Clip(clip) => collect_clip_guids(clip, guids),
        StateMotion::BlendTree1D { thresholds, .. } => {
            for (_, clip) in thresholds {
                collect_clip_guids(clip, guids);
            }
        }
        StateMotion::BlendTree2D { children, .. } => {
            for (_, clip) in children {
                collect_clip_guids(clip, guids);
            }
        }
        StateMotion::BlendTreeDirect { children } => {
            for (_, clip) in children {
                collect_clip_guids(clip, guids);
            }
        }
    }
}

fn collect_clip_guids(clip: &AnimationClip, guids: &mut BTreeSet<String>) {
    for binding in &clip.bindings {
        if let PropertyCurve::ObjectReference(object) = &binding.curve {
            for key in &object.keys {
                guids.insert(key.reference.guid_hex());
            }
        }
    }
}

fn cook_navigation(
    navigation: &crate::scene::NavigationBinding,
) -> (
    Vec<CookedNavAgent>,
    Vec<CookedNavObstacle>,
    Vec<CookedNavLink>,
    Vec<CookedNavSurface>,
) {
    let agents = navigation
        .agents
        .iter()
        .map(|agent| CookedNavAgent {
            entity: agent.entity.as_u64(),
            enabled: agent.enabled,
            agent_type_id: agent.agent_type_id,
            radius: agent.radius,
            speed: agent.speed,
            acceleration: agent.acceleration,
            avoidance_priority: agent.avoidance_priority,
            angular_speed: agent.angular_speed,
            stopping_distance: agent.stopping_distance,
            auto_traverse_off_mesh_link: agent.auto_traverse_off_mesh_link,
            auto_braking: agent.auto_braking,
            auto_repath: agent.auto_repath,
            height: agent.height,
            base_offset: agent.base_offset,
            walkable_mask: agent.walkable_mask,
            obstacle_avoidance_type: agent.obstacle_avoidance_type,
        })
        .collect();
    let obstacles = navigation
        .obstacles
        .iter()
        .map(|obstacle| CookedNavObstacle {
            entity: obstacle.entity.as_u64(),
            enabled: obstacle.enabled,
            shape: obstacle.shape as u8,
            center: obstacle.center,
            size: obstacle.size,
            radius: obstacle.radius,
            height: obstacle.height,
            carving: obstacle.carving,
            carve_only_stationary: obstacle.carve_only_stationary,
            move_threshold: obstacle.move_threshold,
            time_to_stationary: obstacle.time_to_stationary,
        })
        .collect();
    let links = navigation
        .links
        .iter()
        .map(|link| CookedNavLink {
            entity: link.entity.as_u64(),
            enabled: link.enabled,
            start: link.start.map(|id| id.as_u64()),
            end: link.end.map(|id| id.as_u64()),
            cost_override: link.cost_override,
            bi_directional: link.bi_directional,
            activated: link.activated,
            auto_update_positions: link.auto_update_positions,
            area_index: link.area_index,
        })
        .collect();
    let surfaces = navigation
        .surfaces
        .iter()
        .map(|surface| CookedNavSurface {
            entity: surface.entity.as_u64(),
            enabled: surface.enabled,
            agent_type_id: surface.agent_type_id,
            collect_objects: match surface.collect_objects {
                crate::scene::CollectObjects::Volume => 1,
                crate::scene::CollectObjects::Children => 2,
                crate::scene::CollectObjects::All => 0,
            },
            size: surface.size,
            center: surface.center,
            layer_mask: surface.layer_mask,
            use_geometry: surface.use_geometry,
            default_area: surface.default_area,
            triangles: surface
                .triangles
                .iter()
                .map(|triangle| triangle.vertices)
                .collect(),
            areas: surface
                .triangles
                .iter()
                .map(|triangle| triangle.area)
                .collect(),
        })
        .collect();
    (agents, obstacles, links, surfaces)
}

fn cook_terrains(bindings: &[TerrainBinding]) -> Result<Vec<CookedTerrain>, CookedSceneError> {
    let cooked = bindings
        .iter()
        .map(|binding| {
            let data = &binding.terrain_data;
            CookedTerrain {
                entity: binding.entity.as_u64(),
                enabled: binding.enabled,
                heightmap_resolution: data.heightmap_resolution,
                size: data.size,
                heights: data.heights.clone(),
                diagnostics: binding.diagnostics.clone(),
                terrain_layers: data
                    .terrain_layers
                    .iter()
                    .map(|layer| CookedTerrainLayer {
                        name: layer.name.clone(),
                        layer_guid: layer.layer_guid.clone(),
                        diffuse_texture_guid: layer.diffuse_texture_guid.clone(),
                    })
                    .collect(),
                tree_prototypes: data
                    .tree_prototypes
                    .iter()
                    .map(|proto| CookedTreePrototype {
                        prefab_guid: proto.prefab_guid.clone(),
                        bend_factor: proto.bend_factor,
                    })
                    .collect(),
                tree_instances: data
                    .tree_instances
                    .iter()
                    .map(|instance| CookedTreeInstance {
                        prototype_index: instance.prototype_index,
                        position: instance.position,
                        width_scale: instance.width_scale,
                        height_scale: instance.height_scale,
                        rotation: instance.rotation,
                        color: instance.color,
                    })
                    .collect(),
                detail_prototypes: data
                    .detail_prototypes
                    .iter()
                    .map(|proto| CookedDetailPrototype {
                        prototype_guid: proto.prototype_guid.clone(),
                        prototype_texture_guid: proto.prototype_texture_guid.clone(),
                        density: proto.density,
                        min_width: proto.min_width,
                        max_width: proto.max_width,
                        min_height: proto.min_height,
                        max_height: proto.max_height,
                        noise_spread: proto.noise_spread,
                        healthy_color: proto.healthy_color,
                        dry_color: proto.dry_color,
                        render_mode: proto.render_mode,
                        use_prototype_mesh: proto.use_prototype_mesh,
                    })
                    .collect(),
                detail_patches: data
                    .detail_patches
                    .iter()
                    .map(|patch| CookedDetailPatch {
                        center: patch.center,
                        extent: patch.extent,
                        layer_indices: patch.layer_indices.clone(),
                        number_of_objects: patch.number_of_objects.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    Ok(cooked)
}

/// Bakes the sprite a UI image names: the GUID the parse stage resolved
/// becomes the cooked texture, so the payload carries the sprite itself and
/// a changed sprite changes the digest. A GUID that names no baked texture
/// (missing or unresolvable) leaves the image unsprited, as before.
fn cook_ui_sprite(guid: Option<&str>, index: Option<&GuidIndex>) -> Option<CookedTextureBlob> {
    let path = guid_path(index, guid?)?;
    load_or_cook_texture(&path).map(|cooked| CookedTextureBlob::from_cooked(&cooked))
}

fn cook_ui(
    ui: &crate::scene::UiBinding,
    index: Option<&GuidIndex>,
) -> Result<CookedUi, CookedSceneError> {
    let canvases = ui
        .canvases
        .iter()
        .map(|canvas| CookedCanvas {
            entity: canvas.entity.as_u64(),
            render_mode: canvas.render_mode as u8,
            sorting_order: canvas.sorting_order,
            scaler: canvas.scaler.as_ref().map(|scaler| CookedCanvasScaler {
                ui_scale_mode: scaler.ui_scale_mode as u8,
                reference_resolution: scaler.reference_resolution,
                screen_match_mode: scaler.screen_match_mode as u8,
                match_width_or_height: scaler.match_width_or_height,
            }),
        })
        .collect();
    let rects = ui
        .rect_transforms
        .iter()
        .map(|rect| CookedRectTransform {
            entity: rect.entity.as_u64(),
            parent: rect.parent.map(|id| id.as_u64()),
            anchor_min: rect.anchor_min,
            anchor_max: rect.anchor_max,
            anchored_position: rect.anchored_position,
            size_delta: rect.size_delta,
            pivot: rect.pivot,
        })
        .collect();
    let elements = ui
        .elements
        .iter()
        .map(|element| match element {
            crate::scene::UiElementComponent::Image(image) => CookedUiElement::Image {
                entity: image.entity.as_u64(),
                color: image.color,
                sprite: cook_ui_sprite(image.sprite_guid.as_deref(), index),
                enabled: image.enabled,
                draw_mode: image.draw_mode as u8,
                sprite_border: image.sprite_border,
            },
            crate::scene::UiElementComponent::Text(text) => CookedUiElement::Text {
                entity: text.entity.as_u64(),
                text: text.text.clone(),
                color: text.color,
                font_size: text.font_size,
                enabled: text.enabled,
                best_fit: text.best_fit.map(|best_fit| CookedTextBestFit {
                    enabled: best_fit.enabled,
                    min_size: best_fit.min_size,
                    max_size: best_fit.max_size,
                }),
                rich_text: text.rich_text,
            },
            crate::scene::UiElementComponent::Button(button) => CookedUiElement::Button {
                entity: button.entity.as_u64(),
                target_graphic: button.target_graphic.map(|id| id.as_u64()),
                interactable: button.interactable,
            },
            crate::scene::UiElementComponent::Toggle {
                entity,
                is_on,
                interactable,
                enabled,
                graphic,
                group,
            } => CookedUiElement::Toggle {
                entity: entity.as_u64(),
                is_on: *is_on,
                interactable: *interactable,
                enabled: *enabled,
                graphic: graphic.map(|id| id.as_u64()),
                group: group.map(|id| id.as_u64()),
            },
            crate::scene::UiElementComponent::Slider {
                entity,
                value,
                min_value,
                max_value,
                whole_numbers,
                interactable,
                enabled,
                direction,
                fill_rect,
                handle_rect,
            } => CookedUiElement::Slider {
                entity: entity.as_u64(),
                value: *value,
                min_value: *min_value,
                max_value: *max_value,
                whole_numbers: *whole_numbers,
                interactable: *interactable,
                enabled: *enabled,
                direction: *direction,
                fill_rect: fill_rect.map(|id| id.as_u64()),
                handle_rect: handle_rect.map(|id| id.as_u64()),
            },
            crate::scene::UiElementComponent::ScrollRect {
                entity,
                content,
                viewport,
                horizontal,
                vertical,
                scroll_sensitivity,
                normalized_position,
                enabled,
            } => CookedUiElement::ScrollRect {
                entity: entity.as_u64(),
                content: content.map(|id| id.as_u64()),
                viewport: viewport.map(|id| id.as_u64()),
                horizontal: *horizontal,
                vertical: *vertical,
                scroll_sensitivity: *scroll_sensitivity,
                normalized_position: *normalized_position,
                enabled: *enabled,
            },
            crate::scene::UiElementComponent::InputField {
                entity,
                text,
                placeholder,
                caret_position,
                interactable,
                character_limit,
                color,
                placeholder_color,
                background_color,
                font_size,
                enabled,
            } => CookedUiElement::InputField {
                entity: entity.as_u64(),
                text: text.clone(),
                placeholder: placeholder.clone(),
                caret_position: *caret_position,
                interactable: *interactable,
                character_limit: *character_limit,
                color: *color,
                placeholder_color: *placeholder_color,
                background_color: *background_color,
                font_size: *font_size,
                enabled: *enabled,
            },
            crate::scene::UiElementComponent::CanvasGroup {
                entity,
                alpha,
                interactable,
                blocks_raycasts,
                ignore_parent_groups,
                enabled,
            } => CookedUiElement::CanvasGroup {
                entity: entity.as_u64(),
                alpha: *alpha,
                interactable: *interactable,
                blocks_raycasts: *blocks_raycasts,
                ignore_parent_groups: *ignore_parent_groups,
                enabled: *enabled,
            },
        })
        .collect();
    let groups = ui
        .layout_groups
        .iter()
        .map(|group| CookedLayoutGroup {
            entity: group.entity.as_u64(),
            axis: group.axis as u8,
            padding: CookedPadding {
                left: group.padding.left,
                right: group.padding.right,
                top: group.padding.top,
                bottom: group.padding.bottom,
            },
            spacing: group.spacing,
            child_alignment: group.child_alignment,
            child_control_width: group.child_control_width,
            child_control_height: group.child_control_height,
            child_force_expand_width: group.child_force_expand_width,
            child_force_expand_height: group.child_force_expand_height,
            enabled: group.enabled,
        })
        .collect();
    let fitters = ui
        .content_size_fitters
        .iter()
        .map(|fitter| CookedContentSizeFitter {
            entity: fitter.entity.as_u64(),
            horizontal_fit: fitter.horizontal_fit as u8,
            vertical_fit: fitter.vertical_fit as u8,
            enabled: fitter.enabled,
        })
        .collect();
    Ok(CookedUi {
        canvases,
        rect_transforms: rects,
        ui_elements: elements,
        layout_groups: groups,
        content_size_fitters: fitters,
    })
}

fn cook_tilemaps(
    scene_path: &Path,
    index: Option<&GuidIndex>,
) -> Result<Vec<CookedTilemap>, CookedSceneError> {
    let Ok(text) = std::fs::read_to_string(scene_path) else {
        return Ok(Vec::new());
    };
    let maps =
        crate::database::tilemap::scene::parse_scene_tilemaps(&text, index).map_err(|error| {
            CookedSceneError::Payload {
                section: "tilemaps",
                reason: error.to_string(),
            }
        })?;
    let mut cooked = Vec::new();
    for map in maps {
        let mut tiles = Vec::new();
        for tile in &map.tiles {
            tiles.push(CookedTileAsset {
                kind: tile.kind as u8,
                name: tile.name.clone(),
                sprite: tile
                    .sprite
                    .as_ref()
                    .and_then(|sprite| texture_by_reference(sprite, index)),
                collider_type: tile.collider_type as u8,
                pivot: tile.pivot,
                color: tile.color,
                rules: tile
                    .rules
                    .iter()
                    .map(|rule| CookedTilingRule {
                        sprite: rule
                            .sprite
                            .as_ref()
                            .and_then(|sprite| texture_by_reference(sprite, index)),
                        probability: rule.probability,
                        transform: rule.transform,
                        override_sprite: rule
                            .override_tile
                            .as_ref()
                            .and_then(|sprite| texture_by_reference(sprite, index)),
                        neighbors: rule
                            .neighbors
                            .iter()
                            .map(|neighbor| CookedRuleNeighbor {
                                direction: neighbor.direction.clone(),
                                sprite: neighbor
                                    .sprite
                                    .as_ref()
                                    .and_then(|sprite| texture_by_reference(sprite, index)),
                            })
                            .collect(),
                    })
                    .collect(),
            });
        }
        let cells =
            crate::database::tilemap::scene::cells_for_resolved_tiles(&map.cells, tiles.len());
        cooked.push(CookedTilemap {
            ordinal: map.ordinal,
            sorting_layer: map.sorting_layer,
            sorting_order: map.sorting_order,
            tile_anchor: map.tile_anchor,
            tiles,
            cells: cells
                .into_iter()
                .map(|cell| CookedTileCell {
                    position: cell.position,
                    tile_index: cell.tile_index,
                })
                .collect(),
        });
    }
    Ok(cooked)
}

fn texture_by_reference(
    reference: &crate::database::tilemap::AssetReference,
    index: Option<&GuidIndex>,
) -> Option<CookedTextureBlob> {
    let path = guid_path(index, &reference.guid)?;
    load_or_cook_texture(&path).map(|cooked| CookedTextureBlob::from_cooked(&cooked))
}

fn sprite_border(path: Option<&Path>) -> [f32; 4] {
    let Some(path) = path else {
        return [0.0; 4];
    };
    let mut meta = path.as_os_str().to_os_string();
    meta.push(".meta");
    let Ok(text) = std::fs::read_to_string(PathBuf::from(meta)) else {
        return [0.0; 4];
    };
    let Ok(settings) = crate::texture::import::TextureImportSettings::from_meta_text(&text) else {
        return [0.0; 4];
    };
    let Some(slice) = settings.sprite_slices.first() else {
        return [0.0; 4];
    };
    [
        slice.border_left,
        slice.border_bottom,
        slice.border_right,
        slice.border_top,
    ]
}

fn cook_wheel_friction(
    friction: &crate::scene::scene_physics::WheelFrictionComponent,
) -> CookedWheelFriction {
    CookedWheelFriction {
        extremum_slip: friction.extremum_slip,
        extremum_value: friction.extremum_value,
        asymptote_slip: friction.asymptote_slip,
        asymptote_value: friction.asymptote_value,
        stiffness: friction.stiffness,
    }
}

fn collider_material(collider: &crate::scene::ColliderComponent) -> Option<CookedMaterialValues> {
    let material = match collider {
        crate::scene::ColliderComponent::Box(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Sphere(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Capsule(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Mesh(component) => component.material.as_ref(),
    }?;
    Some(CookedMaterialValues {
        friction: material.friction,
        restitution: material.restitution,
        friction_combine: material.friction_combine as u8,
        bounce_combine: material.bounce_combine as u8,
    })
}

fn collider_material_diagnostic(collider: &crate::scene::ColliderComponent) -> Option<String> {
    match collider {
        crate::scene::ColliderComponent::Box(component) => component.material_diagnostic.clone(),
        crate::scene::ColliderComponent::Sphere(component) => component.material_diagnostic.clone(),
        crate::scene::ColliderComponent::Capsule(component) => {
            component.material_diagnostic.clone()
        }
        crate::scene::ColliderComponent::Mesh(component) => component.material_diagnostic.clone(),
    }
}

fn collider_geometry_diagnostic(collider: &crate::scene::ColliderComponent) -> Option<String> {
    match collider {
        crate::scene::ColliderComponent::Capsule(component) => {
            component.geometry_diagnostic.clone()
        }
        crate::scene::ColliderComponent::Mesh(component) => component.mesh_diagnostic.clone(),
        _ => None,
    }
}

fn collider_is_trigger(collider: &crate::scene::ColliderComponent) -> bool {
    match collider {
        crate::scene::ColliderComponent::Box(component) => component.is_trigger,
        crate::scene::ColliderComponent::Sphere(component) => component.is_trigger,
        crate::scene::ColliderComponent::Capsule(component) => component.is_trigger,
        crate::scene::ColliderComponent::Mesh(component) => component.is_trigger,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooked_project::default_project;

    fn empty_cooked_scene(name: &str) -> CookedScene {
        CookedScene {
            scene_name: name.to_string(),
            digest: 0,
            nodes: Vec::new(),
            scripts: Vec::new(),
            bodies: Vec::new(),
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            rigidbodies_2d: Vec::new(),
            audio: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers: Vec::new(),
            lights: Vec::new(),
            environment: None,
            sprites: Vec::new(),
            particles: Vec::new(),
            trails: Vec::new(),
            animators: Vec::new(),
            nav_agents: Vec::new(),
            nav_obstacles: Vec::new(),
            nav_links: Vec::new(),
            nav_surfaces: Vec::new(),
            terrains: Vec::new(),
            canvases: Vec::new(),
            rect_transforms: Vec::new(),
            ui_elements: Vec::new(),
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
            tilemaps: Vec::new(),
            project_settings: default_project(),
        }
    }

    #[test]
    fn cooks_the_full_control_set() -> Result<(), Box<dyn std::error::Error>> {
        let root =
            std::env::temp_dir().join(format!("unitas_cooked_control_set_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Assets"))?;
        let scene_path = root.join("Assets/Controls.unity");
        std::fs::write(&scene_path, CONTROL_SCENE)?;
        let cooked = cook_scene_file(&scene_path, None)?;
        let toggle = cooked
            .ui_elements
            .iter()
            .find_map(|element| match element {
                CookedUiElement::Toggle {
                    is_on,
                    interactable,
                    enabled,
                    graphic,
                    group,
                    ..
                } => Some((*is_on, *interactable, *enabled, *graphic, *group)),
                _ => None,
            })
            .ok_or("the cooked scene has no toggle")?;
        assert!(toggle.0);
        assert!(toggle.1);
        assert!(toggle.2);
        assert!(toggle.3.is_some());
        assert_eq!(toggle.4, None);
        let slider = cooked
            .ui_elements
            .iter()
            .find_map(|element| match element {
                CookedUiElement::Slider {
                    value,
                    min_value,
                    max_value,
                    whole_numbers,
                    direction,
                    fill_rect,
                    handle_rect,
                    ..
                } => Some((
                    *value,
                    *min_value,
                    *max_value,
                    *whole_numbers,
                    *direction,
                    *fill_rect,
                    *handle_rect,
                )),
                _ => None,
            })
            .ok_or("the cooked scene has no slider")?;
        assert_eq!(slider.0, 0.25);
        assert_eq!(slider.1, 0.0);
        assert_eq!(slider.2, 1.0);
        assert!(!slider.3);
        assert_eq!(slider.4, 0);
        assert!(slider.5.is_some() && slider.6.is_some());
        let scroll = cooked
            .ui_elements
            .iter()
            .find_map(|element| match element {
                CookedUiElement::ScrollRect {
                    content,
                    viewport,
                    horizontal,
                    vertical,
                    scroll_sensitivity,
                    ..
                } => Some((
                    *content,
                    *viewport,
                    *horizontal,
                    *vertical,
                    *scroll_sensitivity,
                )),
                _ => None,
            })
            .ok_or("the cooked scene has no scroll rect")?;
        assert!(scroll.0.is_some() && scroll.1.is_some());
        assert!(scroll.2);
        assert!(!scroll.3);
        assert_eq!(scroll.4, 20.0);
        let field = cooked
            .ui_elements
            .iter()
            .find_map(|element| match element {
                CookedUiElement::InputField {
                    text,
                    placeholder,
                    character_limit,
                    interactable,
                    ..
                } => Some((
                    text.clone(),
                    placeholder.clone(),
                    *character_limit,
                    *interactable,
                )),
                _ => None,
            })
            .ok_or("the cooked scene has no input field")?;
        assert_eq!(field.0, "Ada");
        assert_eq!(field.1, "Name");
        assert_eq!(field.2, 12);
        assert!(field.3);
        let group = cooked
            .ui_elements
            .iter()
            .find_map(|element| match element {
                CookedUiElement::CanvasGroup {
                    alpha,
                    interactable,
                    blocks_raycasts,
                    ignore_parent_groups,
                    ..
                } => Some((
                    *alpha,
                    *interactable,
                    *blocks_raycasts,
                    *ignore_parent_groups,
                )),
                _ => None,
            })
            .ok_or("the cooked scene has no canvas group")?;
        assert_eq!(group.0, 0.5);
        assert!(group.1);
        assert!(group.2);
        assert!(!group.3);
        let bytes = cooked.encode()?;
        let decoded = CookedScene::decode(&bytes)?;
        assert_eq!(decoded.ui_elements.len(), cooked.ui_elements.len());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn a_v5_payload_that_holds_only_image_text_and_button_still_decodes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!(
            "unitas_cooked_old_v5_payload_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Assets"))?;
        let scene_path = root.join("Assets/Legacy.unity");
        std::fs::write(&scene_path, LEGACY_SCENE)?;
        let cooked = cook_scene_file(&scene_path, None)?;
        let body = serde_json::to_string(&cooked)?;
        assert!(
            !body.contains("\"Toggle\"")
                && !body.contains("\"Slider\"")
                && !body.contains("\"ScrollRect\"")
                && !body.contains("\"InputField\"")
                && !body.contains("\"CanvasGroup\""),
            "an old payload must not carry the new control variants"
        );
        let bytes = cooked.encode()?;
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into()?),
            COOKED_SCENE_VERSION,
            "the payload keeps the v5 envelope"
        );
        let decoded = CookedScene::decode(&bytes)?;
        assert_eq!(decoded.ui_elements.len(), 3);
        assert!(matches!(
            decoded.ui_elements[0],
            CookedUiElement::Image { .. }
        ));
        assert!(matches!(
            decoded.ui_elements[1],
            CookedUiElement::Text { .. }
        ));
        assert!(matches!(
            decoded.ui_elements[2],
            CookedUiElement::Button { .. }
        ));
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    const LEGACY_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Panel, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_SizeDelta: {x: 200, y: 100}}
--- !u!1 &3
GameObject: {m_Name: Face, m_Layer: 5}
--- !u!224 &4
RectTransform: {m_GameObject: {fileID: 3}, m_Father: {fileID: 2}, m_SizeDelta: {x: 200, y: 100}}
--- !u!114 &5
MonoBehaviour: {m_GameObject: {fileID: 3}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &6
GameObject: {m_Name: Caption, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 2}, m_SizeDelta: {x: 200, y: 30}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Play\", m_FontSize: 18, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}, m_TargetGraphic: {fileID: 5}, m_Interactable: 1}
";

    const CONTROL_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Hud, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas: {m_GameObject: {fileID: 1}, m_RenderMode: 0, m_SortingOrder: 0}
--- !u!1 &4
GameObject: {m_Name: SoundToggle, m_Layer: 5}
--- !u!224 &5
RectTransform: {m_GameObject: {fileID: 4}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -20}, m_SizeDelta: {x: 40, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &6
GameObject: {m_Name: CheckMark, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 5}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 1, b: 0, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 4}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 9085046f02f69544eb97fd06b6048fe2, type: 3}, m_IsOn: 1, m_Interactable: 1, m_Graphic: {fileID: 8}}
--- !u!1 &10
GameObject: {m_Name: VolumeSlider, m_Layer: 5}
--- !u!224 &11
RectTransform: {m_GameObject: {fileID: 10}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -80}, m_SizeDelta: {x: 200, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &12
GameObject: {m_Name: Fill, m_Layer: 5}
--- !u!224 &13
RectTransform: {m_GameObject: {fileID: 12}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 200, y: 0}, m_Pivot: {x: 0, y: 0.5}}
--- !u!114 &14
MonoBehaviour: {m_GameObject: {fileID: 12}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 0, b: 1, a: 1}}
--- !u!1 &15
GameObject: {m_Name: Handle, m_Layer: 5}
--- !u!224 &16
RectTransform: {m_GameObject: {fileID: 15}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &17
MonoBehaviour: {m_GameObject: {fileID: 15}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 0, a: 1}}
--- !u!114 &18
MonoBehaviour: {m_GameObject: {fileID: 10}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 67db9e8f0e2ae9c40bc1e2b64352a6b4, type: 3}, m_Value: 0.25, m_MinValue: 0, m_MaxValue: 1, m_WholeNumbers: 0, m_Interactable: 1, m_Direction: 0, m_FillRect: {fileID: 13}, m_HandleRect: {fileID: 16}}
--- !u!1 &19
GameObject: {m_Name: LogView, m_Layer: 5}
--- !u!224 &20
RectTransform: {m_GameObject: {fileID: 19}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -120}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &21
GameObject: {m_Name: Viewport, m_Layer: 5}
--- !u!224 &22
RectTransform: {m_GameObject: {fileID: 21}, m_Father: {fileID: 20}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &23
GameObject: {m_Name: Content, m_Layer: 5}
--- !u!224 &24
RectTransform: {m_GameObject: {fileID: 23}, m_Father: {fileID: 22}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 400}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &25
MonoBehaviour: {m_GameObject: {fileID: 19}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 1aa08ab6e0800fa44ae55d278d1423e3, type: 3}, m_Content: {fileID: 24}, m_Viewport: {fileID: 22}, m_Horizontal: 1, m_Vertical: 0, m_ScrollSensitivity: 20}
--- !u!1 &26
GameObject: {m_Name: NameField, m_Layer: 5}
--- !u!224 &27
RectTransform: {m_GameObject: {fileID: 26}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -260}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &28
GameObject: {m_Name: FieldText, m_Layer: 5}
--- !u!224 &29
RectTransform: {m_GameObject: {fileID: 28}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &30
MonoBehaviour: {m_GameObject: {fileID: 28}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Ada\", m_FontSize: 16, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &31
GameObject: {m_Name: Placeholder, m_Layer: 5}
--- !u!224 &32
RectTransform: {m_GameObject: {fileID: 31}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &33
MonoBehaviour: {m_GameObject: {fileID: 31}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Name\", m_FontSize: 16, m_Color: {r: 0.6, g: 0.6, b: 0.6, a: 0.85}}
--- !u!114 &34
MonoBehaviour: {m_GameObject: {fileID: 26}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 2da0c512f12947e489f739169773d7ca, type: 3}, m_Text: {fileID: 30}, m_Placeholder: {fileID: 33}, m_CharacterLimit: 12, m_Interactable: 1}
--- !u!1 &35
GameObject: {m_Name: Dimmed, m_Layer: 5}
--- !u!224 &36
RectTransform: {m_GameObject: {fileID: 35}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 100, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &37
GameObject: {m_Name: DimmedImage, m_Layer: 5}
--- !u!224 &38
RectTransform: {m_GameObject: {fileID: 37}, m_Father: {fileID: 36}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &39
MonoBehaviour: {m_GameObject: {fileID: 37}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 0, b: 1, a: 1}}
--- !u!114 &40
MonoBehaviour: {m_GameObject: {fileID: 35}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 0dc44c1031e13a943bb63640046fad76, type: 3}, m_Alpha: 0.5, m_Interactable: 1, m_BlocksRaycasts: 1, m_IgnoreParentGroups: 0}
";

    #[test]
    fn validate_rejects_cell_naming_tile_beyond_baked_tiles() {
        let mut scene = empty_cooked_scene("probe");
        scene.nodes.push(CookedNode {
            id: 1,
            name: "Root".to_string(),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        });
        scene.tilemaps.push(CookedTilemap {
            ordinal: 0,
            sorting_layer: 0,
            sorting_order: 0,
            tile_anchor: [0.5, 0.5],
            tiles: Vec::new(),
            cells: vec![CookedTileCell {
                position: [0, 0, 0],
                tile_index: 0,
            }],
        });
        let validated = scene.validate();
        assert!(
            validated.is_err(),
            "a cell naming tile 0 with zero tiles must fail validation"
        );
        if let Err(error) = validated {
            assert!(
                error
                    .to_string()
                    .contains("cell names tile 0 beyond 0 tiles"),
                "unexpected validation error: {error}"
            );
        }
    }

    #[test]
    fn cooks_empty_tile_asset_array_without_invalid_cell_indices(
    ) -> Result<(), Box<dyn std::error::Error>> {
        const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &600
GameObject:
  m_Name: InlineTilemapObj
--- !u!4 &601
Transform:
  m_GameObject: {fileID: 600}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
--- !u!1839735485 &602
Tilemap:
  m_GameObject: {fileID: 600}
  m_Tiles:
  - m_X: 0
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
  m_TileAssetArray: []
";
        let root = std::env::temp_dir().join(format!(
            "unitas_cooked_empty_tile_asset_array_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Assets"))?;
        let scene_path = root.join("Assets/Inline.unity");
        std::fs::write(&scene_path, SCENE)?;

        let cooked = cook_scene_file(&scene_path, None)?;
        assert_eq!(cooked.tilemaps.len(), 1);
        let tilemap = &cooked.tilemaps[0];
        assert!(tilemap.tiles.is_empty());
        assert!(
            tilemap
                .cells
                .iter()
                .all(|cell| cell.tile_index < 0
                    || (cell.tile_index as usize) < tilemap.tiles.len()),
            "cook must not emit a cell index it did not bake: {:?}",
            tilemap.cells
        );
        assert!(
            tilemap.cells.is_empty(),
            "empty m_TileAssetArray leaves no resolvable tile; out-of-range cell 0 is dropped"
        );
        cooked.encode()?;
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn terrain_splat_tree_detail_payload_round_trips_on_v5() -> Result<(), String> {
        let terrain = CookedTerrain {
            entity: 7,
            enabled: true,
            heightmap_resolution: 2,
            size: [64.0, 16.0, 64.0],
            heights: vec![0.0, 0.25, 0.5, 1.0],
            diagnostics: Vec::new(),
            terrain_layers: vec![
                CookedTerrainLayer {
                    name: String::from("Grass"),
                    layer_guid: Some(String::from("layer-a")),
                    diffuse_texture_guid: Some(String::from("diff-a")),
                },
                CookedTerrainLayer {
                    name: String::from("Dirt"),
                    layer_guid: Some(String::from("layer-b")),
                    diffuse_texture_guid: None,
                },
                CookedTerrainLayer {
                    name: String::from("Rock"),
                    layer_guid: None,
                    diffuse_texture_guid: Some(String::from("diff-c")),
                },
            ],
            tree_prototypes: vec![
                CookedTreePrototype {
                    prefab_guid: Some(String::from("tree-oak")),
                    bend_factor: 0.25,
                },
                CookedTreePrototype {
                    prefab_guid: Some(String::from("tree-fir")),
                    bend_factor: 0.0,
                },
            ],
            tree_instances: vec![
                CookedTreeInstance {
                    prototype_index: 0,
                    position: [0.25, 0.0, 0.75],
                    width_scale: 1.0,
                    height_scale: 1.2,
                    rotation: 0.5,
                    color: [1.0, 1.0, 1.0, 1.0],
                },
                CookedTreeInstance {
                    prototype_index: 1,
                    position: [0.8, 0.0, 0.2],
                    width_scale: 1.5,
                    height_scale: 2.0,
                    rotation: 1.0,
                    color: [0.9, 0.8, 0.7, 1.0],
                },
            ],
            detail_prototypes: vec![CookedDetailPrototype {
                prototype_guid: None,
                prototype_texture_guid: Some(String::from("grass-tex")),
                density: 0.8,
                min_width: 0.5,
                max_width: 1.5,
                min_height: 0.4,
                max_height: 1.2,
                noise_spread: 0.2,
                healthy_color: [0.2, 0.9, 0.1, 1.0],
                dry_color: [0.8, 0.7, 0.2, 1.0],
                render_mode: 2,
                use_prototype_mesh: false,
            }],
            detail_patches: vec![CookedDetailPatch {
                center: [8.0, 0.0, 8.0],
                extent: [8.0, 1.0, 8.0],
                layer_indices: vec![0, 0],
                number_of_objects: vec![3, 1],
            }],
        };
        let mut scene = empty_cooked_scene("terrain-roundtrip");
        scene.nodes.push(CookedNode {
            id: 7,
            name: String::from("Ground"),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        });
        scene.terrains.push(terrain.clone());
        scene.digest = scene_digest(&scene);
        let encoded = scene.encode().map_err(|err| err.to_string())?;
        assert_eq!(
            u32::from_le_bytes(
                TryInto::<[u8; 4]>::try_into(&encoded[4..8]).map_err(|err| err.to_string())?
            ),
            COOKED_SCENE_VERSION
        );
        assert_eq!(COOKED_SCENE_VERSION, 5);
        let decoded = CookedScene::decode(&encoded).map_err(|err| err.to_string())?;
        assert_eq!(decoded.terrains, scene.terrains);
        assert_eq!(decoded.terrains[0].terrain_layers.len(), 3);
        assert_eq!(decoded.terrains[0].tree_instances.len(), 2);
        assert_eq!(decoded.terrains[0].detail_patches.len(), 1);
        assert_eq!(
            decoded.terrains[0].detail_patches[0].number_of_objects,
            vec![3, 1]
        );
        Ok(())
    }
}
