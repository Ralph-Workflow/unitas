use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use unitas_asset::cooked_scene::{
    CookedScene, CookedTextureBlob, CookedVolume, CookedVolumeProfile, VolumeComponentKind,
    VolumeOverride,
};
use unitas_asset::meta::GuidIndex;
use unitas_asset::project_settings::QualityLevel;
use unitas_asset::scene::{
    AmbientMode, CameraClearFlags, CameraComponent, FogKind as SceneFogKind, LightComponent,
    MeshRendererComponent, RenderBinding, SceneEnvironment, SceneLightKind, SpriteDrawMode,
    SpriteRendererComponent,
};
use unitas_asset::texture::import::TextureImportSettings;
use unitas_core::{EntityId, IDENTITY_ROTATION, SceneChange, SceneGraph, Transform, rotate_vector};
use unitas_render::image::Image;
use unitas_render::{
    AmbientSettings, Camera, DirectionalLight, EnvironmentSettings, FogKind, FogSettings, Light2D,
    Light2DKind, MAX_LIGHTS_2D, Mat4, Mesh, MeshAttributes, Renderer, ShadowCastingMode,
    SkyboxCubemap, SkyboxSettings, Vec3, cube,
    cull::{Aabb, Frustum, visible},
    gpu::{GpuLight, GpuLightKind, MAX_GPU_LIGHTS},
    look_at,
};

use super::runtime_tilemap::RenderTilemap;
use super::{LoadedScene, Runtime};
use crate::animation_math::normalize_vector;
use crate::error::RenderError;
use crate::post_volumes::{CameraPostLayer, VolumeContribution, VolumeProfileOverrides};
use crate::presenter::{
    DESKTOP_QUALITY_TARGET_GROUP, GpuCameraBinding, PresentationStats,
    quality_level_index_for_runtime, transform_to_mat4, view_matrix_from_transform,
};
use crate::runtime_cooked::{BakedRenderInputs, BakedRenderMaterial, BakedRenderMesh, BakedSprite};
use crate::runtime_reports::{
    POST_VOLUME_KIND_POST_PROCESS_LAYER, POST_VOLUME_KIND_POST_PROCESS_VOLUME,
    POST_VOLUME_KIND_VOLUME, PostVolumeDiagnostic,
};
use crate::skybox_material::{SkyParameters, resolve_cubemap};

#[path = "runtime_render/sprites.rs"]
mod sprites;

pub const DEFAULT_MATERIAL_COLOR: [f32; 4] = [0.5, 0.5, 0.5, 1.0];
const SPRITE_PIXELS_PER_UNIT: f32 = 100.0;
const DEFAULT_FRAME_ASPECT: f32 = 16.0 / 9.0;

