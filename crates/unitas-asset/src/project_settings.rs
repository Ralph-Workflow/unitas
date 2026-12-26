use std::fmt;
use std::path::{Path, PathBuf};

pub(crate) use crate::project_settings_loader::parse_layer_collision_matrix;
use crate::scene_save;
use crate::unity_yaml::{Document, Header, Node, Stream, YamlError};

pub(crate) use crate::project_settings_parse::parse_script_execution_order;

pub use crate::project_settings_parse::{
    parse_audio_manager, parse_audio_manager_stream, parse_color_space, parse_color_space_stream,
    parse_dynamics_manager, parse_dynamics_manager_stream, parse_editor_build_settings,
    parse_editor_build_settings_stream, parse_editor_settings, parse_editor_settings_stream,
    parse_graphics_settings, parse_graphics_settings_stream, parse_input_manager,
    parse_input_manager_stream, parse_mono_manager, parse_mono_manager_stream,
    parse_nav_mesh_areas, parse_nav_mesh_areas_stream, parse_package_manager_settings,
    parse_package_manager_settings_stream, parse_physics2d_settings,
    parse_physics2d_settings_stream, parse_physics_manager, parse_physics_manager_stream,
    parse_player_settings, parse_player_settings_stream, parse_preset_manager,
    parse_preset_manager_stream, parse_quality_settings, parse_quality_settings_stream,
    parse_tag_manager, parse_tag_manager_stream, parse_time_manager, parse_time_manager_stream,
    parse_version_control_settings, parse_version_control_settings_stream,
    physics2d_setting_diagnostics, physics3d_setting_diagnostics, physics_setting_diagnostics,
};

pub const DEFAULT_FIXED_TIMESTEP: f64 = 0.02;
pub const DEFAULT_GRAVITY: [f64; 3] = [0.0, -9.81, 0.0];
pub const DEFAULT_GRAVITY_2D: [f64; 2] = [0.0, -9.81];
pub const DEFAULT_PHYSICS2D_VELOCITY_ITERATIONS: u32 = 8;
pub const DEFAULT_PHYSICS2D_POSITION_ITERATIONS: u32 = 3;
pub const DEFAULT_SHADOW_CASCADES: u32 = 1;
pub const DEFAULT_SHADOW_CASCADE2_SPLIT: f64 = 0.33333334;
pub const DEFAULT_SHADOW_CASCADE4_SPLIT: [f64; 3] = [0.06666667, 0.2, 0.46666667];

const DEFAULT_SOLVER_ITERATIONS: u32 = 6;
const DEFAULT_SOLVER_VELOCITY_ITERATIONS: u32 = 2;
const DEFAULT_BOUNCE_THRESHOLD: f64 = 2.0;
const DEFAULT_CONTACT_OFFSET: f64 = 0.01;
const DEFAULT_SLEEP_THRESHOLD: f64 = 0.005;
const DEFAULT_SLEEP_ANGULAR_THRESHOLD: f64 = 0.02;
const DEFAULT_MAX_ANGULAR_SPEED: f64 = 7.0;
const DEFAULT_MAX_DEPENETRATION_VELOCITY: f64 = 10.0;
const DEFAULT_AUTO_SYNC_TRANSFORMS: bool = true;
const DEFAULT_QUERIES_HIT_TRIGGERS: bool = true;
const DEFAULT_AUTO_SIMULATION: bool = true;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeSettings {
    pub fixed_timestep: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsSettings {
    pub gravity: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsSolverType {
    Default,
    Tgs,
    TgsSoft,
}

/// A Unity physics setting unitas recognises but cannot honour yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsSettingGap {
    pub key: String,
    pub reason: String,
}

/// A Unity object reference to a physics material asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsMaterialReference {
    pub guid: String,
    pub file_id: i64,
}

/// How unitas treats one Unity physics setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicsSettingKey {
    /// Every on-disk spelling Unity uses for this setting (first entry is the current spelling).
    pub names: &'static [&'static str],
    /// True when unitas honours this setting today.
    pub honoured: bool,
    /// Why the setting is not honoured (None when honoured == true).
    pub reason: Option<&'static str>,
}

/// A Unity setting unitas honours: it reaches the simulation.
const fn honoured(names: &'static [&'static str]) -> PhysicsSettingKey {
    PhysicsSettingKey {
        names,
        honoured: true,
        reason: None,
    }
}

/// A Unity setting unitas recognises but cannot honour: the reason names the difference.
const fn gap(names: &'static [&'static str], reason: &'static str) -> PhysicsSettingKey {
    PhysicsSettingKey {
        names,
        honoured: false,
        reason: Some(reason),
    }
}

