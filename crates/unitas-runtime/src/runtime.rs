use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use unitas_asset::cooked_scene::{
    COOKED_SCENE_MAGIC, CookedAudio, CookedAudioClip, CookedScene, cook_scene_from_stream,
};
use unitas_asset::dependencies::ImportDiagnostic;
use unitas_asset::meta::GuidIndex;
use unitas_asset::mixer_import::{MixerAsset, parse_mixer};
use unitas_asset::particle::ParticleSystemBinding;
use unitas_asset::project_settings::{
    GraphicsSettings, Physics2DProjectSettings, PhysicsProjectSettings, QualityLevel,
    QualitySettings, physics2d_setting_diagnostics, physics3d_setting_diagnostics,
};
use unitas_asset::scene::assemble_scene_with_index;
use unitas_asset::scene::{
    AudioSourceComponent, CharacterControllerComponent, ParticleBinding, PhysicsBinding,
    RenderBinding, ScriptBinding, TrailBinding,
};
use unitas_asset::trail::TrailRendererBinding;
use unitas_asset::urp_pipeline::{ImportedRenderPipelineAsset, UrpPipelineAsset, UrpRenderingMode};
use unitas_asset::{DEFAULT_FIXED_TIMESTEP, ProjectIdentity};
use unitas_audio::mixer::MixGraph;
use unitas_audio::{AudioClip, AudioSourceState, AudioWorld};
use unitas_core::{
    ChangeReaderId, EntityId, SceneChange, SceneGraph, Transform,
    compat::URP_ADDITIONAL_CAMERA_DATA_SCRIPT_GUID, multiply_rotation, normalize_rotation,
};
use unitas_physics::navigation::NavMesh;
use unitas_physics::particles::ParticleSystem;
use unitas_physics::simulate::SimulationMode;
use unitas_physics::trails::Trail;
use unitas_physics::{
    BodyRole, CharacterController, ColliderDesc, CollisionEvent, CollisionPayload, ForceMode,
    MoveResult, QueryHit, SolverType, TriggerEvent,
};
use unitas_render::Renderer;

use crate::presenter::{EffectiveRenderPipeline, effective_render_pipeline, urp_renderer_data};
use crate::runtime_cooked::BakedRenderInputs;
pub use crate::runtime_reports::{
    PipelineSource, QualityPipelineReport, RenderPipelineReport, UnsupportedFeatureReport,
    UnsupportedRenderFeature,
};
const KINEMATIC_TRANSFORM_SNAP_LIMIT: f64 = 2.0;
fn distance3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

use self::runtime_physics::{
    BodySpec, body_descs, collect_character_controllers, collect_material_diagnostics,
    collect_scene_rigidbodies, contact_phase_code, controller_from_component, normalized,
    ordered_pair, rotations_equivalent, shift_scene_bodies, validate_bodies,
};
use self::ui_components::UiComponents;
use crate::animation::{AnimationWorld, TwoBoneIkSkeletonChain};
use crate::error::RuntimeError;
use crate::input::InputState;
use crate::jobs::shared_job_system;
use crate::navigation::NavigationRuntimeWorld;
use crate::particles::{ParticleDrawItem, ParticleRuntimeWorld, ParticleRuntimeWorld2D};
use crate::physics::{CollisionPayload2D, ContactEvent, PhysicsRuntimeWorld};
use crate::physics_settings::{
    apply_physics2d_default_material, apply_physics2d_project_settings,
    apply_physics3d_project_settings, layer_matrix_of, material_of, solver_settings_of,
};
use crate::physics2d_colliders::attach_scene_physics_2d;
use crate::player_loop::{
    BuiltinWork, CustomSystemPosition, PlayerLoop, PlayerLoopCallback, PlayerLoopError,
    PlayerLoopStep, PlayerLoopSystem, abi_profiler,
};
use crate::terrain::TerrainWorld;
use crate::timeline::TimelineWorld;
use crate::trails::{TrailDrawItem, TrailRuntimeWorld};
use unitas_animation::SampledBinding;
use unitas_jobs::JobSystem;

#[path = "ui_components.rs"]
pub(crate) mod ui_components;

#[path = "runtime_animation.rs"]
pub(crate) mod runtime_animation;
#[path = "runtime_input.rs"]
mod runtime_input;
#[path = "runtime_local_physics.rs"]
mod runtime_local_physics;
#[path = "runtime_navigation.rs"]
mod runtime_navigation;
#[path = "runtime_physics.rs"]
mod runtime_physics;
#[path = "runtime_render.rs"]
pub(crate) mod runtime_render;
#[path = "runtime_terrain.rs"]
mod runtime_terrain;
#[path = "runtime_tilemap.rs"]
mod runtime_tilemap;
#[path = "runtime_ui.rs"]
mod runtime_ui;

pub use runtime_physics::*;
pub use runtime_render::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadSceneMode {
    Single,
    Additive,
}

type DestroyChannel = Arc<Mutex<Vec<EntityId>>>;

static DESTROY_CHANNELS: OnceLock<Mutex<HashMap<u64, DestroyChannel>>> = OnceLock::new();

thread_local! {
    static BOUND_DESTROY_CHANNEL: RefCell<Option<(u64, DestroyChannel)>> = const { RefCell::new(None) };
}

fn destroy_channels() -> &'static Mutex<HashMap<u64, DestroyChannel>> {
    DESTROY_CHANNELS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[unsafe(export_name = "unitas_runtime_bind_destroy_channel")]
pub extern "C" fn unitas_runtime_bind_destroy_channel(handle: u64) -> i32 {
    #[used]
    static KEEP: extern "C" fn(u64) -> i32 = unitas_runtime_bind_destroy_channel;
    let channel = {
        let Ok(mut channels) = destroy_channels().lock() else {
            return -1;
        };
        channels
            .entry(handle)
            .or_insert_with(|| Arc::new(Mutex::new(Vec::new())))
            .clone()
    };
    BOUND_DESTROY_CHANNEL.with(|cell| {
        *cell.borrow_mut() = Some((handle, channel));
    });
    0
}

#[unsafe(export_name = "unitas_runtime_mark_destroyed")]
pub extern "C" fn unitas_runtime_mark_destroyed(handle: u64, entity: u64) -> i32 {
    #[used]
    static KEEP: extern "C" fn(u64, u64) -> i32 = unitas_runtime_mark_destroyed;
    let Ok(channels) = destroy_channels().lock() else {
        return -1;
    };
    let Some(channel) = channels.get(&handle) else {
        return -1;
    };
    let Ok(mut requests) = channel.lock() else {
        return -1;
    };
    requests.push(EntityId::new(entity));
    0
}

/// Per-scene change readers: one journal cursor per runtime consumer, so one
/// consumer's read never erases another consumer's change input.
pub(crate) struct SceneChangeReaders {
    pub(crate) terrain: ChangeReaderId,
    pub(crate) navigation: ChangeReaderId,
}

impl SceneChangeReaders {
    /// Both readers start at the journal start: scene graphs arrive pre-built
    /// with assembly-time Created records already journaled, and each
    /// consumer's first read must observe them.
    pub(crate) fn register(graph: &mut SceneGraph) -> Self {
        Self {
            terrain: graph.register_change_reader_from_journal_start(),
            navigation: graph.register_change_reader_from_journal_start(),
        }
    }

    /// Release both cursors; idempotent, so overlapping teardown paths are safe.
    pub(crate) fn release(&self, graph: &mut SceneGraph) {
        graph.release_change_reader(self.terrain);
        graph.release_change_reader(self.navigation);
    }
}

pub struct LoadedScene {
    pub(crate) name: String,
    pub(crate) graph: SceneGraph,
    pub(crate) change_readers: SceneChangeReaders,
    pub(crate) scripts: Vec<ScriptInstance>,
    pub(crate) bodies: Vec<EntityId>,
    pub(crate) body_offsets: Vec<(EntityId, [f32; 3])>,
    pub(crate) body_colliders: Vec<(EntityId, Vec<ColliderDesc>)>,
    pub(crate) character_controllers: Vec<(EntityId, CharacterControllerComponent)>,
    pub(crate) audio_sources: Vec<(EntityId, AudioSourceComponent)>,
    pub(crate) animators: Vec<EntityId>,
    pub(crate) particles: Vec<EntityId>,
    pub(crate) trails: Vec<EntityId>,
    pub(crate) ui: UiComponents,
    pub(crate) diagnostics: Vec<(EntityId, String)>,
    pub(crate) entity_base: u64,
    pub(crate) entity_count: u64,
    pub(crate) rigid_bodies: std::collections::BTreeSet<EntityId>,
    pub(crate) cameras: Vec<EntityId>,
    pub(crate) urp_overlay_cameras: Vec<EntityId>,
}

/// The records a cooked payload contributes, resolved and validated
/// before the live scene set changes.
pub(crate) struct CookedSceneRecords {
    graph: SceneGraph,
    script_bindings: Vec<ScriptBinding>,
    scripts: Vec<ScriptInstance>,
    physics: Vec<PhysicsBinding>,
    bodies: Vec<(EntityId, BodySpec)>,
    collider_diagnostics: Vec<(EntityId, String)>,
}

impl CookedSceneRecords {
    pub(crate) fn from_cooked(cooked: &CookedScene) -> Result<Self, RuntimeError> {
        let graph = crate::runtime_cooked::graph_from_cooked(cooked)?;
        let script_bindings = crate::runtime_cooked::scripts_from_cooked(&cooked.scripts);
        let scripts = build_script_instances(&script_bindings)?;
        let physics = crate::runtime_cooked::physics_from_cooked(&cooked.bodies);
        let baked_colliders = crate::runtime_cooked::baked_collider_meshes_from_cooked(cooked);
        let (bodies, collider_diagnostics) = body_descs(&graph, &physics, baked_colliders);
        validate_bodies(&bodies)?;
        Ok(Self {
            graph,
            script_bindings,
            scripts,
            physics,
            bodies,
            collider_diagnostics,
        })
    }
}

impl LoadedScene {
    pub fn scripts(&self) -> &[ScriptInstance] {
        &self.scripts
    }

    pub fn bodies(&self) -> &[EntityId] {
        &self.bodies
    }
    pub fn body_colliders(&self, entity: EntityId) -> &[ColliderDesc] {
        self.body_colliders
            .iter()
            .find(|(body, _)| *body == entity)
            .map_or(&[], |(_, colliders)| colliders.as_slice())
    }
    pub fn character_controllers(&self) -> &[(EntityId, CharacterControllerComponent)] {
        &self.character_controllers
    }
    pub fn audio_sources(&self) -> &[(EntityId, AudioSourceComponent)] {
        &self.audio_sources
    }
    pub fn animators(&self) -> &[EntityId] {
        &self.animators
    }

    pub fn diagnostics(&self) -> &[(EntityId, String)] {
        &self.diagnostics
    }
}

#[derive(Clone, Copy)]
pub struct Callbacks {
    pub create_script: extern "C" fn(u64, u64, u64) -> u64,
    pub awake: extern "C" fn(u64),
    pub on_enable: extern "C" fn(u64),
    pub start: extern "C" fn(u64),
    pub fixed_update: extern "C" fn(u64, f64),
    pub update: extern "C" fn(u64, f64),
    pub late_update: extern "C" fn(u64, f64),
    pub on_disable: extern "C" fn(u64),
    pub destroy: extern "C" fn(u64),
    pub collision: extern "C" fn(u64, u64, u32),
    pub trigger: extern "C" fn(u64, u64, u32),
    pub script_batch_dispatch: extern "C" fn(u32, usize, usize, u64),
}

/// Managed-host callback slots for animator script events. Kept out of
/// `Callbacks` so the existing callback-table layout stays stable.
#[derive(Clone, Copy)]
pub struct AnimatorScriptCallbacks {
    pub state_event: extern "C" fn(u64, u64, u32, u32, *const u8, u32, *const u8, u32),
    pub animator_ik: extern "C" fn(u64, u64, u32),
    pub animator_move: extern "C" fn(u64, u64, *const f32, *const f32) -> u32,
}

extern "C" fn noop_animator_state_event(
    _handle: u64,
    _entity: u64,
    _kind: u32,
    _layer_index: u32,
    _state_name: *const u8,
    _state_name_len: u32,
    _machine_name: *const u8,
    _machine_name_len: u32,
) {
}

extern "C" fn noop_animator_ik(_handle: u64, _entity: u64, _layer_index: u32) {}