pub(crate) fn shadow_casting_mode_from_code(code: u32) -> Option<ShadowCastingMode> {
    match code {
        0 => Some(ShadowCastingMode::Off),
        1 => Some(ShadowCastingMode::On),
        2 => Some(ShadowCastingMode::TwoSided),
        3 => Some(ShadowCastingMode::ShadowsOnly),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderCameraParams {
    pub orthographic: bool,
    pub orthographic_size: f32,
    pub field_of_view: f32,
    pub near_clip_plane: f32,
    pub far_clip_plane: f32,
    pub background_color: [f32; 3],
    /// The camera's place in the render order, lowest depth draws first.
    pub depth: f32,
    /// The normalized viewport rectangle (x, y, width, height).
    pub viewport_rect: [f32; 4],
    pub clear_flags: CameraClearFlags,
    /// The layer mask the camera renders, one bit per layer.
    pub culling_mask: u32,
}

impl Default for RenderCameraParams {
    fn default() -> Self {
        Self {
            orthographic: false,
            orthographic_size: 5.0,
            field_of_view: 60.0,
            near_clip_plane: 0.3,
            far_clip_plane: 1000.0,
            background_color: [0.0; 3],
            depth: 0.0,
            viewport_rect: [0.0, 0.0, 1.0, 1.0],
            clear_flags: CameraClearFlags::Skybox,
            culling_mask: u32::MAX,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderMaterial {
    pub color: [f32; 4],
    pub albedo: Option<Image>,
    pub normal: Option<Image>,
    pub emissive: Option<Image>,
    pub metallic: f32,
    pub smoothness: f32,
    pub emission_color: Option<[f32; 4]>,
}

impl RenderMaterial {
    pub fn plain() -> Self {
        Self {
            color: DEFAULT_MATERIAL_COLOR,
            albedo: None,
            normal: None,
            emissive: None,
            metallic: 0.0,
            smoothness: 0.0,
            emission_color: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderCamera {
    pub entity: Option<EntityId>,
    pub params: RenderCameraParams,
    /// The size of the frame the camera last drew.
    pub frame_size: Option<(u32, u32)>,
}

/// The camera and the frame size the runtime draws, so every staging seam
/// culls against the camera and the dimensions of the frame in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderFrame {
    pub camera: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderRenderer {
    pub entity: Option<EntityId>,
    pub mesh: Option<u64>,
    pub material: Option<u64>,
    pub enabled: bool,
    pub shadow_casting_mode: ShadowCastingMode,
    pub property_block_color: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug)]
pub struct SceneRenderable<'a> {
    pub entity: EntityId,
    pub mesh: &'a Mesh,
    pub bounds: Option<Aabb>,
    pub attributes: &'a MeshAttributes,
    pub material: &'a RenderMaterial,
    /// The handle of the material, so a reader can tell that it changed.
    pub material_handle: Option<u64>,
    pub color: [f32; 3],
    pub shadow_casting_mode: ShadowCastingMode,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderMesh {
    pub mesh: Mesh,
    pub attributes: MeshAttributes,
    /// The local-space bounds of the mesh, so the staging seam does not
    /// rebuild them for every frame.
    pub bounds: Option<Aabb>,
}

/// The geometry a render mesh holds: the positions, normals, indices and uvs
/// it draws.
#[derive(Clone, Debug)]
pub(crate) struct RenderMeshGeometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub struct SceneCamera {
    pub entity: Option<EntityId>,
    pub params: RenderCameraParams,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderLight {
    pub entity: Option<EntityId>,
    pub kind: GpuLightKind,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub inner_spot_angle_deg: f32,
    pub spot_angle_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderLight2D {
    pub entity: Option<EntityId>,
    pub kind: Light2DKind,
    pub color: [f32; 3],
    pub intensity: f32,
    pub position: [f32; 2],
    pub direction: [f32; 2],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub inner_angle_deg: f32,
    pub outer_angle_deg: f32,
    pub enabled: bool,
    pub position_override: bool,
    pub direction_override: bool,
}

impl RenderLight2D {
    pub fn new(entity: Option<EntityId>) -> Self {
        Self {
            entity,
            kind: Light2DKind::Point,
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            position: [0.0, 0.0],
            direction: [0.0, 1.0],
            inner_radius: 0.0,
            outer_radius: 1.0,
            inner_angle_deg: 180.0,
            outer_angle_deg: 180.0,
            enabled: true,
            position_override: false,
            direction_override: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RenderSprite {
    pub entity: EntityId,
    pub texture: Option<Arc<Image>>,
    pub color: [f32; 4],
    pub sorting_layer: i32,
    pub sorting_order: i32,
    pub size: [f32; 2],
    pub flip_x: bool,
    pub flip_y: bool,
    pub enabled: bool,
    pub draw_mode: SpriteDrawMode,
    pub border: [f32; 4],
    pub local_offset: [f32; 2],
    pub world_size: Option<[f32; 2]>,
    pub(crate) slices: RefCell<Option<SpriteSlices>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RenderSortingGroup {
    pub(crate) sorting_layer: i32,
    pub(crate) sorting_order: i32,
    pub(crate) enabled: bool,
}

/// The sorting a sprite draws with.
struct EffectiveSorting {
    /// The layer the sprite draws in.
    layer: i32,
    /// The order the sprite draws at inside the layer.
    order: i32,
    /// The nearest enabled sorting group the sprite draws under.
    group: Option<EntityId>,
}

/// The place a sprite takes in the draw order.
#[derive(Clone, Copy, Debug)]
struct SpritePlacement {
    /// The identity of the nearest ancestor sorting group. Zero means the
    /// sprite draws outside every group.
    group: u64,
    /// The place of the sprite among the children of its group.
    child: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct SpriteSlices {
    source: Arc<Image>,
    mode: SpriteDrawMode,
    parts: Vec<Arc<Image>>,
}

#[derive(Clone, Copy, Debug)]
struct CameraBasis {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    view: Mat4,
}

/// The post-processing volumes of the loaded scene: the components the
/// scene authors, the typed overrides of the profiles they reference and the
/// diagnostics the import raised.
#[derive(Clone, Debug, Default)]
pub struct ScenePostVolumes {
    components: Vec<CookedVolume>,
    profiles: HashMap<String, VolumeProfileOverrides>,
    diagnostics: Vec<PostVolumeDiagnostic>,
}

/// One post-processing volume of the loaded scene: the contribution it makes
/// to a camera's blend and the kind of the component that authored it.
#[derive(Clone, Debug)]
pub struct ScenePostVolume {
    /// The contribution the volume makes.
    pub contribution: VolumeContribution,
    /// The kind of the authored component: `volume`, `post-process-volume`
    /// or `post-process-layer`.
    pub kind: String,
}

#[derive(Debug)]
pub struct RenderWorld {
    meshes: HashMap<u64, RenderMesh>,
    materials: HashMap<u64, RenderMaterial>,
    material_revisions: HashMap<u64, u64>,
    plain_material: RenderMaterial,
    cameras: HashMap<u64, RenderCamera>,
    frame: Option<RenderFrame>,
    renderers: HashMap<u64, RenderRenderer>,
    lights: HashMap<u64, RenderLight>,
    lights_2d: HashMap<u64, RenderLight2D>,
    pub(crate) tilemaps: HashMap<u64, RenderTilemap>,
    pub(crate) skinned_meshes: HashMap<u64, crate::runtime_skinning::SkinnedMeshInstance>,
    ambient: [f32; 3],
    environment: Option<SceneEnvironment>,
    /// The cubemap the scene's skybox material resolved to, bound for the
    /// sky pass.
    skybox_cubemap: Option<Arc<SkyboxCubemap>>,
    /// The assets of the project the scene belongs to, so the skybox
    /// material can be resolved to the file that holds it.
    skybox_asset_paths: HashMap<String, PathBuf>,
    pub(crate) sprites: Vec<RenderSprite>,
    sorting_groups: HashMap<EntityId, RenderSortingGroup>,
    pub(crate) sprite_asset_paths: HashMap<String, PathBuf>,
    sprite_texture_cache: HashMap<PathBuf, Arc<Image>>,
    camera_defaults: HashMap<EntityId, RenderCameraParams>,
    light_defaults: HashMap<EntityId, RenderLight>,
    /// The post-processing volumes of the loaded scene.
    post_volumes: ScenePostVolumes,
    /// The revision of the scene's post-processing volume set, bumped
    /// whenever the set changes.
    post_volume_revision: u64,
    effect_mesh: Mesh,
    next_handle: u64,
    renderer_set_generation: u64,
    material_generation: u64,
    sprite_generation: u64,
    light_generation: u64,
    camera_generation: u64,
    sprite_rebuilds: AtomicU64,
    transform_queries: AtomicU64,
}

impl Default for RenderWorld {
    fn default() -> Self {
        Self {
            meshes: HashMap::new(),
            materials: HashMap::new(),
            material_revisions: HashMap::new(),
            plain_material: RenderMaterial::plain(),
            cameras: HashMap::new(),
            frame: None,
            renderers: HashMap::new(),
            lights: HashMap::new(),
            lights_2d: HashMap::new(),
            tilemaps: HashMap::new(),
            skinned_meshes: HashMap::new(),
            ambient: [0.0; 3],
            environment: None,
            skybox_cubemap: None,
            skybox_asset_paths: HashMap::new(),
            sprites: Vec::new(),
            sorting_groups: HashMap::new(),
            sprite_asset_paths: HashMap::new(),
            sprite_texture_cache: HashMap::new(),
            camera_defaults: HashMap::new(),
            light_defaults: HashMap::new(),
            post_volumes: ScenePostVolumes::default(),
            post_volume_revision: 0,
            effect_mesh: cube(1.0),
            next_handle: 0,
            renderer_set_generation: 0,
            material_generation: 0,
            sprite_generation: 0,
            light_generation: 0,
            camera_generation: 0,
            sprite_rebuilds: AtomicU64::new(0),
            transform_queries: AtomicU64::new(0),
        }
    }
}

impl RenderWorld {
    pub(crate) fn allocate(&mut self) -> u64 {
        self.next_handle = self.next_handle.saturating_add(1);
        self.next_handle
    }

    fn bump_renderer_set_generation(&mut self) {
        self.renderer_set_generation = self.renderer_set_generation.wrapping_add(1);
    }

    fn bump_sprite_generation(&mut self) {
        self.sprite_generation = self.sprite_generation.wrapping_add(1);
    }

    fn bump_light_generation(&mut self) {
        self.light_generation = self.light_generation.wrapping_add(1);
    }

    /// Records that a camera changed, so a reader that kept the camera can
    /// tell that it went stale.
    fn bump_camera_generation(&mut self) {
        self.camera_generation = self.camera_generation.wrapping_add(1);
    }

    /// Records that a material changed, so a reader that kept it can tell
    /// that it went stale.
    fn bump_material_revision(&mut self, handle: u64) {
        let revision = self.material_revisions.entry(handle).or_insert(0);
        *revision = revision.wrapping_add(1);
        self.material_generation = self.material_generation.wrapping_add(1);
    }
}

/// The name the report spells an authored volume component kind with.
fn post_volume_kind(kind: VolumeComponentKind) -> &'static str {
    match kind {
        VolumeComponentKind::Volume => POST_VOLUME_KIND_VOLUME,
        VolumeComponentKind::PostProcessVolume => POST_VOLUME_KIND_POST_PROCESS_VOLUME,
        VolumeComponentKind::PostProcessLayer => POST_VOLUME_KIND_POST_PROCESS_LAYER,
    }
}

// The colour adjustments the runtime hands the blend are in the renderer's
// units, because the blend starts from the renderer's own neutral settings.
// The authored values arrive in Unity's units, so they are converted here.
//
// Provenance: Unity's public Color Adjustments documentation - the
// contrast slider runs -100..100 with 0 neutral, the post exposure is in
// stops (-8..8, 0 neutral), the colour temperature is in Kelvin with 6500
// neutral, the colour tint is a -100..100 slider with 0 neutral, and lift is
// an additive shadows offset with 0 neutral. Gamma, gain and the colour
// filter carry the same unit in both systems and pass through unchanged.

/// Unity's contrast slider (-100..100, 0 neutral) becomes the renderer's
/// contrast multiplier around mid grey (1.0 neutral).
fn renderer_contrast(authored: f32) -> f32 {
    1.0 + authored / 100.0
}

/// Unity's post exposure in stops (-8..8, 0 neutral) becomes the renderer's
/// exposure multiplier (1.0 neutral).
fn renderer_post_exposure(authored: f32) -> f32 {
    2.0f32.powf(authored)
}

/// Unity's colour temperature in Kelvin (6500 neutral) becomes the
/// renderer's white balance temperature (0.0 neutral).
fn renderer_white_balance_temperature(authored: f32) -> f32 {
    (authored - 6500.0) / 5000.0
}

/// Unity's colour tint slider (-100..100, 0 neutral) becomes the renderer's
/// white balance tint (0.0 neutral).
fn renderer_white_balance_tint(authored: f32) -> f32 {
    authored / 100.0
}

/// Unity's additive lift offset per channel (0 neutral) becomes the
/// renderer's multiplicative lift factor (1.0 neutral).
fn renderer_lift(authored: [f32; 3]) -> [f32; 3] {
    [1.0 + authored[0], 1.0 + authored[1], 1.0 + authored[2]]
}

/// The typed overrides of a volume profile. An override whose schema the
/// importer does not know never reaches the blend: the import reports it.
fn profile_overrides(profile: &CookedVolumeProfile) -> VolumeProfileOverrides {
    let mut overrides = VolumeProfileOverrides::default();
    for override_ in &profile.overrides {
        match override_ {
            VolumeOverride::Tonemapping { mode } => {
                overrides.tonemapping_mode = Some(*mode);
            }
            VolumeOverride::Bloom {
                intensity,
                threshold,
            } => {
                overrides.bloom_intensity = Some(*intensity);
                overrides.bloom_threshold = Some(*threshold);
            }
            VolumeOverride::ColorAdjustments {
                post_exposure,
                contrast,
                color_filter,
                color_temperature,
                color_tint,
                lift,
                gamma,
                gain,
            } => {
                overrides.post_exposure = Some(renderer_post_exposure(*post_exposure));
                overrides.contrast = Some(renderer_contrast(*contrast));
                overrides.color_filter = Some([color_filter[0], color_filter[1], color_filter[2]]);
                overrides.white_balance_temperature =
                    Some(renderer_white_balance_temperature(*color_temperature));
                overrides.white_balance_tint = Some(renderer_white_balance_tint(*color_tint));
                overrides.lift = Some(renderer_lift(*lift));
                overrides.gamma = Some(*gamma);
                overrides.gain = Some(*gain);
            }
            VolumeOverride::Vignette {
                intensity,
                smoothness,
            } => {
                overrides.vignette_intensity = Some(*intensity);
                overrides.vignette_smoothness = Some(*smoothness);
            }
            VolumeOverride::Unknown { .. } => {}
        }
    }
    overrides
}

// Convention: the toward-light vector points from the scene towards the light
// source; it is the vector the shading uses and the vector the sky's sun sits on.
fn toward_light_direction(rotation: [f32; 4], travel: [f32; 3]) -> [f32; 3] {
    let rotated = rotate_vector(rotation, travel);
    [-rotated[0], -rotated[1], -rotated[2]]
}

pub(crate) fn projection_for(params: &RenderCameraParams, aspect: f32) -> Camera {
    let near = params.near_clip_plane.max(0.001);
    let far = params.far_clip_plane.max(near + 0.001);
    let mut camera = if params.orthographic {
        Camera::orthographic(params.orthographic_size.max(0.001), aspect, near, far)
    } else {
        Camera::perspective(params.field_of_view.max(1.0), aspect, near, far)
    };
    camera.depth = params.depth;
    camera.viewport_rect = params.viewport_rect;
    camera.clear_flags = match params.clear_flags {
        unitas_asset::scene::CameraClearFlags::Skybox => {
            unitas_render::camera::CameraClearFlags::Skybox
        }
        unitas_asset::scene::CameraClearFlags::SolidColor => {
            unitas_render::camera::CameraClearFlags::SolidColor
        }
        unitas_asset::scene::CameraClearFlags::Depth => {
            unitas_render::camera::CameraClearFlags::DepthOnly
        }
        unitas_asset::scene::CameraClearFlags::None
        | unitas_asset::scene::CameraClearFlags::Nothing => {
            unitas_render::camera::CameraClearFlags::DontClear
        }
    };
    camera.culling_mask = params.culling_mask;
    camera
}

impl Runtime {
    pub(super) fn render_viewport(&self) -> Option<(u32, u32)> {
        self.render
            .cameras
            .values()
            .find_map(|camera| camera.frame_size)
    }

    pub(crate) fn renderer_set_generation(&self) -> u64 {
        self.render.renderer_set_generation
    }

    /// The generation that changes when the sprite set changes.
    pub(crate) fn sprite_generation(&self) -> u64 {
        self.render.sprite_generation
    }

    /// The generation that changes when the light set changes.
    pub(crate) fn light_generation(&self) -> u64 {
        self.render.light_generation
    }

    /// The generation that changes when any material changes.
    pub fn material_generation(&self) -> u64 {
        self.render.material_generation
    }

    /// The generation that changes when a camera changes.
    pub(crate) fn camera_generation(&self) -> u64 {
        self.render.camera_generation
    }

    /// The revision of a material. The revision changes whenever the
    /// material changes, so a reader that kept the material can tell that
    /// it went stale.
    pub fn material_revision(&self, handle: u64) -> u64 {
        self.render
            .material_revisions
            .get(&handle)
            .copied()
            .unwrap_or(0)
    }

    pub fn render_material(&self, handle: u64) -> Option<&RenderMaterial> {
        self.render.materials.get(&handle)
    }

    /// The version of the entity's world transform. The version changes
    /// whenever the transform is invalidated, so a reader that kept the
    /// transform can tell that it went stale.
    pub(crate) fn world_transform_version(&self, entity: EntityId) -> u64 {
        for scene in &self.scenes {
            if let Some(version) = scene.graph.world_version(entity) {
                return version;
            }
        }
        0
    }

    /// Reads the world transform of an entity for the presentation and counts
    /// the read, so a caller can measure the cost of a frame.
    pub(crate) fn presentation_transform(&self, entity: EntityId) -> Option<Transform> {
        self.render
            .transform_queries
            .fetch_add(1, Ordering::Relaxed);
        self.entity_transform(entity)
    }

    /// The presentation work the runtime did.
    pub fn presentation_stats(&self) -> PresentationStats {
        PresentationStats {
            sprite_rebuilds: self.render.sprite_rebuilds.load(Ordering::Relaxed),
            transform_queries: self.render.transform_queries.load(Ordering::Relaxed),
        }
    }

    /// Stages the scene changes since the last staging for the presenter, so
    /// the presenter's read-only frame path can consume them without a mutable
    /// borrow. Called on the tick path the runtime already owns; re-registers
    /// the presenter's cursors whenever the scene set changed, and resets the
    /// buffer once per staging so one frame never reads stale records.
    pub(crate) fn stage_presentation_changes(&mut self) {
        self.update_skinned_meshes();
        let epoch = self
            .scenes
            .iter()
            .fold(0x9e3779b97f4a7c15_u64, |hash, scene| {
                (hash ^ scene.entity_base)
                    .rotate_left(7)
                    .wrapping_add(scene.graph.len() as u64)
            });
        let mut readers = self.presentation_readers.borrow_mut();
        if readers.0 != epoch || readers.1.len() != self.scenes.len() {
            readers.0 = epoch;
            readers.1 = self
                .scenes
                .iter_mut()
                .map(|scene| scene.graph.register_change_reader_from_journal_start())
                .collect();
        }
        let mut staged = Vec::new();
        for (scene, reader) in self.scenes.iter_mut().zip(readers.1.iter()) {
            staged.extend(scene.graph.read_changes(*reader));
        }
        drop(readers);
        *self.presentation_changes.borrow_mut() = staged;
    }

    /// The staged scene changes, drained once per frame by the presenter; an
    /// empty vec when nothing changed or nothing was staged this frame.
    pub(crate) fn take_presentation_changes(&self) -> Vec<SceneChange> {
        std::mem::take(&mut *self.presentation_changes.borrow_mut())
    }

    pub(crate) fn create_render_mesh(
        &mut self,
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
        indices: Vec<u32>,
    ) -> u64 {
        self.create_render_mesh_with_uvs(positions, normals, indices, Vec::new())
    }

    pub(crate) fn create_render_mesh_with_uvs(
        &mut self,
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
        indices: Vec<u32>,
        uvs: Vec<[f32; 2]>,
    ) -> u64 {
        let handle = self.render.allocate();
        let mesh = Mesh {
            positions,
            normals,
            indices,
        };
        let attributes = MeshAttributes::compute(&mesh, uvs);
        let bounds = Aabb::from_positions(&mesh.positions);
        self.render.meshes.insert(
            handle,
            RenderMesh {
                mesh,
                attributes,
                bounds,
            },
        );
        self.render.bump_renderer_set_generation();
        handle
    }

    pub(crate) fn update_render_mesh_positions_normals(
        &mut self,
        handle: u64,
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
    ) -> bool {
        let Some(slot) = self.render.meshes.get_mut(&handle) else {
            return false;
        };
        slot.mesh.positions = positions;
        slot.mesh.normals = normals;
        slot.bounds = Aabb::from_positions(&slot.mesh.positions);
        self.render.bump_renderer_set_generation();
        true
    }

    /// Copies the geometry of the mesh at `from` into the mesh at `to` and
    /// returns it, so a caller that adopts a mesh as its own draws the
    /// geometry it adopted while the mesh it adopted stays untouched.
    pub(crate) fn copy_render_mesh_geometry(
        &mut self,
        from: u64,
        to: u64,
    ) -> Option<RenderMeshGeometry> {
        let source = self.render.meshes.get(&from)?;
        let geometry = RenderMeshGeometry {
            positions: source
                .mesh
                .positions
                .iter()
                .map(|position| [position.x, position.y, position.z])
                .collect(),
            normals: source
                .mesh
                .normals
                .iter()
                .map(|normal| [normal.x, normal.y, normal.z])
                .collect(),
            indices: source.mesh.indices.clone(),
            uvs: source.attributes.uvs.clone(),
        };
        let target = self.render.meshes.get_mut(&to)?;
        target.mesh.positions = geometry
            .positions
            .iter()
            .map(|position| Vec3::new(position[0], position[1], position[2]))
            .collect();
        target.mesh.normals = geometry
            .normals
            .iter()
            .map(|normal| Vec3::new(normal[0], normal[1], normal[2]))
            .collect();
        target.mesh.indices = geometry.indices.clone();
        // The attributes carry the uvs and the tangents the renderer uploads,
        // so they follow the geometry that was copied.
        target.attributes = MeshAttributes::compute(&target.mesh, geometry.uvs.clone());
        target.bounds = Aabb::from_positions(&target.mesh.positions);
        self.render.bump_renderer_set_generation();
        Some(geometry)
    }

    pub(crate) fn destroy_render_mesh(&mut self, handle: u64) -> bool {
        let removed = self.render.meshes.remove(&handle).is_some();
        if removed {
            self.render.bump_renderer_set_generation();
        }
        removed
    }

    pub(crate) fn render_mesh_collision_geometry(
        &self,
        handle: u64,
    ) -> Option<(Vec<[f64; 3]>, Vec<u32>)> {
        let slot = self.render.meshes.get(&handle)?;
        let vertices = slot
            .mesh
            .positions
            .iter()
            .map(|position| {
                [
                    f64::from(position.x),
                    f64::from(position.y),
                    f64::from(position.z),
                ]
            })
            .collect();
        Some((vertices, slot.mesh.indices.clone()))
    }

    pub(crate) fn create_render_material(&mut self) -> u64 {
        let handle = self.render.allocate();
        self.render
            .materials
            .insert(handle, RenderMaterial::plain());
        handle
    }

    pub(crate) fn set_render_material(&mut self, handle: u64, material: RenderMaterial) -> bool {
        let Some(slot) = self.render.materials.get_mut(&handle) else {
            return false;
        };
        if *slot == material {
            return true;
        }
        *slot = material;
        self.render.bump_material_revision(handle);
        true
    }

    pub(crate) fn set_render_material_color(&mut self, handle: u64, color: [f32; 4]) -> bool {
        let Some(material) = self.render.materials.get_mut(&handle) else {
            return false;
        };
        if material.color == color {
            return true;
        }
        material.color = color;
        self.render.bump_material_revision(handle);
        true
    }

    pub(crate) fn create_render_camera(&mut self, entity: Option<EntityId>) -> u64 {
        let handle = self.render.allocate();
        let params = entity
            .and_then(|entity| self.render.camera_defaults.get(&entity).copied())
            .unwrap_or_default();
        self.render.cameras.insert(
            handle,
            RenderCamera {
                entity,
                params,
                frame_size: None,
            },
        );
        self.render.bump_camera_generation();
        handle
    }

    pub(crate) fn update_render_camera(&mut self, handle: u64, params: RenderCameraParams) -> bool {
        match self.render.cameras.get_mut(&handle) {
            Some(camera) => {
                camera.params = params;
                self.render.bump_camera_generation();
                true
            }
            None => false,
        }
    }

    pub(crate) fn create_render_renderer(
        &mut self,
        entity: Option<EntityId>,
        mesh: Option<u64>,
        material: Option<u64>,
    ) -> u64 {
        let handle = self.render.allocate();
        self.render.renderers.insert(
            handle,
            RenderRenderer {
                entity,
                mesh,
                material,
                enabled: true,
                shadow_casting_mode: ShadowCastingMode::On,
                property_block_color: None,
            },
        );
        self.render.bump_renderer_set_generation();
        handle
    }

    /// Removes the renderer record, so a replaced renderer leaves no dead
    /// record behind in the render store.
    pub(crate) fn destroy_render_renderer(&mut self, handle: u64) -> bool {
        let removed = self.render.renderers.remove(&handle).is_some();
        if removed {
            self.render.bump_renderer_set_generation();
        }
        removed
    }

    /// Whether the renderer record still draws: it exists, it is enabled and
    /// the mesh it draws is present.
    pub(crate) fn render_renderer_is_live(&self, handle: u64) -> bool {
        let Some(renderer) = self.render.renderers.get(&handle) else {
            return false;
        };
        if !renderer.enabled {
            return false;
        }
        renderer
            .mesh
            .is_some_and(|mesh| self.render.meshes.contains_key(&mesh))
    }

    /// The mesh a renderer draws, so a caller can tell a renderer that draws
    /// no mesh from one that draws a mesh the render store holds.
    pub(crate) fn render_renderer_mesh(&self, handle: u64) -> Option<u64> {
        self.render
            .renderers
            .get(&handle)
            .and_then(|renderer| renderer.mesh)
    }

    /// The renderer records the render store holds, live and dead alike.
    pub fn renderer_record_count(&self) -> usize {
        self.render.renderers.len()
    }

    pub(crate) fn set_render_renderer_enabled(&mut self, handle: u64, enabled: bool) -> bool {
        match self.render.renderers.get_mut(&handle) {
            Some(renderer) => {
                renderer.enabled = enabled;
                self.render.bump_renderer_set_generation();
                true
            }
            None => false,
        }
    }

    pub(crate) fn set_render_renderer_shadow_casting_mode(
        &mut self,
        handle: u64,
        mode: ShadowCastingMode,
    ) -> bool {
        match self.render.renderers.get_mut(&handle) {
            Some(renderer) => {
                renderer.shadow_casting_mode = mode;
                self.render.bump_renderer_set_generation();
                true
            }
            None => false,
        }
    }

    pub(crate) fn render_renderer_shadow_casting_mode(
        &self,
        handle: u64,
    ) -> Option<ShadowCastingMode> {
        self.render
            .renderers
            .get(&handle)
            .map(|renderer| renderer.shadow_casting_mode)
    }

    pub(crate) fn active_quality_level(&self) -> Option<&QualityLevel> {
        self.quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
    }

    fn active_quality_level_mut(&mut self) -> Option<&mut QualityLevel> {
        let index = quality_level_index_for_runtime(self)?;
        self.quality_settings.levels.get_mut(index)
    }

    pub(crate) fn set_quality_shadow_cascades(&mut self, cascades: u32) -> bool {
        let Some(level) = self.active_quality_level_mut() else {
            return false;
        };
        level.shadow_cascades = cascades;
        self.bump_quality_shadow_generation();
        self.refresh_shadow_settings();
        true
    }

    pub(crate) fn quality_shadow_cascades(&self) -> u32 {
        self.active_quality_level()
            .map_or(0, |level| level.shadow_cascades)
    }

    pub(crate) fn set_quality_shadow_distance(&mut self, distance: f64) -> bool {
        let Some(level) = self.active_quality_level_mut() else {
            return false;
        };
        level.shadow_distance = distance;
        self.bump_quality_shadow_generation();
        self.refresh_shadow_settings();
        true
    }

    pub(crate) fn quality_shadow_distance(&self) -> f64 {
        self.active_quality_level()
            .map_or(0.0, |level| level.shadow_distance)
    }

    pub(crate) fn set_quality_shadow_cascade2_split(&mut self, split: f64) -> bool {
        let Some(level) = self.active_quality_level_mut() else {
            return false;
        };
        level.shadow_cascade2_split = split;
        self.bump_quality_shadow_generation();
        self.refresh_shadow_settings();
        true
    }

    pub(crate) fn quality_shadow_cascade2_split(&self) -> f64 {
        self.active_quality_level()
            .map_or(0.0, |level| level.shadow_cascade2_split)
    }

    pub(crate) fn set_quality_shadow_cascade4_split(&mut self, splits: [f64; 3]) -> bool {
        let Some(level) = self.active_quality_level_mut() else {
            return false;
        };
        level.shadow_cascade4_split = splits;
        self.bump_quality_shadow_generation();
        self.refresh_shadow_settings();
        true
    }

    pub(crate) fn quality_shadow_cascade4_split(&self) -> [f64; 3] {
        self.active_quality_level()
            .map_or([0.0; 3], |level| level.shadow_cascade4_split)
    }

    pub(crate) fn refresh_shadow_settings(&mut self) {
        let settings = crate::presenter::shadow_settings_for_runtime(self);
        if let Some(renderer) = &self.gpu_renderer {
            renderer.set_shadow_settings(settings);
        }
    }

    pub(crate) fn set_render_renderer_property_block_color(
        &mut self,
        handle: u64,
        color: Option<[f32; 4]>,
    ) -> bool {
        match self.render.renderers.get_mut(&handle) {
            Some(renderer) => {
                if renderer.property_block_color == color {
                    return true;
                }
                renderer.property_block_color = color;
                self.render.bump_renderer_set_generation();
                true
            }
            None => false,
        }
    }

    pub(crate) fn create_render_light(&mut self, entity: Option<EntityId>) -> u64 {
        let handle = self.render.allocate();
        let mut light = entity
            .and_then(|entity| self.render.light_defaults.get(&entity).copied())
            .unwrap_or(RenderLight {
                entity,
                kind: GpuLightKind::Directional,
                position: [0.0, 0.0, 0.0],
                direction: [0.0, 1.0, 0.0],
                color: [1.0, 1.0, 1.0],
                intensity: 1.0,
                range: 10.0,
                inner_spot_angle_deg: 21.80208,
                spot_angle_deg: 30.0,
            });
        light.entity = entity;
        self.render.lights.insert(handle, light);
        self.render.bump_light_generation();
        handle
    }

    pub(crate) fn update_render_light(
        &mut self,
        handle: u64,
        direction: [f32; 3],
        color: [f32; 3],
        intensity: f32,
    ) -> bool {
        match self.render.lights.get_mut(&handle) {
            Some(light) => {
                light.direction = direction;
                light.color = color;
                light.intensity = intensity;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub(crate) fn update_render_light_full(&mut self, handle: u64, updated: RenderLight) -> bool {
        match self.render.lights.get_mut(&handle) {
            Some(light) => {
                let entity = light.entity;
                *light = updated;
                light.entity = entity;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn create_render_light_2d(&mut self, entity: Option<EntityId>) -> u64 {
        let handle = self.render.allocate();
        self.render
            .lights_2d
            .insert(handle, RenderLight2D::new(entity));
        self.render.bump_light_generation();
        handle
    }

    pub fn destroy_render_light_2d(&mut self, handle: u64) -> bool {
        let removed = self.render.lights_2d.remove(&handle).is_some();
        if removed {
            self.render.bump_light_generation();
        }
        removed
    }

    pub fn render_light_2d(&self, handle: u64) -> Option<RenderLight2D> {
        self.render.lights_2d.get(&handle).copied()
    }

    pub fn set_render_light_2d_kind(&mut self, handle: u64, kind: Light2DKind) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.kind = kind;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_color(&mut self, handle: u64, color: [f32; 3]) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.color = color;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_intensity(&mut self, handle: u64, intensity: f32) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.intensity = intensity;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_radii(&mut self, handle: u64, inner: f32, outer: f32) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.inner_radius = inner;
                light.outer_radius = outer;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_angles(
        &mut self,
        handle: u64,
        inner_deg: f32,
        outer_deg: f32,
    ) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.inner_angle_deg = inner_deg;
                light.outer_angle_deg = outer_deg;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_position(&mut self, handle: u64, position: [f32; 2]) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.position = position;
                light.position_override = true;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_direction(&mut self, handle: u64, direction: [f32; 2]) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.direction = direction;
                light.direction_override = true;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_render_light_2d_enabled(&mut self, handle: u64, enabled: bool) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                light.enabled = enabled;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn update_render_light_2d(&mut self, handle: u64, updated: RenderLight2D) -> bool {
        match self.render.lights_2d.get_mut(&handle) {
            Some(light) => {
                let entity = light.entity;
                *light = updated;
                light.entity = entity;
                self.render.bump_light_generation();
                true
            }
            None => false,
        }
    }

    pub fn set_ambient_light(&mut self, ambient: [f32; 3]) {
        self.render.ambient = [
            ambient[0].max(0.0),
            ambient[1].max(0.0),
            ambient[2].max(0.0),
        ];
    }

    pub fn ambient(&self) -> [f32; 3] {
        self.render.ambient
    }

    /// The scene's authored environment mapped onto the renderer's ambient,
    /// fog, and skybox settings. A scene without one keeps every setting
    /// disabled, so its pixels do not move.
    pub fn environment_settings(&self) -> EnvironmentSettings {
        let Some(environment) = self.render.environment.as_ref() else {
            return EnvironmentSettings::default();
        };
        // Trilight and skybox ambient blend the three colours by the surface
        // normal; flat and custom ambient light every surface with one
        // colour, which the flat ambient seam carries instead.
        let ambient = AmbientSettings {
            enabled: matches!(
                environment.ambient_mode,
                AmbientMode::Trilight | AmbientMode::Skybox
            ),
            sky_color: color4(environment.ambient_sky_color),
            equator_color: color4(environment.ambient_equator_color),
            ground_color: color4(environment.ambient_ground_color),
        };
        let fog = FogSettings {
            enabled: environment.fog_enabled,
            kind: match environment.fog_kind {
                SceneFogKind::Linear => FogKind::Linear,
                SceneFogKind::Exp => FogKind::Exp,
                SceneFogKind::Exp2 => FogKind::Exp2,
            },
            color: color4(environment.fog_color),
            density: environment.fog_density,
            start: environment.fog_start,
            end: environment.fog_end,
        };
        // The sun disc sits on the same toward-light vector the shading uses.
        let (sun_direction, sun_color, sun_disc_intensity) = match self.primary_directional_handle()
        {
            Some((_, light)) => (
                normalize_vector(light.direction, [0.0, 1.0, 0.0]),
                light.color,
                light.intensity.max(0.0),
            ),
            None => ([0.0, 1.0, 0.0], [1.0, 1.0, 1.0], 0.0),
        };
        let skybox = SkyboxSettings {
            // A scene that names a cubemap skybox material draws that
            // cubemap; a scene without one keeps the procedural sky.
            enabled: environment.skybox_material_guid.is_none()
                || self.render.skybox_cubemap.is_some(),
            zenith_color: color4(environment.ambient_sky_color),
            horizon_color: color4(environment.ambient_equator_color),
            sun_direction,
            sun_color: color4(sun_color),
            sun_disc_intensity,
            cubemap: self.render.skybox_cubemap.clone(),
        };
        EnvironmentSettings {
            ambient,
            fog,
            skybox,
        }
    }

    pub(super) fn populate_render_world(
        &mut self,
        binding: &RenderBinding,
        entity_base: u64,
        graph: &SceneGraph,
        scene_path: Option<&Path>,
        baked: Option<&BakedRenderInputs>,
    ) -> Vec<(EntityId, String)> {
        let mut diagnostics = Vec::new();
        self.populate_scene_cameras(&binding.cameras, entity_base);
        self.populate_scene_renderers(
            &binding.renderers,
            entity_base,
            &mut diagnostics,
            baked.map(|inputs| &inputs.meshes),
            baked.map(|inputs| &inputs.materials),
        );
        self.populate_scene_sprites(
            &binding.sprites,
            entity_base,
            &mut diagnostics,
            baked.map(|inputs| &inputs.sprites),
        );
        self.populate_scene_lights(&binding.lights, entity_base, graph, &mut diagnostics);
        self.apply_scene_environment(binding.environment.as_ref(), &mut diagnostics);
        if let Some(scene_path) = scene_path {
            diagnostics.extend(self.populate_scene_tilemaps(scene_path, entity_base));
        }
        diagnostics
    }

    /// Registers the post-processing volumes of a loaded scene: the
    /// components the scene authors, mapped onto the typed overrides of the
    /// profiles they reference. A component without a profile is reported
    /// and contributes nothing.
    pub(crate) fn register_scene_post_volumes(&mut self, cooked: &CookedScene, entity_base: u64) {
        let mut volumes = ScenePostVolumes::default();
        for component in &cooked.volumes {
            let mut component = component.clone();
            component.entity += entity_base;
            if component.kind != VolumeComponentKind::PostProcessLayer
                && component.profile_guid.is_none()
            {
                volumes.diagnostics.push(PostVolumeDiagnostic {
                    profile_guid: String::new(),
                    override_name: String::new(),
                    message: format!(
                        "post processing volume on entity {} references no profile",
                        component.entity
                    ),
                });
            }
            volumes.components.push(component);
        }
        for profile in &cooked.volume_profiles {
            volumes
                .profiles
                .insert(profile.guid.clone(), profile_overrides(profile));
            for diagnostic in &profile.diagnostics {
                volumes.diagnostics.push(PostVolumeDiagnostic {
                    profile_guid: diagnostic.profile_guid.clone(),
                    override_name: diagnostic.override_name.clone(),
                    message: diagnostic.message.clone(),
                });
            }
        }
        self.render.post_volumes = volumes;
        self.render.post_volume_revision = self.render.post_volume_revision.wrapping_add(1);
    }

    /// The post-processing volume components of the loaded scene.
    pub fn scene_post_volumes(&self) -> &[CookedVolume] {
        &self.render.post_volumes.components
    }

    /// The revision of the scene's post-processing volume set. The runtime
    /// bumps it whenever the set changes, so a camera only blends again
    /// when the volumes did.
    pub fn post_volume_revision(&self) -> u64 {
        self.render.post_volume_revision
    }

    /// The problems the scene's post-processing volumes raised.
    pub fn post_volume_diagnostics(&self) -> &[PostVolumeDiagnostic] {
        &self.render.post_volumes.diagnostics
    }

    /// The post-processing volumes of the loaded scene, as the contributions
    /// they make to a camera's blend. A volume the scene gives no profile
    /// contributes nothing.
    pub fn post_volume_contributions(&self) -> Vec<ScenePostVolume> {
        let mut volumes = Vec::new();
        for component in &self.render.post_volumes.components {
            if component.kind == VolumeComponentKind::PostProcessLayer {
                continue;
            }
            let Some(guid) = component.profile_guid.clone() else {
                continue;
            };
            let Some(overrides) = self.render.post_volumes.profiles.get(&guid) else {
                continue;
            };
            volumes.push(ScenePostVolume {
                contribution: VolumeContribution {
                    profile_guid: guid,
                    is_global: component.is_global,
                    weight: component.weight,
                    priority: component.priority,
                    blend_distance: component.blend_distance,
                    shape_center: self.post_volume_center(component.entity),
                    shape_half_extents: [0.0; 3],
                    overrides: overrides.clone(),
                },
                kind: post_volume_kind(component.kind).to_string(),
            });
        }
        volumes
    }

    /// The post-processing layer of a camera: the PPv2
    /// `PostProcessLayer` component on the camera's entity.
    pub fn camera_post_layer(&self, entity: Option<EntityId>) -> Option<CameraPostLayer> {
        let entity = entity?;
        let component = self
            .render
            .post_volumes
            .components
            .iter()
            .find(|component| {
                component.kind == VolumeComponentKind::PostProcessLayer
                    && component.entity == entity.as_u64()
            })?;
        let guid = component.profile_guid.clone()?;
        let overrides = self.render.post_volumes.profiles.get(&guid)?.clone();
        Some(CameraPostLayer {
            profile_guid: guid,
            weight: component.weight,
            overrides,
        })
    }

    /// The centre of a volume's shape: the position of the entity that owns
    /// the volume component.
    fn post_volume_center(&self, entity: u64) -> [f32; 3] {
        self.scene_graph()
            .and_then(|graph| graph.world_transform(EntityId::new(entity)))
            .map(|transform| transform.translation)
            .unwrap_or([0.0, 0.0, 0.0])
    }

    fn populate_scene_cameras(&mut self, cameras: &[CameraComponent], entity_base: u64) {
        for camera in cameras {
            let entity = EntityId::new(entity_base + camera.entity.as_u64());
            let params = RenderCameraParams {
                orthographic: camera.orthographic,
                orthographic_size: camera.orthographic_size,
                field_of_view: camera.field_of_view,
                near_clip_plane: camera.near_clip_plane,
                far_clip_plane: camera.far_clip_plane,
                background_color: camera.background_color,
                depth: camera.depth,
                viewport_rect: camera.viewport_rect,
                clear_flags: camera.clear_flags,
                culling_mask: camera.culling_mask,
            };
            self.render.camera_defaults.insert(entity, params);
            let handle = self.create_render_camera(Some(entity));
            self.update_render_camera(handle, params);
        }
    }

    fn populate_scene_renderers(
        &mut self,
        renderers: &[MeshRendererComponent],
        entity_base: u64,
        diagnostics: &mut Vec<(EntityId, String)>,
        baked_meshes: Option<&BTreeMap<u64, BakedRenderMesh>>,
        baked_materials: Option<&BTreeMap<u64, BakedRenderMaterial>>,
    ) {
        for renderer in renderers {
            let entity = EntityId::new(entity_base + renderer.entity.as_u64());
            let baked_material = baked_materials.and_then(|map| map.get(&renderer.entity.as_u64()));
            let material = self.create_render_material();
            self.set_render_material(
                material,
                render_material_with_baked(renderer, baked_material),
            );
            let baked_mesh = baked_meshes.and_then(|map| map.get(&renderer.entity.as_u64()));
            let mesh = self.import_scene_mesh(renderer, baked_mesh);
            let handle = self.create_render_renderer(Some(entity), mesh, Some(material));
            self.set_render_renderer_enabled(handle, renderer.enabled);
            if let Some(mode) = shadow_casting_mode_from_code(u32::from(renderer.cast_shadows)) {
                self.set_render_renderer_shadow_casting_mode(handle, mode);
            }
            if mesh.is_none() {
                if let Some(diagnostic) = &renderer.mesh_diagnostic {
                    diagnostics.push((entity, diagnostic.clone()));
                } else if let Some(guid) = &renderer.mesh_guid {
                    diagnostics.push((
                        entity,
                        format!(
                            "MeshRenderer on entity {} references mesh guid {} that could not be imported",
                            entity.as_u64(),
                            guid
                        ),
                    ));
                }
            }
            if let Some(diagnostic) = &renderer.material_diagnostic {
                diagnostics.push((entity, diagnostic.clone()));
            } else if renderer.material_path.is_none()
                && baked_material.is_none()
                && let Some(guid) = &renderer.material_guid
                && !is_builtin_material_reference(guid, None)
            {
                diagnostics.push((
                    entity,
                    format!(
                        "MeshRenderer on entity {} references material guid {} that could not be imported",
                        entity.as_u64(),
                        guid
                    ),
                ));
            }
        }
    }

    fn populate_scene_sprites(
        &mut self,
        sprites: &[SpriteRendererComponent],
        entity_base: u64,
        diagnostics: &mut Vec<(EntityId, String)>,
        baked_sprites: Option<&BTreeMap<u64, BakedSprite>>,
    ) {
        for sprite in sprites {
            let entity = EntityId::new(entity_base + sprite.entity.as_u64());
            if let (Some(guid), Some(path)) = (&sprite.sprite_guid, &sprite.sprite_path) {
                self.register_sprite_asset_root(path);
                self.render
                    .sprite_asset_paths
                    .insert(guid.to_ascii_lowercase(), path.clone());
                self.animation.register_sprite_asset(guid, path);
            }
            let baked = baked_sprites.and_then(|map| map.get(&sprite.entity.as_u64()));
            let texture = baked
                .map(|baked| Arc::clone(&baked.texture))
                .or_else(|| self.load_cached_sprite_texture(sprite.sprite_path.as_deref()));
            if let (Some(path), Some(tex)) = (&sprite.sprite_path, &texture) {
                self.render
                    .sprite_texture_cache
                    .insert(path.clone(), Arc::clone(tex));
                if let Some(guid) = &sprite.sprite_guid {
                    self.animation
                        .register_sprite_texture(guid, path, Arc::clone(tex));
                }
            }
            if texture.is_none() {
                diagnostics.push((
                    entity,
                    format!(
                        "SpriteRenderer on entity {} references sprite guid {} that could not be imported",
                        entity.as_u64(),
                        sprite.sprite_guid.as_deref().unwrap_or("none")
                    ),
                ));
            }
            let size = texture.as_ref().map_or([0.0, 0.0], |image| {
                [
                    image.width as f32 / SPRITE_PIXELS_PER_UNIT,
                    image.height as f32 / SPRITE_PIXELS_PER_UNIT,
                ]
            });
            let border = baked.map_or_else(
                || sprite_border_from_meta(sprite.sprite_path.as_deref()),
                |baked| baked.border,
            );
            self.render.sprites.push(RenderSprite {
                entity,
                texture,
                color: sprite.color,
                sorting_layer: sprite.sorting_layer,
                sorting_order: sprite.sorting_order,
                size,
                flip_x: sprite.flip_x,
                flip_y: sprite.flip_y,
                enabled: sprite.enabled,
                draw_mode: sprite.draw_mode,
                border,
                local_offset: [0.0, 0.0],
                world_size: None,
                slices: RefCell::new(None),
            });
        }
        self.render.bump_sprite_generation();
    }

    fn populate_scene_lights(
        &mut self,
        lights: &[LightComponent],
        entity_base: u64,
        graph: &SceneGraph,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        for light in lights {
            let entity = EntityId::new(entity_base + light.entity.as_u64());
            let kind = match light.kind {
                SceneLightKind::Directional => GpuLightKind::Directional,
                SceneLightKind::Point => GpuLightKind::Point,
                SceneLightKind::Spot => GpuLightKind::Spot,
                SceneLightKind::Unsupported => {
                    if let Some(diagnostic) = &light.unsupported_diagnostic {
                        diagnostics.push((entity, diagnostic.clone()));
                    }
                    continue;
                }
            };
            let (position, rotation) = graph
                .world_transform(entity)
                .map(|transform| (transform.translation, transform.rotation))
                .unwrap_or(([0.0, 0.0, 0.0], IDENTITY_ROTATION));
            let travel = match kind {
                GpuLightKind::Directional => light.direction,
                GpuLightKind::Point | GpuLightKind::Spot => [0.0, 0.0, 1.0],
            };
            let direction = toward_light_direction(rotation, travel);
            let render_light = RenderLight {
                entity: Some(entity),
                kind,
                position,
                direction,
                color: light.color,
                intensity: light.intensity,
                range: light.range,
                inner_spot_angle_deg: light.inner_spot_angle_deg,
                spot_angle_deg: light.spot_angle_deg,
            };
            self.render.light_defaults.insert(entity, render_light);
            let handle = self.create_render_light(Some(entity));
            self.update_render_light_full(handle, render_light);
        }
    }

    /// Stores the scene's authored environment. A flat or custom ambient
    /// lights every surface with one colour, which the flat ambient seam
    /// carries; the tri-light ambient replaces it otherwise.
    fn apply_scene_environment(
        &mut self,
        environment: Option<&SceneEnvironment>,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        self.render.environment = environment.cloned();
        self.render.skybox_cubemap = None;
        let Some(environment) = environment else {
            return;
        };
        if matches!(
            environment.ambient_mode,
            AmbientMode::Flat | AmbientMode::Custom
        ) {
            self.set_ambient_light(environment.ambient_sky_color);
        }
        if let Some(guid) = environment.skybox_material_guid.as_deref() {
            match self.resolve_skybox_material(guid, environment) {
                Ok(cubemap) => {
                    self.render.skybox_cubemap = Some(Arc::new(cubemap));
                }
                Err(message) => diagnostics.push((EntityId::new(0), message)),
            }
        }
    }

    /// Resolves the skybox material the scene names into the six-face
    /// cubemap the sky samples. A material that is missing or malformed
    /// keeps the clear colour and says why.
    fn resolve_skybox_material(
        &mut self,
        guid: &str,
        environment: &SceneEnvironment,
    ) -> Result<SkyboxCubemap, String> {
        let unrenderable = format!(
            "the scene names the skybox material {guid} that unitas cannot render; the background keeps the clear colour"
        );
        let Some(material_path) = self.skybox_asset_path(guid) else {
            return Err(unrenderable);
        };
        let (sun_direction, sun_color, sun_intensity) = match self.primary_directional_handle() {
            Some((_, light)) => (
                normalize_vector(light.direction, [0.0, 1.0, 0.0]),
                color4(light.color),
                light.intensity.max(0.0),
            ),
            None => ([0.0, 1.0, 0.0], [1.0, 1.0, 1.0, 1.0], 0.0),
        };
        let sky = SkyParameters {
            zenith_color: color4(environment.ambient_sky_color),
            horizon_color: color4(environment.ambient_equator_color),
            sun_direction,
            sun_color,
            sun_intensity,
        };
        let mut lookup = |texture_guid: &str| self.skybox_asset_path(texture_guid);
        resolve_cubemap(&material_path, &mut lookup, &sky)
            .map_err(|error| format!("{unrenderable}: {error}"))
    }

    /// The file the given asset guid names, in the project the scene
    /// belongs to.
    fn skybox_asset_path(&mut self, guid: &str) -> Option<PathBuf> {
        let lower = guid.trim().to_ascii_lowercase();
        if let Some(path) = self.render.sprite_asset_paths.get(&lower) {
            return Some(path.clone());
        }
        if self.render.skybox_asset_paths.is_empty() {
            self.render.skybox_asset_paths = self.build_skybox_asset_paths();
        }
        self.render.skybox_asset_paths.get(&lower).cloned()
    }

    /// Indexes the assets of the project the scene belongs to.
    fn build_skybox_asset_paths(&self) -> HashMap<String, PathBuf> {
        let mut paths = HashMap::new();
        for root in self.project_asset_roots() {
            let Ok(index) = GuidIndex::build(&root) else {
                continue;
            };
            for (guid, path) in index.iter() {
                paths
                    .entry(guid.to_ascii_lowercase())
                    .or_insert_with(|| path.to_path_buf());
            }
        }
        paths
    }

    /// The asset roots of the project the loaded scene belongs to.
    fn project_asset_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        // The first cooked root is the directory the scene lives in.
        let Some(scene_dir) = self.cooked_audio_roots.first() else {
            return roots;
        };
        for ancestor in scene_dir.ancestors() {
            if ancestor.file_name().and_then(|name| name.to_str()) == Some("Assets") {
                roots.push(ancestor.to_path_buf());
                break;
            }
            if ancestor.join("ProjectSettings").is_dir() {
                let assets = ancestor.join("Assets");
                roots.push(if assets.is_dir() {
                    assets
                } else {
                    ancestor.to_path_buf()
                });
                break;
            }
        }
        roots
    }

    fn import_scene_mesh(
        &mut self,
        renderer: &MeshRendererComponent,
        baked: Option<&BakedRenderMesh>,
    ) -> Option<u64> {
        if let (Some(file_id), Some(guid)) = (renderer.mesh_file_id, renderer.mesh_guid.as_deref())
            && let Some(primitive) =
                unitas_asset::primitive::builtin_primitive_by_identity(file_id, guid)
        {
            let mut data = unitas_asset::primitive::primitive_mesh(primitive);
            if primitive == unitas_asset::primitive::BuiltinPrimitive::Sphere {
                for position in &mut data.positions {
                    *position = [position[0] * 0.5, position[1] * 0.5, position[2] * 0.5];
                }
            }
            return Some(self.register_mesh_data(
                &data.positions,
                &data.normals,
                &data.indices,
                &data.uvs,
            ));
        }
        if let Some(path) = &renderer.mesh_path
            && let Some(data) = unitas_asset::model::load_or_cook_mesh(path)
                .map(unitas_asset::model::CookedMesh::into_mesh)
        {
            return Some(self.register_mesh_data(
                &data.positions,
                &data.normals,
                &data.indices,
                &data.uvs,
            ));
        }
        let baked = baked?;
        Some(self.register_mesh_data(&baked.positions, &baked.normals, &baked.indices, &baked.uvs))
    }

    fn register_mesh_data(
        &mut self,
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        indices: &[u32],
        uvs: &[[f32; 2]],
    ) -> u64 {
        let positions = positions
            .iter()
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect();
        let normals = normals
            .iter()
            .map(|n| Vec3::new(n[0], n[1], n[2]))
            .collect();
        self.create_render_mesh_with_uvs(positions, normals, indices.to_vec(), uvs.to_vec())
    }

    pub(super) fn remove_scene_render_handles(&mut self, scene: &LoadedScene) {
        let base = scene.entity_base;
        let count = scene.entity_count;
        let in_scene = |entity: Option<EntityId>| match entity {
            Some(entity) => {
                let value = entity.as_u64();
                value >= base && value < base + count
            }
            None => false,
        };
        self.render
            .cameras
            .retain(|_, camera| !in_scene(camera.entity));
        self.render
            .renderers
            .retain(|_, renderer| !in_scene(renderer.entity));
        self.render
            .lights
            .retain(|_, light| !in_scene(light.entity));
        self.render
            .lights_2d
            .retain(|_, light| !in_scene(light.entity));
        self.render
            .sprites
            .retain(|sprite| !in_scene(Some(sprite.entity)));
        self.render
            .camera_defaults
            .retain(|entity, _| !in_scene(Some(*entity)));
        self.render
            .light_defaults
            .retain(|entity, _| !in_scene(Some(*entity)));
        self.render.bump_renderer_set_generation();
        self.render.bump_sprite_generation();
        self.render.bump_light_generation();
    }

    fn camera_basis(&self, entity: Option<EntityId>) -> Option<CameraBasis> {
        let entity = entity?;
        let transform = self.entity_transform(entity)?;
        let eye = Vec3::new(
            transform.translation[0],
            transform.translation[1],
            transform.translation[2],
        );
        let rotated = rotate_vector(transform.rotation, [0.0, 0.0, 1.0]);
        let mut forward = Vec3::new(rotated[0], rotated[1], rotated[2]);
        if forward.length_squared() < 1e-8 {
            forward = Vec3::new(0.0, 0.0, 1.0);
        }
        let forward = forward.normalize();
        let mut up = Vec3::new(0.0, 1.0, 0.0);
        if up.cross(forward).length_squared() < 1e-8 {
            up = Vec3::new(0.0, 0.0, 1.0);
        }
        let view = look_at(eye, eye + forward, up);
        let right = Vec3::new(view.get(0, 0), view.get(1, 0), view.get(2, 0));
        let up_axis = Vec3::new(view.get(0, 1), view.get(1, 1), view.get(2, 1));
        Some(CameraBasis {
            eye,
            right,
            up: up_axis,
            forward,
            view,
        })
    }

    fn primary_directional_handle(&self) -> Option<(u64, RenderLight)> {
        let mut selected: Option<(u64, RenderLight)> = None;
        for (handle, light) in &self.render.lights {
            if light.kind != GpuLightKind::Directional {
                continue;
            }
            let replace = match selected {
                Some((best, _)) => *handle > best,
                None => true,
            };
            if replace {
                selected = Some((*handle, *light));
            }
        }
        selected
    }

    pub fn directional_light(&self) -> DirectionalLight {
        match self.primary_directional_handle() {
            Some((_, light)) => DirectionalLight {
                direction: Vec3::new(light.direction[0], light.direction[1], light.direction[2]),
                color: light.color,
                intensity: light.intensity,
            },
            None if !self.render.lights.is_empty() => DirectionalLight {
                direction: Vec3::new(0.0, 1.0, 0.0),
                color: [0.0, 0.0, 0.0],
                intensity: 1.0,
            },
            None => DirectionalLight {
                direction: Vec3::new(0.0, 1.0, 0.0),
                color: [1.0, 1.0, 1.0],
                intensity: 1.0,
            },
        }
    }

    pub fn lights(&self) -> Vec<GpuLight> {
        self.lights_with_entities()
            .into_iter()
            .map(|(_, light)| light)
            .collect()
    }

    /// The lights and the entities they follow, in draw order.
    pub(crate) fn lights_with_entities(&self) -> Vec<(Option<EntityId>, GpuLight)> {
        let primary_handle = self.primary_directional_handle().map(|(handle, _)| handle);
        let mut handles: Vec<u64> = self.render.lights.keys().copied().collect();
        handles.sort_unstable();
        let mut collected = Vec::new();
        for handle in handles {
            if Some(handle) == primary_handle {
                continue;
            }
            let Some(light) = self.render.lights.get(&handle) else {
                continue;
            };
            let (position, direction) = match light
                .entity
                .and_then(|entity| self.presentation_transform(entity))
            {
                Some(transform) => {
                    let pos = Vec3::new(
                        transform.translation[0],
                        transform.translation[1],
                        transform.translation[2],
                    );
                    let dir = Vec3::new(light.direction[0], light.direction[1], light.direction[2]);
                    (pos, dir)
                }
                None => (
                    Vec3::new(light.position[0], light.position[1], light.position[2]),
                    Vec3::new(light.direction[0], light.direction[1], light.direction[2]),
                ),
            };
            collected.push((
                light.entity,
                GpuLight {
                    kind: light.kind,
                    position,
                    direction,
                    color: light.color,
                    intensity: light.intensity,
                    range: light.range,
                    inner_spot_angle_deg: light.inner_spot_angle_deg,
                    spot_angle_deg: light.spot_angle_deg,
                },
            ));
            if collected.len() >= MAX_GPU_LIGHTS {
                break;
            }
        }
        collected
    }

    pub fn lights_2d(&self) -> Vec<Light2D> {
        self.lights_2d_with_entities()
            .into_iter()
            .map(|(_, light)| light)
            .collect()
    }

    /// The two-dimensional lights and the entities they follow, in draw order.
    pub(crate) fn lights_2d_with_entities(&self) -> Vec<(Option<EntityId>, Light2D)> {
        let mut handles: Vec<u64> = self.render.lights_2d.keys().copied().collect();
        handles.sort_unstable();
        let mut collected = Vec::new();
        for handle in handles {
            let Some(light) = self.render.lights_2d.get(&handle) else {
                continue;
            };
            if !light.enabled {
                continue;
            }
            let transform = light
                .entity
                .and_then(|entity| self.presentation_transform(entity));
            let position = match (light.position_override, transform.as_ref()) {
                (false, Some(tf)) => [tf.translation[0], tf.translation[1]],
                _ => light.position,
            };
            let direction = match (light.direction_override, transform.as_ref()) {
                (false, Some(tf)) => {
                    let up = rotate_vector(tf.rotation, [0.0, 1.0, 0.0]);
                    let len = (up[0] * up[0] + up[1] * up[1]).sqrt();
                    if len > 1e-8 {
                        [up[0] / len, up[1] / len]
                    } else {
                        light.direction
                    }
                }
                _ => light.direction,
            };
            collected.push((
                light.entity,
                Light2D {
                    kind: light.kind,
                    color: light.color,
                    intensity: light.intensity,
                    position,
                    direction,
                    inner_radius: light.inner_radius,
                    outer_radius: light.outer_radius,
                    inner_angle_deg: light.inner_angle_deg,
                    outer_angle_deg: light.outer_angle_deg,
                },
            ));
            if collected.len() >= MAX_LIGHTS_2D {
                break;
            }
        }
        collected
    }

    pub fn scene_renderables(&self) -> Vec<SceneRenderable<'_>> {
        let mut handles: Vec<u64> = self.render.renderers.keys().copied().collect();
        handles.sort_unstable();
        handles
            .iter()
            .filter_map(|handle| {
                let renderer = self.render.renderers.get(handle)?;
                if !renderer.enabled {
                    return None;
                }
                let entity = renderer.entity?;
                let render_mesh = renderer
                    .mesh
                    .and_then(|mesh| self.render.meshes.get(&mesh))?;
                let material_handle = renderer
                    .material
                    .filter(|handle| self.render.materials.contains_key(handle));
                let material = material_handle
                    .and_then(|handle| self.render.materials.get(&handle))
                    .unwrap_or(&self.render.plain_material);
                let color = match renderer.property_block_color {
                    Some(override_color) => {
                        [override_color[0], override_color[1], override_color[2]]
                    }
                    None => [material.color[0], material.color[1], material.color[2]],
                };
                Some(SceneRenderable {
                    entity,
                    mesh: &render_mesh.mesh,
                    bounds: render_mesh.bounds,
                    attributes: &render_mesh.attributes,
                    material,
                    material_handle,
                    color,
                    shadow_casting_mode: renderer.shadow_casting_mode,
                })
            })
            .collect()
    }

    pub fn scene_camera(&self) -> Option<SceneCamera> {
        let camera = self.render.cameras.get(&self.scene_camera_handle()?)?;
        Some(SceneCamera {
            entity: camera.entity,
            params: camera.params,
        })
    }
    /// Ordered list of all registered cameras, sorted by `depth` ascending
    /// (tie-broken by handle descending, so the camera registered last is the
    /// one the scene draws with).
    pub fn ordered_scene_cameras(&self) -> Vec<(u64, SceneCamera)> {
        let mut cameras: Vec<(u64, SceneCamera)> = self
            .render
            .cameras
            .iter()
            .map(|(&handle, camera)| {
                (
                    handle,
                    SceneCamera {
                        entity: camera.entity,
                        params: camera.params,
                    },
                )
            })
            .collect();
        cameras.sort_by(|a, b| {
            a.1.params
                .depth
                .total_cmp(&b.1.params.depth)
                .then_with(|| b.0.cmp(&a.0))
        });
        cameras
    }
    /// The layer index (0..32) assigned to an entity, defaulting to 0.
    pub(crate) fn entity_layer(&self, entity: EntityId) -> u32 {
        self.navigation
            .entity_layers()
            .get(&entity)
            .copied()
            .unwrap_or(0)
    }
    /// The handle of the primary camera the scene renders through, so a caller
    /// can ask for the frustum of the camera a frame draws with.
    pub(crate) fn scene_camera_handle(&self) -> Option<u64> {
        self.ordered_scene_cameras()
            .first()
            .map(|(handle, _)| *handle)
    }
    /// The entity a camera handle renders through.
    pub(crate) fn camera_entity(&self, camera: u64) -> Option<EntityId> {
        self.render
            .cameras
            .get(&camera)
            .and_then(|camera| camera.entity)
    }
    /// The meshes a frame of this camera and size stages, so a caller can
    /// see what the camera sees before the frame is drawn.
    pub fn staged_meshes_for_camera(&self, camera: u64, width: u32, height: u32) -> Vec<EntityId> {
        let frustum = self.camera_frustum_for(camera, Some((width, height)));
        crate::presenter::scene_gpu_meshes_for_frustum(self, frustum.as_ref())
            .iter()
            .filter_map(|binding| binding.entity)
            .collect()
    }
    /// The frustum the submission seam culls against: the camera and the
    /// dimensions of the frame in progress, or the scene camera when no
    /// frame runs. None when the scene has no camera, so every mesh stays
    /// visible.
    pub(crate) fn staging_frustum(&self) -> Option<Frustum> {
        if let Some(frame) = self.render.frame {
            return self.camera_frustum_for(frame.camera, Some((frame.width, frame.height)));
        }
        let camera = self.scene_camera()?;
        self.frustum_for_camera(camera.entity, &camera.params, DEFAULT_FRAME_ASPECT)
    }
    /// The frustum for a specific camera handle and frame dimensions, so
    /// offscreen renders cull against the exact camera and aspect they draw.
    /// None without a frame size, so an unknown frame keeps every mesh.
    pub(crate) fn camera_frustum_for(
        &self,
        camera: u64,
        size: Option<(u32, u32)>,
    ) -> Option<Frustum> {
        let state = self.render.cameras.get(&camera)?;
        let (width, height) = size?;
        if height == 0 {
            return None;
        }
        let aspect = width.max(1) as f32 / height as f32;
        self.frustum_for_camera(state.entity, &state.params, aspect)
    }
    /// The frustum for the camera a frame draws with and the dimensions of that
    /// frame, so a capture culls against the camera it renders through and not
    /// against another camera in the scene.
    pub(crate) fn camera_frustum_for_entity(
        &self,
        entity: EntityId,
        size: (u32, u32),
    ) -> Option<Frustum> {
        let handle = self
            .render
            .cameras
            .iter()
            .find(|(_, camera)| camera.entity == Some(entity))
            .map(|(handle, _)| *handle)?;
        self.camera_frustum_for(handle, Some(size))
    }
    pub(crate) fn frustum_for_camera(
        &self,
        entity: Option<EntityId>,
        params: &RenderCameraParams,
        aspect: f32,
    ) -> Option<Frustum> {
        let view = match entity {
            Some(entity) => view_matrix_from_transform(&self.world_transform_of(entity)?),
            None => GpuCameraBinding::default().view,
        };
        let projection = projection_for(params, aspect);
        Some(Frustum::from_view_projection(
            &(projection.projection_matrix() * view),
        ))
    }
    /// Whether the camera sees the renderable's mesh: a mesh without bounds
    /// stays visible, because the camera cannot rule it out.
    pub(crate) fn renderable_visible(
        &self,
        renderable: &SceneRenderable<'_>,
        frustum: Option<&Frustum>,
    ) -> bool {
        let Some(frustum) = frustum else {
            return true;
        };
        let Some(transform) = self.world_transform_of(renderable.entity) else {
            return true;
        };
        let bounds = renderable.bounds;
        visible(bounds.as_ref(), &transform_to_mat4(&transform), frustum)
    }
    /// Feeds the camera's visibility to the animators, so an off-screen
    /// animator follows its culling mode instead of always advancing.
    pub(crate) fn feed_animation_visibility(&mut self) {
        if self.animation.entries.is_empty() {
            return;
        }
        let updates = {
            let frustum = self.staging_frustum();
            let renderables = self.scene_renderables();
            self.animation
                .entities()
                .into_iter()
                .map(|entity| {
                    let seen = self.animator_visible(entity, &renderables, frustum.as_ref());
                    (entity, seen)
                })
                .collect::<Vec<_>>()
        };
        for (entity, seen) in updates {
            let _ = self.animation.set_visible(entity, seen);
        }
    }
    /// Whether the camera sees the animator: a renderer in its subtree that
    /// passes the frustum test. An animator without a renderer in its
    /// subtree stays visible, because the camera cannot rule it out.
    fn animator_visible(
        &self,
        entity: EntityId,
        renderables: &[SceneRenderable<'_>],
        frustum: Option<&Frustum>,
    ) -> bool {
        let subtree = self.subtree_entities(entity);
        let mut drew = false;
        for renderable in renderables {
            if !subtree.contains(&renderable.entity) {
                continue;
            }
            drew = true;
            if self.renderable_visible(renderable, frustum) {
                return true;
            }
        }
        !drew
    }
    /// The entity and the entities below it, so a renderer on a child of the
    /// animator counts as the animator's own renderer.
    fn subtree_entities(&self, entity: EntityId) -> Vec<EntityId> {
        let mut entities = vec![entity];
        let Some(graph) = self.scene_graph() else {
            return entities;
        };
        let mut pending = vec![entity];
        while let Some(current) = pending.pop() {
            for child in graph.children(current) {
                entities.push(*child);
                pending.push(*child);
            }
        }
        entities
    }
    /// Whether a renderer draws the entity, so a reader knows the entity's
    /// move can change what the camera sees.
    pub(crate) fn has_render_renderer(&self, entity: EntityId) -> bool {
        self.render
            .renderers
            .values()
            .any(|renderer| renderer.entity == Some(entity))
    }

    /// The material the entity's scene renderer draws with, when the entity
    /// has a renderer that draws with one.
    pub(crate) fn scene_renderer_material(&self, entity: EntityId) -> Option<u64> {
        self.render
            .renderers
            .values()
            .find(|renderer| renderer.entity == Some(entity))
            .and_then(|renderer| renderer.material)
    }

    /// Writes an image into the albedo of the material the entity's scene
    /// renderer draws with and bumps that material's revision, so the
    /// presenter re-uploads the material to the GPU on the next frame.
    pub(crate) fn set_scene_renderer_albedo(&mut self, entity: EntityId, image: Image) -> bool {
        let Some(handle) = self.scene_renderer_material(entity) else {
            return false;
        };
        let Some(material) = self.render.materials.get_mut(&handle) else {
            return false;
        };
        if material.albedo.as_ref() == Some(&image) {
            return true;
        }
        material.albedo = Some(image);
        self.render.bump_material_revision(handle);
        true
    }

    pub(crate) fn render_frame(
        &mut self,
        camera: u64,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidArgument(
                "frame size must be greater than zero".to_string(),
            ));
        }
        let state = match self.render.cameras.get(&camera) {
            Some(state) => *state,
            None => return Err(RenderError::UnknownHandle),
        };
        if let Some(entity) = state.entity
            && self.world_transform_of(entity).is_none()
        {
            return Err(RenderError::InvalidArgument(
                "camera entity is not in a loaded scene".to_string(),
            ));
        }
        let renderer = self.gpu_renderer()?;
        renderer.set_sprites(self.sprite_instances());
        renderer.set_lights_2d(&self.lights_2d());
        renderer.set_scene_lighting(&self.lights(), self.ambient());
        self.render.frame = Some(RenderFrame {
            camera,
            width,
            height,
        });
        let image = {
            let mut presenter = crate::presenter::GpuFramePresenter::new(renderer);
            presenter.stage_meshes_for_camera(self, Some(camera), width, height);
            let default = GpuCameraBinding::default();
            presenter.set_camera_binding(GpuCameraBinding {
                entity: state.entity,
                camera: projection_for(&state.params, default.camera.aspect),
                view: default.view,
                background: state.params.background_color,
            });
            presenter.set_light(self.directional_light());
            crate::presenter::apply_pending_display_quality(self);
            presenter.set_shadow_settings(crate::presenter::shadow_settings_for_runtime(self));
            presenter.set_post_settings(crate::presenter::post_settings_for_runtime(self));
            presenter.render_offscreen(self, width, height)
        };
        self.render.frame = None;
        let bytes = image
            .map_err(|error| RenderError::DeviceFailed(error.to_string()))?
            .to_bmp_bytes();
        if let Some(camera_state) = self.render.cameras.get_mut(&camera) {
            camera_state.frame_size = Some((width, height));
        }
        Ok(bytes)
    }

    pub(crate) fn render_id_map(
        &mut self,
        camera: u64,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidArgument(
                "frame size must be greater than zero".to_string(),
            ));
        }
        let state = match self.render.cameras.get(&camera) {
            Some(state) => *state,
            None => return Err(RenderError::UnknownHandle),
        };
        if let Some(entity) = state.entity
            && self.world_transform_of(entity).is_none()
        {
            return Err(RenderError::InvalidArgument(
                "camera entity is not in a loaded scene".to_string(),
            ));
        }
        let renderer = self.gpu_renderer()?;
        renderer.set_sprites(self.sprite_instances());
        renderer.set_lights_2d(&self.lights_2d());
        renderer.set_scene_lighting(&self.lights(), self.ambient());
        self.render.frame = Some(RenderFrame {
            camera,
            width,
            height,
        });
        let frame = {
            let mut presenter = crate::presenter::GpuFramePresenter::new(renderer);
            presenter.stage_meshes_for_camera(self, Some(camera), width, height);
            let default = GpuCameraBinding::default();
            presenter.set_camera_binding(GpuCameraBinding {
                entity: state.entity,
                camera: projection_for(&state.params, default.camera.aspect),
                view: default.view,
                background: state.params.background_color,
            });
            presenter.set_light(self.directional_light());
            presenter.sync_quality_shadow_settings(self);
            crate::capture::capture_offscreen(&mut presenter, self, width, height)
        };
        self.render.frame = None;
        let frame = frame.map_err(|error| RenderError::DeviceFailed(error.to_string()))?;
        let mut bytes = Vec::with_capacity(frame.id_map.len() * 4);
        for id in frame.id_map {
            bytes.extend_from_slice(&id.to_le_bytes());
        }
        if let Some(camera_state) = self.render.cameras.get_mut(&camera) {
            camera_state.frame_size = Some((width, height));
        }
        Ok(bytes)
    }

    pub fn capture_scene_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<unitas_render::CaptureFrame, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidArgument(
                "frame size must be greater than zero".to_string(),
            ));
        }
        let renderer = self.gpu_renderer()?;
        renderer.set_sprites(self.sprite_instances());
        renderer.set_lights_2d(&self.lights_2d());
        renderer.set_scene_lighting(&self.lights(), self.ambient());
        let camera = self.scene_camera_handle();
        self.render.frame = camera.map(|camera| RenderFrame {
            camera,
            width,
            height,
        });
        let frame = {
            let mut presenter = crate::presenter::GpuFramePresenter::new(renderer);
            presenter.sync_quality_shadow_settings(self);
            presenter.bind_scene(self);
            presenter.stage_meshes_for_camera(self, camera, width, height);
            crate::capture::capture_offscreen(&mut presenter, self, width, height)
        };
        self.render.frame = None;
        frame.map_err(|error| RenderError::DeviceFailed(error.to_string()))
    }

    pub(crate) fn gpu_renderer(&mut self) -> Result<Arc<Renderer>, RenderError> {
        if let Some(renderer) = &self.gpu_renderer {
            return Ok(Arc::clone(renderer));
        }
        let renderer = Renderer::new()
            .map(Arc::new)
            .map_err(|error| RenderError::DeviceFailed(error.to_string()))?;
        self.gpu_renderer = Some(Arc::clone(&renderer));
        Ok(renderer)
    }

    pub(crate) fn effect_mesh(&self) -> &Mesh {
        &self.render.effect_mesh
    }

    pub(crate) fn entity_name(&self, entity: EntityId) -> Option<&str> {
        self.scene_graph()
            .and_then(|graph| graph.entity(entity))
            .map(|entity| entity.name())
    }

    pub(crate) fn camera_world_to_screen_point(
        &self,
        camera: u64,
        point: [f32; 3],
    ) -> Result<[f32; 3], RenderError> {
        let state = match self.render.cameras.get(&camera) {
            Some(state) => *state,
            None => return Err(RenderError::UnknownHandle),
        };
        let (width, height) = match state.frame_size {
            Some(viewport) => viewport,
            None => {
                return Err(RenderError::InvalidArgument(
                    "camera has no rendered frame".to_string(),
                ));
            }
        };
        let basis = match self.camera_basis(state.entity) {
            Some(basis) => basis,
            None => {
                return Err(RenderError::InvalidArgument(
                    "camera entity is not in a loaded scene".to_string(),
                ));
            }
        };
        let projection = projection_for(&state.params, width as f32 / height as f32);
        let clip = projection.projection_matrix() * basis.view;
        let world = Vec3::new(point[0], point[1], point[2]);
        let clip = clip.transform_point(world);
        if clip.w <= 1e-6 {
            return Err(RenderError::InvalidArgument(
                "point is behind the camera".to_string(),
            ));
        }
        let x_pixel = (clip.x / clip.w + 1.0) * 0.5 * width as f32;
        let y_pixel = (clip.y / clip.w + 1.0) * 0.5 * height as f32;
        let distance = (world - basis.eye).dot(basis.forward);
        Ok([x_pixel, y_pixel, distance])
    }

    pub(crate) fn camera_screen_point_to_ray(
        &self,
        camera: u64,
        point: [f32; 3],
    ) -> Result<[f32; 6], RenderError> {
        let state = match self.render.cameras.get(&camera) {
            Some(state) => *state,
            None => return Err(RenderError::UnknownHandle),
        };
        let (width, height) = match state.frame_size {
            Some(viewport) => viewport,
            None => {
                return Err(RenderError::InvalidArgument(
                    "camera has no rendered frame".to_string(),
                ));
            }
        };
        let basis = match self.camera_basis(state.entity) {
            Some(basis) => basis,
            None => {
                return Err(RenderError::InvalidArgument(
                    "camera entity is not in a loaded scene".to_string(),
                ));
            }
        };
        let aspect = width as f32 / height as f32;
        let ndc_x = point[0] / (0.5 * width as f32) - 1.0;
        let ndc_y = point[1] / (0.5 * height as f32) - 1.0;
        let near = state.params.near_clip_plane.max(0.001);
        let (view_x, view_y) = if state.params.orthographic {
            (
                ndc_x * state.params.orthographic_size * aspect,
                ndc_y * state.params.orthographic_size,
            )
        } else {
            let half = (state.params.field_of_view.to_radians() * 0.5).tan();
            (ndc_x * near * half * aspect, ndc_y * near * half)
        };
        let direction =
            (basis.right * view_x + basis.up * view_y + basis.forward * near).normalize();
        Ok([
            basis.eye.x,
            basis.eye.y,
            basis.eye.z,
            direction.x,
            direction.y,
            direction.z,
        ])
    }
}

/// A colour with the opaque alpha the environment settings carry.
fn color4(color: [f32; 3]) -> [f32; 4] {
    [color[0], color[1], color[2], 1.0]
}

fn is_builtin_material_reference(guid: &str, file_id: Option<i64>) -> bool {
    let _ = file_id;
    guid.eq_ignore_ascii_case(unitas_asset::primitive::BUILTIN_EXTRA_GUID)
}

fn render_material_for(renderer: &MeshRendererComponent) -> RenderMaterial {
    if let Some(path) = renderer.material_path.as_deref()
        && let Ok(material) = unitas_asset::material::parse_material(path)
    {
        return RenderMaterial {
            color: material.color,
            albedo: load_texture_image(renderer.albedo_tex_path.as_deref()),
            normal: load_texture_image(renderer.normal_tex_path.as_deref()),
            emissive: load_texture_image(renderer.emission_tex_path.as_deref()),
            metallic: material.metallic.or(renderer.metallic).unwrap_or(0.0),
            smoothness: material.glossiness.or(renderer.smoothness).unwrap_or(0.0),
            emission_color: material.emission_color.or(renderer.emission_color),
        };
    }
    let baked = renderer.baked_material.as_ref();
    let blob_image =
        |blob: Option<&CookedTextureBlob>| blob.and_then(crate::runtime_cooked::image_from_blob);
    RenderMaterial {
        color: renderer.material_color,
        albedo: load_texture_image(renderer.albedo_tex_path.as_deref())
            .or_else(|| blob_image(baked.and_then(|baked| baked.albedo.as_ref()))),
        normal: load_texture_image(renderer.normal_tex_path.as_deref())
            .or_else(|| blob_image(baked.and_then(|baked| baked.normal.as_ref()))),
        emissive: load_texture_image(renderer.emission_tex_path.as_deref())
            .or_else(|| blob_image(baked.and_then(|baked| baked.emission.as_ref()))),
        metallic: renderer.metallic.unwrap_or(0.0),
        smoothness: renderer.smoothness.unwrap_or(0.0),
        emission_color: renderer.emission_color,
    }
}

fn render_material_with_baked(
    renderer: &MeshRendererComponent,
    baked: Option<&BakedRenderMaterial>,
) -> RenderMaterial {
    let mut material = render_material_for(renderer);
    let Some(baked) = baked else {
        return material;
    };
    if let Some(albedo) = &baked.albedo {
        material.albedo = Some(albedo.clone());
    }
    if let Some(normal) = &baked.normal {
        material.normal = Some(normal.clone());
    }
    if let Some(emission) = &baked.emission {
        material.emissive = Some(emission.clone());
    }
    material
}

fn sprite_model(transform: &Transform, sprite: &RenderSprite) -> Mat4 {
    let flip_x = if sprite.flip_x { -1.0 } else { 1.0 };
    let flip_y = if sprite.flip_y { -1.0 } else { 1.0 };
    let scale = Mat4::from_cols_array([
        sprite.size[0] * flip_x,
        0.0,
        0.0,
        0.0,
        0.0,
        sprite.size[1] * flip_y,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]);
    let mut offset = Mat4::identity();
    offset.set(3, 0, sprite.local_offset[0]);
    offset.set(3, 1, sprite.local_offset[1]);
    crate::presenter::transform_to_mat4(transform) * offset * scale
}

fn sprite_part_model(
    transform: &Transform,
    sprite: &RenderSprite,
    target_size: [f32; 2],
    part: &unitas_render::sprite::SpritePart,
) -> Mat4 {
    let width = part.target[2] / target_size[0];
    let height = part.target[3] / target_size[1];
    let center_x = part.target[0] / target_size[0] + width * 0.5 - 0.5;
    let center_y = part.target[1] / target_size[1] + height * 0.5 - 0.5;
    let offset = Mat4::from_cols_array([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, center_x, center_y, 0.0, 1.0,
    ]);
    let scale = Mat4::from_cols_array([
        width, 0.0, 0.0, 0.0, 0.0, height, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    sprite_model(transform, sprite) * offset * scale
}

fn sprite_border_from_meta(path: Option<&Path>) -> [f32; 4] {
    let Some(path) = path else {
        return [0.0; 4];
    };
    let mut meta = path.as_os_str().to_os_string();
    meta.push(".meta");
    let Ok(text) = std::fs::read_to_string(PathBuf::from(meta)) else {
        return [0.0; 4];
    };
    let Ok(settings) = TextureImportSettings::from_meta_text(&text) else {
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

pub(crate) fn load_texture_image(path: Option<&Path>) -> Option<Image> {
    let path = path?;
    let cooked = unitas_asset::texture::load_or_cook_texture(path)?;
    let mut image = image_from_cooked(&cooked);
    if cooked.srgb {
        linearize_image(&mut image);
    }
    Some(image)
}

fn image_from_cooked(cooked: &unitas_asset::texture::CookedTexture) -> Image {
    let mut image = Image::new(cooked.width, cooked.height);
    for (index, pixel) in image.pixels.iter_mut().enumerate() {
        let offset = index * 4;
        pixel[0] = cooked.rgba.get(offset).copied().unwrap_or(0);
        pixel[1] = cooked.rgba.get(offset + 1).copied().unwrap_or(0);
        pixel[2] = cooked.rgba.get(offset + 2).copied().unwrap_or(0);
    }
    image
}

fn linearize_image(image: &mut Image) {
    for pixel in &mut image.pixels {
        for channel in pixel.iter_mut() {
            let linear = unitas_asset::texture::import::srgb_to_linear(*channel);
            *channel = (linear * 255.0).round() as u8;
        }
    }
}

#[cfg(test)]
#[path = "runtime_render_tests.rs"]
mod tests;
