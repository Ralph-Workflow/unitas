use std::path::Path;

use crate::dependencies::ImportDiagnostic;
use crate::unity_yaml::{self, Node, Stream};

use super::{
    parse_bool_node, parse_finite_f64, ProjectSettingsError, DEFAULT_GRAVITY, DEFAULT_GRAVITY_2D,
    DEFAULT_PHYSICS2D_POSITION_ITERATIONS, DEFAULT_PHYSICS2D_VELOCITY_ITERATIONS,
};

const DEFAULT_SOLVER_ITERATIONS: u32 = 6;

const DEFAULT_SOLVER_VELOCITY_ITERATIONS: u32 = 2;

const DEFAULT_BOUNCE_THRESHOLD: f64 = 2.0;

const DEFAULT_CONTACT_OFFSET: f64 = 0.01;

const DEFAULT_SLEEP_THRESHOLD: f64 = 0.005;

const DEFAULT_SLEEP_ANGULAR_THRESHOLD: f64 = 0.02;

const DEFAULT_MAX_ANGULAR_SPEED: f64 = 7.0;

const DEFAULT_AUTO_SYNC_TRANSFORMS: bool = true;

const DEFAULT_QUERIES_HIT_TRIGGERS: bool = true;

const DEFAULT_AUTO_SIMULATION: bool = true;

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
    gap(
        &["m_DefaultMaxDepenetrationVelocity"],
        "Rapier's depenetration speed is fixed at the backend default; Unity's project value is not applied.",
    ),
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
        &["m_ClothInterCollisionSettingsToggle"],
        "The unitas cloth solver has no inter-collision settings toggle; the value is ignored.",
    ),
    gap(
        &["m_InterCollisionSettingsToggle"],
        "The unitas cloth solver has no inter-collision settings toggle; the value is ignored.",
    ),
    gap(
        &["m_ClothGravity"],
        "The unitas cloth solver falls with the world gravity; Unity's separate cloth gravity is not applied.",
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

fn physics_setting_key_3d(name: &str) -> Option<&'static PhysicsSettingKey> {
    PHYSICS_SETTING_KEYS_3D
        .iter()
        .find(|entry| entry.names.contains(&name))
}

fn physics_setting_key_2d(name: &str) -> Option<&'static PhysicsSettingKey> {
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
    pub auto_simulation: bool,
    pub default_material: Option<PhysicsMaterialReference>,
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
            auto_simulation: DEFAULT_AUTO_SIMULATION,
            default_material: None,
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

pub fn parse_physics_manager(
    path: &Path,
) -> Result<Option<PhysicsProjectSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_physics_manager_stream(&stream).map(Some)
}

pub fn parse_physics_manager_stream(
    stream: &Stream,
) -> Result<PhysicsProjectSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("PhysicsManager")
                .or_else(|| document.root.get("DynamicsManager"))
        })
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;

    let mut settings = PhysicsProjectSettings::default();
    for (key, node) in body.as_mapping().unwrap_or_default() {
        let Some(entry) = physics_setting_key_3d(key) else {
            settings.unknown_keys.push(key.clone());
            continue;
        };
        if !entry.honoured {
            settings.gaps.push(PhysicsSettingGap {
                key: key.clone(),
                reason: entry.reason.unwrap_or_default().to_string(),
            });
            continue;
        }
        apply_physics_setting_3d(&mut settings, entry.names[0], node)?;
    }
    Ok(settings)
}

fn apply_physics_setting_3d(
    settings: &mut PhysicsProjectSettings,
    name: &str,
    node: &Node,
) -> Result<(), ProjectSettingsError> {
    match name {
        "m_Gravity" => {
            settings.gravity = [
                parse_finite_f64(node, "x")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
                parse_finite_f64(node, "y")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
                parse_finite_f64(node, "z")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
            ];
        }
        "m_DefaultSolverIterations" => {
            settings.default_solver_iterations = setting_u32(node, "PhysicsManager")?;
        }
        "m_DefaultSolverVelocityIterations" => {
            settings.default_solver_velocity_iterations = setting_u32(node, "PhysicsManager")?;
        }
        "m_BounceThreshold" => settings.bounce_threshold = setting_f64(node, "PhysicsManager")?,
        "m_DefaultContactOffset" => {
            settings.default_contact_offset = setting_f64(node, "PhysicsManager")?;
        }
        "m_DefaultSleepThreshold" => {
            settings.sleep_threshold = setting_f64(node, "PhysicsManager")?;
        }
        "m_SleepAngularThreshold" => {
            settings.sleep_angular_threshold = setting_f64(node, "PhysicsManager")?;
        }
        "m_SolverType" => settings.solver_type = physics_solver_type(Some(node)),
        "m_EnableEnhancedDeterminism" => {
            settings.enhanced_determinism = setting_bool(node, "PhysicsManager")?;
        }
        "m_LayerCollisionMatrix" => {
            settings.layer_collision_matrix =
                parse_layer_collision_matrix_node(node, "PhysicsManager")?;
        }
        "m_AutoSyncTransforms" => {
            settings.auto_sync_transforms = setting_bool(node, "PhysicsManager")?;
        }
        "m_QueriesHitTriggers" => {
            settings.queries_hit_triggers = setting_bool(node, "PhysicsManager")?;
        }
        "m_DefaultMaxAngluarSpeed" => {
            settings.default_max_angular_speed = setting_f64(node, "PhysicsManager")?;
        }
        "m_AutoSimulation" => settings.auto_simulation = setting_bool(node, "PhysicsManager")?,
        "m_DefaultMaterial" => settings.default_material = parse_material_reference(node),
        _ => {
            debug_assert!(
                matches!(name, "m_ObjectHideFlags" | "serializedVersion"),
                "honoured setting {name} has no typed field"
            );
        }
    }
    Ok(())
}

