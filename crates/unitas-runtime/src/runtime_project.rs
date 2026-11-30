//! Free project-settings discovery and helper functions split out of
//! `runtime.rs` to keep that file under the size gate.
use std::path::{Path, PathBuf};

use unitas_asset::cooked_project::{
    CookedGraphicsSettings, CookedInputAxis, CookedPipelineAsset, CookedPipelineAssetKind,
    CookedProjectSettings,
};
use unitas_asset::meta::GuidIndex;
use unitas_asset::mixer_import::{MixerAsset, MixerExposedParameterAsset};
use unitas_asset::project_settings::{
    ColorSpaceSetting, GraphicsSettings, Physics2DProjectSettings, PhysicsMaterialReference,
    PhysicsProjectSettings, QualityLevel, QualitySettings, parse_graphics_settings,
    parse_physics_manager, parse_physics2d_settings, parse_quality_settings,
};
use unitas_asset::scene::scene_physics::resolve_default_material;
use unitas_asset::scene::{BounceCombine, FrictionCombine, MaterialValues, ScriptBinding};
use unitas_asset::urp_pipeline::{
    import_render_pipeline_asset, ImportedRenderPipelineAsset, PipelineAssetKind, UrpPipelineAsset,
    UrpRendererData, UrpRenderingMode,
};
use unitas_asset::{
    parse_dynamics_manager, parse_input_manager, parse_player_settings, parse_time_manager,
    InputAxis, ProjectIdentity, DEFAULT_FIXED_TIMESTEP, DEFAULT_GRAVITY,
};
use unitas_audio::mixer::{
    MixExposedParamDesc, MixGraphDesc, MixGroupDesc, MixParameter, MixSnapshotDesc,
    MixSnapshotEntryDesc,
};
use unitas_core::{normalize_rotation, rotate_vector, EntityId};

use crate::error::RuntimeError;
use crate::input::{default_axis_configs, AxisConfig};
use crate::runtime::ScriptInstance;

pub(crate) fn empty_discovered_project() -> DiscoveredProject {
    DiscoveredProject {
        fixed_timestep: DEFAULT_FIXED_TIMESTEP,
        gravity: DEFAULT_GRAVITY,
        axes: default_axis_configs(),
        identity: ProjectIdentity::default(),
        physics: None,
        physics_2d: None,
        physics_default_material: None,
        physics_default_material_diagnostic: None,
        physics_2d_default_material: None,
        physics_2d_default_material_diagnostic: None,
        quality: QualitySettings::default(),
        graphics: None,
        pipeline_assets: Vec::new(),
    }
}

