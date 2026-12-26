//! Bakes project settings into the cooked scene payload, mirroring the
//! runtime's `discover_project_settings` walk without leaving a source
//! ProjectSettings dependency at load time.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::cooked_scene::CookedMaterialValues;
use crate::meta::GuidIndex;
use crate::project_settings::{
    parse_dynamics_manager, parse_graphics_settings, parse_input_manager, parse_physics2d_settings,
    parse_physics_manager, parse_player_settings, parse_quality_settings, parse_time_manager,
    GraphicsSettings, Physics2DProjectSettings, PhysicsMaterialReference, PhysicsProjectSettings,
    PhysicsSettingGap, ProjectIdentity, QualityLevel, QualitySettings,
    DEFAULT_SHADOW_CASCADE2_SPLIT, DEFAULT_SHADOW_CASCADE4_SPLIT, DEFAULT_SHADOW_CASCADES,
};
use crate::scene::scene_physics::resolve_default_material;
use crate::scene::MaterialValues;
use crate::urp_pipeline::{import_render_pipeline_asset, PipelineAssetKind};

// The cooked project settings must use the same defaults the runtime
// applies, so a scene cooked without a discoverable project keeps Unity's
// 50 Hz fixed timestep instead of a divergent one.
pub use crate::project_settings::{DEFAULT_FIXED_TIMESTEP, DEFAULT_GRAVITY};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedProjectSettings {
    pub fixed_timestep: f64,
    pub gravity: [f64; 3],
    pub axes: Vec<CookedInputAxis>,
    pub identity: CookedProjectIdentity,
    pub physics: Option<CookedPhysicsSettings>,
    pub physics_2d: Option<CookedPhysics2DSettings>,
    pub quality: CookedQualitySettings,
    pub graphics: Option<CookedGraphicsSettings>,
    pub pipeline_assets: Vec<CookedPipelineAsset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedInputAxis {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookedProjectIdentity {
    pub company_name: Option<String>,
    pub product_name: Option<String>,
    pub bundle_version: Option<String>,
    pub active_color_space: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedPhysicsSettings {
    pub gravity: [f64; 3],
    pub default_solver_iterations: u32,
    pub default_solver_velocity_iterations: u32,
    pub bounce_threshold: f64,
    pub default_contact_offset: f64,
    pub sleep_threshold: f64,
    pub sleep_angular_threshold: f64,
    pub solver_type: u8,
    pub enhanced_determinism: bool,
    pub layer_collision_matrix: [u32; 32],
    #[serde(default = "unity_default_true")]
    pub auto_sync_transforms: bool,
    #[serde(default = "unity_default_true")]
    pub queries_hit_triggers: bool,
    #[serde(default = "unity_default_max_angular_speed")]
    pub default_max_angular_speed: f64,
    #[serde(default = "unity_default_max_depenetration_velocity")]
    pub default_max_depenetration_velocity: f64,
    #[serde(default)]
    pub default_max_depenetration_velocity_diagnostic: Option<String>,
    #[serde(default = "unity_default_true")]
    pub auto_simulation: bool,
    #[serde(default)]
    pub default_material: Option<PhysicsMaterialReference>,
    /// The reference resolved to concrete values at cook time, so a packaged
    /// player applies the same default material the source path applies.
    #[serde(default)]
    pub default_material_values: Option<CookedMaterialValues>,
    /// Names an `m_DefaultMaterial` reference that could not be resolved at
    /// cook time; absent for a valid null reference.
    #[serde(default)]
    pub default_material_diagnostic: Option<String>,
    #[serde(default)]
    pub gaps: Vec<PhysicsSettingGap>,
    #[serde(default)]
    pub unknown_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedPhysics2DSettings {
    pub gravity: [f64; 2],
    pub velocity_iterations: u32,
    pub position_iterations: u32,
    pub queries_hit_triggers: bool,
    pub queries_start_in_colliders: bool,
    pub callbacks_on_disable: bool,
    pub auto_sync_transforms: bool,
    pub layer_collision_matrix: [u32; 32],
    #[serde(default)]
    pub default_material: Option<PhysicsMaterialReference>,
    /// The reference resolved to concrete values at cook time, so a packaged
    /// player applies the same default material the source path applies.
    #[serde(default)]
    pub default_material_values: Option<CookedMaterialValues>,
    /// Names an `m_DefaultMaterial` reference that could not be resolved at
    /// cook time; absent for a valid null reference.
    #[serde(default)]
    pub default_material_diagnostic: Option<String>,
    #[serde(default)]
    pub gaps: Vec<PhysicsSettingGap>,
    #[serde(default)]
    pub unknown_keys: Vec<String>,
}

const fn unity_default_true() -> bool {
    true
}

const fn unity_default_max_angular_speed() -> f64 {
    7.0
}

const fn unity_default_max_depenetration_velocity() -> f64 {
    10.0
}

const fn unity_default_shadow_cascades() -> u32 {
    DEFAULT_SHADOW_CASCADES
}

const fn unity_default_shadow_cascade2_split() -> f64 {
    DEFAULT_SHADOW_CASCADE2_SPLIT
}

const fn unity_default_shadow_cascade4_split() -> [f64; 3] {
    DEFAULT_SHADOW_CASCADE4_SPLIT
}

#[derive(Serialize, Deserialize)]
struct PhysicsSettingGapWire {
    key: String,
    reason: String,
}

#[derive(Serialize, Deserialize)]
struct PhysicsMaterialReferenceWire {
    guid: String,
    file_id: i64,
}

impl Serialize for PhysicsSettingGap {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PhysicsSettingGapWire {
            key: self.key.clone(),
            reason: self.reason.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PhysicsSettingGap {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = PhysicsSettingGapWire::deserialize(deserializer)?;
        Ok(PhysicsSettingGap {
            key: wire.key,
            reason: wire.reason,
        })
    }
}

impl Serialize for PhysicsMaterialReference {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PhysicsMaterialReferenceWire {
            guid: self.guid.clone(),
            file_id: self.file_id,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PhysicsMaterialReference {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = PhysicsMaterialReferenceWire::deserialize(deserializer)?;
        Ok(PhysicsMaterialReference {
            guid: wire.guid,
            file_id: wire.file_id,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedQualityLevel {
    pub name: String,
    pub pixel_light_count: u32,
    pub shadows: u32,
    pub shadow_resolution: u32,
    #[serde(default = "unity_default_shadow_cascades")]
    pub shadow_cascades: u32,
    #[serde(default = "unity_default_shadow_cascade2_split")]
    pub shadow_cascade2_split: f64,
    #[serde(default = "unity_default_shadow_cascade4_split")]
    pub shadow_cascade4_split: [f64; 3],
    pub shadow_distance: f64,
    pub texture_quality: u32,
    pub anisotropic_textures: u32,
    pub anti_aliasing: u32,
    pub v_sync_count: u32,
    pub lod_bias: f64,
    pub custom_render_pipeline_guid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CookedQualitySettings {
    pub current_quality: usize,
    pub levels: Vec<CookedQualityLevel>,
    pub per_platform_default_quality: Vec<(String, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookedGraphicsSettings {
    pub custom_render_pipeline_guid: Option<String>,
    pub transparency_sort_mode: i64,
    pub always_included_shader_count: usize,
    pub tier_settings_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedPipelineAsset {
    pub guid: String,
    pub kind: CookedPipelineAssetKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CookedPipelineAssetKind {
    UrpPipeline {
        script_guid: Option<String>,
        default_renderer_index: i64,
        renderer_data_guids: Vec<Option<String>>,
        supports_hdr: bool,
        msaa_sample_count: u32,
        render_scale: f64,
        require_depth_texture: bool,
        require_opaque_texture: bool,
        additional_lights_per_object_limit: u32,
        shadow_distance: f64,
    },
    UrpRenderer {
        script_guid: Option<String>,
        rendering_mode: i64,
        renderer_feature_guids: Vec<String>,
    },
    Other,
}

fn settings_dir_of(scene_path: &Path) -> Option<std::path::PathBuf> {
    let parent = scene_path.parent()?;
    for ancestor in parent.ancestors() {
        let candidate = ancestor.join("ProjectSettings");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn assets_index_root(project_root: Option<&Path>) -> Option<std::path::PathBuf> {
    let root = project_root?;
    let assets = root.join("Assets");
    Some(if assets.is_dir() {
        assets
    } else {
        root.to_path_buf()
    })
}

/// The GUID index over the project that owns `scene_path`: the nearest
/// ancestor with a `ProjectSettings` directory supplies the index root
/// (its `Assets` directory when present), and a scene outside a project
/// has no project index.
pub fn discover_project_index(scene_path: &Path) -> Option<GuidIndex> {
    let parent = scene_path.parent()?;
    let project_root = parent
        .ancestors()
        .find(|ancestor| ancestor.join("ProjectSettings").is_dir())?;
    let root = assets_index_root(Some(project_root))?;
    GuidIndex::build(&root).ok()
}

fn project_root_of(scene_path: &Path) -> Option<std::path::PathBuf> {
    let parent = scene_path.parent()?;
    for ancestor in parent.ancestors() {
        if ancestor.join("ProjectSettings").is_dir() {
            return Some(ancestor.to_path_buf());
        }
        if ancestor.file_name().and_then(|name| name.to_str()) == Some("Assets") {
            return ancestor.parent().map(Path::to_path_buf);
        }
    }
    None
}

pub fn default_project() -> CookedProjectSettings {
    CookedProjectSettings {
        fixed_timestep: DEFAULT_FIXED_TIMESTEP,
        gravity: DEFAULT_GRAVITY,
        axes: Vec::new(),
        identity: CookedProjectIdentity {
            company_name: None,
            product_name: None,
            bundle_version: None,
            active_color_space: 0,
        },
        physics: None,
        physics_2d: None,
        quality: CookedQualitySettings {
            current_quality: 0,
            levels: Vec::new(),
            per_platform_default_quality: Vec::new(),
        },
        graphics: None,
        pipeline_assets: Vec::new(),
    }
}

/// Walk the scene's project once at cook time; a scene cooked without a
/// discoverable project carries Unity's defaults, matching the runtime.
pub fn discover_project(scene_path: &Path) -> CookedProjectSettings {
    let Some(settings_dir) = settings_dir_of(scene_path) else {
        return default_project();
    };
    let fixed_timestep = parse_time_manager(&settings_dir.join("TimeManager.asset"))
        .ok()
        .flatten()
        .map_or(DEFAULT_FIXED_TIMESTEP, |settings| settings.fixed_timestep);
    let gravity = parse_dynamics_manager(&settings_dir.join("DynamicsManager.asset"))
        .ok()
        .flatten()
        .map_or(DEFAULT_GRAVITY, |settings| settings.gravity);
    let axes = parse_input_manager(&settings_dir.join("InputManager.asset"))
        .ok()
        .flatten()
        .map(|settings| {
            settings
                .axes
                .into_iter()
                .map(|axis| CookedInputAxis {
                    name: axis.name,
                    negative_button: axis.negative_button,
                    positive_button: axis.positive_button,
                    alt_negative_button: axis.alt_negative_button,
                    alt_positive_button: axis.alt_positive_button,
                    gravity: axis.gravity,
                    dead: axis.dead,
                    sensitivity: axis.sensitivity,
                    snap: axis.snap,
                    invert: axis.invert,
                    axis_type: axis.axis_type,
                    axis: axis.axis,
                })
                .collect()
        })
        .unwrap_or_default();
    let identity = parse_player_settings(&settings_dir.join("ProjectSettings.asset"))
        .ok()
        .flatten()
        .map_or(
            CookedProjectIdentity {
                company_name: None,
                product_name: None,
                bundle_version: None,
                active_color_space: 0,
            },
            cook_identity,
        );
    let physics = parse_physics_manager(&settings_dir.join("DynamicsManager.asset"))
        .ok()
        .flatten()
        .map(|settings| {
            let index = assets_index_root(project_root_of(&settings_dir).as_deref())
                .and_then(|root| crate::meta::GuidIndex::build(&root).ok());
            cook_physics(settings, index.as_ref())
        });
    let physics_2d = parse_physics2d_settings(&settings_dir.join("Physics2DSettings.asset"))
        .ok()
        .flatten()
        .map(|settings| {
            let index = assets_index_root(project_root_of(&settings_dir).as_deref())
                .and_then(|root| crate::meta::GuidIndex::build(&root).ok());
            cook_physics_2d(settings, index.as_ref())
        });
    let quality = parse_quality_settings(&settings_dir.join("QualitySettings.asset"))
        .ok()
        .flatten()
        .map_or(CookedQualitySettings::default(), cook_quality);
    let graphics = parse_graphics_settings(&settings_dir.join("GraphicsSettings.asset"))
        .ok()
        .flatten()
        .map(cook_graphics);
    let pipeline_assets = resolve_pipeline_assets(&settings_dir, &graphics, &quality);
    CookedProjectSettings {
        fixed_timestep,
        gravity,
        axes,
        identity,
        physics,
        physics_2d,
        quality,
        graphics,
        pipeline_assets,
    }
}

fn resolve_pipeline_assets(
    settings_dir: &Path,
    graphics: &Option<CookedGraphicsSettings>,
    quality: &CookedQualitySettings,
) -> Vec<CookedPipelineAsset> {
    let project_root = project_root_of(settings_dir);
    let index_root = match assets_index_root(project_root.as_deref()) {
        Some(root) => root,
        None => return Vec::new(),
    };
    let Ok(index) = crate::meta::GuidIndex::build(&index_root) else {
        return Vec::new();
    };
    let mut queue: Vec<String> = graphics
        .as_ref()
        .and_then(|settings| settings.custom_render_pipeline_guid.clone())
        .into_iter()
        .collect();
    for level in &quality.levels {
        if let Some(guid) = &level.custom_render_pipeline_guid {
            queue.push(guid.clone());
        }
    }
    let mut imported = Vec::new();
    while let Some(guid) = queue.pop() {
        let trimmed = guid.trim().to_string();
        if imported
            .iter()
            .any(|asset: &CookedPipelineAsset| asset.guid == trimmed)
        {
            continue;
        }
        let Some(path) = index
            .get(&trimmed)
            .or_else(|| index.get(&trimmed.to_ascii_lowercase()))
        else {
            continue;
        };
        let Ok(asset) = import_render_pipeline_asset(&trimmed, path) else {
            continue;
        };
        if let PipelineAssetKind::UrpPipelineAsset(pipeline) = &asset.kind {
            queue.extend(pipeline.renderer_data_guids.iter().flatten().cloned());
        }
        imported.push(cook_pipeline_asset(&asset));
    }
    imported
}

fn cook_identity(identity: ProjectIdentity) -> CookedProjectIdentity {
    CookedProjectIdentity {
        company_name: identity.company_name,
        product_name: identity.product_name,
        bundle_version: identity.bundle_version,
        active_color_space: match identity.active_color_space {
            crate::project_settings::ColorSpaceSetting::Linear => 1,
            crate::project_settings::ColorSpaceSetting::Gamma => 0,
        },
    }
}

fn cook_physics(
    physics: PhysicsProjectSettings,
    index: Option<&crate::meta::GuidIndex>,
) -> CookedPhysicsSettings {
    let (default_material_values, default_material_diagnostic) =
        cook_default_material(physics.default_material.as_ref(), index);
    CookedPhysicsSettings {
        gravity: physics.gravity,
        default_solver_iterations: physics.default_solver_iterations,
        default_solver_velocity_iterations: physics.default_solver_velocity_iterations,
        bounce_threshold: physics.bounce_threshold,
        default_contact_offset: physics.default_contact_offset,
        sleep_threshold: physics.sleep_threshold,
        sleep_angular_threshold: physics.sleep_angular_threshold,
        solver_type: match physics.solver_type {
            crate::project_settings::PhysicsSolverType::Default => 0,
            crate::project_settings::PhysicsSolverType::Tgs => 1,
            crate::project_settings::PhysicsSolverType::TgsSoft => 2,
        },
        enhanced_determinism: physics.enhanced_determinism,
        layer_collision_matrix: physics.layer_collision_matrix,
        auto_sync_transforms: physics.auto_sync_transforms,
        queries_hit_triggers: physics.queries_hit_triggers,
        default_max_angular_speed: physics.default_max_angular_speed,
        default_max_depenetration_velocity: physics.default_max_depenetration_velocity,
        default_max_depenetration_velocity_diagnostic: physics
            .default_max_depenetration_velocity_diagnostic,
        auto_simulation: physics.auto_simulation,
        default_material: physics.default_material,
        default_material_values,
        default_material_diagnostic,
        gaps: physics.gaps,
        unknown_keys: physics.unknown_keys,
    }
}

/// Resolve a cooked default material at cook time. A valid null reference
/// produces neither values nor a diagnostic; a reference that cannot be
/// resolved produces only the diagnostic naming it.
fn cook_default_material(
    reference: Option<&PhysicsMaterialReference>,
    index: Option<&crate::meta::GuidIndex>,
) -> (Option<CookedMaterialValues>, Option<String>) {
    let Some(reference) = reference else {
        return (None, None);
    };
    let Some(index) = index else {
        return (None, None);
    };
    let (values, diagnostic) = resolve_default_material(reference, Some(index));
    (values.map(cooked_material_values), diagnostic)
}

fn cook_physics_2d(
    physics: Physics2DProjectSettings,
    index: Option<&crate::meta::GuidIndex>,
) -> CookedPhysics2DSettings {
    let (default_material_values, default_material_diagnostic) =
        cook_default_material_2d(physics.default_material.as_ref(), index);
    CookedPhysics2DSettings {
        gravity: physics.gravity,
        velocity_iterations: physics.velocity_iterations,
        position_iterations: physics.position_iterations,
        queries_hit_triggers: physics.queries_hit_triggers,
        queries_start_in_colliders: physics.queries_start_in_colliders,
        callbacks_on_disable: physics.callbacks_on_disable,
        auto_sync_transforms: physics.auto_sync_transforms,
        layer_collision_matrix: physics.layer_collision_matrix,
        default_material: physics.default_material,
        default_material_values,
        default_material_diagnostic,
        gaps: physics.gaps,
        unknown_keys: physics.unknown_keys,
    }
}
/// Resolve the cooked 2D default material at cook time. A valid null
/// reference produces neither values nor a diagnostic; a reference that
/// cannot be resolved produces only the diagnostic naming it.
fn cook_default_material_2d(
    reference: Option<&PhysicsMaterialReference>,
    index: Option<&crate::meta::GuidIndex>,
) -> (Option<CookedMaterialValues>, Option<String>) {
    cook_default_material(reference, index)
}
fn cooked_material_values(values: MaterialValues) -> CookedMaterialValues {
    CookedMaterialValues {
        friction: values.friction,
        restitution: values.restitution,
        friction_combine: values.friction_combine as u8,
        bounce_combine: values.bounce_combine as u8,
    }
}

fn cook_quality(settings: QualitySettings) -> CookedQualitySettings {
    CookedQualitySettings {
        current_quality: settings.current_quality,
        levels: settings
            .levels
            .into_iter()
            .map(|level: QualityLevel| CookedQualityLevel {
                name: level.name,
                pixel_light_count: level.pixel_light_count,
                shadows: level.shadows,
                shadow_resolution: level.shadow_resolution,
                shadow_cascades: level.shadow_cascades,
                shadow_cascade2_split: level.shadow_cascade2_split,
                shadow_cascade4_split: level.shadow_cascade4_split,
                shadow_distance: level.shadow_distance,
                texture_quality: level.texture_quality,
                anisotropic_textures: level.anisotropic_textures,
                anti_aliasing: level.anti_aliasing,
                v_sync_count: level.v_sync_count,
                lod_bias: level.lod_bias,
                custom_render_pipeline_guid: level.custom_render_pipeline_guid,
            })
            .collect(),
        per_platform_default_quality: settings.per_platform_default_quality,
    }
}

fn cook_graphics(settings: GraphicsSettings) -> CookedGraphicsSettings {
    CookedGraphicsSettings {
        custom_render_pipeline_guid: settings.custom_render_pipeline_guid,
        transparency_sort_mode: settings.transparency_sort_mode,
        always_included_shader_count: settings.always_included_shader_count,
        tier_settings_count: settings.tier_settings_count,
    }
}

fn cook_pipeline_asset(
    asset: &crate::urp_pipeline::ImportedRenderPipelineAsset,
) -> CookedPipelineAsset {
    let kind = match &asset.kind {
        PipelineAssetKind::UrpPipelineAsset(pipeline) => CookedPipelineAssetKind::UrpPipeline {
            script_guid: pipeline.script_guid.clone(),
            default_renderer_index: pipeline.default_renderer_index,
            renderer_data_guids: pipeline.renderer_data_guids.clone(),
            supports_hdr: pipeline.supports_hdr,
            msaa_sample_count: pipeline.msaa_sample_count,
            render_scale: pipeline.render_scale,
            require_depth_texture: pipeline.require_depth_texture,
            require_opaque_texture: pipeline.require_opaque_texture,
            additional_lights_per_object_limit: pipeline.additional_lights_per_object_limit,
            shadow_distance: pipeline.shadow_distance,
        },
        PipelineAssetKind::UrpRendererData(data) => CookedPipelineAssetKind::UrpRenderer {
            script_guid: data.script_guid.clone(),
            rendering_mode: data.rendering_mode.code(),
            renderer_feature_guids: data.renderer_feature_guids.clone(),
        },
        PipelineAssetKind::Other => CookedPipelineAssetKind::Other,
    };
    CookedPipelineAsset {
        guid: asset.guid.clone(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gap(key: &str, reason: &str) -> PhysicsSettingGap {
        PhysicsSettingGap {
            key: key.to_string(),
            reason: reason.to_string(),
        }
    }

    fn material(guid: &str, file_id: i64) -> PhysicsMaterialReference {
        PhysicsMaterialReference {
            guid: guid.to_string(),
            file_id,
        }
    }

    #[test]
    fn cooked_project_defaults_match_the_runtime_defaults() {
        assert_eq!(DEFAULT_FIXED_TIMESTEP, 0.02);
        assert_eq!(default_project().fixed_timestep, DEFAULT_FIXED_TIMESTEP);
        assert_eq!(default_project().gravity, DEFAULT_GRAVITY);
    }

    #[test]
    fn cook_physics_carries_the_new_settings_and_the_honest_report() {
        let cooked = cook_physics(
            PhysicsProjectSettings {
                auto_sync_transforms: false,
                queries_hit_triggers: true,
                default_max_angular_speed: 12.5,
                default_max_depenetration_velocity: 25.5,
                default_max_depenetration_velocity_diagnostic: Some(String::from(
                    "m_DefaultMaxDepenetrationVelocity was negative (-5); clamped to 0.0",
                )),
                auto_simulation: false,
                default_material: Some(material("abc", 2100000)),
                gaps: vec![gap("m_BroadphaseType", "Rapier picks its own broad phase")],
                unknown_keys: vec!["m_FutureSetting".to_string()],
                ..PhysicsProjectSettings::default()
            },
            None,
        );
        assert!(!cooked.auto_sync_transforms);
        assert!(cooked.queries_hit_triggers);
        assert_eq!(cooked.default_max_angular_speed, 12.5);
        assert_eq!(cooked.default_max_depenetration_velocity, 25.5);
        assert_eq!(
            cooked.default_max_depenetration_velocity_diagnostic,
            Some(String::from(
                "m_DefaultMaxDepenetrationVelocity was negative (-5); clamped to 0.0"
            ))
        );
        assert!(!cooked.auto_simulation);
        assert_eq!(cooked.default_material, Some(material("abc", 2100000)));
        assert_eq!(
            cooked.gaps,
            vec![gap("m_BroadphaseType", "Rapier picks its own broad phase")]
        );
        assert_eq!(cooked.unknown_keys, vec!["m_FutureSetting".to_string()]);
    }

    #[test]
    fn cook_physics_2d_carries_the_default_material_and_the_honest_report() {
        let cooked = cook_physics_2d(
            Physics2DProjectSettings {
                default_material: Some(material("abc", 2100000)),
                gaps: vec![gap(
                    "m_VelocityThreshold",
                    "Rapier has no velocity threshold",
                )],
                unknown_keys: vec!["m_FutureSetting".to_string()],
                ..Physics2DProjectSettings::default()
            },
            None,
        );
        assert_eq!(cooked.default_material, Some(material("abc", 2100000)));
        assert_eq!(
            cooked.gaps,
            vec![gap(
                "m_VelocityThreshold",
                "Rapier has no velocity threshold"
            )]
        );
        assert_eq!(cooked.unknown_keys, vec!["m_FutureSetting".to_string()]);
    }

    #[test]
    fn the_cooked_physics_settings_survive_the_json_round_trip(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cooked = cook_physics(
            PhysicsProjectSettings {
                auto_sync_transforms: false,
                default_max_angular_speed: 12.5,
                auto_simulation: false,
                default_material: Some(material("abc", 2100000)),
                gaps: vec![gap("m_BroadphaseType", "Rapier picks its own broad phase")],
                unknown_keys: vec!["m_FutureSetting".to_string()],
                ..PhysicsProjectSettings::default()
            },
            None,
        );
        let json = serde_json::to_string(&cooked)?;
        let decoded: CookedPhysicsSettings = serde_json::from_str(&json)?;
        assert_eq!(decoded, cooked);
        Ok(())
    }

    #[test]
    fn a_payload_cooked_before_these_settings_still_decodes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let legacy = r#"{"gravity":[0.0,-9.81,0.0],"default_solver_iterations":6,"default_solver_velocity_iterations":2,"bounce_threshold":2.0,"default_contact_offset":0.01,"sleep_threshold":0.005,"sleep_angular_threshold":0.02,"solver_type":0,"enhanced_determinism":false,"layer_collision_matrix":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}"#;
        let decoded: CookedPhysicsSettings = serde_json::from_str(legacy)?;
        assert!(decoded.auto_sync_transforms);
        assert!(decoded.queries_hit_triggers);
        assert_eq!(decoded.default_max_angular_speed, 7.0);
        assert!(decoded.auto_simulation);
        assert_eq!(decoded.default_material, None);
        assert!(decoded.gaps.is_empty());
        assert!(decoded.unknown_keys.is_empty());
        Ok(())
    }

    #[test]
    fn a_payload_cooked_before_the_shadow_cascade_settings_still_decodes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let legacy = r#"{"name":"Low","pixel_light_count":1,"shadows":1,"shadow_resolution":2,"shadow_distance":50.0,"texture_quality":0,"anisotropic_textures":1,"anti_aliasing":0,"v_sync_count":0,"lod_bias":1.0,"custom_render_pipeline_guid":null}"#;
        let decoded: CookedQualityLevel = serde_json::from_str(legacy)?;
        assert_eq!(decoded.shadow_cascades, 1);
        assert!((decoded.shadow_cascade2_split - 0.33333334).abs() < 1e-9);
        assert!((decoded.shadow_cascade4_split[0] - 0.06666667).abs() < 1e-9);
        assert!((decoded.shadow_cascade4_split[1] - 0.2).abs() < 1e-9);
        assert!((decoded.shadow_cascade4_split[2] - 0.46666667).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn the_cooked_quality_level_survives_the_json_round_trip(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cooked = CookedQualityLevel {
            name: String::from("High"),
            pixel_light_count: 4,
            shadows: 2,
            shadow_resolution: 2,
            shadow_cascades: 4,
            shadow_cascade2_split: 0.25,
            shadow_cascade4_split: [0.1, 0.3, 0.6],
            shadow_distance: 50.0,
            texture_quality: 0,
            anisotropic_textures: 1,
            anti_aliasing: 2,
            v_sync_count: 1,
            lod_bias: 1.0,
            custom_render_pipeline_guid: None,
        };
        let json = serde_json::to_string(&cooked)?;
        let decoded: CookedQualityLevel = serde_json::from_str(&json)?;
        assert_eq!(decoded, cooked);
        Ok(())
    }
}
