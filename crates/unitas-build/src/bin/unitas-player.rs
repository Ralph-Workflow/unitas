use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use unitas_asset::project_settings_loader::load_project_settings;
use unitas_build::control;
#[cfg(feature = "device")]
use unitas_build::launch_bundle_windowed;
use unitas_build::package::package_web_target;
use unitas_build::player::install_project_trust;
#[cfg(feature = "device")]
use unitas_build::player::{
    decode_bmp_bytes, mean_image_channel_error, CANVAS_TEXT_SEPARATOR,
    DEFAULT_DEVICE_VERIFY_HEIGHT, DEFAULT_DEVICE_VERIFY_WIDTH,
};
use unitas_build::{
    attempt_desktop_targets, launch_bundle, load_and_validate_bundle_manifest,
    stage_bundle_for_host, BuildConfiguration, BuildMode, BuildTarget, WindowedLaunchOptions,
    STARTUP_FAILURE_EXIT_CODE,
};
#[cfg(feature = "device")]
use unitas_render::{Image, GPU_CPU_MEAN_ERROR_TOLERANCE};
#[cfg(feature = "device")]
use unitas_runtime::window::GpuFramePresenter;
#[cfg(feature = "device")]
use unitas_runtime::Runtime;

const USAGE: &str = "usage: unitas-player <bundle-dir | --project <dir>> [--windowed] [--frames <N>] [--dt <seconds>] [--width <W>] [--height <H>] [--demo-input] [--verify-device <ref.bmp>] [--capture-reference <out.bmp>] [--control-stdio] [--package-desktop <dir>] [--package-web <dir> --package-web-scene <scene path...>] [--stage <dir>] [--debug]";

const HELP: &str = "--debug   compile the staged Managed/ payload with script debugging enabled\n--package-web-scene <path...>   the scene(s) to package into the web player; the first scene is the startup scene";

const TRUST_REQUIRED_EXIT_CODE: u8 = 3;
#[cfg(feature = "device")]
const DEFAULT_DEVICE_VERIFY_FRAMES: usize = 12;
#[cfg(feature = "device")]
const WINDOWED_CAPTURE_SECONDS: u32 = 8;
#[cfg(feature = "device")]
const DEVICE_AUDIO_CAPTURE_PATH: &str = "target/device-lane/device_audio.wav";

#[derive(Debug, Clone, PartialEq)]
struct CliOptions {
    bundle_dir: Option<PathBuf>,
    project: Option<PathBuf>,
    windowed: bool,
    package_desktop: Option<PathBuf>,
    package_web: Option<PathBuf>,
    stage: Option<PathBuf>,
    package_web_scenes: Vec<PathBuf>,
    frames: Option<usize>,
    delta_seconds: f64,
    width: u32,
    height: u32,
    capture_reference: Option<PathBuf>,
    verify_device: Option<PathBuf>,
    demo_input: bool,
    control_stdio: bool,
    script_debugging: bool,
    help: bool,
}

impl Default for CliOptions {
    fn default() -> Self {
        Self {
            bundle_dir: None,
            project: None,
            windowed: false,
            package_desktop: None,
            package_web: None,
            stage: None,
            package_web_scenes: Vec::new(),
            frames: None,
            delta_seconds: 1.0 / 60.0,
            width: 1280,
            height: 720,
            capture_reference: None,
            verify_device: None,
            demo_input: false,
            control_stdio: false,
            script_debugging: false,
            help: false,
        }
    }
}

fn parse_cli_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let mut options = CliOptions::default();
    while let Some(arg) = iter.next() {
        apply_cli_argument(&mut options, &mut iter, &arg)?;
    }
    validate_cli_options(&options)?;
    Ok(options)
}

fn validate_cli_options(options: &CliOptions) -> Result<(), String> {
    if options.help {
        return Ok(());
    }
    if options.bundle_dir.is_some() && options.project.is_some() {
        return Err(String::from(
            "conflicting input sources: a bundle directory and --project were both supplied",
        ));
    }
    if let Some(message) = stage_mode_conflict(options) {
        return Err(message);
    }
    let input_missing = options.bundle_dir.is_none() && options.project.is_none();
    if options.control_stdio && input_missing {
        return Err(String::from(
            "'--control-stdio' requires a bundle directory or --project",
        ));
    }
    if options.capture_reference.is_some() && input_missing {
        return Err(String::from(
            "'--capture-reference' requires a bundle directory or --project",
        ));
    }
    if options.verify_device.is_some() && input_missing {
        return Err(String::from(
            "'--verify-device' requires a bundle directory or --project",
        ));
    }
    for (active, flag) in [
        (options.package_desktop.is_some(), "--package-desktop"),
        (options.stage.is_some(), "--stage"),
    ] {
        if active && options.project.is_none() {
            return Err(format!("--project is required for '{flag}'"));
        }
    }
    if options.package_desktop.is_some() && options.package_web.is_some() {
        return Err(String::from(
            "conflicting modes: '--package-desktop' and '--package-web' cannot be combined",
        ));
    }
    if input_missing && options.package_web.is_none() {
        return Err(String::from(USAGE));
    }
    Ok(())
}