/// The project settings the payload baked, in the shape the runtime applies.
pub(crate) fn cooked_project_settings(settings: &CookedProjectSettings) -> DiscoveredProject {
    DiscoveredProject {
        fixed_timestep: settings.fixed_timestep,
        gravity: settings.gravity,
        axes: settings.axes.iter().map(cooked_input_axis).collect(),
        identity: ProjectIdentity {
            company_name: settings.identity.company_name.clone(),
            product_name: settings.identity.product_name.clone(),
            bundle_version: settings.identity.bundle_version.clone(),
            active_color_space: ColorSpaceSetting::from_code(i64::from(
                settings.identity.active_color_space,
            ))
            .unwrap_or_default(),
        },
        physics: settings
            .physics
            .as_ref()
            .map(|physics| PhysicsProjectSettings {
                gravity: physics.gravity,
                default_solver_iterations: physics.default_solver_iterations,
                default_solver_velocity_iterations: physics.default_solver_velocity_iterations,
                bounce_threshold: physics.bounce_threshold,
                default_contact_offset: physics.default_contact_offset,
                sleep_threshold: physics.sleep_threshold,
                sleep_angular_threshold: physics.sleep_angular_threshold,
                solver_type: match physics.solver_type {
                    1 => unitas_asset::project_settings::PhysicsSolverType::Tgs,
                    2 => unitas_asset::project_settings::PhysicsSolverType::TgsSoft,
                    _ => unitas_asset::project_settings::PhysicsSolverType::Default,
                },
                enhanced_determinism: physics.enhanced_determinism,
                layer_collision_matrix: physics.layer_collision_matrix,
                auto_sync_transforms: physics.auto_sync_transforms,
                queries_hit_triggers: physics.queries_hit_triggers,
                default_max_angular_speed: physics.default_max_angular_speed,
                auto_simulation: physics.auto_simulation,
                default_material: physics.default_material.clone(),
                default_material_diagnostic: None,
                gaps: physics.gaps.clone(),
                unknown_keys: physics.unknown_keys.clone(),
            }),
        physics_2d: settings
            .physics_2d
            .as_ref()
            .map(|physics| Physics2DProjectSettings {
                gravity: physics.gravity,
                velocity_iterations: physics.velocity_iterations,
                position_iterations: physics.position_iterations,
                queries_hit_triggers: physics.queries_hit_triggers,
                queries_start_in_colliders: physics.queries_start_in_colliders,
                callbacks_on_disable: physics.callbacks_on_disable,
                auto_sync_transforms: physics.auto_sync_transforms,
                layer_collision_matrix: physics.layer_collision_matrix,
                default_material: physics.default_material.clone(),
                default_material_diagnostic: None,
                gaps: physics.gaps.clone(),
                unknown_keys: physics.unknown_keys.clone(),
            }),
        physics_2d_default_material: settings.physics_2d.as_ref().and_then(|physics| {
            physics
                .default_material_values
                .as_ref()
                .map(|values| MaterialValues {
                    friction: values.friction,
                    restitution: values.restitution,
                    friction_combine: friction_combine_from_code(values.friction_combine),
                    bounce_combine: bounce_combine_from_code(values.bounce_combine),
                })
        }),
        physics_2d_default_material_diagnostic: settings
            .physics_2d
            .as_ref()
            .and_then(|physics| physics.default_material_diagnostic.clone()),
        physics_default_material: settings.physics.as_ref().and_then(|physics| {
            physics
                .default_material_values
                .as_ref()
                .map(|values| MaterialValues {
                    friction: values.friction,
                    restitution: values.restitution,
                    friction_combine: friction_combine_from_code(values.friction_combine),
                    bounce_combine: bounce_combine_from_code(values.bounce_combine),
                })
        }),
        physics_default_material_diagnostic: settings
            .physics
            .as_ref()
            .and_then(|physics| physics.default_material_diagnostic.clone()),
        quality: QualitySettings {
            current_quality: settings.quality.current_quality,
            levels: settings
                .quality
                .levels
                .iter()
                .map(|level| QualityLevel {
                    name: level.name.clone(),
                    pixel_light_count: level.pixel_light_count,
                    shadows: level.shadows,
                    shadow_resolution: level.shadow_resolution,
                    shadow_distance: level.shadow_distance,
                    texture_quality: level.texture_quality,
                    anisotropic_textures: level.anisotropic_textures,
                    anti_aliasing: level.anti_aliasing,
                    v_sync_count: level.v_sync_count,
                    lod_bias: level.lod_bias,
                    custom_render_pipeline_guid: level.custom_render_pipeline_guid.clone(),
                })
                .collect(),
            per_platform_default_quality: settings.quality.per_platform_default_quality.clone(),
        },
        graphics: settings.graphics.as_ref().map(cooked_graphics_settings),
        pipeline_assets: settings
            .pipeline_assets
            .iter()
            .map(cooked_pipeline_asset)
            .collect(),
    }
}

/// The friction combine a cooked default-material code restores; the codes
/// match Unity's serialized `PhysicMaterial` combine enum.
fn friction_combine_from_code(code: u8) -> FrictionCombine {
    match code {
        1 => FrictionCombine::Minimum,
        2 => FrictionCombine::Multiply,
        3 => FrictionCombine::Maximum,
        _ => FrictionCombine::Average,
    }
}

fn bounce_combine_from_code(code: u8) -> BounceCombine {
    match code {
        1 => BounceCombine::Minimum,
        2 => BounceCombine::Maximum,
        3 => BounceCombine::Multiply,
        _ => BounceCombine::Average,
    }
}

fn cooked_graphics_settings(graphics: &CookedGraphicsSettings) -> GraphicsSettings {
    let mut settings = GraphicsSettings::default();
    settings.custom_render_pipeline_guid = graphics.custom_render_pipeline_guid.clone();
    settings.transparency_sort_mode = graphics.transparency_sort_mode;
    settings.always_included_shader_count = graphics.always_included_shader_count;
    settings.tier_settings_count = graphics.tier_settings_count;
    settings
}