/// The keys Unity 2022.3 writes in `ProjectSettings/DynamicsManager.asset`.
///
/// `m_ObjectHideFlags` and `serializedVersion` are editor metadata with no simulation
/// effect; unitas keeps them byte-exact on round-trip, so they count as honoured.
const PHYSICS_SETTING_KEYS_3D: &[PhysicsSettingKey] = &[
    honoured(&["m_ObjectHideFlags"]),
    honoured(&["serializedVersion"]),
    honoured(&["m_Gravity"]),
    honoured(&["m_DefaultMaterial"]),
    honoured(&["m_DefaultSolverIterations", "m_SolverIterationCount"]),
    honoured(&["m_DefaultSolverVelocityIterations"]),
    honoured(&["m_BounceThreshold"]),
    honoured(&["m_DefaultContactOffset", "m_ContactOffset"]),
    honoured(&["m_DefaultSleepThreshold", "m_SleepThreshold"]),
    honoured(&["m_SleepAngularThreshold", "m_DefaultSleepAngularThreshold"]),
    honoured(&["m_SolverType"]),
    honoured(&["m_EnableEnhancedDeterminism", "m_EnhancedDeterminism"]),
    honoured(&["m_LayerCollisionMatrix"]),
    honoured(&["m_AutoSyncTransforms"]),
    honoured(&["m_QueriesHitTriggers"]),
    honoured(&[
        "m_DefaultMaxAngluarSpeed",
        "m_DefaultMaxAngularSpeed",
        "m_DefaultAngularSpeed",
    ]),
    honoured(&["m_AutoSimulation"]),
    gap(
        &["m_QueriesHitBackfaces"],
        "Rapier casts hit a collider from either side; Unity's backface-only query mode has no counterpart.",
    ),
    gap(
        &["m_ReuseCollisionCallbacks"],
        "Rapier always works from its persistent contact graph; Unity's collision-callback reuse switch changes nothing.",
    ),
    gap(
        &["m_ContactPairsMode"],
        "Rapier's contact-pair mode is always the default pair mode; Unity's per-pair skip-list is not expressed.",
    ),
    gap(
        &["m_BroadphaseType"],
        "Rapier's broadphase is fixed to the backend default; Unity's alternate broadphase is not selectable.",
    ),
    gap(
        &["m_WorldBounds"],
        "Rapier derives the simulation bounds from the colliders; Unity's explicit world bounds are not applied.",
    ),
    gap(
        &["m_WorldSubdivisions"],
        "Rapier's broadphase subdivides on its own; Unity's world subdivision count is not applied.",
    ),
    gap(
        &["m_FrictionType"],
        "Rapier combines friction with the geometric mean; Unity's additive friction mode is not selectable.",
    ),
    gap(
        &["m_EnableAdaptiveForce"],
        "Rapier has no adaptive-force term; Unity's adaptive force setting changes no simulation result.",
    ),
    gap(
        &["m_EnableUnifiedHeightmaps"],
        "Rapier already collides heightfields as one shape; Unity's toggle has no separate effect.",
    ),
    gap(
        &["m_ContactsGeneration"],
        "Rapier always generates contacts from the collider set; Unity's contact-generation mode is not selectable.",
    ),
    honoured(&["m_DefaultMaxDepenetrationVelocity"]),
    gap(
        &["m_SimulationMode"],
        "Rapier always steps the world in fixed steps; Unity's simulation-mode switch is not applied.",
    ),
    gap(
        &["m_Bounces"],
        "Unity's legacy default bounce material is not read; only the merged m_DefaultMaterial is honoured.",
    ),
    gap(
        &["m_Friction"],
        "Unity's legacy default friction material is not read; only the merged m_DefaultMaterial is honoured.",
    ),
    gap(
        &["m_ClothInterCollisionDistance"],
        "The unitas cloth solver has no inter-collision distance; the value is ignored.",
    ),
    gap(
        &["m_ClothInterCollisionStiffness"],
        "The unitas cloth solver has no inter-collision stiffness; the value is ignored.",
    ),
    gap(
        &["m_ClothInterCollisionDepthBias"],
        "The unitas cloth solver has no inter-collision depth bias; the value is ignored.",
    ),
    gap(
        &["m_ClothInterCollisionRadius"],
        "The unitas cloth solver has no inter-collision radius; the value is ignored.",
    ),
    gap(
        &[
            "m_ClothInterCollisionSettingsToggle",
            "m_InterCollisionSettingsToggle",
        ],
        "The unitas cloth solver has no inter-collision settings toggle; the value is ignored.",
    ),
    gap(
        &["m_ClothGravity"],
        "The unitas cloth solver falls with the world gravity; Unity's separate cloth gravity is not applied.",
    ),
    gap(
        &["m_InvokeCollisionCallbacks"],
        "Unitas always delivers collision callbacks to scripts; Unity's master switch is not applied.",
    ),
    gap(
        &["m_ImprovedPatchFriction"],
        "Rapier's friction model has no patch-friction optimization switch; the toggle changes no simulation result.",
    ),
    gap(
        &["m_FastMotionThreshold"],
        "Rapier's CCD runs on its own motion threshold; Unity's sweep threshold value is not applied.",
    ),
];