fn stage_mode_conflict(options: &CliOptions) -> Option<String> {
    options.stage.as_ref()?;
    if options.bundle_dir.is_some() {
        return Some(String::from(
            "conflicting modes: '--stage' cannot be combined with a bundle directory",
        ));
    }
    let conflicts = [
        (options.package_desktop.is_some(), "--package-desktop"),
        (options.package_web.is_some(), "--package-web"),
        (options.control_stdio, "--control-stdio"),
        (options.capture_reference.is_some(), "--capture-reference"),
        (options.verify_device.is_some(), "--verify-device"),
        (options.windowed, "--windowed"),
        (options.frames.is_some(), "--frames"),
    ];
    conflicts
        .into_iter()
        .find(|(active, _)| *active)
        .map(|(_, flag)| format!("conflicting modes: '--stage' cannot be combined with '{flag}'"))
}

fn next_value<I>(iter: &mut I, message: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    iter.next().ok_or_else(|| String::from(message))
}

fn apply_cli_argument<I>(options: &mut CliOptions, iter: &mut I, arg: &str) -> Result<(), String>
where
    I: Iterator<Item = String>,
{
    match arg {
        "--project" => {
            let raw = next_value(iter, "missing directory for '--project'")?;
            options.project = Some(PathBuf::from(raw));
        }
        "--windowed" => options.windowed = true,
        "--demo-input" => options.demo_input = true,
        "--control-stdio" => options.control_stdio = true,
        "--debug" => options.script_debugging = true,
        "--help" => options.help = true,
        "--package-desktop" => {
            let raw = next_value(iter, "missing directory for '--package-desktop'")?;
            options.package_desktop = Some(PathBuf::from(raw));
        }
        "--package-web" => {
            let raw = next_value(iter, "missing directory for '--package-web'")?;
            options.package_web = Some(PathBuf::from(raw));
        }
        "--stage" => {
            let raw = next_value(iter, "missing directory for '--stage'")?;
            options.stage = Some(PathBuf::from(raw));
        }
        "--package-web-scene" => {
            let raw = next_value(iter, "missing path for '--package-web-scene'")?;
            options.package_web_scenes.push(PathBuf::from(raw));
        }
        "--capture-reference" => {
            let raw = next_value(iter, "missing path for '--capture-reference'")?;
            options.capture_reference = Some(PathBuf::from(raw));
        }
        "--verify-device" => {
            let raw = next_value(iter, "missing path for '--verify-device'")?;
            options.verify_device = Some(PathBuf::from(raw));
        }
        _ => apply_cli_measured_argument(options, iter, arg)?,
    }
    Ok(())
}

fn apply_cli_measured_argument<I>(
    options: &mut CliOptions,
    iter: &mut I,
    arg: &str,
) -> Result<(), String>
where
    I: Iterator<Item = String>,
{
    match arg {
        "--frames" => {
            let raw = next_value(iter, "missing value for '--frames'")?;
            options.frames = Some(parse_frames(&raw)?);
        }
        "--dt" => {
            let raw = next_value(iter, "missing value for '--dt'")?;
            options.delta_seconds = parse_delta_seconds(&raw)?;
        }
        "--width" => {
            let raw = next_value(iter, "missing value for '--width'")?;
            options.width = parse_dimension(&raw, "--width")?;
        }
        "--height" => {
            let raw = next_value(iter, "missing value for '--height'")?;
            options.height = parse_dimension(&raw, "--height")?;
        }
        flag if flag.starts_with('-') => {
            return Err(format!("unrecognized argument '{flag}'"));
        }
        positional => {
            if options.bundle_dir.is_some() {
                return Err(format!(
                    "unexpected extra positional argument '{positional}'"
                ));
            }
            options.bundle_dir = Some(PathBuf::from(positional));
        }
    }
    Ok(())
}

fn parse_frames(raw: &str) -> Result<usize, String> {
    raw.parse::<usize>()
        .map_err(|err| format!("invalid '--frames' value '{raw}': {err}"))
}

fn parse_delta_seconds(raw: &str) -> Result<f64, String> {
    let delta_seconds = raw
        .parse::<f64>()
        .map_err(|err| format!("invalid '--dt' value '{raw}': {err}"))?;
    if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
        return Err(format!(
            "invalid '--dt' value '{raw}': must be a positive finite number"
        ));
    }
    Ok(delta_seconds)
}

fn parse_dimension(raw: &str, flag: &str) -> Result<u32, String> {
    let value = raw
        .parse::<u32>()
        .map_err(|err| format!("invalid '{flag}' value '{raw}': {err}"))?;
    if value == 0 {
        return Err(format!("invalid '{flag}' value '0': must be positive"));
    }
    Ok(value)
}