fn cooked_input_axis(axis: &CookedInputAxis) -> AxisConfig {
    AxisConfig {
        name: axis.name.clone(),
        negative_button: axis.negative_button.clone(),
        positive_button: axis.positive_button.clone(),
        alt_negative_button: axis.alt_negative_button.clone(),
        alt_positive_button: axis.alt_positive_button.clone(),
        gravity: axis.gravity,
        dead: axis.dead,
        sensitivity: axis.sensitivity,
        snap: axis.snap,
        invert: axis.invert,
        axis_type: axis.axis_type,
        axis: axis.axis,
    }
}

fn cooked_pipeline_asset(asset: &CookedPipelineAsset) -> ImportedRenderPipelineAsset {
    let kind = match &asset.kind {
        CookedPipelineAssetKind::UrpPipeline {
            script_guid,
            default_renderer_index,
            renderer_data_guids,
            supports_hdr,
            msaa_sample_count,
            render_scale,
            require_depth_texture,
            require_opaque_texture,
            additional_lights_per_object_limit,
            shadow_distance,
        } => PipelineAssetKind::UrpPipelineAsset(UrpPipelineAsset {
            script_guid: script_guid.clone(),
            default_renderer_index: *default_renderer_index,
            renderer_data_guids: renderer_data_guids.clone(),
            supports_hdr: *supports_hdr,
            msaa_sample_count: *msaa_sample_count,
            render_scale: *render_scale,
            require_depth_texture: *require_depth_texture,
            require_opaque_texture: *require_opaque_texture,
            additional_lights_per_object_limit: *additional_lights_per_object_limit,
            shadow_distance: *shadow_distance,
        }),
        CookedPipelineAssetKind::UrpRenderer {
            script_guid,
            rendering_mode,
            renderer_feature_guids,
        } => PipelineAssetKind::UrpRendererData(UrpRendererData {
            script_guid: script_guid.clone(),
            rendering_mode: UrpRenderingMode::from_code(*rendering_mode),
            renderer_feature_guids: renderer_feature_guids.clone(),
        }),
        CookedPipelineAssetKind::Other => PipelineAssetKind::Other,
    };
    ImportedRenderPipelineAsset {
        guid: asset.guid.clone(),
        path: PathBuf::new(),
        kind,
    }
}

pub(crate) fn discover_project_settings(scene_path: &Path) -> DiscoveredProject {
    let Some(settings_dir) = find_project_settings_dir(scene_path) else {
        return empty_discovered_project();
    };
    let fixed_timestep = match parse_time_manager(&settings_dir.join("TimeManager.asset")) {
        Ok(Some(settings)) => settings.fixed_timestep,
        Ok(None) | Err(_) => DEFAULT_FIXED_TIMESTEP,
    };
    let gravity = match parse_dynamics_manager(&settings_dir.join("DynamicsManager.asset")) {
        Ok(Some(settings)) => settings.gravity,
        Ok(None) | Err(_) => DEFAULT_GRAVITY,
    };
    let axes = match parse_input_manager(&settings_dir.join("InputManager.asset")) {
        Ok(Some(settings)) => map_input_axes(settings.axes),
        Ok(None) | Err(_) => default_axis_configs(),
    };
    let identity = match parse_player_settings(&settings_dir.join("ProjectSettings.asset")) {
        Ok(Some(settings)) => settings,
        Ok(None) | Err(_) => ProjectIdentity::default(),
    };
    let physics = match parse_physics_manager(&settings_dir.join("DynamicsManager.asset")) {
        Ok(Some(settings)) => Some(settings),
        Ok(None) | Err(_) => None,
    };
    let physics_2d = match parse_physics2d_settings(&settings_dir.join("Physics2DSettings.asset")) {
        Ok(Some(settings)) => Some(settings),
        Ok(None) | Err(_) => None,
    };
    let quality = match parse_quality_settings(&settings_dir.join("QualitySettings.asset")) {
        Ok(Some(settings)) => settings,
        Ok(None) | Err(_) => QualitySettings::default(),
    };
    let graphics = match parse_graphics_settings(&settings_dir.join("GraphicsSettings.asset")) {
        Ok(Some(settings)) => Some(settings),
        Ok(None) | Err(_) => None,
    };
    let index = build_project_guid_index(&settings_dir);
    let pipeline_assets = resolve_pipeline_assets(index.as_ref(), &graphics, &quality);
    let (physics_2d_default_material, physics_2d_default_material_diagnostic) =
        resolve_default_physics_material_2d(
            index.as_ref(),
            physics_2d
                .as_ref()
                .and_then(|settings| settings.default_material.as_ref()),
        );
    let (physics_default_material, physics_default_material_diagnostic) =
        resolve_default_physics_material_3d(
            index.as_ref(),
            physics
                .as_ref()
                .and_then(|settings| settings.default_material.as_ref()),
        );
    DiscoveredProject {
        fixed_timestep,
        gravity,
        axes,
        identity,
        physics,
        physics_2d,
        physics_default_material,
        physics_default_material_diagnostic,
        physics_2d_default_material,
        physics_2d_default_material_diagnostic,
        quality,
        graphics,
        pipeline_assets,
    }
}