/// The keys Unity 2022.3 writes in `ProjectSettings/Physics2DSettings.asset`.
const PHYSICS_SETTING_KEYS_2D: &[PhysicsSettingKey] = &[
    honoured(&["m_ObjectHideFlags"]),
    honoured(&["serializedVersion"]),
    honoured(&["m_Gravity"]),
    honoured(&["m_DefaultMaterial"]),
    honoured(&["m_VelocityIterations"]),
    honoured(&["m_PositionIterations"]),
    honoured(&["m_QueriesHitTriggers"]),
    honoured(&["m_QueriesStartInColliders"]),
    honoured(&["m_CallbacksOnDisable"]),
    honoured(&["m_AutoSyncTransforms"]),
    honoured(&["m_LayerCollisionMatrix"]),
    gap(
        &["m_DefaultContactOffset"],
        "The unitas 2D world keeps a fixed contact offset; Unity's project value is not applied.",
    ),
    gap(
        &["m_ReuseCollisionCallbacks"],
        "Rapier always works from its persistent contact graph; Unity's collision-callback reuse switch changes nothing.",
    ),
    gap(
        &["m_SimulationMode"],
        "The unitas 2D world always steps in fixed steps; Unity's simulation-mode switch is not applied.",
    ),
    gap(
        &["m_VelocityThreshold"],
        "The unitas 2D world has no velocity threshold; slow bodies still collide.",
    ),
    gap(
        &["m_MaxLinearCorrection"],
        "The unitas 2D solver corrects the overlap it finds; Unity's per-step linear correction cap is not applied.",
    ),
    gap(
        &["m_MaxAngularCorrection"],
        "The unitas 2D solver corrects the overlap it finds; Unity's per-step angular correction cap is not applied.",
    ),
    gap(
        &["m_MaxTranslationSpeed"],
        "The unitas 2D world has no maximum translation speed; Unity's cap is not applied.",
    ),
    gap(
        &["m_MaxRotationSpeed"],
        "The unitas 2D world has no maximum rotation speed; Unity's cap is not applied.",
    ),
    gap(
        &["m_MinPenetrationForPenalty"],
        "The unitas 2D solver corrects any overlap it finds; Unity's minimum penetration threshold is not applied.",
    ),
    gap(
        &["m_BaumgarteScale"],
        "The unitas 2D solver uses a fixed Baumgarte factor; Unity's scale is not applied.",
    ),
    gap(
        &["m_BaumgarteTimeOfImpactScale"],
        "The unitas 2D solver uses a fixed time-of-impact factor; Unity's scale is not applied.",
    ),
    gap(
        &["m_TimeToSleep"],
        "The unitas 2D world puts bodies to sleep on its own timing; Unity's sleep time is not applied.",
    ),
    gap(
        &["m_LinearSleepTolerance"],
        "The unitas 2D world uses a fixed linear sleep tolerance; Unity's value is not applied.",
    ),
    gap(
        &["m_AngularSleepTolerance"],
        "The unitas 2D world uses a fixed angular sleep tolerance; Unity's value is not applied.",
    ),
    gap(
        &["m_ChangeStopsCallbacks"],
        "The unitas 2D world always reports contact changes; Unity's stop-callbacks switch is not applied.",
    ),
];

/// The keys Unity 2022.3 writes in `ProjectSettings/DynamicsManager.asset`.
pub fn physics_setting_keys_3d() -> &'static [PhysicsSettingKey] {
    PHYSICS_SETTING_KEYS_3D
}

/// The keys Unity 2022.3 writes in `ProjectSettings/Physics2DSettings.asset`.
pub fn physics_setting_keys_2d() -> &'static [PhysicsSettingKey] {
    PHYSICS_SETTING_KEYS_2D
}

pub(crate) fn physics_setting_key_3d(name: &str) -> Option<&'static PhysicsSettingKey> {
    PHYSICS_SETTING_KEYS_3D
        .iter()
        .find(|entry| entry.names.contains(&name))
}

pub(crate) fn physics_setting_key_2d(name: &str) -> Option<&'static PhysicsSettingKey> {
    PHYSICS_SETTING_KEYS_2D
        .iter()
        .find(|entry| entry.names.contains(&name))
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsProjectSettings {
    pub gravity: [f64; 3],
    pub default_solver_iterations: u32,
    pub default_solver_velocity_iterations: u32,
    pub bounce_threshold: f64,
    pub default_contact_offset: f64,
    pub sleep_threshold: f64,
    pub sleep_angular_threshold: f64,
    pub solver_type: PhysicsSolverType,
    pub enhanced_determinism: bool,
    pub layer_collision_matrix: [u32; 32],
    pub auto_sync_transforms: bool,
    pub queries_hit_triggers: bool,
    pub default_max_angular_speed: f64,
    pub default_max_depenetration_velocity: f64,
    /// Named problem when `m_DefaultMaxDepenetrationVelocity` is negative and clamped.
    pub default_max_depenetration_velocity_diagnostic: Option<String>,
    pub auto_simulation: bool,
    pub default_material: Option<PhysicsMaterialReference>,
    /// Named problem when `m_DefaultMaterial` is a malformed non-null reference.
    pub default_material_diagnostic: Option<String>,
    pub gaps: Vec<PhysicsSettingGap>,
    pub unknown_keys: Vec<String>,
}