fn project_build_configuration(
    project_dir: &Path,
    script_debugging: bool,
) -> Result<BuildConfiguration, String> {
    if !project_dir.join("ProjectSettings").is_dir() {
        return Err(format!(
            "'{}' is not a Unity project root: ProjectSettings/ is missing",
            project_dir.display()
        ));
    }
    let settings = load_project_settings(project_dir).map_err(|error| {
        format!(
            "failed to load project settings from '{}': {error}",
            project_dir.display()
        )
    })?;
    let product = settings
        .identity
        .product_name
        .clone()
        .or_else(|| {
            project_dir
                .file_name()
                .and_then(|name| name.to_str())
                .map(String::from)
        })
        .unwrap_or_else(|| String::from("Unitas"));
    let company = settings
        .identity
        .company_name
        .clone()
        .unwrap_or_else(|| String::from("Unitas"));
    let version = settings
        .identity
        .bundle_version
        .clone()
        .unwrap_or_else(|| String::from("0.1.0"));
    let mut scenes: Vec<PathBuf> = settings
        .editor_build
        .as_ref()
        .into_iter()
        .flat_map(|editor| editor.scenes.iter())
        .filter(|entry| entry.enabled)
        .map(|entry| project_dir.join(&entry.path))
        .collect();
    if scenes.is_empty() {
        collect_unity_scenes(&project_dir.join("Assets"), &mut scenes);
        scenes.sort();
    }
    if scenes.is_empty() {
        return Err(format!(
            "the project at '{}' has no scenes to build",
            project_dir.display()
        ));
    }
    let identifier = format!("com.unitas.{}", sanitize_identifier_segment(&product));
    Ok(BuildConfiguration::new(
        scenes,
        company,
        product,
        identifier,
        version,
        BuildTarget::host(),
    )
    .with_mode(BuildMode::Development)
    .with_script_debugging(script_debugging))
}

fn collect_unity_scenes(directory: &Path, scenes: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_unity_scenes(&path, scenes);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("unity") {
            scenes.push(path);
        }
    }
}

fn sanitize_identifier_segment(value: &str) -> String {
    let mut segment = String::with_capacity(value.len());
    let mut last_was_dash = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            segment.push(character.to_ascii_lowercase());
            last_was_dash = false;
        } else if !last_was_dash {
            segment.push('-');
            last_was_dash = true;
        }
    }
    while segment.starts_with('-') {
        segment.remove(0);
    }
    while segment.ends_with('-') {
        segment.pop();
    }
    if segment.is_empty() {
        segment.push_str("project");
    }
    segment
}

