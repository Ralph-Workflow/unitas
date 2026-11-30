use std::path::{Path, PathBuf};

use unitas_asset::cooked_project::{
    CookedGraphicsSettings, CookedInputAxis, CookedPipelineAsset, CookedPipelineAssetKind,
    CookedProjectSettings,
};
use unitas_asset::dependencies::ImportDiagnostic;
use unitas_asset::meta::GuidIndex;
use unitas_asset::project_settings::{
    ColorSpaceSetting, GraphicsSettings, Physics2DProjectSettings, PhysicsMaterialReference,
    PhysicsProjectSettings, QualityLevel, QualitySettings, parse_graphics_settings,
    parse_physics_manager, parse_physics2d_settings, parse_quality_settings,
    physics2d_setting_diagnostics, physics3d_setting_diagnostics,
};
use unitas_asset::scene::MaterialValues;
use unitas_asset::scene::scene_physics::resolve_default_material;
use unitas_asset::urp_pipeline::{
    ImportedRenderPipelineAsset, PipelineAssetKind, UrpPipelineAsset, UrpRendererData,
    UrpRenderingMode, import_render_pipeline_asset,
};
use unitas_asset::{
    DEFAULT_FIXED_TIMESTEP, DEFAULT_GRAVITY, InputAxis, ProjectIdentity, parse_dynamics_manager,
    parse_input_manager, parse_player_settings, parse_time_manager,
};
use unitas_physics::simulate::SimulationMode;

use crate::input::{AxisConfig, default_axis_configs};
use crate::physics_settings::{
    apply_physics2d_default_material, apply_physics2d_project_settings,
    apply_physics3d_project_settings, layer_matrix_of, solver_settings_of,
};
use crate::presenter::{EffectiveRenderPipeline, effective_render_pipeline};

use super::Runtime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineSource {
    QualityOverride,
    GraphicsDefault,
    BuiltInDefault,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualityPipelineReport {
    pub level_index: usize,
    pub name: String,
    pub source: PipelineSource,
    pub pipeline: EffectiveRenderPipeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedRenderFeature {
    CameraStacking,
    DeferredRendering,
    ForwardPlusRendering,
    Msaa,
    RendererFeatures,
}

impl UnsupportedRenderFeature {
    pub fn name(self) -> &'static str {
        match self {
            UnsupportedRenderFeature::CameraStacking => "camera-stacking",
            UnsupportedRenderFeature::DeferredRendering => "deferred-rendering",
            UnsupportedRenderFeature::ForwardPlusRendering => "forward-plus-rendering",
            UnsupportedRenderFeature::Msaa => "msaa",
            UnsupportedRenderFeature::RendererFeatures => "renderer-features",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnsupportedFeatureReport {
    pub camera: String,
    pub level_index: usize,
    pub level_name: String,
    pub feature: UnsupportedRenderFeature,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderPipelineReport {
    pub levels: Vec<QualityPipelineReport>,
    pub unsupported: Vec<UnsupportedFeatureReport>,
}

impl Runtime {
    pub(super) fn apply_project_settings(&mut self, settings: &DiscoveredProject) {
        self.physics.world_3d_mut().set_gravity(settings.gravity);
        self.fixed_timestep = settings.fixed_timestep;
        self.input.set_axes(settings.axes.clone());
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
        let renderer = usize::try_from(asset.default_renderer_index)
            .ok()
            .and_then(|index| asset.renderer_data_guids.get(index))
            .and_then(|guid| guid.as_ref())
            .and_then(|guid| {
                self.pipeline_assets
                    .iter()
                    .find(|imported| &imported.guid == guid)
            })
            .and_then(|imported| match &imported.kind {
                PipelineAssetKind::UrpRendererData(data) => Some(data),
                _ => None,
            });
        for (camera, is_overlay) in &targets {
            if asset.msaa_sample_count > 1 {
                unsupported.push(UnsupportedFeatureReport {
                    camera: camera.clone(),
                    level_index,
                    level_name: level_name.to_string(),
                    feature: UnsupportedRenderFeature::Msaa,
                    detail: format!(
                        "URP asset requests MSAA x{} and the renderer has no MSAA support",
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
}

pub(super) fn empty_discovered_project() -> DiscoveredProject {
    DiscoveredProject {
        fixed_timestep: DEFAULT_FIXED_TIMESTEP,
        gravity: DEFAULT_GRAVITY,
        axes: default_axis_configs(),
        identity: ProjectIdentity::default(),
        physics: None,
        physics_2d: None,
        physics_2d_default_material: None,
        physics_2d_default_material_diagnostic: None,
        quality: QualitySettings::default(),
        graphics: None,
        pipeline_assets: Vec::new(),
    }
}

/// The project settings the payload baked, in the shape the runtime applies.
pub(super) fn cooked_project_settings(settings: &CookedProjectSettings) -> DiscoveredProject {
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
                gaps: physics.gaps.clone(),
                unknown_keys: physics.unknown_keys.clone(),
            }),
        physics_2d_default_material: None,
        physics_2d_default_material_diagnostic: None,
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

pub(super) fn discover_project_settings(scene_path: &Path) -> DiscoveredProject {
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
    DiscoveredProject {
        fixed_timestep,
        gravity,
        axes,
        identity,
        physics,
        physics_2d,
        physics_2d_default_material,
        physics_2d_default_material_diagnostic,
        quality,
        graphics,
        pipeline_assets,
    }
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

pub(super) struct DiscoveredProject {
    fixed_timestep: f64,
    gravity: [f64; 3],
    axes: Vec<AxisConfig>,
    identity: ProjectIdentity,
    physics: Option<PhysicsProjectSettings>,
    physics_2d: Option<Physics2DProjectSettings>,
    physics_2d_default_material: Option<MaterialValues>,
    physics_2d_default_material_diagnostic: Option<String>,
    quality: QualitySettings,
    graphics: Option<GraphicsSettings>,
    pipeline_assets: Vec<ImportedRenderPipelineAsset>,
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