impl Default for PhysicsProjectSettings {
    fn default() -> Self {
        Self {
            gravity: DEFAULT_GRAVITY,
            default_solver_iterations: DEFAULT_SOLVER_ITERATIONS,
            default_solver_velocity_iterations: DEFAULT_SOLVER_VELOCITY_ITERATIONS,
            bounce_threshold: DEFAULT_BOUNCE_THRESHOLD,
            default_contact_offset: DEFAULT_CONTACT_OFFSET,
            sleep_threshold: DEFAULT_SLEEP_THRESHOLD,
            sleep_angular_threshold: DEFAULT_SLEEP_ANGULAR_THRESHOLD,
            solver_type: PhysicsSolverType::Default,
            enhanced_determinism: false,
            layer_collision_matrix: [0xFFFF_FFFFu32; 32],
            auto_sync_transforms: DEFAULT_AUTO_SYNC_TRANSFORMS,
            queries_hit_triggers: DEFAULT_QUERIES_HIT_TRIGGERS,
            default_max_angular_speed: DEFAULT_MAX_ANGULAR_SPEED,
            default_max_depenetration_velocity: DEFAULT_MAX_DEPENETRATION_VELOCITY,
            default_max_depenetration_velocity_diagnostic: None,
            auto_simulation: DEFAULT_AUTO_SIMULATION,
            default_material: None,
            default_material_diagnostic: None,
            gaps: Vec::new(),
            unknown_keys: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Physics2DProjectSettings {
    pub gravity: [f64; 2],
    pub velocity_iterations: u32,
    pub position_iterations: u32,
    pub queries_hit_triggers: bool,
    pub queries_start_in_colliders: bool,
    pub callbacks_on_disable: bool,
    pub auto_sync_transforms: bool,
    pub layer_collision_matrix: [u32; 32],
    pub default_material: Option<PhysicsMaterialReference>,
    /// Named problem when `m_DefaultMaterial` is a malformed non-null reference.
    pub default_material_diagnostic: Option<String>,
    pub gaps: Vec<PhysicsSettingGap>,
    pub unknown_keys: Vec<String>,
}

impl Default for Physics2DProjectSettings {
    fn default() -> Self {
        Self {
            gravity: DEFAULT_GRAVITY_2D,
            velocity_iterations: DEFAULT_PHYSICS2D_VELOCITY_ITERATIONS,
            position_iterations: DEFAULT_PHYSICS2D_POSITION_ITERATIONS,
            queries_hit_triggers: true,
            queries_start_in_colliders: true,
            callbacks_on_disable: true,
            auto_sync_transforms: true,
            layer_collision_matrix: [0xFFFF_FFFFu32; 32],
            default_material: None,
            default_material_diagnostic: None,
            gaps: Vec::new(),
            unknown_keys: Vec::new(),
        }
    }
}

impl Physics2DProjectSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_physics2d_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_physics2d_settings(path)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputAxis {
    pub name: String,
    pub negative_button: String,
    pub positive_button: String,
    pub alt_negative_button: String,
    pub alt_positive_button: String,
    pub gravity: f64,
    pub dead: f64,
    pub sensitivity: f64,
    pub snap: bool,
    pub invert: bool,
    pub axis_type: u32,
    pub axis: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputManagerSettings {
    pub axes: Vec<InputAxis>,
    pub skipped_axes: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualityLevel {
    pub name: String,
    pub pixel_light_count: u32,
    pub shadows: u32,
    pub shadow_resolution: u32,
    pub shadow_cascades: u32,
    pub shadow_cascade2_split: f64,
    pub shadow_cascade4_split: [f64; 3],
    pub shadow_distance: f64,
    pub texture_quality: u32,
    pub anisotropic_textures: u32,
    pub anti_aliasing: u32,
    pub v_sync_count: u32,
    pub lod_bias: f64,
    pub custom_render_pipeline_guid: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QualitySettings {
    pub current_quality: usize,
    pub levels: Vec<QualityLevel>,
    pub per_platform_default_quality: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectIdentity {
    pub company_name: Option<String>,
    pub product_name: Option<String>,
    pub bundle_version: Option<String>,
    pub active_color_space: ColorSpaceSetting,
}

pub type PlayerSettings = ProjectIdentity;

impl ProjectIdentity {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_player_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_player_settings(path)
    }

    pub fn active_color_space(&self) -> ColorSpaceSetting {
        self.active_color_space
    }

    pub fn set_active_color_space(&mut self, color_space: ColorSpaceSetting) {
        self.active_color_space = color_space;
    }

    pub fn apply_to_stream(&self, stream: &mut Stream) -> Result<(), ProjectSettingsError> {
        let entries = root_mapping_mut(stream, "PlayerSettings")?;
        if let Some(company) = &self.company_name {
            set_mapping_scalar(entries, "companyName", company);
        }
        if let Some(product) = &self.product_name {
            set_mapping_scalar(entries, "productName", product);
        }
        if let Some(version) = &self.bundle_version {
            set_mapping_scalar(entries, "bundleVersion", version);
        }
        set_mapping_scalar(
            entries,
            "m_ActiveColorSpace",
            &self.active_color_space.code().to_string(),
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SortingLayerEntry {
    pub name: String,
    pub unique_id: i64,
    pub locked: bool,
}

pub type SortingLayer = SortingLayerEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagManagerSettings {
    pub tags: Vec<String>,
    pub layers: Vec<String>,
    pub sorting_layers: Vec<SortingLayerEntry>,
    pub(crate) stream: Option<Stream>,
}

impl Default for TagManagerSettings {
    fn default() -> Self {
        TagManagerSettings {
            tags: Vec::new(),
            layers: vec![String::new(); 32],
            sorting_layers: Vec::new(),
            stream: None,
        }
    }
}

impl TagManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_tag_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_tag_manager(path)
    }

    pub fn tags(&self) -> Vec<String> {
        self.tags.clone()
    }

    pub fn add_tag(&mut self, tag: &str) {
        if !self.tags.iter().any(|existing| existing == tag) {
            self.tags.push(tag.to_string());
        }
        if let Some(stream) = &mut self.stream {
            if let Ok(entries) = root_mapping_mut(stream, "TagManager") {
                let tag_nodes = self
                    .tags
                    .iter()
                    .map(|value| Node::Scalar(value.clone()))
                    .collect();
                set_mapping_node(entries, "tags", Node::Sequence(tag_nodes));
            }
        }
    }

    pub fn layers(&self) -> Vec<String> {
        self.layers.clone()
    }

    pub fn set_layer(&mut self, index: usize, name: &str) -> Result<(), ProjectSettingsError> {
        if index >= 32 {
            return Err(ProjectSettingsError::InvalidValue("TagManager"));
        }
        if self.layers.len() <= index {
            self.layers.resize(index + 1, String::new());
        }
        self.layers[index] = name.to_string();
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "TagManager")?;
            let layer_nodes = self
                .layers
                .iter()
                .map(|value| Node::Scalar(value.clone()))
                .collect();
            set_mapping_node(entries, "layers", Node::Sequence(layer_nodes));
        }
        Ok(())
    }

    pub fn sorting_layers(&self) -> Vec<SortingLayerEntry> {
        self.sorting_layers.clone()
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let tag_nodes = self
            .tags
            .iter()
            .map(|value| Node::Scalar(value.clone()))
            .collect();
        let layer_nodes = self
            .layers
            .iter()
            .map(|value| Node::Scalar(value.clone()))
            .collect();
        let sorting_nodes = self
            .sorting_layers
            .iter()
            .map(|entry| {
                Node::Mapping(vec![
                    (String::from("name"), Node::Scalar(entry.name.clone())),
                    (
                        String::from("uniqueID"),
                        Node::Scalar(entry.unique_id.to_string()),
                    ),
                    (
                        String::from("locked"),
                        Node::Scalar(if entry.locked { "1" } else { "0" }.to_string()),
                    ),
                ])
            })
            .collect();
        default_single_doc_stream(
            78,
            "TagManager",
            vec![
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("tags"), Node::Sequence(tag_nodes)),
                (String::from("layers"), Node::Sequence(layer_nodes)),
                (
                    String::from("m_SortingLayers"),
                    Node::Sequence(sorting_nodes),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphicsSettings {
    pub custom_render_pipeline_guid: Option<String>,
    pub transparency_sort_mode: i64,
    pub always_included_shader_count: usize,
    pub tier_settings_count: usize,
    pub(crate) stream: Option<Stream>,
}

impl GraphicsSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_graphics_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_graphics_settings(path)
    }

    pub fn custom_render_pipeline_guid(&self) -> Option<String> {
        self.custom_render_pipeline_guid.clone()
    }

    pub fn set_custom_render_pipeline_guid(
        &mut self,
        guid: Option<&str>,
    ) -> Result<(), ProjectSettingsError> {
        self.custom_render_pipeline_guid = guid.map(str::to_string);
        if let (Some(stream), Some(guid)) = (&mut self.stream, guid) {
            let entries = root_mapping_mut(stream, "GraphicsSettings")?;
            let node = Node::Mapping(vec![
                (
                    String::from("fileID"),
                    Node::Scalar(String::from("11400000")),
                ),
                (String::from("guid"), Node::Scalar(guid.to_string())),
                (String::from("type"), Node::Scalar(String::from("2"))),
            ]);
            set_mapping_node(entries, "m_CustomRenderPipeline", node);
        }
        Ok(())
    }

    pub fn transparency_sort_mode(&self) -> i64 {
        self.transparency_sort_mode
    }

    pub fn set_transparency_sort_mode(&mut self, mode: i64) -> Result<(), ProjectSettingsError> {
        if mode < 0 {
            return Err(ProjectSettingsError::InvalidValue("GraphicsSettings"));
        }
        self.transparency_sort_mode = mode;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "GraphicsSettings")?;
            set_mapping_scalar(entries, "m_TransparencySortMode", &mode.to_string());
        }
        Ok(())
    }

    pub fn always_included_shader_count(&self) -> usize {
        self.always_included_shader_count
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let pipeline = match &self.custom_render_pipeline_guid {
            Some(guid) => Node::Mapping(vec![
                (
                    String::from("fileID"),
                    Node::Scalar(String::from("11400000")),
                ),
                (String::from("guid"), Node::Scalar(guid.clone())),
                (String::from("type"), Node::Scalar(String::from("2"))),
            ]),
            None => Node::Mapping(vec![(
                String::from("fileID"),
                Node::Scalar(String::from("0")),
            )]),
        };
        default_single_doc_stream(
            30,
            "GraphicsSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("15")),
                ),
                (String::from("m_CustomRenderPipeline"), pipeline),
                (
                    String::from("m_TransparencySortMode"),
                    Node::Scalar(self.transparency_sort_mode.to_string()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorSpaceSetting {
    #[default]
    Gamma,
    Linear,
}

impl ColorSpaceSetting {
    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(ColorSpaceSetting::Gamma),
            1 => Some(ColorSpaceSetting::Linear),
            _ => None,
        }
    }

    pub fn code(self) -> i64 {
        match self {
            ColorSpaceSetting::Gamma => 0,
            ColorSpaceSetting::Linear => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioManagerSettings {
    pub volume: f64,
    pub rolloff_scale: f64,
    pub doppler_factor: f64,
    pub default_speaker_mode: i64,
    pub dsp_buffer_size: i64,
    pub virtual_voice_count: i64,
    pub real_voice_count: i64,
    pub disable_audio: bool,
    pub(crate) stream: Option<Stream>,
}

impl Default for AudioManagerSettings {
    fn default() -> Self {
        AudioManagerSettings {
            volume: 1.0,
            rolloff_scale: 1.0,
            doppler_factor: 1.0,
            default_speaker_mode: 2,
            dsp_buffer_size: 1024,
            virtual_voice_count: 512,
            real_voice_count: 32,
            disable_audio: false,
            stream: None,
        }
    }
}

impl AudioManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_audio_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_audio_manager(path)
    }

    pub fn volume(&self) -> f64 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f64) -> Result<(), ProjectSettingsError> {
        if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
            return Err(ProjectSettingsError::InvalidValue("AudioManager"));
        }
        self.volume = volume;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "AudioManager")?;
            set_mapping_scalar(entries, "m_Volume", &format_float_scalar(volume));
        }
        Ok(())
    }

    pub fn rolloff_scale(&self) -> f64 {
        self.rolloff_scale
    }

    pub fn doppler_factor(&self) -> f64 {
        self.doppler_factor
    }

    pub fn default_speaker_mode(&self) -> i64 {
        self.default_speaker_mode
    }

    pub fn dsp_buffer_size(&self) -> i64 {
        self.dsp_buffer_size
    }

    pub fn virtual_voice_count(&self) -> i64 {
        self.virtual_voice_count
    }

    pub fn real_voice_count(&self) -> i64 {
        self.real_voice_count
    }

    pub fn disable_audio(&self) -> bool {
        self.disable_audio
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            89,
            "AudioManager",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (
                    String::from("m_Volume"),
                    Node::Scalar(format_float_scalar(self.volume)),
                ),
                (
                    String::from("Rolloff Scale"),
                    Node::Scalar(format_float_scalar(self.rolloff_scale)),
                ),
                (
                    String::from("Doppler Factor"),
                    Node::Scalar(format_float_scalar(self.doppler_factor)),
                ),
                (
                    String::from("Default Speaker Mode"),
                    Node::Scalar(self.default_speaker_mode.to_string()),
                ),
                (
                    String::from("m_DSPBufferSize"),
                    Node::Scalar(self.dsp_buffer_size.to_string()),
                ),
                (
                    String::from("m_VirtualVoiceCount"),
                    Node::Scalar(self.virtual_voice_count.to_string()),
                ),
                (
                    String::from("m_RealVoiceCount"),
                    Node::Scalar(self.real_voice_count.to_string()),
                ),
                (
                    String::from("m_DisableAudio"),
                    Node::Scalar(if self.disable_audio { "1" } else { "0" }.to_string()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavMeshAreaEntry {
    pub name: String,
    pub cost: f64,
}

pub type NavMeshArea = NavMeshAreaEntry;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavMeshAreaSettings {
    pub areas: Vec<NavMeshAreaEntry>,
    pub(crate) stream: Option<Stream>,
}

impl NavMeshAreaSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_nav_mesh_areas_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_nav_mesh_areas(path)
    }

    pub fn areas(&self) -> Vec<NavMeshAreaEntry> {
        self.areas.clone()
    }

    pub fn set_area_cost(&mut self, index: usize, cost: f64) -> Result<(), ProjectSettingsError> {
        if !cost.is_finite() || cost < 0.0 || index >= self.areas.len() {
            return Err(ProjectSettingsError::InvalidValue("NavMeshAreas"));
        }
        self.areas[index].cost = cost;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "NavMeshAreas")?;
            let seq_key = if entries.iter().any(|(k, _)| k == "areas") {
                "areas"
            } else {
                "m_Settings"
            };
            if let Some((_, Node::Sequence(items))) = entries.iter_mut().find(|(k, _)| k == seq_key)
            {
                if let Some(Node::Mapping(item_entries)) = items.get_mut(index) {
                    set_mapping_scalar(item_entries, "cost", &format_float_scalar(cost));
                }
            }
        }
        Ok(())
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let area_nodes = self
            .areas
            .iter()
            .map(|area| {
                Node::Mapping(vec![
                    (String::from("name"), Node::Scalar(area.name.clone())),
                    (
                        String::from("cost"),
                        Node::Scalar(format_float_scalar(area.cost)),
                    ),
                ])
            })
            .collect();
        default_single_doc_stream(
            126,
            "NavMeshAreas",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("areas"), Node::Sequence(area_nodes)),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSettings {
    pub serialization_mode: i64,
    pub default_behavior_mode: i64,
    pub line_endings_for_new_scripts: i64,
    pub(crate) stream: Option<Stream>,
}

impl Default for EditorSettings {
    fn default() -> Self {
        EditorSettings {
            serialization_mode: 2,
            default_behavior_mode: 0,
            line_endings_for_new_scripts: 0,
            stream: None,
        }
    }
}

impl EditorSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_editor_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_editor_settings(path)
    }

    pub fn serialization_mode(&self) -> i64 {
        self.serialization_mode
    }

    pub fn set_serialization_mode(&mut self, mode: i64) -> Result<(), ProjectSettingsError> {
        if !(0..=2).contains(&mode) {
            return Err(ProjectSettingsError::InvalidValue("EditorSettings"));
        }
        self.serialization_mode = mode;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "EditorSettings")?;
            set_mapping_scalar(entries, "m_SerializationMode", &mode.to_string());
        }
        Ok(())
    }

    pub fn default_behavior_mode(&self) -> i64 {
        self.default_behavior_mode
    }

    pub fn line_endings_for_new_scripts(&self) -> i64 {
        self.line_endings_for_new_scripts
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            159,
            "EditorSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("9")),
                ),
                (
                    String::from("m_SerializationMode"),
                    Node::Scalar(self.serialization_mode.to_string()),
                ),
                (
                    String::from("m_DefaultBehaviorMode"),
                    Node::Scalar(self.default_behavior_mode.to_string()),
                ),
                (
                    String::from("m_LineEndingsForNewScripts"),
                    Node::Scalar(self.line_endings_for_new_scripts.to_string()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonoManagerSettings {
    pub execution_orders: Vec<(String, i64)>,
    pub(crate) stream: Option<Stream>,
}

impl MonoManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_mono_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_mono_manager(path)
    }

    pub fn execution_orders(&self) -> Vec<(String, i64)> {
        self.execution_orders.clone()
    }

    pub fn set_execution_order(&mut self, script_guid: &str, order: i64) {
        if let Some(existing) = self
            .execution_orders
            .iter_mut()
            .find(|(key, _)| key == script_guid)
        {
            existing.1 = order;
        } else {
            self.execution_orders.push((script_guid.to_string(), order));
        }

        if let Some(stream) = &mut self.stream {
            if let Ok(entries) = root_mapping_mut(stream, "MonoManager") {
                if let Some((_, Node::Mapping(map_entries))) =
                    entries.iter_mut().find(|(k, _)| k == "m_ExecutionOrder")
                {
                    set_mapping_scalar(map_entries, script_guid, &order.to_string());
                    return;
                }
                let seq_key = if entries.iter().any(|(k, _)| k == "m_ExecutionOrder") {
                    "m_ExecutionOrder"
                } else if entries.iter().any(|(k, _)| k == "m_ScriptExecutionOrders") {
                    "m_ScriptExecutionOrders"
                } else {
                    set_mapping_node(
                        entries,
                        "m_ExecutionOrder",
                        Node::Mapping(
                            self.execution_orders
                                .iter()
                                .map(|(k, v)| (k.clone(), Node::Scalar(v.to_string())))
                                .collect(),
                        ),
                    );
                    return;
                };
                if let Some((_, Node::Sequence(items))) =
                    entries.iter_mut().find(|(k, _)| k == seq_key)
                {
                    for item in items.iter_mut() {
                        if let Some((key, _)) = parse_script_execution_order(item) {
                            if key == script_guid {
                                if let Node::Mapping(item_entries) = item {
                                    if item_entries.iter().any(|(k, _)| k == "order") {
                                        set_mapping_scalar(
                                            item_entries,
                                            "order",
                                            &order.to_string(),
                                        );
                                    } else {
                                        set_mapping_scalar(
                                            item_entries,
                                            "second",
                                            &order.to_string(),
                                        );
                                    }
                                }
                                return;
                            }
                        }
                    }
                    items.push(Node::Mapping(vec![
                        (String::from("guid"), Node::Scalar(script_guid.to_string())),
                        (String::from("order"), Node::Scalar(order.to_string())),
                    ]));
                }
            }
        }
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let map_entries = self
            .execution_orders
            .iter()
            .map(|(k, v)| (k.clone(), Node::Scalar(v.to_string())))
            .collect();
        default_single_doc_stream(
            116,
            "MonoManager",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_ExecutionOrder"), Node::Mapping(map_entries)),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetManagerSettings {
    pub default_preset_type_count: usize,
    pub(crate) stream: Option<Stream>,
}

impl PresetManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_preset_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_preset_manager(path)
    }

    pub fn default_preset_type_count(&self) -> usize {
        self.default_preset_type_count
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            1386491679,
            "PresetManager",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_DefaultPresets"), Node::Sequence(Vec::new())),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageManagerSettings {
    pub enable_pre_release_packages: bool,
    pub scoped_registries_count: usize,
    pub(crate) stream: Option<Stream>,
}

impl PackageManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_package_manager_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_package_manager_settings(path)
    }

    pub fn enable_pre_release_packages(&self) -> bool {
        self.enable_pre_release_packages
    }

    pub fn set_enable_pre_release_packages(
        &mut self,
        enabled: bool,
    ) -> Result<(), ProjectSettingsError> {
        self.enable_pre_release_packages = enabled;
        if let Some(stream) = &mut self.stream {
            let entries = package_manager_mapping_mut(stream)?;
            let key = if entries.iter().any(|(k, _)| k == "enablePreReleasePackages") {
                "enablePreReleasePackages"
            } else {
                "m_EnablePreReleasePackages"
            };
            set_mapping_scalar(entries, key, if enabled { "1" } else { "0" });
        }
        Ok(())
    }

    pub fn scoped_registries_count(&self) -> usize {
        self.scoped_registries_count
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            114,
            "PackageManagerSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("m_EnablePreReleasePackages"),
                    Node::Scalar(
                        if self.enable_pre_release_packages {
                            "1"
                        } else {
                            "0"
                        }
                        .to_string(),
                    ),
                ),
                (
                    String::from("m_ScopedRegistries"),
                    Node::Sequence(Vec::new()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionControlSettings {
    pub mode: String,
    pub(crate) stream: Option<Stream>,
}

impl Default for VersionControlSettings {
    fn default() -> Self {
        VersionControlSettings {
            mode: String::from("Visible Meta Files"),
            stream: None,
        }
    }
}

impl VersionControlSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_version_control_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_version_control_settings(path)
    }

    pub fn mode(&self) -> Result<&str, ProjectSettingsError> {
        if self.mode.is_empty() {
            return Err(ProjectSettingsError::MissingDocument(
                "VersionControlSettings",
            ));
        }
        Ok(self.mode.as_str())
    }

    pub fn set_mode(&mut self, mode: &str) -> Result<(), ProjectSettingsError> {
        let trimmed = mode.trim();
        if trimmed.is_empty() {
            return Err(ProjectSettingsError::InvalidValue("VersionControlSettings"));
        }
        self.mode = trimmed.to_string();
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "VersionControlSettings")?;
            let key = if entries.iter().any(|(k, _)| k == "mode") {
                "mode"
            } else {
                "m_Mode"
            };
            set_mapping_scalar(entries, key, trimmed);
        }
        Ok(())
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            890905787,
            "VersionControlSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (String::from("m_Mode"), Node::Scalar(self.mode.clone())),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildSceneEntry {
    pub enabled: bool,
    pub path: String,
    pub guid: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorBuildSettings {
    pub scenes: Vec<BuildSceneEntry>,
    pub(crate) stream: Option<Stream>,
}

impl EditorBuildSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_editor_build_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_editor_build_settings(path)
    }

    pub fn scenes(&self) -> Vec<BuildSceneEntry> {
        self.scenes.clone()
    }

    pub fn set_scene_enabled(
        &mut self,
        path: &str,
        enabled: bool,
    ) -> Result<(), ProjectSettingsError> {
        let scene = self
            .scenes
            .iter_mut()
            .find(|entry| entry.path == path)
            .ok_or(ProjectSettingsError::InvalidValue("EditorBuildSettings"))?;
        scene.enabled = enabled;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "EditorBuildSettings")?;
            if let Some((_, Node::Sequence(items))) =
                entries.iter_mut().find(|(k, _)| k == "m_Scenes")
            {
                for item in items.iter_mut() {
                    let matches_path = item
                        .get("path")
                        .and_then(Node::as_str)
                        .is_some_and(|candidate| candidate == path);
                    if matches_path {
                        if let Node::Mapping(item_entries) = item {
                            set_mapping_scalar(
                                item_entries,
                                "enabled",
                                if enabled { "1" } else { "0" },
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let scene_nodes = self
            .scenes
            .iter()
            .map(|scene| {
                Node::Mapping(vec![
                    (
                        String::from("enabled"),
                        Node::Scalar(if scene.enabled { "1" } else { "0" }.to_string()),
                    ),
                    (String::from("path"), Node::Scalar(scene.path.clone())),
                    (String::from("guid"), Node::Scalar(scene.guid.clone())),
                ])
            })
            .collect();
        default_single_doc_stream(
            1045,
            "EditorBuildSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_Scenes"), Node::Sequence(scene_nodes)),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectSettingsError {
    MissingDocument(&'static str),
    InvalidValue(&'static str),
    Yaml {
        error: YamlError,
    },
    MalformedFile {
        path: PathBuf,
        error: Box<ProjectSettingsError>,
    },
}

impl fmt::Display for ProjectSettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectSettingsError::MissingDocument(document) => {
                write!(formatter, "stream contains no {document} document")
            }
            ProjectSettingsError::InvalidValue(document) => {
                write!(formatter, "invalid setting value in {document}")
            }
            ProjectSettingsError::Yaml { error } => write!(formatter, "{error}"),
            ProjectSettingsError::MalformedFile { path, error } => {
                write!(formatter, "{}: {}", path.display(), error)
            }
        }
    }
}

impl std::error::Error for ProjectSettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProjectSettingsError::Yaml { error } => Some(error),
            ProjectSettingsError::MissingDocument(_) | ProjectSettingsError::InvalidValue(_) => {
                None
            }
            ProjectSettingsError::MalformedFile { error, .. } => Some(error.as_ref()),
        }
    }
}

impl From<YamlError> for ProjectSettingsError {
    fn from(error: YamlError) -> Self {
        ProjectSettingsError::Yaml { error }
    }
}

fn default_single_doc_stream(
    class_id: u32,
    root_key: &str,
    entries: Vec<(String, Node)>,
) -> Stream {
    Stream {
        header: Some(Header {
            yaml_version: String::from("1.1"),
            tag_handle: Some(String::from("!u!")),
            tag_prefix: Some(String::from("tag:unity3d.com,2011:")),
        }),
        documents: vec![Document {
            class_id,
            file_id: 1,
            stripped: false,
            root: Node::Mapping(vec![(root_key.to_string(), Node::Mapping(entries))]),
        }],
    }
}

fn root_mapping_mut<'a>(
    stream: &'a mut Stream,
    root_key: &'static str,
) -> Result<&'a mut Vec<(String, Node)>, ProjectSettingsError> {
    let doc = stream
        .documents
        .iter_mut()
        .filter(|document| !document.stripped)
        .find(|document| document.root.get(root_key).is_some())
        .ok_or(ProjectSettingsError::MissingDocument(root_key))?;
    if let Node::Mapping(root_entries) = &mut doc.root {
        if let Some((_, Node::Mapping(entries))) =
            root_entries.iter_mut().find(|(k, _)| k == root_key)
        {
            return Ok(entries);
        }
    }
    Err(ProjectSettingsError::MissingDocument(root_key))
}