fn run_stage(output_dir: &Path, project_dir: &Path, script_debugging: bool) -> ExitCode {
    let config = match project_build_configuration(project_dir, script_debugging) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    if output_dir.is_dir() {
        if let Err(error) = fs::remove_dir_all(output_dir) {
            eprintln!(
                "unitas-player startup failed: failed to clear '{}': {error}",
                output_dir.display()
            );
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    }
    if let Err(error) = fs::create_dir_all(output_dir) {
        eprintln!(
            "unitas-player startup failed: failed to create '{}': {error}",
            output_dir.display()
        );
        return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
    }
    match stage_bundle_for_host(&config, output_dir, None) {
        Ok(staged) => {
            let staged_path =
                std::path::absolute(output_dir).unwrap_or_else(|_| output_dir.to_path_buf());
            println!("staged_bundle={}", staged_path.display());
            for diagnostic in &staged.diagnostics {
                eprintln!("staged_bundle diagnostic: {diagnostic}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            ExitCode::from(STARTUP_FAILURE_EXIT_CODE)
        }
    }
}

fn run_package_desktop(output_dir: &Path, config: &BuildConfiguration) -> ExitCode {
    let outcomes = match attempt_desktop_targets(config, output_dir) {
        Ok(outcomes) => outcomes,
        Err(error) => {
            eprintln!("unitas-player packaging failed: {error}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    for outcome in &outcomes {
        let label = outcome.target.os_name();
        if let Some(unavailable) = outcome.unavailable.as_ref() {
            println!(
                "build_report[{label}]={}",
                outcome.build_report_path.display()
            );
            println!("unavailable[{label}]={}", unavailable.tool);
            println!("resolving_action[{label}]={}", unavailable.resolving_action);
            continue;
        }
        let (Some(app_path), Some(launch_artifact)) = (&outcome.app_path, &outcome.launch_artifact)
        else {
            eprintln!(
                "unitas-player packaging failed: target '{label}' recorded no package and no unavailable cause"
            );
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        };
        println!("packaged_app[{label}]={}", app_path.display());
        println!(
            "build_report[{label}]={}",
            outcome.build_report_path.display()
        );
        println!("launch_artifact[{label}]={}", launch_artifact.display());
    }
    ExitCode::SUCCESS
}

fn run_package_web(output_dir: &Path, config: &BuildConfiguration) -> ExitCode {
    let packaged = match package_web_target(config, output_dir) {
        Ok(packaged) => packaged,
        Err(error) => {
            eprintln!("unitas-player packaging failed: {error}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    println!("packaged_app[web]={}", packaged.app_path.display());
    ExitCode::SUCCESS
}

fn run_packaging(cli: &CliOptions) -> Option<ExitCode> {
    let (output_dir, is_web) = match (&cli.package_desktop, &cli.package_web) {
        (Some(dir), _) => (dir, false),
        (None, Some(dir)) => (dir, true),
        (None, None) => return None,
    };
    let flag = if is_web {
        "--package-web"
    } else {
        "--package-desktop"
    };
    let config = if is_web {
        match web_package_configuration(
            cli.project.as_deref(),
            &cli.package_web_scenes,
            cli.script_debugging,
        ) {
            Ok(config) => config,
            Err(message) => {
                eprintln!("unitas-player packaging failed: {message}");
                return Some(ExitCode::from(STARTUP_FAILURE_EXIT_CODE));
            }
        }
    } else {
        let Some(ref project_dir) = cli.project else {
            eprintln!("unitas-player argument error: --project is required for '{flag}'");
            return Some(ExitCode::from(2));
        };
        match project_build_configuration(project_dir, cli.script_debugging) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("unitas-player startup failed: {error}");
                return Some(ExitCode::from(STARTUP_FAILURE_EXIT_CODE));
            }
        }
    };
    let exit_code = if is_web {
        run_package_web(output_dir, &config)
    } else {
        run_package_desktop(output_dir, &config)
    };
    Some(exit_code)
}

fn web_package_configuration(
    project_dir: Option<&Path>,
    scenes: &[PathBuf],
    script_debugging: bool,
) -> Result<BuildConfiguration, String> {
    if scenes.is_empty() {
        return Err(String::from(
            "--package-web requires at least one --package-web-scene <path>",
        ));
    }
    for scene in scenes {
        if !scene.is_file() {
            return Err(format!(
                "the --package-web-scene '{}' does not exist",
                scene.display()
            ));
        }
    }
    let mut config = match project_dir {
        Some(project_dir) => project_build_configuration(project_dir, script_debugging)?,
        None => {
            // The bundle's startup scene is the first scene of the selection,
            // so the product name follows that same scene.
            let product = scenes
                .first()
                .and_then(|scene| scene.file_stem())
                .and_then(|stem| stem.to_str())
                .unwrap_or("WebGame")
                .to_string();
            BuildConfiguration::new(
                scenes.to_vec(),
                "DefaultCompany",
                product,
                "com.default.web-player",
                "0.1.0",
                BuildTarget::WEB_WASM32,
            )
            .with_mode(BuildMode::Development)
        }
    };
    config.scenes = scenes.to_vec();
    config.target = BuildTarget::WEB_WASM32;
    config.script_debugging = script_debugging;
    Ok(config)
}

fn main() -> ExitCode {
    let args = env::args().skip(1);
    let cli = match parse_cli_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("unitas-player argument error: {message}");
            return ExitCode::from(2);
        }
    };

    if cli.help {
        println!("{USAGE}\n{HELP}");
        return ExitCode::SUCCESS;
    }

    if let (Some(ref output_dir), Some(ref project_dir)) = (&cli.stage, &cli.project) {
        return run_stage(output_dir, project_dir, cli.script_debugging);
    }

    if let Some(exit_code) = run_packaging(&cli) {
        return exit_code;
    }

    if cli.control_stdio {
        return run_control_stdio(&cli);
    }

    if let Some(ref reference_out) = cli.capture_reference {
        return run_capture_reference(&cli, reference_out);
    }

    if let Some(ref reference_path) = cli.verify_device {
        return run_verify_device(&cli, reference_path);
    }

    let (resolved_bundle_dir, staged_temp_dir) = match resolve_launch_input(&cli) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };

    let run_headless = !cli.windowed && (cli.frames.is_some() || cli.bundle_dir.is_some());

    if let Err(error) = install_project_trust(&resolved_bundle_dir) {
        eprintln!("unitas-player refused to run project code: {error}");
        if let Some(ref dir) = staged_temp_dir {
            let _ = fs::remove_dir_all(dir);
        }
        return ExitCode::from(TRUST_REQUIRED_EXIT_CODE);
    }

    let exit_code = if run_headless {
        run_headless_launch(&resolved_bundle_dir, &cli)
    } else {
        run_windowed_launch(&resolved_bundle_dir, &cli)
    };

    if let Some(ref dir) = staged_temp_dir {
        let _ = fs::remove_dir_all(dir);
    }
    exit_code
}

fn resolve_launch_input(cli: &CliOptions) -> Result<(PathBuf, Option<PathBuf>), ExitCode> {
    let Some(ref dir) = cli.bundle_dir else {
        return stage_project_bundle_temp(cli);
    };
    Ok((dir.clone(), None))
}

fn stage_project_bundle_temp(cli: &CliOptions) -> Result<(PathBuf, Option<PathBuf>), ExitCode> {
    let Some(ref project_dir) = cli.project else {
        eprintln!("unitas-player argument error: a bundle directory or --project is required");
        return Err(ExitCode::from(2));
    };
    let config = match project_build_configuration(project_dir, cli.script_debugging) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            return Err(ExitCode::from(STARTUP_FAILURE_EXIT_CODE));
        }
    };
    let temp_dir = env::temp_dir().join(format!(
        "unitas_player_project_bundle_{}",
        std::process::id()
    ));
    match stage_bundle_for_host(&config, &temp_dir, None) {
        Ok(_) => Ok((temp_dir.clone(), Some(temp_dir))),
        Err(error) => {
            let _ = fs::remove_dir_all(&temp_dir);
            eprintln!("unitas-player startup failed: {error}");
            Err(ExitCode::from(STARTUP_FAILURE_EXIT_CODE))
        }
    }
}

fn run_headless_launch(bundle_dir: &Path, cli: &CliOptions) -> ExitCode {
    let frames = cli.frames.unwrap_or(1);
    match launch_bundle(bundle_dir, frames, cli.delta_seconds) {
        Ok(result) => {
            println!(
                "launched_product={} startup_scene={} loaded_scenes={} root_objects={} frames_stepped={} development_diagnostics={} script_host={} hud=false",
                result.manifest.product_name,
                result.startup_scene_path.display(),
                result.loaded_scene_count,
                result.root_object_count,
                result.frames_stepped,
                result.development_diagnostics_enabled,
                result.script_host.as_str()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            ExitCode::from(STARTUP_FAILURE_EXIT_CODE)
        }
    }
}

fn run_windowed_launch(bundle_dir: &Path, cli: &CliOptions) -> ExitCode {
    let options = WindowedLaunchOptions {
        width: cli.width,
        height: cli.height,
        max_frames: cli.frames.map(|n| n as u64),
        fixed_delta_seconds: Some(cli.delta_seconds),
        capture_last_frame: false,
        start_audio_device: true,
        inject_demo_input: cli.demo_input,
        pause_audio_on_focus_loss: true,
    };
    run_windowed(bundle_dir, &options)
}

#[cfg(feature = "device")]
fn run_windowed(bundle_dir: &Path, options: &WindowedLaunchOptions) -> ExitCode {
    match launch_bundle_windowed(bundle_dir, options) {
        Ok(result) => {
            println!(
                "launched_product={} startup_scene={} loaded_scenes={} root_objects={} frames_stepped={} development_diagnostics={} script_host={} mode=windowed frames_presented={} audio_status=\"{}\" audio_frames={} audio_underflow_frames={} canvas_texts=\"{}\"",
                result.launch.manifest.product_name,
                result.launch.startup_scene_path.display(),
                result.launch.loaded_scene_count,
                result.launch.root_object_count,
                result.launch.frames_stepped,
                result.launch.development_diagnostics_enabled,
                result.launch.script_host.as_str(),
                result.frames_presented,
                result.audio_device_status,
                result.audio_frames_pushed,
                result.audio_underflow_frames,
                result.canvas_texts.join(CANVAS_TEXT_SEPARATOR)
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            ExitCode::from(STARTUP_FAILURE_EXIT_CODE)
        }
    }
}

#[cfg(not(feature = "device"))]
fn run_windowed(bundle_dir: &Path, _options: &WindowedLaunchOptions) -> ExitCode {
    if let Err(error) = load_and_validate_bundle_manifest(bundle_dir) {
        eprintln!("unitas-player startup failed: {error}");
        return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
    }
    eprintln!("unitas-player: the windowed player requires the device feature");
    ExitCode::from(2)
}

#[cfg(feature = "device")]
fn capture_dimensions(cli: &CliOptions) -> (u32, u32) {
    let width = if cli.width == 1280 {
        DEFAULT_DEVICE_VERIFY_WIDTH
    } else {
        cli.width
    };
    let height = if cli.height == 720 {
        DEFAULT_DEVICE_VERIFY_HEIGHT
    } else {
        cli.height
    };
    (width, height)
}

#[cfg(feature = "device")]
fn capture_bundle_frame(bundle_dir: &Path, width: u32, height: u32) -> Result<Image, String> {
    let (_manifest, startup_scene_path) =
        load_and_validate_bundle_manifest(bundle_dir).map_err(|error| error.to_string())?;
    let mut runtime = Runtime::new().map_err(|error| error.to_string())?;
    let bytes = unitas_build::player::read_cooked_scene_bytes(&startup_scene_path)
        .map_err(|error| error.to_string())?;
    runtime
        .load_cooked_scene_bytes(&bytes)
        .map_err(|error| error.to_string())?;
    let mut presenter =
        GpuFramePresenter::from_new_renderer().map_err(|error| error.to_string())?;
    presenter.bind_scene(&runtime);
    runtime
        .tick(1.0 / 60.0)
        .map_err(|error| error.to_string())?;
    let image = presenter
        .render_offscreen(&runtime, width.max(1), height.max(1))
        .map_err(|error| error.to_string())?;
    let _ = runtime.shutdown();
    Ok(image)
}

#[cfg(feature = "device")]
fn run_capture_reference(cli: &CliOptions, reference_out: &Path) -> ExitCode {
    let (bundle_dir, staged_dir) = match resolve_launch_input(cli) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };
    let (width, height) = capture_dimensions(cli);
    let exit_code = match capture_bundle_frame(&bundle_dir, width, height) {
        Ok(image) => match image.write_bmp(reference_out) {
            Ok(()) => {
                println!(
                    "captured_reference={} width={} height={}",
                    reference_out.display(),
                    image.width,
                    image.height
                );
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!(
                    "unitas-player startup failed: failed to write '{}': {error}",
                    reference_out.display()
                );
                ExitCode::from(STARTUP_FAILURE_EXIT_CODE)
            }
        },
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            ExitCode::from(STARTUP_FAILURE_EXIT_CODE)
        }
    };
    remove_staged_dir(staged_dir);
    exit_code
}

#[cfg(not(feature = "device"))]
fn run_capture_reference(_cli: &CliOptions, _reference_out: &Path) -> ExitCode {
    eprintln!("unitas-player: '--capture-reference' requires the device feature");
    ExitCode::from(2)
}

#[cfg(feature = "device")]
fn run_verify_device(cli: &CliOptions, reference_path: &Path) -> ExitCode {
    let (bundle_dir, staged_dir) = match resolve_launch_input(cli) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };
    let frames = cli.frames.unwrap_or(DEFAULT_DEVICE_VERIFY_FRAMES) as u64;
    let exit_code = verify_bundle_device(&bundle_dir, reference_path, frames);
    remove_staged_dir(staged_dir);
    exit_code
}