extern "C" fn noop_animator_move(
    _handle: u64,
    _entity: u64,
    _delta_pos: *const f32,
    _delta_rot: *const f32,
) -> u32 {
    0
}

impl Default for AnimatorScriptCallbacks {
    fn default() -> Self {
        Self {
            state_event: noop_animator_state_event,
            animator_ik: noop_animator_ik,
            animator_move: noop_animator_move,
        }
    }
}

pub const SCRIPT_PHASE_FIXED_UPDATE: u32 = 0;
pub const SCRIPT_PHASE_UPDATE: u32 = 1;
pub const SCRIPT_PHASE_LATE_UPDATE: u32 = 2;

pub extern "C" fn per_phase_script_dispatch(
    _kind: u32,
    _handles: usize,
    _deltas: usize,
    _len: u64,
) {
}

extern "C" fn noop_create_script(_entity: u64, _guid_hi: u64, _guid_lo: u64) -> u64 {
    0
}

extern "C" fn noop_script_callback(_handle: u64) {}

extern "C" fn noop_timed_callback(_handle: u64, _delta: f64) {}

extern "C" fn noop_phase_callback(_first: u64, _second: u64, _phase: u32) {}

impl Default for Callbacks {
    fn default() -> Self {
        Self {
            create_script: noop_create_script,
            awake: noop_script_callback,
            on_enable: noop_script_callback,
            start: noop_script_callback,
            fixed_update: noop_timed_callback,
            update: noop_timed_callback,
            late_update: noop_timed_callback,
            on_disable: noop_script_callback,
            destroy: noop_script_callback,
            collision: noop_phase_callback,
            trigger: noop_phase_callback,
            script_batch_dispatch: per_phase_script_dispatch,
        }
    }
}

pub(crate) struct PhysicsMessages {
    pub(crate) events: Vec<CollisionEvent>,
    pub(crate) trigger_events: Vec<TriggerEvent>,
    pub(crate) contacts_2d: Vec<ContactEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QueryRecord {
    pub entity: u64,
    pub distance: f64,
    pub point: [f64; 3],
    pub normal: [f64; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueryRecord2D {
    pub entity: u64,
    pub distance: f32,
    pub point: [f32; 2],
    pub normal: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterMoveRequest {
    pub entity: Option<EntityId>,
    pub position: [f64; 3],
    pub motion: [f64; 3],
    pub radius: f64,
    pub height: f64,
    pub center: [f64; 3],
    pub slope_limit_deg: f64,
    pub step_offset: f64,
    pub skin_width: f64,
    pub min_move_distance: f64,
    pub layer_mask: u32,
    pub enabled: bool,
    pub delta_seconds: f64,
}

#[derive(Debug, Clone)]
pub struct ScriptInstance {
    pub entity: EntityId,
    pub guid: String,
    pub guid_hi: u64,
    pub guid_lo: u64,
    pub script_handle: u64,
    pub awake_called: bool,
    pub on_enable_called: bool,
    pub start_called: bool,
}

pub const DEFAULT_UI_REFERENCE_RESOLUTION: [f32; 2] = [800.0, 600.0];

pub const DEFAULT_MAXIMUM_DELTA_TIME: f64 = 1.0 / 3.0;

pub struct Runtime {
    pub(crate) scenes: Vec<LoadedScene>,
    pub(crate) active_scene: Option<usize>,
    pub(crate) persistent: Vec<ScriptInstance>,
    pub(crate) persistent_entities: Vec<EntityId>,
    pub(crate) persistent_character_controllers: Vec<(EntityId, CharacterControllerComponent)>,
    pub(crate) persistent_audio_sources: Vec<(EntityId, AudioSourceComponent)>,
    pub(crate) persistent_animators: Vec<EntityId>,
    pub(crate) animator_child_bindings: BTreeMap<EntityId, Vec<SampledBinding>>,
    pub(crate) skeleton_ik_chains:
        BTreeMap<(EntityId, crate::animation::AvatarIkGoal), TwoBoneIkSkeletonChain>,
    pub(crate) pending_play_on_awake: Vec<EntityId>,
    pub(crate) dynamic_entity_floor: u64,
    pub(crate) character_states: HashMap<EntityId, CharacterController>,
    pub(crate) default_character_state: CharacterController,
    pub(crate) script_view: Vec<ScriptInstance>,
    pub(crate) pending_scripts: bool,
    pub(crate) physics: PhysicsRuntimeWorld,
    pub(crate) particles: ParticleRuntimeWorld,
    pub(crate) particles_2d: ParticleRuntimeWorld2D,
    pub(crate) trails: TrailRuntimeWorld,
    pub(crate) navigation: NavigationRuntimeWorld,
    pub(crate) terrain: TerrainWorld,
    pub(crate) audio: AudioWorld,
    pub(crate) cooked_audio_roots: Vec<PathBuf>,
    pub(crate) pending_audio_streams: Vec<(EntityId, String)>,
    pub(crate) animation: AnimationWorld,
    pub(crate) timeline: TimelineWorld,
    pub(crate) input: InputState,
    pub(crate) render: RenderWorld,
    pub(crate) ui_screen_size: Option<[f32; 2]>,
    /// The immediate-mode GUI the scripts draw with OnGUI.
    pub(crate) imgui: crate::canvas::ImguiState,
    pub(crate) gpu_renderer: Option<Arc<Renderer>>,
    pub(crate) pending_ui_clicks: Vec<u64>,
    pub(crate) ui_pressed_button: Option<EntityId>,
    pub(crate) project_identity: ProjectIdentity,
    pub(crate) physics_settings: Option<PhysicsProjectSettings>,
    pub(crate) physics_2d_settings: Option<Physics2DProjectSettings>,
    pub(crate) physics_setting_diagnostics: Vec<ImportDiagnostic>,
    pub(crate) quality_settings: QualitySettings,
    pub(crate) graphics_settings: Option<GraphicsSettings>,
    pub(crate) pipeline_assets: Vec<ImportedRenderPipelineAsset>,
    pub(crate) collision_payloads: HashMap<(u64, u64), CollisionPayload>,
    pub(crate) collision_payloads_2d: HashMap<(u64, u64), CollisionPayload2D>,
    pub(crate) callbacks: Option<Callbacks>,
    pub(crate) animator_script_callbacks: Option<AnimatorScriptCallbacks>,
    pub(crate) script_batch_handles: Vec<u64>,
    pub(crate) script_batch_deltas: Vec<f64>,
    pub(crate) fixed_timestep: f64,
    pub(crate) maximum_delta_time: f64,
    pub(crate) time_scale: f64,
    pub(crate) accumulator: f64,
    pub(crate) published_time: f64,
    pub(crate) first_tick: bool,
    pub(crate) is_shutdown: bool,
    pub(crate) destroy_handle: Option<u64>,
    pub(crate) destroy_channel: Option<DestroyChannel>,
    pub(crate) player_loop: PlayerLoop,
    // Whether a host installed a custom batch dispatcher for the per-frame script
    // phases; without one the runtime drives the per-phase slots itself.
    pub(crate) script_batch_dispatch_installed: bool,
    pub(crate) pending_physics_messages: Option<PhysicsMessages>,
    pub(crate) job_system: Arc<JobSystem>,
    pub(crate) extra_diagnostics: Vec<(EntityId, String)>,
    pub(crate) mixer_asset: Option<MixerAsset>,
    pub(crate) mixer_log: Vec<String>,
    pub(crate) video_owner: u64,
    pub network: crate::net::NetworkRuntime,
    // Staged scene-change records for the presenter; see stage_presentation_changes.
    presentation_changes: RefCell<Vec<SceneChange>>,
    // The presenter's per-graph journal cursors, revived whenever a scene set
    // changes (epoch, next id); released implicitly when the graph drops.
    presentation_readers: RefCell<(u64, Vec<ChangeReaderId>)>,
}

impl Runtime {
    pub fn new() -> Result<Self, RuntimeError> {
        Self::with_job_system(shared_job_system())
    }

    pub fn with_job_system(job_system: Arc<JobSystem>) -> Result<Self, RuntimeError> {
        Ok(Self {
            scenes: Vec::new(),
            active_scene: None,
            persistent: Vec::new(),
            persistent_entities: Vec::new(),
            persistent_character_controllers: Vec::new(),
            persistent_audio_sources: Vec::new(),
            persistent_animators: Vec::new(),
            pending_play_on_awake: Vec::new(),
            dynamic_entity_floor: 1,
            character_states: HashMap::new(),
            default_character_state: CharacterController::default(),
            script_view: Vec::new(),
            pending_scripts: false,
            physics: PhysicsRuntimeWorld::new(),
            particles: ParticleRuntimeWorld::new(),
            particles_2d: ParticleRuntimeWorld2D::new(),
            trails: TrailRuntimeWorld::new(),
            navigation: NavigationRuntimeWorld::new(NavMesh::default()),
            terrain: TerrainWorld::new(),
            audio: AudioWorld::new(),
            cooked_audio_roots: Vec::new(),
            pending_audio_streams: Vec::new(),
            animation: AnimationWorld::new(),
            timeline: TimelineWorld::new(),
            animator_child_bindings: BTreeMap::new(),
            skeleton_ik_chains: BTreeMap::new(),
            input: InputState::with_default_axes(),
            render: RenderWorld::default(),
            ui_screen_size: None,
            imgui: crate::canvas::ImguiState::default(),
            gpu_renderer: None,
            pending_ui_clicks: Vec::new(),
            ui_pressed_button: None,
            project_identity: ProjectIdentity::default(),
            physics_settings: None,
            physics_2d_settings: None,
            physics_setting_diagnostics: Vec::new(),
            quality_settings: QualitySettings::default(),
            graphics_settings: None,
            pipeline_assets: Vec::new(),
            collision_payloads: HashMap::new(),
            collision_payloads_2d: HashMap::new(),
            callbacks: None,
            animator_script_callbacks: None,
            script_batch_dispatch_installed: false,
            script_batch_handles: Vec::new(),
            script_batch_deltas: Vec::new(),
            fixed_timestep: DEFAULT_FIXED_TIMESTEP,
            maximum_delta_time: DEFAULT_MAXIMUM_DELTA_TIME,
            time_scale: 1.0,
            accumulator: 0.0,
            published_time: 0.0,
            first_tick: true,
            is_shutdown: false,
            destroy_handle: None,
            destroy_channel: None,
            player_loop: PlayerLoop::new(),
            pending_physics_messages: None,
            job_system,
            extra_diagnostics: Vec::new(),
            mixer_asset: None,
            mixer_log: Vec::new(),
            video_owner: crate::video::next_video_runtime_owner(),
            network: crate::net::NetworkRuntime::new(),
            presentation_changes: RefCell::new(Vec::new()),
            presentation_readers: RefCell::new((0, Vec::new())),
        })
    }

    pub fn job_system(&self) -> &JobSystem {
        &self.job_system
    }

    /// The identity that owns this runtime's video players.
    pub(crate) fn video_owner(&self) -> u64 {
        self.video_owner
    }

    pub fn last_animation_job_workers(&self) -> usize {
        self.animation.last_job_workers()
    }

    /// Load a scene from a cooked payload: the decoder validates the
    /// artifact before the live scene set changes, and the runtime
    /// materializes the cooked records into the scene graph and into the
    /// subsystem registrations. Returns the script count of the new scene.
    pub fn load_cooked_scene_bytes(&mut self, bytes: &[u8]) -> Result<usize, RuntimeError> {
        self.load_cooked_scene_bytes_with_hook(bytes, LoadSceneMode::Single, |_, f| f())?;
        Ok(self.scenes.last().map_or(0, |scene| scene.scripts().len()))
    }

    /// Load a scene file: a staged cooked payload is materialized directly and
    /// a Unity source scene is cooked with the production importer first, so
    /// the live world always comes from the cooked path. Returns the script
    /// count of the newly loaded scene.
    pub fn load_cooked_scene_file(&mut self, path: &Path) -> Result<usize, RuntimeError> {
        self.load_cooked_scene_file_with_hook(path, LoadSceneMode::Single, |_, f| f())?;
        Ok(self.scenes.last().map_or(0, |scene| scene.scripts().len()))
    }

    /// Cook a scene source and load it in the given mode, mirroring
    /// [`Runtime::load_cooked_scene_file`] for additive lifecycle tests.
    pub fn load_cooked_scene_file_with_mode(
        &mut self,
        path: &Path,
        mode: LoadSceneMode,
    ) -> Result<usize, RuntimeError> {
        self.load_cooked_scene_file_with_hook(path, mode, |_, f| f())
    }
    /// Load a scene file in the given mode, running `hook` around the
    /// scene-set change: a staged payload is validated and a source scene is
    /// cooked and validated first, so a bad file leaves the loaded scene set
    /// untouched.
    pub fn load_cooked_scene_file_with_hook<H>(
        &mut self,
        path: &Path,
        mode: LoadSceneMode,
        hook: H,
    ) -> Result<usize, RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        self.cooked_audio_roots = crate::runtime_audio::cooked_audio_roots(path);
        let file_bytes = std::fs::read(path).map_err(RuntimeError::Io)?;
        if file_bytes.starts_with(&COOKED_SCENE_MAGIC) {
            return self.load_cooked_scene_bytes_with_hook(&file_bytes, mode, hook);
        }
        let cooked = cook_scene_file_for_runtime(path)?;
        let entity_layers = crate::runtime_scene_layers::authored_entity_layers_for_source(path);
        let bytes = cooked
            .encode()
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        let loaded =
            self.load_cooked_scene_bytes_with_hook_and_layers(&bytes, mode, hook, entity_layers)?;
        // Object-reference animation curves still name project GUIDs; index the
        // source tree beside the cooked payload so mid-play sprite swaps and
        // unresolved-reference diagnostics keep working for hosts that cook
        // from a live project path.
        self.register_sprite_asset_root(path);
        // Pipeline assets (quality/graphics) may be absent from a freshly
        // cooked payload; merge any still missing from the project tree.
        self.enrich_cooked_load_from_source(path);
        Ok(loaded)
    }

    /// Load a scene path for hosts and tests: a staged cooked payload is
    /// materialized directly; a Unity source scene is cooked first so the
    /// live world always comes from the cooked path. Returns the script
    /// count of the newly loaded scene.
    pub fn load_scene(&mut self, path: &Path) -> Result<usize, RuntimeError> {
        self.load_scene_with_hook(path, LoadSceneMode::Single, |_, f| f())?;
        Ok(self.scenes.last().map_or(0, |scene| scene.scripts().len()))
    }

    /// Load a scene path in the given mode (see [`Runtime::load_scene`]).
    pub fn load_scene_with_mode(
        &mut self,
        path: &Path,
        mode: LoadSceneMode,
    ) -> Result<usize, RuntimeError> {
        self.load_scene_with_hook(path, mode, |_, f| f())
    }

    /// Load a scene path, running `hook` around the scene-set change.
    pub fn load_scene_with_hook<H>(
        &mut self,
        path: &Path,
        mode: LoadSceneMode,
        hook: H,
    ) -> Result<usize, RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        self.load_cooked_scene_file_with_hook(path, mode, hook)
    }

    /// Load scene YAML (or a cooked payload) from memory without a filesystem
    /// path: used by hosts that download scene text or cooked bytes.
    pub fn load_scene_bytes_with_hook<H>(
        &mut self,
        bytes: &[u8],
        mode: LoadSceneMode,
        hook: H,
    ) -> Result<usize, RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        if bytes.starts_with(&COOKED_SCENE_MAGIC) {
            return self.load_cooked_scene_bytes_with_hook(bytes, mode, hook);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| RuntimeError::InvalidUtf8)?;
        let stream = unitas_asset::unity_yaml::parse(text)
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        let index = GuidIndex::default();
        let assembled = assemble_scene_with_index(&stream, &index)
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        let synthetic = Path::new("memory.unity");
        let cooked = cook_scene_from_stream("memory", &stream, &assembled, synthetic, Some(&index))
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        let entity_layers = assembled.entity_layers;
        let payload = cooked
            .encode()
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        self.load_cooked_scene_bytes_with_hook_and_layers(&payload, mode, hook, entity_layers)
    }

    /// Load a cooked payload in the given mode: `Single` replaces the
    /// loaded scene set, `Additive` keeps it and adds the payload.
    pub fn load_cooked_scene_bytes_with_mode(
        &mut self,
        bytes: &[u8],
        mode: LoadSceneMode,
    ) -> Result<usize, RuntimeError> {
        self.load_cooked_scene_bytes_with_hook(bytes, mode, |_, f| f())
    }

    /// Load a cooked payload, running `hook` around the scene-set change.
    /// The payload is decoded and validated first, so a corrupt artifact
    /// leaves the loaded scene set untouched.
    pub fn load_cooked_scene_bytes_with_hook<H>(
        &mut self,
        bytes: &[u8],
        mode: LoadSceneMode,
        hook: H,
    ) -> Result<usize, RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        self.load_cooked_scene_bytes_with_hook_and_layers(
            bytes,
            mode,
            hook,
            std::collections::BTreeMap::new(),
        )
    }