fn setting_u32(node: &Node, document: &'static str) -> Result<u32, ProjectSettingsError> {
    node.as_i64()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(ProjectSettingsError::MissingDocument(document))
}

fn setting_f64(node: &Node, document: &'static str) -> Result<f64, ProjectSettingsError> {
    node.as_f64()
        .filter(|value| value.is_finite())
        .ok_or(ProjectSettingsError::MissingDocument(document))
}

fn setting_bool(node: &Node, document: &'static str) -> Result<bool, ProjectSettingsError> {
    parse_bool_node(node, document)
}

fn parse_material_reference(node: &Node) -> Option<PhysicsMaterialReference> {
    let entries = node.as_mapping()?;
    let guid = entries
        .iter()
        .find(|(key, _)| key == "guid")
        .and_then(|(_, value)| value.as_str())
        .map(str::trim)
        .unwrap_or_default();
    if guid.is_empty() {
        return None;
    }
    let file_id = entries
        .iter()
        .find(|(key, _)| key == "fileID")
        .and_then(|(_, value)| value.as_i64())
        .unwrap_or_default();
    Some(PhysicsMaterialReference {
        guid: guid.to_string(),
        file_id,
    })
}

fn physics_solver_type(node: Option<&Node>) -> PhysicsSolverType {
    match node.and_then(Node::as_i64) {
        Some(1) => PhysicsSolverType::Tgs,
        Some(2) => PhysicsSolverType::TgsSoft,
        _ => PhysicsSolverType::Default,
    }
}

pub fn parse_physics2d_settings(
    path: &Path,
) -> Result<Option<Physics2DProjectSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_physics2d_settings_stream(&stream).map(Some)
}

pub fn parse_physics2d_settings_stream(
    stream: &Stream,
) -> Result<Physics2DProjectSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("Physics2DSettings")
                .or_else(|| document.root.get("Physics2DManager"))
        })
        .ok_or(ProjectSettingsError::MissingDocument("Physics2DSettings"))?;

    let mut settings = Physics2DProjectSettings::default();
    for (key, node) in body.as_mapping().unwrap_or_default() {
        let Some(entry) = physics_setting_key_2d(key) else {
            settings.unknown_keys.push(key.clone());
            continue;
        };
        if !entry.honoured {
            settings.gaps.push(PhysicsSettingGap {
                key: key.clone(),
                reason: entry.reason.unwrap_or_default().to_string(),
            });
            continue;
        }
        apply_physics2d_setting(&mut settings, entry.names[0], node)?;
    }
    Ok(settings)
}

fn apply_physics2d_setting(
    settings: &mut Physics2DProjectSettings,
    name: &str,
    node: &Node,
) -> Result<(), ProjectSettingsError> {
    match name {
        "m_Gravity" => {
            settings.gravity = [
                parse_finite_f64(node, "x")
                    .ok_or(ProjectSettingsError::InvalidValue("Physics2DSettings"))?,
                parse_finite_f64(node, "y")
                    .ok_or(ProjectSettingsError::InvalidValue("Physics2DSettings"))?,
            ];
        }
        "m_VelocityIterations" => {
            settings.velocity_iterations = setting_u32(node, "Physics2DSettings")?;
        }
        "m_PositionIterations" => {
            settings.position_iterations = setting_u32(node, "Physics2DSettings")?;
        }
        "m_QueriesHitTriggers" => {
            settings.queries_hit_triggers = setting_bool(node, "Physics2DSettings")?;
        }
        "m_QueriesStartInColliders" => {
            settings.queries_start_in_colliders = setting_bool(node, "Physics2DSettings")?;
        }
        "m_CallbacksOnDisable" => {
            settings.callbacks_on_disable = setting_bool(node, "Physics2DSettings")?;
        }
        "m_AutoSyncTransforms" => {
            settings.auto_sync_transforms = setting_bool(node, "Physics2DSettings")?;
        }
        "m_LayerCollisionMatrix" => {
            settings.layer_collision_matrix =
                parse_layer_collision_matrix_node(node, "Physics2DSettings")?;
        }
        "m_DefaultMaterial" => settings.default_material = parse_material_reference(node),
        _ => {
            debug_assert!(
                matches!(name, "m_ObjectHideFlags" | "serializedVersion"),
                "honoured setting {name} has no typed field"
            );
        }
    }
    Ok(())
}

