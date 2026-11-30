//! Loaded-project-settings aggregation split out of `project_settings.rs`
//! to keep that file under the size gate.

use std::path::{Path, PathBuf};

use crate::project_settings::{
    AudioManagerSettings, ColorSpaceSetting, DEFAULT_FIXED_TIMESTEP, DEFAULT_GRAVITY,
    EditorBuildSettings, EditorSettings, GraphicsSettings, MonoManagerSettings,
    NavMeshAreaSettings, PackageManagerSettings, Physics2DProjectSettings, PresetManagerSettings,
    ProjectIdentity, ProjectSettingsError, QualitySettings, TagManagerSettings,
    VersionControlSettings, parse_audio_manager_stream, parse_dynamics_manager_stream,
    parse_editor_build_settings_stream,
    parse_editor_settings_stream, parse_graphics_settings_stream,
    parse_mono_manager_stream, parse_nav_mesh_areas_stream,
    parse_package_manager_settings_stream, parse_physics2d_settings_stream,
    parse_player_settings_stream, parse_preset_manager_stream,
    parse_quality_settings_stream, parse_tag_manager_stream, parse_time_manager_stream,
    parse_version_control_settings_stream,
};
use crate::unity_yaml::{self, Node, Stream};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingBoundary {
    NextRecompilation,
    NextPlaySession,
    NextPhysicsStep,
    NextBuild,
    Immediate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValueSource {
    Default,
    TargetOverride,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveTargetSetting {
    pub target_group_id: String,
    pub target_name: String,
    pub effective_value: String,
    pub source: SettingValueSource,
    pub boundary: SettingBoundary,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedProjectSettings {
    pub fixed_timestep: f64,
    pub maximum_allowed_timestep: f64,
    pub time_scale: f64,
    pub gravity: [f64; 3],
    pub layer_collision_matrix: [u32; 32],
    pub gravity_2d: [f64; 2],
    pub layer_collision_matrix_2d: [u32; 32],
    pub physics_2d: Physics2DProjectSettings,
    pub identity: ProjectIdentity,
    pub quality: QualitySettings,
    pub default_scripting_defines: String,
    pub target_scripting_defines: Vec<(String, String)>,
    pub color_space: ColorSpaceSetting,
    pub tag_manager: Option<TagManagerSettings>,
    pub graphics: Option<GraphicsSettings>,
    pub audio: Option<AudioManagerSettings>,
    pub nav_mesh_areas: Option<NavMeshAreaSettings>,
    pub editor: Option<EditorSettings>,
    pub mono_manager: Option<MonoManagerSettings>,
    pub preset_manager: Option<PresetManagerSettings>,
    pub package_manager: Option<PackageManagerSettings>,
    pub version_control: Option<VersionControlSettings>,
    pub editor_build: Option<EditorBuildSettings>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixedStepBoundaryEvaluation {
    pub fixed_timestep: f64,
    pub fixed_steps_executed: usize,
    pub simulated_seconds: f64,
    pub residual_accumulator_seconds: f64,
    pub gravity_y_displacement_meters: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionBoundaryEvaluation {
    pub layer_a: usize,
    pub layer_b: usize,
    pub collides_3d: bool,
    pub collides_2d: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecompileBoundaryEvaluation {
    pub target_group_id: String,
    pub target_name: String,
    pub active_symbols: Vec<String>,
    pub source: SettingValueSource,
}

impl QualitySettings {
    pub fn effective_quality(
        &self,
        target_group_id: &str,
        target_name: &str,
    ) -> EffectiveTargetSetting {
        let (index, source) = match self
            .per_platform_default_quality
            .iter()
            .find(|(platform, _)| platform == target_group_id)
        {
            Some((_, index)) => (*index, SettingValueSource::TargetOverride),
            None => (self.current_quality, SettingValueSource::Default),
        };
        EffectiveTargetSetting {
            target_group_id: target_group_id.to_string(),
            target_name: target_name.to_string(),
            effective_value: self
                .levels
                .get(index)
                .map(|level| level.name.clone())
                .unwrap_or_default(),
            source,
            boundary: SettingBoundary::NextPlaySession,
        }
    }
}

impl LoadedProjectSettings {
    pub fn fixed_timestep(&self) -> f64 {
        self.fixed_timestep
    }

    pub fn fixed_timestep_boundary(&self) -> SettingBoundary {
        SettingBoundary::NextPlaySession
    }

    pub fn collision_matrix_boundary(&self) -> SettingBoundary {
        SettingBoundary::NextPhysicsStep
    }

    pub fn layers_collide(&self, layer_a: usize, layer_b: usize) -> bool {
        if layer_a >= 32 || layer_b >= 32 {
            return false;
        }
        (self.layer_collision_matrix[layer_a] & (1u32 << layer_b)) != 0
    }

    pub fn layers_collide_2d(&self, layer_a: usize, layer_b: usize) -> bool {
        if layer_a >= 32 || layer_b >= 32 {
            return false;
        }
        (self.layer_collision_matrix_2d[layer_a] & (1u32 << layer_b)) != 0
    }

    pub fn evaluate_fixed_step_boundary(
        &self,
        frame_delta_seconds: f64,
    ) -> FixedStepBoundaryEvaluation {
        let clamped_delta = frame_delta_seconds
            .max(0.0)
            .min(self.maximum_allowed_timestep);
        let scaled_delta = clamped_delta * self.time_scale.max(0.0);
        let dt = self.fixed_timestep;
        if !dt.is_finite() || dt <= 0.0 {
            return FixedStepBoundaryEvaluation {
                fixed_timestep: dt,
                fixed_steps_executed: 0,
                simulated_seconds: 0.0,
                residual_accumulator_seconds: scaled_delta,
                gravity_y_displacement_meters: 0.0,
            };
        }
        let mut accumulator = scaled_delta;
        let mut steps = 0usize;
        let mut velocity_y = 0.0f64;
        let mut position_y = 0.0f64;
        while accumulator + 1e-12 >= dt {
            accumulator = (accumulator - dt).max(0.0);
            steps += 1;
            velocity_y += self.gravity[1] * dt;
            position_y += velocity_y * dt;
        }
        FixedStepBoundaryEvaluation {
            fixed_timestep: dt,
            fixed_steps_executed: steps,
            simulated_seconds: (steps as f64) * dt,
            residual_accumulator_seconds: accumulator,
            gravity_y_displacement_meters: position_y,
        }
    }

    pub fn evaluate_collision_boundary(
        &self,
        layer_a: usize,
        layer_b: usize,
    ) -> CollisionBoundaryEvaluation {
        CollisionBoundaryEvaluation {
            layer_a,
            layer_b,
            collides_3d: self.layers_collide(layer_a, layer_b),
            collides_2d: self.layers_collide_2d(layer_a, layer_b),
        }
    }

    pub fn evaluate_recompile_boundary(
        &self,
        target_group_id: &str,
        target_name: &str,
    ) -> RecompileBoundaryEvaluation {
        let effective = self.effective_scripting_defines(target_group_id, target_name);
        let active_symbols = effective
            .effective_value
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        RecompileBoundaryEvaluation {
            target_group_id: effective.target_group_id,
            target_name: effective.target_name,
            active_symbols,
            source: effective.source,
        }
    }

    pub fn effective_scripting_defines(
        &self,
        target_group_id: &str,
        target_name: &str,
    ) -> EffectiveTargetSetting {
        if let Some((_, value)) = self
            .target_scripting_defines
            .iter()
            .find(|(k, v)| k == target_group_id && !v.is_empty())
        {
            return EffectiveTargetSetting {
                target_group_id: target_group_id.to_string(),
                target_name: target_name.to_string(),
                effective_value: value.clone(),
                source: SettingValueSource::TargetOverride,
                boundary: SettingBoundary::NextRecompilation,
            };
        }
        EffectiveTargetSetting {
            target_group_id: target_group_id.to_string(),
            target_name: target_name.to_string(),
            effective_value: self.default_scripting_defines.clone(),
            source: SettingValueSource::Default,
            boundary: SettingBoundary::NextRecompilation,
        }
    }

    pub fn effective_quality(
        &self,
        target_group_id: &str,
        target_name: &str,
    ) -> EffectiveTargetSetting {
        self.quality.effective_quality(target_group_id, target_name)
    }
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

fn malformed_file(path: &Path, error: impl Into<ProjectSettingsError>) -> ProjectSettingsError {
    ProjectSettingsError::MalformedFile {
        path: path.to_path_buf(),
        error: Box::new(error.into()),
    }
}

fn load_optional_settings_family<T>(
    path: &Path,
    parse: impl Fn(&Stream) -> Result<T, ProjectSettingsError>,
) -> Result<Option<T>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path).map_err(|error| malformed_file(path, error))?;
    parse(&stream)
        .map(Some)
        .map_err(|error| malformed_file(path, error))
}

fn resolve_settings_dir(project_or_settings_dir: &Path) -> PathBuf {
    let candidate = project_or_settings_dir.join("ProjectSettings");
    if candidate.is_dir() {
        candidate
    } else {
        project_or_settings_dir.to_path_buf()
    }
}

pub fn load_project_settings(
    project_or_settings_dir: &Path,
) -> Result<LoadedProjectSettings, ProjectSettingsError> {
    let settings_dir = resolve_settings_dir(project_or_settings_dir);
    let time_path = settings_dir.join("TimeManager.asset");
    let mut fixed_timestep = DEFAULT_FIXED_TIMESTEP;
    let mut maximum_allowed_timestep = 0.33333334;
    let mut time_scale = 1.0;
    if time_path.exists() {
        let stream = unity_yaml::parse_file(&time_path)
            .map_err(|error| malformed_file(&time_path, error))?;
        fixed_timestep = parse_time_manager_stream(&stream)
            .map_err(|error| malformed_file(&time_path, error))?
            .fixed_timestep;
        if let Some(body) = stream
            .documents
            .iter()
            .filter(|d| !d.stripped)
            .find_map(|d| d.root.get("TimeManager"))
        {
            if let Some(max_dt) = body
                .get("m_MaximumAllowedTimestep")
                .and_then(Node::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                maximum_allowed_timestep = max_dt;
            }
            if let Some(scale) = body
                .get("m_TimeScale")
                .and_then(Node::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
            {
                time_scale = scale;
            }
        }
    }

    let dynamics_path = settings_dir.join("DynamicsManager.asset");
    let mut gravity = DEFAULT_GRAVITY;
    let mut layer_collision_matrix = [0xFFFF_FFFFu32; 32];
    if dynamics_path.exists() {
        let stream = unity_yaml::parse_file(&dynamics_path)
            .map_err(|error| malformed_file(&dynamics_path, error))?;
        gravity = parse_dynamics_manager_stream(&stream)
            .map_err(|error| malformed_file(&dynamics_path, error))?
            .gravity;
        if let Some(body) = stream
            .documents
            .iter()
            .filter(|d| !d.stripped)
            .find_map(|d| {
                d.root
                    .get("PhysicsManager")
                    .or_else(|| d.root.get("DynamicsManager"))
            })
        {
            if let Some(hex) = body.get("m_LayerCollisionMatrix").and_then(Node::as_str) {
                layer_collision_matrix = parse_layer_collision_matrix(hex);
            }
        }
    }

    let physics2d_path = settings_dir.join("Physics2DSettings.asset");
    let mut physics_2d = Physics2DProjectSettings::default();
    if physics2d_path.exists() {
        let stream = unity_yaml::parse_file(&physics2d_path)
            .map_err(|error| malformed_file(&physics2d_path, error))?;
        physics_2d = parse_physics2d_settings_stream(&stream)
            .map_err(|error| malformed_file(&physics2d_path, error))?;
    }
    let gravity_2d = physics_2d.gravity;
    let layer_collision_matrix_2d = physics_2d.layer_collision_matrix;

    let quality_path = settings_dir.join("QualitySettings.asset");
    let mut quality = QualitySettings::default();
    if quality_path.exists() {
        let stream = unity_yaml::parse_file(&quality_path)
            .map_err(|error| malformed_file(&quality_path, error))?;
        quality = parse_quality_settings_stream(&stream)
            .map_err(|error| malformed_file(&quality_path, error))?;
    }

    let player_path = settings_dir.join("ProjectSettings.asset");
    let mut identity = ProjectIdentity::default();
    let mut default_scripting_defines = String::new();
    let mut target_scripting_defines = Vec::new();
    let mut color_space = ColorSpaceSetting::default();
    if player_path.exists() {
        let stream = unity_yaml::parse_file(&player_path)
            .map_err(|error| malformed_file(&player_path, error))?;
        identity = parse_player_settings_stream(&stream)
            .map_err(|error| malformed_file(&player_path, error))?;
        color_space = identity.active_color_space;
        if let Some(body) = stream
            .documents
            .iter()
            .filter(|d| !d.stripped)
            .find_map(|d| d.root.get("PlayerSettings"))
        {
            if let Some(Node::Mapping(entries)) = body.get("scriptingDefineSymbols") {
                for (key, val) in entries {
                    if let Some(text) = val.as_str() {
                        if key == "default" {
                            default_scripting_defines = text.to_string();
                        } else {
                            target_scripting_defines.push((key.clone(), text.to_string()));
                        }
                    }
                }
            }
        }
    }

    let tag_manager = load_optional_settings_family(
        &settings_dir.join("TagManager.asset"),
        parse_tag_manager_stream,
    )?;
    let graphics = load_optional_settings_family(
        &settings_dir.join("GraphicsSettings.asset"),
        parse_graphics_settings_stream,
    )?;
    let audio = load_optional_settings_family(
        &settings_dir.join("AudioManager.asset"),
        parse_audio_manager_stream,
    )?;
    let nav_mesh_areas = load_optional_settings_family(
        &settings_dir.join("NavMeshAreas.asset"),
        parse_nav_mesh_areas_stream,
    )?;
    let editor = load_optional_settings_family(
        &settings_dir.join("EditorSettings.asset"),
        parse_editor_settings_stream,
    )?;
    let mono_manager = load_optional_settings_family(
        &settings_dir.join("MonoManager.asset"),
        parse_mono_manager_stream,
    )?;
    let preset_manager = load_optional_settings_family(
        &settings_dir.join("PresetManager.asset"),
        parse_preset_manager_stream,
    )?;
    let package_manager = load_optional_settings_family(
        &settings_dir.join("PackageManagerSettings.asset"),
        parse_package_manager_settings_stream,
    )?;
    let version_control = load_optional_settings_family(
        &settings_dir.join("VersionControlSettings.asset"),
        parse_version_control_settings_stream,
    )?;
    let editor_build = load_optional_settings_family(
        &settings_dir.join("EditorBuildSettings.asset"),
        parse_editor_build_settings_stream,
    )?;

    Ok(LoadedProjectSettings {
        fixed_timestep,
        maximum_allowed_timestep,
        time_scale,
        gravity,
        layer_collision_matrix,
        gravity_2d,
        layer_collision_matrix_2d,
        physics_2d,
        identity,
        quality,
        default_scripting_defines,
        target_scripting_defines,
        color_space,
        tag_manager,
        graphics,
        audio,
        nav_mesh_areas,
        editor,
        mono_manager,
        preset_manager,
        package_manager,
        version_control,
        editor_build,
    })
}