pub(crate) fn resolve_default_physics_material_3d(
    index: Option<&GuidIndex>,
    reference: Option<&PhysicsMaterialReference>,
) -> (Option<MaterialValues>, Option<String>) {
    let Some(reference) = reference else {
        return (None, None);
    };
    resolve_default_material(reference, index)
}

fn build_project_guid_index(settings_dir: &Path) -> Option<GuidIndex> {
    let root = settings_dir.parent().unwrap_or(settings_dir);
    let assets_root = root.join("Assets");
    let index_root = if assets_root.is_dir() {
        assets_root
    } else {
        root.to_path_buf()
    };
    GuidIndex::build(&index_root).ok()
}

fn resolve_default_physics_material_2d(
    index: Option<&GuidIndex>,
    reference: Option<&PhysicsMaterialReference>,
) -> (Option<MaterialValues>, Option<String>) {
    let Some(reference) = reference else {
        return (None, None);
    };
    let Some(index) = index else {
        return (None, None);
    };
    resolve_default_material(reference, Some(index))
}

fn resolve_pipeline_assets(
    index: Option<&GuidIndex>,
    graphics: &Option<GraphicsSettings>,
    quality: &QualitySettings,
) -> Vec<ImportedRenderPipelineAsset> {
    let Some(index) = index else {
        return Vec::new();
    };
    let mut queue: Vec<String> = graphics
        .as_ref()
        .and_then(|settings| settings.custom_render_pipeline_guid())
        .into_iter()
        .chain(
            quality
                .levels
                .iter()
                .filter_map(|level| level.custom_render_pipeline_guid.clone()),
        )
        .collect();
    let mut imported_assets: Vec<ImportedRenderPipelineAsset> = Vec::new();
    while let Some(guid) = queue.pop() {
        if imported_assets.iter().any(|asset| asset.guid == guid) {
            continue;
        }
        let trimmed = guid.trim();
        let Some(path) = index
            .get(trimmed)
            .or_else(|| index.get(&trimmed.to_ascii_lowercase()))
        else {
            continue;
        };
        let Ok(imported) = import_render_pipeline_asset(&guid, path) else {
            continue;
        };
        if let PipelineAssetKind::UrpPipelineAsset(asset) = &imported.kind {
            queue.extend(asset.renderer_data_guids.iter().flatten().cloned());
        }
        imported_assets.push(imported);
    }
    imported_assets
}

pub(crate) struct DiscoveredProject {
    pub(crate) fixed_timestep: f64,
    pub(crate) gravity: [f64; 3],
    pub(crate) axes: Vec<AxisConfig>,
    pub(crate) identity: ProjectIdentity,
    pub(crate) physics: Option<PhysicsProjectSettings>,
    pub(crate) physics_2d: Option<Physics2DProjectSettings>,
    pub(crate) physics_default_material: Option<MaterialValues>,
    pub(crate) physics_default_material_diagnostic: Option<String>,
    pub(crate) physics_2d_default_material: Option<MaterialValues>,
    pub(crate) physics_2d_default_material_diagnostic: Option<String>,
    pub(crate) quality: QualitySettings,
    pub(crate) graphics: Option<GraphicsSettings>,
    pub(crate) pipeline_assets: Vec<ImportedRenderPipelineAsset>,
}