/// One diagnostic per gap and per unknown key; a gap leaves the document only
/// partly usable, an unknown key is preserved unchanged and costs nothing.
pub fn physics_setting_diagnostics(
    document: &str,
    gaps: &[PhysicsSettingGap],
    unknown_keys: &[String],
) -> Vec<ImportDiagnostic> {
    let mut diagnostics = Vec::with_capacity(gaps.len() + unknown_keys.len());
    for gap in gaps {
        diagnostics.push(
            ImportDiagnostic::new(
                document,
                gap.key.clone(),
                format!("{}; the Unity value is ignored.", gap.reason),
            )
            .partially_usable(),
        );
    }
    for key in unknown_keys {
        diagnostics.push(ImportDiagnostic::new(
            document,
            key.clone(),
            format!(
                "'{key}' is not a key Unity writes in {document}; it is preserved unchanged and has no effect."
            ),
        ));
    }
    diagnostics
}

/// The diagnostics for a `ProjectSettings/DynamicsManager.asset` document.
pub fn physics3d_setting_diagnostics(settings: &PhysicsProjectSettings) -> Vec<ImportDiagnostic> {
    physics_setting_diagnostics(
        "ProjectSettings/DynamicsManager.asset",
        &settings.gaps,
        &settings.unknown_keys,
    )
}

/// The diagnostics for a `ProjectSettings/Physics2DSettings.asset` document.
pub fn physics2d_setting_diagnostics(settings: &Physics2DProjectSettings) -> Vec<ImportDiagnostic> {
    physics_setting_diagnostics(
        "ProjectSettings/Physics2DSettings.asset",
        &settings.gaps,
        &settings.unknown_keys,
    )
}

fn parse_layer_collision_matrix_node(
    node: &Node,
    document: &'static str,
) -> Result<[u32; 32], ProjectSettingsError> {
    if let Some(hex) = node.as_str() {
        return Ok(parse_layer_collision_matrix(hex));
    }
    if let Some(entries) = node.as_sequence() {
        let mut matrix = [0xFFFF_FFFFu32; 32];
        for (layer, entry) in entries.iter().take(32).enumerate() {
            if let Some(val) = entry.as_i64() {
                if let Ok(u) = u32::try_from(val) {
                    matrix[layer] = u;
                } else if let Ok(s) = i32::try_from(val) {
                    matrix[layer] = s as u32;
                } else {
                    return Err(ProjectSettingsError::InvalidValue(document));
                }
            } else if let Some(text) = entry.as_str() {
                let trimmed = text.trim();
                let parsed = if let Some(hex_part) = trimmed
                    .strip_prefix("0x")
                    .or_else(|| trimmed.strip_prefix("0X"))
                {
                    u32::from_str_radix(hex_part, 16).ok()
                } else {
                    trimmed.parse::<u32>().ok()
                };
                if let Some(mask) = parsed {
                    matrix[layer] = mask;
                } else {
                    return Err(ProjectSettingsError::InvalidValue(document));
                }
            } else {
                return Err(ProjectSettingsError::InvalidValue(document));
            }
        }
        return Ok(matrix);
    }
    Err(ProjectSettingsError::InvalidValue(document))
}

pub fn parse_layer_collision_matrix(hex: &str) -> [u32; 32] {
    let mut matrix = [0xFFFF_FFFFu32; 32];
    let trimmed = hex.trim();
    for (layer, chunk) in trimmed.as_bytes().chunks(8).take(32).enumerate() {
        if chunk.len() == 8 {
            if let Ok(hex_str) = std::str::from_utf8(chunk) {
                if let Ok(bytes) = u32::from_str_radix(hex_str, 16) {
                    matrix[layer] = bytes.swap_bytes();
                }
            }
        }
    }
    matrix
}

pub fn format_layer_collision_matrix(matrix: &[u32; 32]) -> String {
    let mut out = String::with_capacity(256);
    for &mask in matrix {
        let swapped = mask.swap_bytes();
        out.push_str(&format!("{swapped:08x}"));
    }
    out
}