    /// Materialize the cooked records into the scene graph and into the
    /// subsystem registrations.
    pub(crate) fn materialize_cooked_scene(
        &mut self,
        cooked: &CookedScene,
        records: CookedSceneRecords,
        entity_base: u64,
        entity_layers: &std::collections::BTreeMap<EntityId, u32>,
        local_scene: Option<u32>,
    ) -> Result<(LoadedScene, Vec<(EntityId, u32)>), RuntimeError> {
        let CookedSceneRecords {
            graph,
            script_bindings,
            scripts,
            physics,
            bodies: descs,
            collider_diagnostics,
        } = records;
        let mut graph = graph;
        graph.shift_entity_ids(entity_base);
        let mut ui = crate::runtime_cooked::ui_from_cooked(cooked);
        ui.shift_entity_ids(entity_base);
        let ui = UiComponents::new(ui);
        let scripts = shift_scene_scripts(scripts, entity_base);
        let (bodies, body_offsets, body_colliders) = shift_scene_bodies(&descs, entity_base);
        let entity_layers =
            crate::runtime_cooked::entity_layers_from_assembled(entity_layers, entity_base);
        let character_controllers =
            self.register_scene_character_controllers(&physics, entity_base);
        let render = crate::runtime_cooked::render_from_cooked(cooked);
        let baked_render = crate::runtime_cooked::baked_render_inputs_from_cooked(cooked);
        let mut diagnostics = self.collect_initial_scene_diagnostics(
            &physics,
            collider_diagnostics,
            &render,
            entity_base,
            &graph,
            &baked_render,
        );
        crate::runtime_cooked::register_scene_lights_2d(self, cooked, entity_base);
        let audio_sources = self.register_scene_audio_sources(
            crate::runtime_cooked::audio_from_cooked(&cooked.audio),
            entity_base,
            &graph,
            &mut diagnostics,
        );
        self.register_cooked_audio_clips(&cooked.audio, entity_base, &mut diagnostics);
        crate::runtime_cooked::register_reverb_zones(self.audio_mut(), cooked, entity_base, &graph);
        self.register_scene_post_volumes(cooked, entity_base);
        let rigidbodies = collect_scene_rigidbodies(&physics, entity_base);
        self.register_scene_bodies_in_local_world(&bodies, &descs, &rigidbodies, local_scene)?;
        let terrains = crate::runtime_cooked::terrain_bindings_from_cooked(cooked);
        self.register_scene_terrains(&terrains, entity_base, &graph, &mut diagnostics);
        self.register_scene_navigation(
            &crate::runtime_cooked::navigation_from_cooked(cooked),
            entity_base,
            &graph,
        );
        // The 2D world is one global world: the scene that loads owns it,
        // so the previous scene's 2D bodies do not survive this load.
        self.physics.clear_2d();
        attach_scene_physics_2d(
            &mut self.physics,
            &graph,
            &crate::runtime_cooked::physics_2d_from_cooked(
                &cooked.colliders_2d,
                &cooked.effectors_2d,
                &cooked.rigidbodies_2d,
            ),
            entity_base,
        );
        let particles = self.register_scene_particles(
            &crate::runtime_cooked::particles_from_cooked(&cooked.particles),
            entity_base,
        );
        let trails = self.register_scene_trails(
            &crate::runtime_cooked::trails_from_cooked(&cooked.trails),
            entity_base,
        );
        let animators = self.register_cooked_scene_animators(
            &crate::runtime_cooked::animators_from_cooked(&cooked.animators),
            &cooked.animators,
            entity_base,
            &graph,
            &mut diagnostics,
        );
        diagnostics.extend(self.populate_cooked_tilemaps(&cooked.tilemaps, entity_base));
        let entity_count = graph.len() as u64;
        let rigid_bodies = rigidbodies.keys().copied().collect();
        let cameras = render
            .cameras
            .iter()
            .map(|camera| EntityId::new(entity_base + camera.entity.as_u64()))
            .collect();
        let urp_overlay_cameras = script_bindings
            .iter()
            .filter(|binding| {
                binding.guid.trim() == URP_ADDITIONAL_CAMERA_DATA_SCRIPT_GUID
                    && binding
                        .fields
                        .get("m_RenderType")
                        .is_some_and(|value| value == "1")
            })
            .map(|binding| EntityId::new(entity_base + binding.entity.as_u64()))
            .collect();
        let name = cooked.scene_name.clone();
        let change_readers = SceneChangeReaders::register(&mut graph);
        Ok((
            LoadedScene {
                name,
                graph,
                change_readers,
                scripts,
                bodies,
                body_offsets,
                body_colliders,
                character_controllers,
                audio_sources,
                animators,
                particles,
                trails,
                ui,
                diagnostics,
                entity_base,
                entity_count,
                rigid_bodies,
                cameras,
                urp_overlay_cameras,
            },
            entity_layers,
        ))
    }

    fn register_scene_character_controllers(
        &mut self,
        physics: &[PhysicsBinding],
        entity_base: u64,
    ) -> Vec<(EntityId, CharacterControllerComponent)> {
        let character_controllers = collect_character_controllers(physics, entity_base);
        for (entity, config) in &character_controllers {
            self.character_states
                .insert(*entity, controller_from_component(Some(*entity), config));
        }
        character_controllers
    }

    /// Merge pipeline assets still missing after cook-from-project materialization.
    /// Clip GUIDs and material RGBA travel in the cooked payload (v2+).
    fn enrich_cooked_load_from_source(&mut self, path: &Path) {
        merge_missing_pipeline_assets(
            &mut self.pipeline_assets,
            &self.quality_settings,
            self.graphics_settings.as_ref(),
            path,
        );
    }

    /// Hand every baked audio clip to the audio world, so a cooked scene
    /// plays the samples the payload carries instead of resolving a source
    /// audio file.
    fn register_cooked_audio_clips(
        &mut self,
        audio: &[CookedAudio],
        entity_base: u64,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        for source in audio {
            let entity = EntityId::new(entity_base + source.entity);
            if let Some(artifact) = crate::runtime_cooked::streamed_audio_artifact(source) {
                self.register_cooked_streamed_audio(entity, artifact, diagnostics);
                continue;
            }
            let CookedAudioClip::Baked {
                channels,
                sample_rate,
                samples,
            } = &source.clip
            else {
                continue;
            };
            let clip = AudioClip::new(
                *channels,
                *sample_rate,
                samples
                    .iter()
                    .map(|sample| f32::from(*sample) / 32768.0)
                    .collect(),
            );
            let clip_id = self.audio.register_clip(clip);
            self.audio.set_source_clip(entity, Some(clip_id));
        }
    }

    fn collect_initial_scene_diagnostics(
        &mut self,
        physics: &[PhysicsBinding],
        collider_diagnostics: Vec<(EntityId, String)>,
        render: &RenderBinding,
        entity_base: u64,
        graph: &SceneGraph,
        baked_render: &BakedRenderInputs,
    ) -> Vec<(EntityId, String)> {
        let mut diagnostics = collect_material_diagnostics(physics, entity_base);
        diagnostics.extend(
            collider_diagnostics
                .into_iter()
                .map(|(entity, text)| (EntityId::new(entity_base + entity.as_u64()), text)),
        );
        diagnostics.extend(self.populate_render_world(
            render,
            entity_base,
            graph,
            None,
            Some(baked_render),
        ));
        diagnostics
    }

    pub(crate) fn finish_scene_load(
        &mut self,
        scene: LoadedScene,
        entity_layers: Vec<(EntityId, u32)>,
    ) -> Result<usize, RuntimeError> {
        self.scenes.push(scene);
        if self.active_scene.is_none() {
            self.active_scene = Some(self.scenes.len() - 1);
        }
        for (entity, layer) in entity_layers {
            let _ = self.navigation.set_entity_layer(entity, layer);
        }
        self.bind_navmesh_scene_geometry();
        self.accumulator = 0.0;
        self.first_tick = true;
        self.is_shutdown = false;
        self.refresh_script_view();
        Ok(self.scenes.len())
    }