#[cfg(not(feature = "device"))]
fn run_verify_device(_cli: &CliOptions, _reference_path: &Path) -> ExitCode {
    eprintln!("unitas-player: '--verify-device' requires the device feature");
    ExitCode::from(2)
}

#[cfg(feature = "device")]
fn verify_bundle_device(bundle_dir: &Path, reference_path: &Path, frames: u64) -> ExitCode {
    let reference_bytes = match fs::read(reference_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "unitas-player startup failed: failed to read the approved reference '{}': {error}",
                reference_path.display()
            );
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    let reference_image = match decode_bmp_bytes(&reference_bytes) {
        Ok(image) => image,
        Err(message) => {
            eprintln!(
                "unitas-player startup failed: invalid approved reference '{}': {message}",
                reference_path.display()
            );
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    let width = reference_image.width;
    let height = reference_image.height;
    let frame = match capture_bundle_frame(bundle_dir, width, height) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    let mean_channel_error = match mean_image_channel_error(&frame, &reference_image) {
        Ok(error) => error,
        Err(message) => {
            eprintln!("unitas-player startup failed: {message}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    let tolerance = GPU_CPU_MEAN_ERROR_TOLERANCE;
    if mean_channel_error > tolerance {
        eprintln!(
            "unitas-player startup failed: GPU frame mean channel error {mean_channel_error:.3} exceeds tolerance {tolerance:.3} against '{}'",
            reference_path.display()
        );
        return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
    }
    if let Err(error) = install_project_trust(bundle_dir) {
        eprintln!("unitas-player refused to run project code: {error}");
        return ExitCode::from(TRUST_REQUIRED_EXIT_CODE);
    }
    let options = WindowedLaunchOptions {
        width,
        height,
        max_frames: Some(frames.max(4)),
        fixed_delta_seconds: Some(1.0 / 60.0),
        capture_last_frame: false,
        start_audio_device: true,
        inject_demo_input: true,
        pause_audio_on_focus_loss: false,
    };
    let audio_capture = unitas_audio::output::arm_capture(WINDOWED_CAPTURE_SECONDS);
    let windowed = match launch_bundle_windowed(bundle_dir, &options) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    if let Err(error) = audio_capture.write_wav(Path::new(DEVICE_AUDIO_CAPTURE_PATH)) {
        eprintln!(
            "unitas-player startup failed: failed to write the device audio capture '{DEVICE_AUDIO_CAPTURE_PATH}': {error}"
        );
        return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
    }
    println!(
        "device_verify=ok reference={} size={}x{} frames_presented={} mean_error={:.4} tolerance={:.4} audio_active={} audio_status=\"{}\" audio_frames={} audio_underflow_frames={} final_pos=({:.3},{:.3},{:.3}) canvas={} canvas_texts=\"{}\" shadow={}",
        reference_path.display(),
        width,
        height,
        windowed.frames_presented,
        mean_channel_error,
        tolerance,
        windowed.audio_device_active,
        windowed.audio_device_status,
        windowed.audio_frames_pushed,
        windowed.audio_underflow_frames,
        windowed.final_ball_position[0],
        windowed.final_ball_position[1],
        windowed.final_ball_position[2],
        windowed.canvas,
        windowed.canvas_texts.join(CANVAS_TEXT_SEPARATOR),
        windowed.shadow
    );
    ExitCode::SUCCESS
}

#[cfg(feature = "device")]
fn remove_staged_dir(staged_dir: Option<PathBuf>) {
    if let Some(dir) = staged_dir {
        let _ = fs::remove_dir_all(dir);
    }
}

fn run_control_stdio(cli: &CliOptions) -> ExitCode {
    let (bundle_dir, staged_dir) = match resolve_launch_input(cli) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };

    if let Err(error) = install_project_trust(&bundle_dir) {
        eprintln!("unitas-player refused to run project code: {error}");
        if let Some(ref dir) = staged_dir {
            let _ = fs::remove_dir_all(dir);
        }
        return ExitCode::from(TRUST_REQUIRED_EXIT_CODE);
    }

    let scene_path = match resolve_control_scene(&bundle_dir) {
        Ok(path) => path,
        Err(code) => {
            if let Some(ref dir) = staged_dir {
                let _ = fs::remove_dir_all(dir);
            }
            return code;
        }
    };

    let mut session = match control::ControlSession::start(
        &bundle_dir,
        &scene_path,
        cli.delta_seconds,
        control_seed(),
    ) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("unitas-player startup failed: {}", error.outcome());
            if let Some(ref dir) = staged_dir {
                let _ = fs::remove_dir_all(dir);
            }
            return ExitCode::from(STARTUP_FAILURE_EXIT_CODE);
        }
    };

    let exit_code = serve_control_lines(&mut session);

    if let Some(ref dir) = staged_dir {
        let _ = fs::remove_dir_all(dir);
    }
    exit_code
}

fn resolve_control_scene(bundle_dir: &Path) -> Result<PathBuf, ExitCode> {
    let (_manifest, startup_scene_path) = match load_and_validate_bundle_manifest(bundle_dir) {
        Ok(resolved) => resolved,
        Err(error) => {
            eprintln!("unitas-player startup failed: {error}");
            return Err(ExitCode::from(STARTUP_FAILURE_EXIT_CODE));
        }
    };
    Ok(startup_scene_path)
}

fn serve_control_lines(session: &mut control::ControlSession) -> ExitCode {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                eprintln!("unitas-player control read failed: {error}");
                return ExitCode::from(1);
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let response = control::handle_line(session, &line);
        if let Err(error) = writeln!(stdout, "{response}") {
            eprintln!("unitas-player control write failed: {error}");
            return ExitCode::from(1);
        }
        if let Err(error) = stdout.flush() {
            eprintln!("unitas-player control flush failed: {error}");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}

fn control_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or_default();
    nanos ^ (u64::from(std::process::id()) << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<CliOptions, String> {
        parse_cli_args(args.iter().map(|arg| String::from(*arg)))
    }

    fn fixture_scene(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    #[test]
    fn project_flag_parses_with_debug_and_rejects_sample() -> Result<(), Box<dyn std::error::Error>>
    {
        let cli = parsed(&["--project", "samples/x", "--debug"]).map_err(std::io::Error::other)?;
        assert_eq!(cli.project, Some(PathBuf::from("samples/x")));
        assert!(cli.script_debugging);

        let plain = parsed(&["--project", "samples/x"]).map_err(std::io::Error::other)?;
        assert!(!plain.script_debugging);

        let flag = String::from("--") + "sample";
        let rejected = parsed(&[&flag, "--project", "samples/x"]);
        assert_eq!(rejected, Err(format!("unrecognized argument '{flag}'")));
        Ok(())
    }

    #[test]
    fn help_output_names_the_debug_flag() -> Result<(), Box<dyn std::error::Error>> {
        let cli = parsed(&["--help"]).map_err(std::io::Error::other)?;
        assert!(cli.help);
        assert!(USAGE.contains("--debug"));
        assert!(HELP.contains("--debug"));
        Ok(())
    }

    #[test]
    fn package_web_flag_parses_with_a_project() -> Result<(), Box<dyn std::error::Error>> {
        let cli = parsed(&["--package-web", "target/web", "--project", "samples/x"])
            .map_err(std::io::Error::other)?;
        assert_eq!(cli.package_web, Some(PathBuf::from("target/web")));
        assert_eq!(cli.project, Some(PathBuf::from("samples/x")));
        assert!(USAGE.contains("--package-web"));
        Ok(())
    }

    #[test]
    fn package_web_flag_requires_a_directory() {
        assert_eq!(
            parsed(&["--package-web"]),
            Err(String::from("missing directory for '--package-web'"))
        );
    }

    #[test]
    fn a_bundle_and_a_project_are_conflicting_inputs() {
        assert_eq!(
            parsed(&["some-bundle", "--project", "samples/x"]),
            Err(String::from(
                "conflicting input sources: a bundle directory and --project were both supplied"
            ))
        );
    }

    #[test]
    fn no_input_is_a_usage_error() {
        assert_eq!(parsed(&[]), Err(String::from(USAGE)));
    }

    #[test]
    fn package_desktop_requires_a_project() {
        assert_eq!(
            parsed(&["--package-desktop", "target/desktop"]),
            Err(String::from(
                "--project is required for '--package-desktop'"
            ))
        );
    }

    #[test]
    fn package_desktop_and_web_are_conflicting_modes() {
        assert_eq!(
            parsed(&[
                "--package-desktop",
                "a",
                "--package-web",
                "b",
                "--project",
                "p"
            ]),
            Err(String::from(
                "conflicting modes: '--package-desktop' and '--package-web' cannot be combined"
            ))
        );
    }

    #[test]
    fn stage_requires_a_project() {
        assert_eq!(
            parsed(&["--stage", "target/staged"]),
            Err(String::from("--project is required for '--stage'"))
        );
    }

    #[test]
    fn stage_rejects_a_positional_bundle() {
        let error = parsed(&["some-bundle", "--stage", "target/staged"]);
        assert_eq!(
            error,
            Err(String::from(
                "conflicting modes: '--stage' cannot be combined with a bundle directory"
            ))
        );
    }

    #[test]
    fn stage_rejects_frames() {
        let error = parsed(&["--project", "p", "--stage", "out", "--frames", "5"]);
        assert_eq!(
            error,
            Err(String::from(
                "conflicting modes: '--stage' cannot be combined with '--frames'"
            ))
        );
    }

    #[test]
    fn stage_parses_with_a_project() -> Result<(), Box<dyn std::error::Error>> {
        let cli = parsed(&["--project", "samples/x", "--stage", "target/staged"])
            .map_err(std::io::Error::other)?;
        assert_eq!(cli.stage, Some(PathBuf::from("target/staged")));
        assert_eq!(cli.project, Some(PathBuf::from("samples/x")));
        assert!(USAGE.contains("--stage"));
        Ok(())
    }

    #[test]
    fn package_web_scene_flag_is_parsed_and_defaults_to_no_selection(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cli = parsed(&[
            "--package-web",
            "target/web",
            "--package-web-scene",
            "samples/marble-rush/Assets/Scenes/MarbleRush.unity",
        ])
        .map_err(std::io::Error::other)?;
        assert_eq!(
            cli.package_web_scenes,
            vec![PathBuf::from(
                "samples/marble-rush/Assets/Scenes/MarbleRush.unity"
            )]
        );
        assert!(USAGE.contains("--package-web-scene"));

        let bare = parsed(&["--package-web", "target/web"]).map_err(std::io::Error::other)?;
        assert!(bare.package_web_scenes.is_empty());
        assert_eq!(
            web_package_configuration(None, &bare.package_web_scenes, false).err(),
            Some(String::from(
                "--package-web requires at least one --package-web-scene <path>"
            ))
        );
        Ok(())
    }

    #[test]
    fn capture_reference_requires_an_input_source() {
        assert_eq!(
            parsed(&["--capture-reference", "out.bmp"]),
            Err(String::from(
                "'--capture-reference' requires a bundle directory or --project"
            ))
        );
    }

    #[test]
    fn verify_device_requires_an_input_source() {
        assert_eq!(
            parsed(&["--verify-device", "ref.bmp"]),
            Err(String::from(
                "'--verify-device' requires a bundle directory or --project"
            ))
        );
    }

    #[test]
    fn control_stdio_requires_an_input_source() {
        assert_eq!(
            parsed(&["--control-stdio"]),
            Err(String::from(
                "'--control-stdio' requires a bundle directory or --project"
            ))
        );
    }

    #[test]
    fn package_web_scene_flag_names_missing_scenes_descriptively(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cli = parsed(&[
            "--package-web",
            "target/web",
            "--package-web-scene",
            "no-such-scene.unity",
        ])
        .map_err(std::io::Error::other)?;
        let message = match web_package_configuration(None, &cli.package_web_scenes, false) {
            Err(message) => message,
            Ok(config) => unreachable!("a missing scene must fail, got {config:?}"),
        };
        assert!(
            message.contains("no-such-scene.unity") && message.contains("does not exist"),
            "the failure must name the missing scene: {message}"
        );
        Ok(())
    }

    #[test]
    fn the_web_package_names_the_product_after_the_startup_scene(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let alpha = fixture_scene("scene_alpha.unity");
        let beta = fixture_scene("scene_beta.unity");
        let config = web_package_configuration(None, &[alpha.clone(), beta.clone()], false)
            .map_err(std::io::Error::other)?;
        // The bundle starts in the first scene of the selection, so the
        // packaged product is named after that same scene.
        assert_eq!(config.product_name, "scene_alpha");
        assert_eq!(config.scenes, vec![alpha, beta]);
        Ok(())
    }

    #[test]
    fn the_help_names_the_first_scene_as_the_startup_scene() {
        assert!(
            HELP.contains("the first scene is the startup scene"),
            "the help must document the first-scene rule: {HELP}"
        );
        assert!(
            !HELP.contains("the last scene is the startup scene"),
            "the help must not document a rule the bundle does not implement: {HELP}"
        );
    }
}