fn map_input_axes(axes: Vec<InputAxis>) -> Vec<AxisConfig> {
    axes.into_iter()
        .map(|axis| AxisConfig {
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
}

fn find_project_settings_dir(scene_path: &Path) -> Option<PathBuf> {
    let parent = scene_path.parent()?;
    for ancestor in parent.ancestors() {
        let candidate = ancestor.join("ProjectSettings");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn build_script_instances(
    bindings: &[ScriptBinding],
) -> Result<Vec<ScriptInstance>, RuntimeError> {
    let mut scripts = Vec::new();
    for binding in bindings {
        if binding.guid.len() != 32 {
            return Err(RuntimeError::InvalidGuid(binding.guid.clone()));
        }
        let guid_hi = match u64::from_str_radix(&binding.guid[0..16], 16) {
            Ok(val) => val,
            Err(_) => return Err(RuntimeError::InvalidGuid(binding.guid.clone())),
        };
        let guid_lo = match u64::from_str_radix(&binding.guid[16..32], 16) {
            Ok(val) => val,
            Err(_) => return Err(RuntimeError::InvalidGuid(binding.guid.clone())),
        };
        scripts.push(ScriptInstance {
            entity: binding.entity,
            guid: binding.guid.clone(),
            guid_hi,
            guid_lo,
            script_handle: 0,
            awake_called: false,
            on_enable_called: false,
            start_called: false,
        });
    }
    Ok(scripts)
}

pub(crate) fn shift_scene_scripts(
    scripts: Vec<ScriptInstance>,
    entity_base: u64,
) -> Vec<ScriptInstance> {
    scripts
        .into_iter()
        .map(|script| ScriptInstance {
            entity: EntityId::new(entity_base + script.entity.as_u64()),
            ..script
        })
        .collect::<Vec<_>>()
}

pub(crate) fn particle_seed(entity: EntityId) -> u64 {
    entity.as_u64().wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

pub(crate) fn teardown_handles(scripts: &[ScriptInstance]) -> (Vec<u64>, Vec<u64>) {
    let disable = scripts
        .iter()
        .rev()
        .filter(|s| s.on_enable_called)
        .map(|s| s.script_handle)
        .collect();
    let destroy = scripts
        .iter()
        .rev()
        .filter(|s| s.script_handle != 0)
        .map(|s| s.script_handle)
        .collect();
    (disable, destroy)
}

pub(crate) fn scene_name_from_path(path: &Path) -> String {
    match path.file_stem().and_then(|stem| stem.to_str()) {
        Some(stem) => stem.to_string(),
        None => String::from("scene"),
    }
}

pub(crate) fn world_to_local_translation(
    parent_world: &unitas_core::Transform,
    world_translation: [f32; 3],
) -> [f32; 3] {
    let delta = [
        world_translation[0] - parent_world.translation[0],
        world_translation[1] - parent_world.translation[1],
        world_translation[2] - parent_world.translation[2],
    ];
    let unit = normalize_rotation(parent_world.rotation);
    let inv_rotation = [-unit[0], -unit[1], -unit[2], unit[3]];
    let unrotated = rotate_vector(inv_rotation, delta);
    [
        if parent_world.scale[0] != 0.0 {
            unrotated[0] / parent_world.scale[0]
        } else {
            unrotated[0]
        },
        if parent_world.scale[1] != 0.0 {
            unrotated[1] / parent_world.scale[1]
        } else {
            unrotated[1]
        },
        if parent_world.scale[2] != 0.0 {
            unrotated[2] / parent_world.scale[2]
        } else {
            unrotated[2]
        },
    ]
}

pub(crate) fn mixer_desc_from_asset(asset: &MixerAsset) -> MixGraphDesc {
    MixGraphDesc {
        groups: asset
            .groups
            .iter()
            .map(|group| MixGroupDesc {
                name: group.name.clone(),
                parent: group.parent.clone(),
                volume: group.volume,
                pitch: group.pitch,
                lowpass_cutoff_hz: group.lowpass_cutoff_hz,
            })
            .collect(),
        snapshots: asset
            .snapshots
            .iter()
            .map(|snapshot| MixSnapshotDesc {
                name: snapshot.name.clone(),
                transition_seconds: snapshot.transition_seconds,
                entries: snapshot
                    .entries
                    .iter()
                    .map(|entry| MixSnapshotEntryDesc {
                        group: entry.group.clone(),
                        volume: entry.volume,
                        pitch: entry.pitch,
                        lowpass_cutoff_hz: entry.lowpass_cutoff_hz,
                    })
                    .collect(),
            })
            .collect(),
        exposed: asset
            .exposed
            .iter()
            .map(|parameter| MixExposedParamDesc {
                name: parameter.name.clone(),
                group: parameter.group.clone(),
                parameter: match parameter.parameter {
                    MixerExposedParameterAsset::Volume => MixParameter::Volume,
                    MixerExposedParameterAsset::Pitch => MixParameter::Pitch,
                    MixerExposedParameterAsset::LowpassCutoff => MixParameter::LowpassCutoff,
                },
            })
            .collect(),
    }
}