    pub(crate) fn prepare_scene_load<H>(
        &mut self,
        mode: LoadSceneMode,
        settings: &DiscoveredProject,
        hook: &mut H,
    ) where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        match mode {
            LoadSceneMode::Single => {
                self.unload_all_scenes(hook);
                self.physics.clear_2d();
                self.apply_project_settings(settings);
            }
            LoadSceneMode::Additive => {
                if self.scenes.is_empty() {
                    self.apply_project_settings(settings);
                }
            }
        }
    }

    fn register_scene_audio_sources(
        &mut self,
        audio_bindings: Vec<(EntityId, AudioSourceComponent)>,
        entity_base: u64,
        graph: &SceneGraph,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) -> Vec<(EntityId, AudioSourceComponent)> {
        let mut audio_sources = Vec::with_capacity(audio_bindings.len());
        for (entity, comp) in audio_bindings {
            let shifted = EntityId::new(entity_base + entity.as_u64());
            self.audio.ensure_source(shifted);
            self.audio.set_volume(shifted, comp.volume);
            self.audio.set_pitch(shifted, comp.pitch);
            self.audio.set_looping(shifted, comp.looping);
            self.audio.set_play_on_awake(shifted, comp.play_on_awake);
            self.audio.set_priority(shifted, comp.priority);
            self.audio.set_spatial_blend(shifted, comp.spatial_blend);
            self.audio.set_min_distance(shifted, comp.min_distance);
            self.audio.set_max_distance(shifted, comp.max_distance);
            self.audio.set_mute(shifted, comp.mute);
            if let Some(world_transform) = graph.world_transform(shifted) {
                self.audio
                    .set_source_position(shifted, world_transform.translation);
            }
            if let Some(ref diag) = comp.clip_diagnostic {
                diagnostics.push((shifted, diag.clone()));
                self.audio.mark_source_unsupported_clip(shifted);
            } else if let Some(ref clip_path) = comp.clip_path {
                match self.audio.load_audio_file(clip_path) {
                    Ok(clip_id) => {
                        self.audio.set_source_clip(shifted, Some(clip_id));
                    }
                    Err(err) => {
                        diagnostics.push((
                            shifted,
                            format!(
                                "AudioSource on entity {} failed to load clip '{}': {err}",
                                shifted.as_u64(),
                                clip_path.display()
                            ),
                        ));
                        self.audio.mark_source_unsupported_clip(shifted);
                    }
                }
            }
            if comp.enabled && comp.play_on_awake {
                self.pending_play_on_awake.push(shifted);
            }
            audio_sources.push((shifted, comp));
        }
        audio_sources
    }

    fn register_scene_particles(
        &mut self,
        particles: &[ParticleBinding],
        entity_base: u64,
    ) -> Vec<EntityId> {
        let mut particle_entities = Vec::with_capacity(particles.len());
        for particle in particles {
            let entity = EntityId::new(entity_base + particle.entity.as_u64());
            let system = self.register_particle_system(
                entity,
                particle_seed(particle.entity),
                &particle.binding,
            );
            system.play();
            particle_entities.push(entity);
        }
        particle_entities
    }

    fn register_scene_trails(
        &mut self,
        trails: &[TrailBinding],
        entity_base: u64,
    ) -> Vec<EntityId> {
        let mut trail_entities = Vec::with_capacity(trails.len());
        for trail in trails {
            let entity = EntityId::new(entity_base + trail.entity.as_u64());
            self.register_trail(entity, &trail.binding);
            trail_entities.push(entity);
        }
        trail_entities
    }

    pub fn unload_scene(&mut self, name: &str) -> Result<(), RuntimeError> {
        self.unload_scene_with_hook(name, |_, f| f())
    }

    pub fn unload_scene_with_hook<H>(&mut self, name: &str, mut hook: H) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let index = match self.scenes.iter().position(|scene| scene.name == name) {
            Some(index) => index,
            None => return Err(RuntimeError::SceneNotFound(name.to_string())),
        };
        let mut scene = self.scenes.remove(index);
        scene.change_readers.release(&mut scene.graph);
        self.remove_scene_render_handles(&scene);
        self.teardown_scene(&scene, &mut hook);
        for body in &scene.bodies {
            self.physics.world_3d_mut().remove_body(*body);
        }
        for entity in &scene.particles {
            self.particles.remove_system(*entity);
        }
        for entity in &scene.trails {
            self.trails.remove_trail(*entity);
        }
        self.trails.rebuild_draw_list();
        for (entity, _) in &scene.character_controllers {
            if !self.persistent_entities.contains(entity) {
                self.character_states.remove(entity);
            }
        }
        for (entity, _) in &scene.audio_sources {
            if !self.persistent_entities.contains(entity) {
                self.pending_play_on_awake.retain(|e| e != entity);
                self.audio.stop(*entity);
                self.audio.remove_source(*entity);
            }
        }
        for entity in &scene.animators {
            if !self.persistent_entities.contains(entity)
                && !self.persistent_animators.contains(entity)
            {
                self.animation.remove_animator(*entity);
            }
        }
        match self.active_scene {
            Some(active) if active == index => {
                self.active_scene = if self.scenes.is_empty() {
                    None
                } else {
                    Some(index.min(self.scenes.len() - 1))
                };
            }
            Some(active) if active > index => self.active_scene = Some(active - 1),
            _ => {}
        }
        self.refresh_script_view();
        Ok(())
    }

    pub fn scene_count(&self) -> usize {
        self.scenes.len()
    }

    pub fn scene_name(&self, index: usize) -> Option<&str> {
        self.scenes.get(index).map(|scene| scene.name.as_str())
    }

    pub fn scene(&self, index: usize) -> Option<&LoadedScene> {
        self.scenes.get(index)
    }

    pub fn set_active_scene(&mut self, index: usize) -> Result<(), RuntimeError> {
        if index >= self.scenes.len() {
            return Err(RuntimeError::InvalidSceneIndex(index));
        }
        self.active_scene = Some(index);
        self.refresh_script_view();
        Ok(())
    }

    pub fn active_scene_index(&self) -> Option<usize> {
        self.active_scene
    }

    fn detach_scene_animator_for_persistence(&mut self, entity: EntityId) -> bool {
        for scene in &mut self.scenes {
            if let Some(anim_index) = scene.animators.iter().position(|id| *id == entity) {
                let entry = scene.animators.remove(anim_index);
                if !self.persistent_animators.contains(&entry) {
                    self.persistent_animators.push(entry);
                }
                return true;
            }
        }
        false
    }

    fn detach_scene_components_for_persistence(&mut self, entity: EntityId) -> bool {
        let mut found = false;
        for scene in &mut self.scenes {
            if let Some(idx) = scene.scripts.iter().position(|s| s.entity == entity) {
                self.persistent.push(scene.scripts.remove(idx));
                found = true;
                break;
            }
        }
        for scene in &mut self.scenes {
            if let Some(idx) = scene.bodies.iter().position(|b| *b == entity) {
                scene.bodies.remove(idx);
                scene.body_offsets.retain(|(id, _)| *id != entity);
                found = true;
                break;
            }
        }
        for scene in &mut self.scenes {
            if let Some(idx) = scene
                .character_controllers
                .iter()
                .position(|(id, _)| *id == entity)
            {
                self.persistent_character_controllers
                    .push(scene.character_controllers.remove(idx));
                found = true;
                break;
            }
        }
        for scene in &mut self.scenes {
            if let Some(idx) = scene.audio_sources.iter().position(|(id, _)| *id == entity) {
                self.persistent_audio_sources
                    .push(scene.audio_sources.remove(idx));
                found = true;
                break;
            }
        }
        found
    }

    pub fn dont_destroy_on_load(&mut self, entity: EntityId) -> Result<(), RuntimeError> {
        if self.persistent_entities.contains(&entity) {
            return Ok(());
        }
        let mut found = self.detach_scene_components_for_persistence(entity);
        if self.detach_scene_animator_for_persistence(entity) {
            found = true;
        }
        if !found && self.animation.entry(entity).is_some() {
            if !self.persistent_animators.contains(&entity) {
                self.persistent_animators.push(entity);
            }
            found = true;
        }
        if !found {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        self.persistent_entities.push(entity);
        self.refresh_script_view();
        Ok(())
    }

    pub fn is_persistent(&self, entity: EntityId) -> bool {
        self.persistent_entities.contains(&entity)
    }

    fn apply_project_settings(&mut self, settings: &DiscoveredProject) {
        self.physics.world_3d_mut().set_gravity(settings.gravity);
        self.fixed_timestep = settings.fixed_timestep;
        // A cook without InputManager leaves axes empty; that means Unity built-in
        // defaults; only a project with its own InputManager replaces them.
        if settings.axes.is_empty() {
            self.input = InputState::with_default_axes();
        } else {
            self.input.set_axes(settings.axes.clone());
        }
        self.input.reset();
        self.project_identity = settings.identity.clone();
        self.physics_settings = settings.physics.clone();
        self.physics_2d_settings = settings.physics_2d.clone();
        self.quality_settings = settings.quality.clone();
        self.graphics_settings = settings.graphics.clone();
        self.pipeline_assets = settings.pipeline_assets.clone();
        let mut diagnostics = Vec::new();
        if let Some(physics) = settings.physics.as_ref() {
            let matrix = layer_matrix_of(physics);
            self.physics.set_layer_collision_matrix_3d(&matrix);
            let solver = solver_settings_of(physics);
            self.physics.set_solver_settings_3d(solver);
            apply_physics3d_project_settings(self.physics.world_3d_mut(), physics);
            if !physics.auto_simulation {
                self.set_simulation_mode_3d(SimulationMode::Script);
            }
            diagnostics.extend(physics3d_setting_diagnostics(physics));
        }
        if let Some(values) = settings.physics_default_material.as_ref() {
            let material = material_of(values);
            self.physics.world_3d_mut().set_default_material(material);
        }
        if let Some(diagnostic) = settings.physics_default_material_diagnostic.as_ref() {
            diagnostics.push(
                ImportDiagnostic::new(
                    "ProjectSettings/DynamicsManager.asset",
                    "m_DefaultMaterial",
                    diagnostic.clone(),
                )
                .partially_usable(),
            );
        }
        let effective_2d = settings.physics_2d.clone().unwrap_or_default();
        apply_physics2d_project_settings(self.physics.world_2d_mut(), &effective_2d);
        if let Some(values) = settings.physics_2d_default_material.as_ref() {
            apply_physics2d_default_material(self.physics.world_2d_mut(), values);
        }
        if let Some(diagnostic) = settings.physics_2d_default_material_diagnostic.as_ref() {
            diagnostics.push(
                ImportDiagnostic::new(
                    "ProjectSettings/Physics2DSettings.asset",
                    "m_DefaultMaterial",
                    diagnostic.clone(),
                )
                .partially_usable(),
            );
        }
        diagnostics.extend(physics2d_setting_diagnostics(&effective_2d));
        self.physics_setting_diagnostics = diagnostics;
    }

    pub fn physics_project_settings(&self) -> Option<&PhysicsProjectSettings> {
        self.physics_settings.as_ref()
    }

    pub fn physics_2d_project_settings(&self) -> Option<&Physics2DProjectSettings> {
        self.physics_2d_settings.as_ref()
    }

    pub fn physics_setting_diagnostics(&self) -> &[ImportDiagnostic] {
        &self.physics_setting_diagnostics
    }

    pub fn quality_settings(&self) -> &QualitySettings {
        &self.quality_settings
    }

    pub fn quality_level_for_target(&self, target_group_id: &str) -> Option<&QualityLevel> {
        let index = self
            .quality_settings
            .per_platform_default_quality
            .iter()
            .find_map(|(platform, level_index)| {
                (platform == target_group_id).then_some(*level_index)
            })
            .unwrap_or(self.quality_settings.current_quality);
        self.quality_settings.levels.get(index)
    }

    pub fn graphics_settings(&self) -> Option<&GraphicsSettings> {
        self.graphics_settings.as_ref()
    }

    pub fn render_pipeline_assets(&self) -> &[ImportedRenderPipelineAsset] {
        &self.pipeline_assets
    }

    pub fn render_pipeline_report(&self) -> RenderPipelineReport {
        let mut levels = Vec::with_capacity(self.quality_settings.levels.len());
        let mut unsupported = Vec::new();
        for (index, level) in self.quality_settings.levels.iter().enumerate() {
            let source = if level.custom_render_pipeline_guid.is_some() {
                PipelineSource::QualityOverride
            } else if self
                .graphics_settings
                .as_ref()
                .and_then(|settings| settings.custom_render_pipeline_guid())
                .is_some()
            {
                PipelineSource::GraphicsDefault
            } else {
                PipelineSource::BuiltInDefault
            };
            let pipeline = effective_render_pipeline(self, index);
            if let EffectiveRenderPipeline::Urp { asset } = &pipeline {
                self.report_urp_unsupported(index, &level.name, asset, &mut unsupported);
            }
            levels.push(QualityPipelineReport {
                level_index: index,
                name: level.name.clone(),
                source,
                pipeline,
            });
        }
        RenderPipelineReport {
            levels,
            unsupported,
        }
    }

    fn report_urp_unsupported(
        &self,
        level_index: usize,
        level_name: &str,
        asset: &UrpPipelineAsset,
        unsupported: &mut Vec<UnsupportedFeatureReport>,
    ) {
        let cameras = self.camera_names_with_overlay();
        let targets: Vec<(String, bool)> = if cameras.is_empty() {
            vec![(String::from("*"), false)]
        } else {
            cameras
        };
        let renderer = urp_renderer_data(self, asset);
        for (camera, is_overlay) in &targets {
            let deferred =
                renderer.is_some_and(|data| data.rendering_mode == UrpRenderingMode::Deferred);
            if deferred && asset.msaa_sample_count > 1 {
                unsupported.push(UnsupportedFeatureReport {
                    camera: camera.clone(),
                    level_index,
                    level_name: level_name.to_string(),
                    feature: UnsupportedRenderFeature::Msaa,
                    detail: format!(
                        "URP Deferred rendering does not use MSAA; the asset requests MSAA x{}",
                        asset.msaa_sample_count
                    ),
                });
            }
            if let Some(data) = renderer {
                match data.rendering_mode {
                    UrpRenderingMode::Deferred => {
                        unsupported.push(UnsupportedFeatureReport {
                            camera: camera.clone(),
                            level_index,
                            level_name: level_name.to_string(),
                            feature: UnsupportedRenderFeature::DeferredRendering,
                            detail: String::from(
                                "URP Deferred rendering is not implemented for this renderer",
                            ),
                        });
                    }
                    UrpRenderingMode::ForwardPlus => {
                        unsupported.push(UnsupportedFeatureReport {
                            camera: camera.clone(),
                            level_index,
                            level_name: level_name.to_string(),
                            feature: UnsupportedRenderFeature::ForwardPlusRendering,
                            detail: String::from(
                                "URP Forward+ rendering is not implemented for this renderer",
                            ),
                        });
                    }
                    _ => {}
                }
                if !data.renderer_feature_guids.is_empty() {
                    unsupported.push(UnsupportedFeatureReport {
                        camera: camera.clone(),
                        level_index,
                        level_name: level_name.to_string(),
                        feature: UnsupportedRenderFeature::RendererFeatures,
                        detail: format!(
                            "{} renderer feature reference(s) on the default renderer are not executed",
                            data.renderer_feature_guids.len()
                        ),
                    });
                }
            }
            if *is_overlay {
                unsupported.push(UnsupportedFeatureReport {
                    camera: camera.clone(),
                    level_index,
                    level_name: level_name.to_string(),
                    feature: UnsupportedRenderFeature::CameraStacking,
                    detail: String::from(
                        "URP overlay camera stacking is not implemented; the overlay camera does not composite",
                    ),
                });
            }
        }
    }

    fn camera_names_with_overlay(&self) -> Vec<(String, bool)> {
        let mut cameras = Vec::new();
        for scene in &self.scenes {
            for entity in &scene.cameras {
                let name = scene.graph.entity(*entity).map_or_else(
                    || format!("camera-{}", entity.as_u64()),
                    |entry| entry.name().to_string(),
                );
                let is_overlay = scene.urp_overlay_cameras.contains(entity);
                cameras.push((name, is_overlay));
            }
        }
        cameras
    }

    pub fn project_identity(&self) -> &ProjectIdentity {
        &self.project_identity
    }

    pub fn company_name(&self) -> Option<&str> {
        self.project_identity.company_name.as_deref()
    }

    pub fn product_name(&self) -> Option<&str> {
        self.project_identity.product_name.as_deref()
    }

    pub fn project_version(&self) -> Option<&str> {
        self.project_identity.bundle_version.as_deref()
    }

    fn unload_all_scenes<H>(&mut self, hook: &mut H)
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let mut scenes = std::mem::take(&mut self.scenes);
        self.active_scene = None;
        for scene in &mut scenes {
            scene.change_readers.release(&mut scene.graph);
        }
        self.presentation_readers.borrow_mut().1.clear();
        self.presentation_changes.borrow_mut().clear();
        for scene in &scenes {
            self.remove_scene_render_handles(scene);
        }
        for scene in &scenes {
            self.teardown_scene(scene, hook);
        }
        for scene in &scenes {
            for body in &scene.bodies {
                self.physics.world_3d_mut().remove_body(*body);
            }
            for entity in &scene.particles {
                self.particles.remove_system(*entity);
            }
            for entity in &scene.trails {
                self.trails.remove_trail(*entity);
            }
            self.trails.rebuild_draw_list();
            for (entity, _) in &scene.character_controllers {
                if !self.persistent_entities.contains(entity) {
                    self.character_states.remove(entity);
                }
            }
            for (entity, _) in &scene.audio_sources {
                if !self.persistent_entities.contains(entity) {
                    self.pending_play_on_awake.retain(|e| e != entity);
                    self.audio.stop(*entity);
                    self.audio.remove_source(*entity);
                }
            }
            for entity in &scene.animators {
                if !self.persistent_entities.contains(entity)
                    && !self.persistent_animators.contains(entity)
                {
                    self.animation.remove_animator(*entity);
                }
            }
        }
        if self.persistent_entities.is_empty() {
            self.dynamic_entity_floor = 1;
        }
    }

    fn teardown_scene<H>(&mut self, scene: &LoadedScene, hook: &mut H)
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let Some(callbacks) = self.callbacks else {
            return;
        };
        let (disable, destroy) = teardown_handles(&scene.scripts);
        self.fire_teardown(disable, destroy, callbacks, hook);
    }

    fn fire_teardown<H>(
        &mut self,
        disable: Vec<u64>,
        destroy: Vec<u64>,
        callbacks: Callbacks,
        hook: &mut H,
    ) where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        for handle in disable {
            hook(self, &mut || {
                (callbacks.on_disable)(handle);
            });
        }
        for handle in destroy {
            hook(self, &mut || {
                (callbacks.destroy)(handle);
            });
        }
    }

    pub(crate) fn next_entity_base(&self) -> u64 {
        let mut highest = self.dynamic_entity_floor.max(1);
        for scene in &self.scenes {
            highest = highest.max(scene.entity_base + scene.entity_count);
        }
        for entity in &self.persistent_entities {
            highest = highest.max(entity.as_u64() + 1);
        }
        highest
    }

    pub fn ensure_audio_source(&mut self, entity: u64) -> EntityId {
        let id = if entity == 0 {
            let allocated = self.next_entity_base();
            self.dynamic_entity_floor = allocated + 1;
            EntityId::new(allocated)
        } else {
            if entity >= self.dynamic_entity_floor {
                self.dynamic_entity_floor = entity + 1;
            }
            EntityId::new(entity)
        };
        self.audio.ensure_source(id);
        id
    }

    pub fn audio(&self) -> &AudioWorld {
        &self.audio
    }

    pub fn audio_mut(&mut self) -> &mut AudioWorld {
        &mut self.audio
    }

    pub fn mixer_diagnostics(&self) -> &[String] {
        &self.mixer_log
    }

    pub fn record_mixer_event(&mut self, line: String) {
        self.mixer_log.push(line);
    }

    pub fn load_mixer_asset(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            format!(
                "mixer asset '{}' could not be read: {error}",
                path.display()
            )
        })?;
        let asset = parse_mixer(&text).map_err(|error| {
            format!(
                "mixer asset '{}' could not be parsed: {error}",
                path.display()
            )
        })?;
        let graph = MixGraph::from_desc(mixer_desc_from_asset(&asset))
            .map_err(|error| format!("mixer graph could not be built: {error}"))?;
        let groups = graph.group_names().len();
        let snapshots = graph.snapshot_names().len();
        let parameters = graph.exposed_names().len();
        self.audio.set_mixer(graph);
        self.mixer_asset = Some(asset);
        self.mixer_log.push(format!(
            "[audio-mixer] loaded={} groups={groups} snapshots={snapshots} parameters={parameters}",
            path.display()
        ));
        Ok(())
    }

    pub fn transition_mixer_snapshot(&mut self, name: &str, seconds: f32) -> Result<(), String> {
        self.audio
            .mixer_mut()
            .transition_to_snapshot(name, seconds)
            .map_err(|error| error.to_string())?;
        let entries = self
            .mixer_asset
            .as_ref()
            .and_then(|asset| asset.snapshots.iter().find(|item| item.name == name))
            .map(|snapshot| snapshot.entries.clone())
            .unwrap_or_default();
        for entry in &entries {
            let lowpass = match entry.lowpass_cutoff_hz {
                Some(cutoff) => format!("{cutoff}"),
                None => "none".to_string(),
            };
            self.mixer_log.push(format!(
                "[audio-mixer] snapshot={name} transition={seconds}s group={} lowpass={lowpass}",
                entry.group
            ));
        }
        if entries.is_empty() {
            self.mixer_log.push(format!(
                "[audio-mixer] snapshot={name} transition={seconds}s group=none lowpass=none"
            ));
        }
        Ok(())
    }

    pub fn physics_mut(&mut self) -> &mut PhysicsRuntimeWorld {
        &mut self.physics
    }

    pub fn particles_mut(&mut self) -> &mut ParticleRuntimeWorld {
        &mut self.particles
    }

    pub fn register_particle_system(
        &mut self,
        entity: EntityId,
        seed: u64,
        binding: &ParticleSystemBinding,
    ) -> &mut ParticleSystem {
        self.particles.register_binding(entity, seed, binding)
    }

    pub fn particle_draw_list(&self) -> &[ParticleDrawItem] {
        self.particles.draw_list()
    }

    pub fn trails(&self) -> &TrailRuntimeWorld {
        &self.trails
    }

    pub fn trails_mut(&mut self) -> &mut TrailRuntimeWorld {
        &mut self.trails
    }

    pub fn register_trail(
        &mut self,
        entity: EntityId,
        binding: &TrailRendererBinding,
    ) -> &mut Trail {
        self.trails.register_binding(entity, binding)
    }

    pub fn trail_draw_list(&self) -> &[TrailDrawItem] {
        self.trails.draw_list()
    }

    pub fn particles_2d_mut(&mut self) -> &mut ParticleRuntimeWorld2D {
        &mut self.particles_2d
    }

    pub fn navigation_mut(&mut self) -> &mut NavigationRuntimeWorld {
        &mut self.navigation
    }

    pub fn terrain(&self) -> &TerrainWorld {
        &self.terrain
    }

    pub fn terrain_mut(&mut self) -> &mut TerrainWorld {
        &mut self.terrain
    }

    fn step_trails(&mut self, delta_time: f32) {
        let entities = self.trails.trail_entities();
        let mut positions = BTreeMap::new();
        for entity in entities {
            if let Some(transform) = self.entity_transform(entity) {
                positions.insert(entity, transform.translation);
            }
        }
        self.trails.step_all(delta_time, &positions);
    }

    pub fn audio_source_config(&self, entity: EntityId) -> Option<&AudioSourceComponent> {
        for scene in &self.scenes {
            if let Some((_, config)) = scene.audio_sources.iter().find(|(id, _)| *id == entity) {
                return Some(config);
            }
        }
        self.persistent_audio_sources
            .iter()
            .find(|(id, _)| *id == entity)
            .map(|(_, config)| config)
    }

    fn drain_pending_play_on_awake(&mut self) {
        self.sync_audio_source_positions();
        self.sync_audio_listener();
        let pending = std::mem::take(&mut self.pending_play_on_awake);
        for entity in pending {
            if self.audio.source_state(entity) == AudioSourceState::Stopped {
                self.audio.play(entity, false);
            }
        }
    }

    pub fn set_callbacks(&mut self, callbacks: Callbacks) {
        self.script_batch_dispatch_installed = !std::ptr::fn_addr_eq(
            callbacks.script_batch_dispatch,
            per_phase_script_dispatch as extern "C" fn(u32, usize, usize, u64),
        );
        self.callbacks = Some(callbacks);
    }

    pub fn set_script_batch_dispatch(&mut self, batch: extern "C" fn(u32, usize, usize, u64)) {
        self.script_batch_dispatch_installed = true;
        self.callbacks
            .get_or_insert_with(Callbacks::default)
            .script_batch_dispatch = batch;
    }

    pub fn set_animator_script_callbacks(&mut self, callbacks: AnimatorScriptCallbacks) {
        self.animator_script_callbacks = Some(callbacks);
    }

    pub fn animator_script_callbacks(&self) -> Option<AnimatorScriptCallbacks> {
        self.animator_script_callbacks
    }

    pub fn player_loop(&self) -> &PlayerLoop {
        &self.player_loop
    }

    pub fn player_loop_tree(&self) -> &PlayerLoopSystem {
        self.player_loop.root()
    }

    pub fn set_player_loop_tree(&mut self, tree: PlayerLoopSystem) -> Result<(), PlayerLoopError> {
        self.player_loop.set_root(tree)
    }

    pub fn register_player_loop_custom_system(
        &mut self,
        name: &str,
        type_name: &str,
        anchor_type: &str,
        position: CustomSystemPosition,
        callback: PlayerLoopCallback,
        user_data: u64,
    ) -> Result<(), PlayerLoopError> {
        self.player_loop.register_custom_system(
            name,
            type_name,
            anchor_type,
            position,
            callback,
            user_data,
        )
    }

    pub fn unregister_player_loop_custom_system(&mut self, type_name: &str) -> bool {
        self.player_loop.unregister_custom_system(type_name)
    }

    /// The generation that changes when a runtime sprite's texture is
    /// replaced, so a caller can tell that new pixels reached the sprite.
    pub fn sprite_texture_generation(&self) -> u64 {
        self.sprite_generation()
    }

    pub fn tick(&mut self, delta_seconds: f64) -> Result<(), RuntimeError> {
        self.tick_with_hook(delta_seconds, |_, f| f())
    }

    pub fn tick_with_hook<H>(&mut self, delta_seconds: f64, hook: H) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        if self.is_shutdown {
            return Err(RuntimeError::AlreadyShutdown);
        }
        self.adopt_destroy_channel();
        self.apply_destroy_requests();
        self.sweep_destroyed_entities();
        let result = self.tick_frame(delta_seconds, hook);
        self.drain_scene_changes();
        self.stage_presentation_changes();
        result
    }

    fn tick_frame<H>(&mut self, delta_seconds: f64, mut hook: H) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        self.recompute_dirty_scene_transforms();
        self.feed_animation_visibility();
        if self.first_tick {
            self.first_tick = false;
            if let Some(callbacks) = self.callbacks {
                self.init_pending_scripts(callbacks, &mut hook);
            }
            self.drain_pending_play_on_awake();
            self.refresh_script_view();
            // The first tick initializes scripts and runs no player-loop
            // phases, but the transport is not a script phase: the frame still
            // renders its sample budget, so the post-mix tap holds the mixed
            // signal and the sample clock follows the simulated clock from
            // the first frame on.
            self.advance_audio_transport(delta_seconds);
            return Ok(());
        }
        if self.pending_scripts {
            if let Some(callbacks) = self.callbacks {
                self.init_pending_scripts(callbacks, &mut hook);
            }
            self.refresh_script_view();
        }
        if !self.pending_play_on_awake.is_empty() {
            self.drain_pending_play_on_awake();
        }
        let scaled_delta = delta_seconds * self.time_scale;
        self.run_player_loop(scaled_delta, delta_seconds, &mut hook)?;
        Ok(())
    }

    fn recompute_dirty_scene_transforms(&mut self) {
        for scene in &mut self.scenes {
            scene.graph.recompute_dirty_transforms();
        }
    }

    fn run_player_loop<H>(
        &mut self,
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let plan = self.player_loop.plan();
        let frame = abi_profiler::begin_frame();
        let result = self.run_player_loop_steps(&plan, scaled_delta, delta_seconds, hook);
        abi_profiler::end_frame(frame);
        result
    }

    fn run_player_loop_steps<H>(
        &mut self,
        steps: &[PlayerLoopStep],
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        for step in steps {
            match step {
                PlayerLoopStep::Builtin(work) => {
                    self.run_player_loop_work(*work, scaled_delta, delta_seconds, hook)?;
                }
                PlayerLoopStep::Custom {
                    callback,
                    user_data,
                } => {
                    let callback = *callback;
                    let user_data = *user_data;
                    hook(self, &mut || {
                        callback(user_data, scaled_delta);
                    });
                    self.dispatch_physics_messages(hook);
                }
                PlayerLoopStep::Phase { name, steps } => {
                    let phase = abi_profiler::begin_phase(name);
                    let result =
                        self.run_player_loop_steps(steps, scaled_delta, delta_seconds, hook);
                    abi_profiler::end_phase(phase);
                    result?;
                }
                PlayerLoopStep::FixedPhase { steps } => {
                    self.run_fixed_update_phase(steps, scaled_delta, delta_seconds, hook)?;
                }
            }
        }
        Ok(())
    }

    fn run_fixed_update_phase<H>(
        &mut self,
        steps: &[PlayerLoopStep],
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        const EPSILON: f64 = 1e-9;
        let fixed_step = self.fixed_timestep;
        while self.accumulator >= fixed_step - EPSILON {
            self.run_player_loop_steps(steps, scaled_delta, delta_seconds, hook)?;
            self.dispatch_physics_messages(hook);
            self.accumulator -= fixed_step;
            if self.accumulator < 0.0 {
                self.accumulator = 0.0;
            }
        }
        Ok(())
    }

    fn invoke_script_delta_callback<H>(&mut self, kind: u32, delta: f64, hook: &mut H)
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let Some(callbacks) = self.callbacks else {
            return;
        };
        let handles = self.all_script_handles();
        self.script_batch_handles.clear();
        self.script_batch_handles.extend(handles);
        self.script_batch_deltas.clear();
        self.script_batch_deltas
            .resize(self.script_batch_handles.len(), delta);
        if self.script_batch_handles.is_empty() {
            return;
        }
        let len = self.script_batch_handles.len() as u64;
        let batch = callbacks.script_batch_dispatch;
        // A host that installed a custom batch dispatcher owns the per-frame dispatch;
        // without one the runtime drives the per-phase slots itself. The flag answers
        // that question because a function address comparison cannot: the wasm target
        // stores function pointers as table indices that do not compare equal for the
        // same function, so the comparison there always failed and the runtime called
        // the default no-op dispatcher instead of the per-phase slots.
        if !self.script_batch_dispatch_installed {
            let phase = match kind {
                SCRIPT_PHASE_FIXED_UPDATE => callbacks.fixed_update,
                SCRIPT_PHASE_UPDATE => callbacks.update,
                _ => callbacks.late_update,
            };
            for index in 0..self.script_batch_handles.len() {
                let handle = self.script_batch_handles[index];
                let phase_delta = self.script_batch_deltas[index];
                hook(self, &mut || phase(handle, phase_delta));
            }
            return;
        }
        let handles = self.script_batch_handles.as_ptr();
        let deltas = self.script_batch_deltas.as_ptr();
        hook(self, &mut || {
            batch(kind, handles as usize, deltas as usize, len);
        });
    }

    fn run_vfx_update(&mut self, scaled_delta: f64) {
        self.particles
            .step_all(scaled_delta as f32, Some(self.physics.world_3d()));
        self.particles_2d
            .step_all(scaled_delta as f32, Some(self.physics.world_2d()));
        self.step_trails(scaled_delta as f32);
        if scaled_delta >= 0.0 {
            let _ = self.navigation.step(scaled_delta);
            self.write_back_navigation_transforms();
        }
        if self.terrain.needs_heightfield_apply() {
            self.terrain.apply_heightfields(self.physics.world_3d_mut());
        }
        if self.terrain.needs_render_mesh_apply() {
            self.apply_terrain_render_meshes();
        }
        let _ = self.refresh_navmesh_surfaces();
    }

    fn run_player_loop_work<H>(
        &mut self,
        work: BuiltinWork,
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        match work {
            BuiltinWork::PlayerUpdateTime => {
                self.published_time += delta_seconds;
                self.accumulator = (self.accumulator + scaled_delta).min(self.maximum_delta_time);
            }
            BuiltinWork::SynchronizeInputs => self.input.begin_frame(scaled_delta),
            BuiltinWork::PhysicsFixedUpdate => self.run_physics_fixed_update_3d()?,
            BuiltinWork::Physics2DFixedUpdate => self.run_physics_fixed_update_2d(),
            BuiltinWork::PhysicsUpdateStep3D => self.run_physics_update_3d(scaled_delta, hook)?,
            BuiltinWork::Physics2DUpdateStep => self.run_physics_update_2d(scaled_delta, hook),
            BuiltinWork::ScriptRunBehaviourFixedUpdate => {
                self.invoke_script_delta_callback(
                    SCRIPT_PHASE_FIXED_UPDATE,
                    self.fixed_timestep,
                    hook,
                );
            }
            BuiltinWork::ScriptRunBehaviourUpdate => {
                self.invoke_script_delta_callback(SCRIPT_PHASE_UPDATE, scaled_delta, hook);
            }
            BuiltinWork::LegacyAnimationUpdate => {
                self.step_regular_animation_with_hook(scaled_delta, delta_seconds, hook);
            }
            BuiltinWork::LegacyFixedAnimationUpdate => self.step_fixed_animation_with_hook(hook),
            BuiltinWork::DirectorUpdate => self.step_timeline_directors(scaled_delta),
            BuiltinWork::DirectorDeferredEvaluate => self.apply_timeline_animation(),
            BuiltinWork::VFXUpdate => self.run_vfx_update(scaled_delta),
            BuiltinWork::UpdateAudio => {
                // The transport follows the unscaled clock: `Time.timeScale`
                // never changes audio pitch or playback rate. A frozen game
                // stops the mix through the gameplay pause instead.
                self.advance_audio_transport(delta_seconds);
            }
            BuiltinWork::UpdateCanvas => self.route_ui_pointer(),
            BuiltinWork::UpdateVideo => self.advance_all_video_players(delta_seconds),
            BuiltinWork::ScriptLateUpdate => {
                self.invoke_script_delta_callback(SCRIPT_PHASE_LATE_UPDATE, scaled_delta, hook);
            }
            BuiltinWork::InitPendingScripts if self.pending_scripts => {
                if let Some(callbacks) = self.callbacks {
                    self.init_pending_scripts(callbacks, hook);
                }
                self.refresh_script_view();
            }
            BuiltinWork::InitPendingScripts => {}
            BuiltinWork::NetworkUpdate => {
                self.network.tick(self.published_time);
                self.extra_diagnostics
                    .extend(self.network.drain_diagnostics());
            }
        }
        Ok(())
    }

    /// The frame's audio work: the source poses and the listener the mix
    /// reads, then the transport the frame's budget renders.
    ///
    /// The first tick runs no player-loop phases, so it runs this path
    /// directly: the transport is not a script phase, and every frame that
    /// advances time renders its samples.
    fn advance_audio_transport(&mut self, delta_seconds: f64) {
        self.sync_audio_source_positions();
        self.sync_audio_listener();
        self.update_audio_transport(delta_seconds);
    }

    /// Single-clock audio transport for one frame (U-3 contract). When an
    /// output producer owns this frame's mix (desktop device presenter or
    /// browser output), it flags the world through `defer_audio_to_producer`
    /// and the UpdateAudio phase leaves the clock frozen; the producer then
    /// mixes the frame budget through the one authoritative path. Without a
    /// producer (headless ticks, ABI tests, remote control), the runtime
    /// renders the frame's sample budget itself through the same mix path,
    /// so scheduled starts, looping, completion, and `dsp_time` stay
    /// identical to a produced frame. `timeScale` never gates this
    /// transport: `dspTime` follows emitted samples, and a zero scale
    /// pauses via `set_time_scale`'s gameplay pause instead.
    pub(crate) fn update_audio_transport(&mut self, delta_seconds: f64) {
        let rate = self.audio.transport_sample_rate();
        // The frame renders exactly the samples its delta buys, so a frame
        // that advances no time renders none and leaves the sample clock
        // where the last frame left it.
        let frames = if delta_seconds.is_finite() && delta_seconds > 0.0 {
            ((delta_seconds * f64::from(rate)).round() as usize).max(1)
        } else {
            0
        };
        if self.audio.audio_deferred() {
            return;
        }
        self.audio.mix_transport(frames);
    }

    /// Flags the audio world so this frame's transport mix belongs to the
    /// output producer (device presenter or browser output) instead of the
    /// next UpdateAudio phase. Producers call this when they will mix the
    /// frame budget themselves; the runtime keeps rendering the budget on
    /// frames where no producer claims it.
    pub fn defer_audio_to_producer(&mut self) {
        self.audio.set_audio_deferred(true);
    }

    fn record_contact_payload(&mut self, contact: &ContactEvent) {
        let (a, b) = (contact.a, contact.b);
        if !contact.is_2d
            && !contact.trigger
            && let Some(payload) = self.physics.world_3d().collision_payload(a, b).cloned()
        {
            self.collision_payloads
                .insert(ordered_pair(a.as_u64(), b.as_u64()), payload);
        }
        if contact.is_2d && !contact.trigger {
            self.collision_payloads_2d.insert(
                (a.as_u64(), b.as_u64()),
                CollisionPayload2D {
                    impulse: contact.contacts.iter().map(|p| p.normal_impulse).sum(),
                    relative_velocity: contact.relative_velocity,
                    contacts: contact.contacts.clone(),
                },
            );
        }
    }

    pub(crate) fn dispatch_physics_messages<H>(&mut self, hook: &mut H)
    where
        H: FnMut(&mut Self, &mut dyn FnMut()) + ?Sized,
    {
        let Some(messages) = self.pending_physics_messages.take() else {
            return;
        };
        let Some(callbacks) = self.callbacks else {
            return;
        };
        let mut contacts: Vec<ContactEvent> = messages
            .events
            .into_iter()
            .map(|event| ContactEvent {
                a: event.a,
                b: event.b,
                trigger: false,
                phase: event.phase,
                is_2d: false,
                contacts: Vec::new(),
                relative_velocity: [0.0; 2],
            })
            .collect();
        for event in messages.trigger_events {
            if self.entity_belongs_to_rigid_body(event.a)
                || self.entity_belongs_to_rigid_body(event.b)
            {
                contacts.push(ContactEvent {
                    a: event.a,
                    b: event.b,
                    trigger: true,
                    phase: event.phase,
                    is_2d: false,
                    contacts: Vec::new(),
                    relative_velocity: [0.0; 2],
                });
            }
        }
        contacts.extend(messages.contacts_2d);
        for contact in contacts {
            self.record_contact_payload(&contact);
            let (a, b) = (contact.a.as_u64(), contact.b.as_u64());
            let phase = contact_phase_code(contact.phase, contact.is_2d);
            if contact.trigger {
                hook(self, &mut || (callbacks.trigger)(a, b, phase));
            } else {
                hook(self, &mut || (callbacks.collision)(a, b, phase));
            }
        }
    }

    pub fn shutdown(&mut self) -> Result<(), RuntimeError> {
        self.shutdown_with_hook(|_, f| f())
    }

    pub fn shutdown_with_hook<H>(&mut self, mut hook: H) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        if self.is_shutdown {
            return Ok(());
        }
        self.is_shutdown = true;
        if let Some(callbacks) = self.callbacks {
            for index in (0..self.scenes.len()).rev() {
                let (disable, destroy) = teardown_handles(&self.scenes[index].scripts);
                self.fire_teardown(disable, destroy, callbacks, &mut hook);
            }
            let (disable, destroy) = teardown_handles(&self.persistent);
            self.fire_teardown(disable, destroy, callbacks, &mut hook);
        }
        self.pending_play_on_awake.clear();
        for scene in &mut self.scenes {
            scene.change_readers.release(&mut scene.graph);
        }
        for scene in &self.scenes {
            for (entity, _) in &scene.audio_sources {
                self.audio.stop(*entity);
                self.audio.remove_source(*entity);
            }
            for entity in &scene.animators {
                self.animation.remove_animator(*entity);
            }
        }
        for (entity, _) in &self.persistent_audio_sources {
            self.audio.stop(*entity);
            self.audio.remove_source(*entity);
        }
        for entity in &self.persistent_animators {
            self.animation.remove_animator(*entity);
        }
        Ok(())
    }

    pub fn scripts(&self) -> &[ScriptInstance] {
        &self.script_view
    }

    pub fn scene_graph(&self) -> Option<&SceneGraph> {
        self.active_scene
            .and_then(|index| self.scenes.get(index))
            .map(|scene| &scene.graph)
    }

    pub fn scene_graph_mut(&mut self) -> Option<&mut SceneGraph> {
        self.active_scene
            .and_then(|index| self.scenes.get_mut(index))
            .map(|scene| &mut scene.graph)
    }

    pub fn mark_destroyed(&mut self, entity: EntityId) -> Result<(), RuntimeError> {
        for scene in &mut self.scenes {
            if scene.graph.contains(entity) {
                return match scene.graph.mark_destroyed(entity) {
                    Ok(()) => Ok(()),
                    Err(_) => Err(RuntimeError::EntityNotFound(entity)),
                };
            }
        }
        Err(RuntimeError::EntityNotFound(entity))
    }

    fn adopt_destroy_channel(&mut self) {
        BOUND_DESTROY_CHANNEL.with(|cell| {
            let Some((handle, channel)) = cell.borrow_mut().take() else {
                return;
            };
            if let Some(current) = self.destroy_handle
                && current != handle
            {
                return;
            }
            self.destroy_handle = Some(handle);
            self.destroy_channel = Some(channel);
        });
    }

    fn apply_destroy_requests(&mut self) {
        let Some(channel) = self.destroy_channel.clone() else {
            return;
        };
        let requests = {
            let Ok(mut requests) = channel.lock() else {
                return;
            };
            std::mem::take(&mut *requests)
        };
        for entity in requests {
            let _ = self.mark_destroyed(entity);
        }
    }

    fn sweep_destroyed_entities(&mut self) {
        let mut swept_all = Vec::new();
        for scene in &mut self.scenes {
            let swept = scene.graph.sweep_destroyed();
            if !swept.is_empty() {
                scene.scripts.retain(|s| !swept.contains(&s.entity));
                scene.bodies.retain(|b| !swept.contains(b));
                scene.body_offsets.retain(|(id, _)| !swept.contains(id));
                swept_all.extend(swept);
            }
        }
        if !swept_all.is_empty() {
            self.persistent.retain(|s| !swept_all.contains(&s.entity));
            self.persistent_entities.retain(|e| !swept_all.contains(e));
            for entity in swept_all {
                self.physics.world_3d_mut().remove_body(entity);
            }
            self.refresh_script_view();
        }
    }

    fn drain_scene_changes(&mut self) {
        let mut world_changed = false;
        for scene in &mut self.scenes {
            let changes = scene.graph.read_changes(scene.change_readers.terrain);
            if !changes.is_empty() {
                world_changed = true;
            }
        }
        if world_changed {
            self.terrain.mark_heightfields_dirty();
        }
    }

    pub fn diagnostics(&self) -> Vec<(EntityId, &str)> {
        let mut items = Vec::new();
        for scene in &self.scenes {
            for (entity, msg) in &scene.diagnostics {
                items.push((*entity, msg.as_str()));
            }
        }
        for (entity, msg) in &self.extra_diagnostics {
            items.push((*entity, msg.as_str()));
        }
        for entity in self.animation.entities() {
            if let Some(diags) = self.animation.diagnostics(entity) {
                for msg in diags {
                    items.push((entity, msg.as_str()));
                }
            }
        }
        items
    }

    pub fn entity_diagnostics(&self, entity: EntityId) -> Vec<&str> {
        let mut items = Vec::new();
        for scene in &self.scenes {
            for (id, msg) in &scene.diagnostics {
                if *id == entity {
                    items.push(msg.as_str());
                }
            }
        }
        for (id, msg) in &self.extra_diagnostics {
            if *id == entity {
                items.push(msg.as_str());
            }
        }
        if let Some(diags) = self.animation.diagnostics(entity) {
            for msg in diags {
                items.push(msg.as_str());
            }
        }
        items
    }

    pub fn raycast(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
        layer_mask: u32,
        include_triggers: bool,
    ) -> Vec<QueryRecord> {
        self.records_from_hits(self.physics.world_3d().raycast_with_triggers(
            origin,
            direction,
            max_distance,
            layer_mask,
            include_triggers,
        ))
    }

    pub fn linecast(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
        layer_mask: u32,
        include_triggers: bool,
    ) -> Vec<QueryRecord> {
        let Some(direction) = normalized(direction) else {
            return Vec::new();
        };
        if max_distance.is_nan() || max_distance <= 0.0 {
            return Vec::new();
        }
        let end = [
            origin[0] + direction[0] * max_distance,
            origin[1] + direction[1] * max_distance,
            origin[2] + direction[2] * max_distance,
        ];
        self.records_from_hits(self.physics.world_3d().linecast(
            origin,
            end,
            layer_mask,
            include_triggers,
        ))
    }

    pub fn sphere_cast(
        &self,
        origin: [f64; 3],
        radius: f64,
        direction: [f64; 3],
        max_distance: f64,
        layer_mask: u32,
        include_triggers: bool,
    ) -> Vec<QueryRecord> {
        self.records_from_hits(self.physics.world_3d().sphere_cast(
            origin,
            radius,
            direction,
            max_distance,
            layer_mask,
            include_triggers,
        ))
    }

    pub fn box_cast(
        &self,
        origin: [f64; 3],
        half_extents: [f64; 3],
        direction: [f64; 3],
        max_distance: f64,
        layer_mask: u32,
        include_triggers: bool,
    ) -> Vec<QueryRecord> {
        self.records_from_hits(self.physics.world_3d().box_cast(
            origin,
            half_extents,
            direction,
            max_distance,
            layer_mask,
            include_triggers,
        ))
    }

    pub fn overlap_sphere(
        &self,
        center: [f64; 3],
        radius: f64,
        layer_mask: u32,
        include_triggers: bool,
    ) -> Vec<QueryRecord> {
        let mut records: Vec<QueryRecord> = self
            .physics
            .world_3d()
            .overlap_sphere_with_triggers(center, radius, layer_mask, include_triggers)
            .into_iter()
            .map(|entity| QueryRecord {
                entity: entity.as_u64(),
                distance: 0.0,
                point: self.physics.world_3d().position(entity).unwrap_or(center),
                normal: [0.0, 0.0, 0.0],
            })
            .collect();
        records.sort_by(|first, second| first.entity.cmp(&second.entity));
        records
    }

    pub fn accumulator(&self) -> f64 {
        self.accumulator
    }

    pub fn fixed_timestep(&self) -> f64 {
        self.fixed_timestep
    }

    pub fn set_fixed_timestep(&mut self, seconds: f64) -> bool {
        if !seconds.is_finite() || seconds <= 0.0 {
            return false;
        }
        self.fixed_timestep = seconds;
        true
    }

    pub fn solver_type(&self) -> SolverType {
        self.physics.world_3d().solver_type()
    }

    pub fn entity_has_rigidbody(&self, entity: EntityId) -> bool {
        self.scenes
            .iter()
            .any(|scene| scene.rigid_bodies.contains(&entity))
    }

    fn entity_belongs_to_rigid_body(&self, entity: EntityId) -> bool {
        if self.entity_has_rigidbody(entity) {
            return true;
        }
        self.scenes.iter().any(|scene| {
            let mut current = scene.graph.parent(entity);
            while let Some(parent) = current {
                if scene.rigid_bodies.contains(&parent) {
                    return true;
                }
                current = scene.graph.parent(parent);
            }
            false
        })
    }

    pub fn time_scale(&self) -> f64 {
        self.time_scale
    }

    pub fn set_time_scale(&mut self, time_scale: f64) {
        self.time_scale = time_scale;
        // A frozen game stops the mix the way a paused listener does, so the
        // sources report the gameplay-paused reason instead of running on.
        self.audio.set_time_scale_paused(time_scale == 0.0);
    }

    pub fn maximum_delta_time(&self) -> f64 {
        self.maximum_delta_time
    }

    pub fn set_maximum_delta_time(&mut self, seconds: f64) {
        self.maximum_delta_time = if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            DEFAULT_MAXIMUM_DELTA_TIME
        };
    }

    pub fn body_position(&self, entity: EntityId) -> Option<[f64; 3]> {
        if let Some(pos) = self.physics.position_of(entity) {
            return Some(pos);
        }
        if let Some(pos_2d) = self.physics.body_position_2d(entity) {
            let z = self
                .entity_transform(entity)
                .map_or(0.0, |t| f64::from(t.translation[2]));
            return Some([f64::from(pos_2d[0]), f64::from(pos_2d[1]), z]);
        }
        None
    }

    pub fn body_velocity(&self, entity: EntityId) -> Option<[f64; 3]> {
        self.physics.velocity_of(entity)
    }

    pub fn set_body_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), RuntimeError> {
        if self.physics.body_role_of(entity) == Some(BodyRole::Kinematic)
            && let Some(current) = self.physics.position_of(entity)
        {
            let body_delta = distance3(position, current);
            if body_delta > KINEMATIC_TRANSFORM_SNAP_LIMIT {
                let restores_graph = self.entity_transform(entity).is_some_and(|world| {
                    let graph = [
                        f64::from(world.translation[0]),
                        f64::from(world.translation[1]),
                        f64::from(world.translation[2]),
                    ];
                    let request_error = distance3(position, graph);
                    let current_error = distance3(current, graph);
                    request_error <= KINEMATIC_TRANSFORM_SNAP_LIMIT && request_error < current_error
                });
                if !restores_graph {
                    return Ok(());
                }
                return self.teleport_body_position(entity, position);
            }
        }
        self.physics.set_position(entity, position)?;
        let applied = self.physics.position_of(entity).unwrap_or(position);
        self.write_back_body_transform(entity, applied);
        Ok(())
    }

    pub fn teleport_body_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), RuntimeError> {
        self.physics.teleport_position(entity, position)?;
        self.write_back_body_transform(entity, position);
        Ok(())
    }

    pub fn move_body_position(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
    ) -> Result<(), RuntimeError> {
        self.physics.move_position(entity, position)?;
        self.write_back_body_transform(entity, position);
        Ok(())
    }

    pub fn collision_payload(&self, first: u64, second: u64) -> Option<&CollisionPayload> {
        self.collision_payloads.get(&ordered_pair(first, second))
    }

    pub fn collision_payload_2d(&self, first: u64, second: u64) -> Option<&CollisionPayload2D> {
        self.collision_payloads_2d
            .get(&(first, second))
            .or_else(|| self.collision_payloads_2d.get(&(second, first)))
    }

    pub fn set_body_velocity(
        &mut self,
        entity: EntityId,
        velocity: [f64; 3],
    ) -> Result<(), RuntimeError> {
        self.physics.set_velocity(entity, velocity)?;
        Ok(())
    }

    pub fn set_body_rotation(
        &mut self,
        entity: EntityId,
        rotation: [f64; 4],
    ) -> Result<(), RuntimeError> {
        self.physics.set_rotation(entity, rotation)?;
        self.write_back_body_rotation(entity, rotation);
        Ok(())
    }

    pub fn add_body_force(
        &mut self,
        entity: EntityId,
        force: [f64; 3],
        mode: ForceMode,
    ) -> Result<(), RuntimeError> {
        self.physics.add_force(entity, force, mode)?;
        Ok(())
    }

    pub fn teleport_body_rotation(
        &mut self,
        entity: EntityId,
        rotation: [f64; 4],
    ) -> Result<(), RuntimeError> {
        self.physics.teleport_rotation(entity, rotation)?;
        self.write_back_body_rotation(entity, rotation);
        Ok(())
    }

    pub fn body_role(&self, entity: EntityId) -> Option<BodyRole> {
        self.physics.body_role_of(entity)
    }

    pub fn body_is_dynamic(&self, entity: EntityId) -> bool {
        self.physics.body_role_of(entity) == Some(BodyRole::Dynamic)
    }

    pub fn character_controller_config(
        &self,
        entity: EntityId,
    ) -> Option<&CharacterControllerComponent> {
        for scene in &self.scenes {
            if let Some((_, config)) = scene
                .character_controllers
                .iter()
                .find(|(id, _)| *id == entity)
            {
                return Some(config);
            }
        }
        self.persistent_character_controllers
            .iter()
            .find(|(id, _)| *id == entity)
            .map(|(_, config)| config)
    }

    pub fn character_move(
        &mut self,
        request: CharacterMoveRequest,
    ) -> Result<MoveResult, RuntimeError> {
        let delta_seconds = if request.delta_seconds > 0.0 {
            request.delta_seconds
        } else {
            self.fixed_timestep
        };
        let mut controller = match request.entity {
            Some(entity) => self
                .character_states
                .get(&entity)
                .copied()
                .unwrap_or_default(),
            None => self.default_character_state,
        };
        controller.radius = request.radius;
        controller.height = request.height;
        controller.center = request.center;
        controller.slope_limit_deg = request.slope_limit_deg;
        controller.step_offset = request.step_offset;
        controller.skin_width = request.skin_width;
        controller.min_move_distance = if request.min_move_distance > 0.0 {
            request.min_move_distance
        } else if request.min_move_distance == 0.0 {
            0.001
        } else {
            request.min_move_distance
        };
        controller.layer_mask = request.layer_mask;
        controller.enabled = request.enabled;
        controller.excluded_entity = request.entity;

        let result = controller.move_character_with_dt(
            self.physics.world_3d(),
            request.position,
            request.motion,
            delta_seconds,
        )?;
        match request.entity {
            Some(entity) => {
                self.character_states.insert(entity, controller);
                self.write_back_entity_transform(entity, result.position);
            }
            None => {
                self.default_character_state = controller;
            }
        }
        Ok(result)
    }

    pub fn character_teleport(
        &mut self,
        entity: Option<EntityId>,
        position: [f64; 3],
    ) -> Result<[f64; 3], RuntimeError> {
        let mut controller = match entity {
            Some(id) => self.character_states.get(&id).copied().unwrap_or_default(),
            None => self.default_character_state,
        };
        let target = controller.teleport(position)?;
        match entity {
            Some(id) => {
                self.character_states.insert(id, controller);
                self.write_back_entity_transform(id, target);
            }
            None => {
                self.default_character_state = controller;
            }
        }
        Ok(target)
    }

    fn write_back_navigation_transforms(&mut self) {
        let entities = self.navigation.agent_entities();
        for entity in entities {
            if let Some(agent) = self.navigation.agent(entity)
                && agent.update_position
            {
                let pos = agent.position();
                self.write_back_entity_transform(entity, pos);
            }
        }
    }

    fn write_back_entity_transform(&mut self, entity: EntityId, world_pos: [f64; 3]) {
        for scene in &mut self.scenes {
            if scene.graph.entity(entity).is_none() {
                continue;
            }
            let world_translation = [
                world_pos[0] as f32,
                world_pos[1] as f32,
                world_pos[2] as f32,
            ];
            let local_translation = match scene
                .graph
                .parent(entity)
                .and_then(|parent| scene.graph.world_transform(parent))
            {
                Some(parent_world) => world_to_local_translation(&parent_world, world_translation),
                None => world_translation,
            };
            if let Some(transform) = scene.graph.transform_mut(entity) {
                transform.translation = local_translation;
            }
            return;
        }
    }

    pub(crate) fn sync_kinematic_transforms(&mut self) {
        for scene in &self.scenes {
            for (entity, offset) in &scene.body_offsets {
                let role = self.physics.body_role_of(*entity);
                if role != Some(BodyRole::Kinematic) {
                    continue;
                }
                let Some(world_transform) = scene.graph.world_transform(*entity) else {
                    continue;
                };
                let graph_pos = [
                    f64::from(world_transform.translation[0]) + f64::from(offset[0]),
                    f64::from(world_transform.translation[1]) + f64::from(offset[1]),
                    f64::from(world_transform.translation[2]) + f64::from(offset[2]),
                ];
                let should_update = match self.physics.position_of(*entity) {
                    Some(current) => {
                        (graph_pos[0] - current[0]).abs() > 1e-6
                            || (graph_pos[1] - current[1]).abs() > 1e-6
                            || (graph_pos[2] - current[2]).abs() > 1e-6
                    }
                    None => false,
                };
                if should_update {
                    let _ = self.physics.set_position(*entity, graph_pos);
                }
                let graph_rotation = normalize_rotation(world_transform.rotation);
                let graph_rotation = [
                    f64::from(graph_rotation[0]),
                    f64::from(graph_rotation[1]),
                    f64::from(graph_rotation[2]),
                    f64::from(graph_rotation[3]),
                ];
                let rotation_changed = match self.physics.rotation_of(*entity) {
                    Some(current) => !rotations_equivalent(current, graph_rotation),
                    None => false,
                };
                if rotation_changed {
                    let _ = self.physics.set_rotation(*entity, graph_rotation);
                }
            }
        }
    }

    fn write_back_body_transform(&mut self, entity: EntityId, world_pos: [f64; 3]) {
        for scene in &mut self.scenes {
            let Some((_, offset)) = scene
                .body_offsets
                .iter()
                .find(|(body_entity, _)| *body_entity == entity)
                .copied()
            else {
                continue;
            };
            let world_translation = [
                world_pos[0] as f32 - offset[0],
                world_pos[1] as f32 - offset[1],
                world_pos[2] as f32 - offset[2],
            ];
            let local_translation = match scene
                .graph
                .parent(entity)
                .and_then(|parent| scene.graph.world_transform(parent))
            {
                Some(parent_world) => world_to_local_translation(&parent_world, world_translation),
                None => world_translation,
            };
            if let Some(transform) = scene.graph.transform_mut(entity) {
                transform.translation = local_translation;
            }
            return;
        }
    }

    fn write_back_body_rotation(&mut self, entity: EntityId, world_rotation: [f64; 4]) {
        for scene in &mut self.scenes {
            if scene.graph.entity(entity).is_none() {
                continue;
            }
            let world = [
                world_rotation[0] as f32,
                world_rotation[1] as f32,
                world_rotation[2] as f32,
                world_rotation[3] as f32,
            ];
            let local = match scene
                .graph
                .parent(entity)
                .and_then(|parent| scene.graph.world_transform(parent))
            {
                Some(parent_world) => {
                    let parent = normalize_rotation(parent_world.rotation);
                    multiply_rotation([-parent[0], -parent[1], -parent[2], parent[3]], world)
                }
                None => world,
            };
            if let Some(transform) = scene.graph.transform_mut(entity) {
                transform.rotation = normalize_rotation(local);
            }
            return;
        }
    }

    pub(crate) fn write_back_dynamic_transforms(&mut self) {
        for scene in &mut self.scenes {
            for (entity, offset) in &scene.body_offsets {
                let role = self.physics.body_role_of(*entity);
                if role != Some(BodyRole::Dynamic) {
                    continue;
                }
                let Some(world_pos) = self.physics.position_of(*entity) else {
                    continue;
                };
                let world_translation = [
                    world_pos[0] as f32 - offset[0],
                    world_pos[1] as f32 - offset[1],
                    world_pos[2] as f32 - offset[2],
                ];
                let local_translation = match scene
                    .graph
                    .parent(*entity)
                    .and_then(|parent| scene.graph.world_transform(parent))
                {
                    Some(parent_world) => {
                        world_to_local_translation(&parent_world, world_translation)
                    }
                    None => world_translation,
                };
                if let Some(transform) = scene.graph.transform_mut(*entity) {
                    transform.translation = local_translation;
                }
            }
        }
    }

    pub fn is_shutdown(&self) -> bool {
        self.is_shutdown
    }

    pub(crate) fn entity_transform(&self, entity: EntityId) -> Option<Transform> {
        for scene in &self.scenes {
            if let Some(transform) = scene.graph.world_transform(entity) {
                return Some(transform);
            }
        }
        None
    }

    fn records_from_hits(&self, hits: Vec<QueryHit>) -> Vec<QueryRecord> {
        let mut records: Vec<QueryRecord> = hits
            .into_iter()
            .map(|hit| QueryRecord {
                entity: hit.entity.as_u64(),
                distance: hit.distance,
                point: hit.point,
                normal: hit.normal,
            })
            .collect();
        records.sort_by(|first, second| {
            first
                .distance
                .total_cmp(&second.distance)
                .then(first.entity.cmp(&second.entity))
        });
        records
    }
}

#[path = "runtime_project.rs"]
mod runtime_project;
pub(crate) use runtime_project::cooked_project_settings;

pub(crate) use runtime_project::{
    DiscoveredProject, build_script_instances, cook_scene_file_for_runtime,
    merge_missing_pipeline_assets, mixer_desc_from_asset, particle_seed, shift_scene_scripts,
    teardown_handles, world_to_local_translation,
};
#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