fn package_manager_mapping_mut(
    stream: &mut Stream,
) -> Result<&mut Vec<(String, Node)>, ProjectSettingsError> {
    let doc = stream
        .documents
        .iter_mut()
        .filter(|document| !document.stripped)
        .find(|document| {
            document.root.get("PackageManagerSettings").is_some()
                || document.root.get("m_EnablePreReleasePackages").is_some()
                || document.root.get("enablePreReleasePackages").is_some()
                || document.root.get("m_ScopedRegistries").is_some()
                || document.root.get("scopedRegistries").is_some()
        })
        .ok_or(ProjectSettingsError::MissingDocument(
            "PackageManagerSettings",
        ))?;
    if let Node::Mapping(root_entries) = &mut doc.root {
        let pos = root_entries
            .iter()
            .position(|(k, v)| k == "PackageManagerSettings" && matches!(v, Node::Mapping(_)));
        return match pos {
            Some(index) => match &mut root_entries[index].1 {
                Node::Mapping(entries) => Ok(entries),
                _ => Err(ProjectSettingsError::MissingDocument(
                    "PackageManagerSettings",
                )),
            },
            None => Ok(root_entries),
        };
    }
    Err(ProjectSettingsError::MissingDocument(
        "PackageManagerSettings",
    ))
}

fn set_mapping_scalar(entries: &mut Vec<(String, Node)>, key: &str, value: &str) {
    set_mapping_node(entries, key, Node::Scalar(value.to_string()));
}

fn set_mapping_node(entries: &mut Vec<(String, Node)>, key: &str, value: Node) {
    if let Some((_, existing)) = entries.iter_mut().find(|(entry_key, _)| entry_key == key) {
        *existing = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

fn format_float_scalar(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}
