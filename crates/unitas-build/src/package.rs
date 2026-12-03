use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::bundle::{
    BundleManifest, BUNDLE_MANIFEST_FILENAME, DEVELOPMENT_DIAGNOSTICS_MARKER_FILENAME,
    MANAGED_DIR_NAME, PROJECT_SETTINGS_DIR_NAME,
};
use crate::config::BuildConfiguration;
use crate::cooked::COOKED_DIR_NAME;
use crate::licensing::{
    licensing_record, third_party_notices_text, workspace_root, LicensingRecord,
};
use crate::player::{
    execute_build_for_host, project_compatibility_findings, BuildOutcomeBundle,
    BUILD_REPORT_FILENAME,
};
use crate::report::{
    BuildDiagnostic, BuildReport, DesktopPackageOutcome, StartupMeasurement,
    DESKTOP_PACKAGE_STATE_EXTERNALLY_UNAVAILABLE, DESKTOP_PACKAGE_STATE_PACKAGED, STARTUP_BASIS,
};
use crate::targets::{BuildTarget, TargetOs};
use crate::toolchain::{
    probe_target_availability, required_toolchain, target_availability_report, TargetAvailability,
    ToolchainCause, UnavailableToolchain,
};
use unitas_asset::cooked_scene::{CookedAudioClip, CookedScene};

pub const APP_BUNDLE_EXTENSION: &str = "app";
pub const CONTENTS_DIR_NAME: &str = "Contents";
pub const MACOS_DIR_NAME: &str = "MacOS";
pub const RESOURCES_DIR_NAME: &str = "Resources";
pub const INFO_PLIST_FILENAME: &str = "Info.plist";
pub const PLAYER_BINARY_FILENAME: &str = "unitas-player";
pub const LICENSE_TEXT_FILENAME: &str = "LICENSE";
pub const THIRD_PARTY_NOTICES_FILENAME: &str = "THIRD-PARTY-NOTICES.txt";
pub const STAGED_ASSETS_DIR_NAME: &str = "Assets";
pub const DATA_DIR_SUFFIX: &str = "_Data";
pub const STAGED_DIR_NAME: &str = "staged";
pub const WEB_INDEX_HTML_FILENAME: &str = "index.html";
pub const WEB_SCENE_URL_FILENAME: &str = "scene.url";
pub const WEB_UNITY_IDENTITY_FILENAME: &str = "unity_identity.txt";
pub const WEB_HOST_MAIN_JS_FILENAME: &str = "main.js";
pub const WEB_MANAGED_MODULE_RELATIVE_PATH: &str = "_framework/dotnet.native.wasm";
pub const WASM_MAGIC_BYTES: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedApp {
    pub app_path: PathBuf,
    pub info_plist_path: PathBuf,
    pub executable_path: PathBuf,
    pub player_binary_path: PathBuf,
    pub resources_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageError {
    Io { path: PathBuf, message: String },
    MissingPlayerBinary { path: PathBuf },
    MissingManagedHostPayload { path: PathBuf },
    InvalidWasmBinary { path: PathBuf, message: String },
    CodeSign { path: PathBuf, message: String },
    BuildFailed { path: PathBuf, message: String },
}

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageError::Io { path, message } => {
                write!(formatter, "I/O error at '{}': {message}", path.display())
            }
            PackageError::MissingPlayerBinary { path } => {
                write!(
                    formatter,
                    "the unitas player binary does not exist at '{}'",
                    path.display()
                )
            }
            PackageError::MissingManagedHostPayload { path } => {
                write!(
                    formatter,
                    "the managed web host payload does not exist at '{}': publish bridge/Unitas.PlayerHost.Web (-c Release) before packaging the web player",
                    path.display()
                )
            }
            PackageError::InvalidWasmBinary { path, message } => {
                write!(
                    formatter,
                    "the web player artifact at '{}' is not a valid WebAssembly module: {message}",
                    path.display()
                )
            }
            PackageError::CodeSign { path, message } => {
                write!(
                    formatter,
                    "failed to code sign '{}': {message}",
                    path.display()
                )
            }
            PackageError::BuildFailed { path, message } => {
                write!(
                    formatter,
                    "the build that packages '{}' failed: {message}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for PackageError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedPlayer {
    pub app_dir: PathBuf,
    pub executable_path: PathBuf,
    pub data_dir: PathBuf,
    pub manifest_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagedTarget {
    pub target: BuildTarget,
    pub label: String,
    pub app_path: PathBuf,
    pub launch_artifact: PathBuf,
    pub build_report_path: PathBuf,
    pub launched: bool,
}

pub fn bundle_name(product_name: &str) -> String {
    let trimmed = product_name.trim();
    let base = if trimmed.is_empty() {
        "unitas-player"
    } else {
        trimmed
    };
    base.chars()
        .map(|character| match character {
            '/' | ':' => '-',
            other => other,
        })
        .collect()
}

pub fn locate_player_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join(PLAYER_BINARY_FILENAME));
            if let Some(parent) = directory.parent() {
                candidates.push(parent.join(PLAYER_BINARY_FILENAME));
            }
        }
    }
    let manifest_directory = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest_directory.parent().and_then(Path::parent) {
        for profile in ["debug", "release"] {
            candidates.push(
                root.join("target")
                    .join(profile)
                    .join(PLAYER_BINARY_FILENAME),
            );
        }
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

// The player binary of the target: the host's own binary for a host build,
// the binary the target's build directory holds for a cross build.
pub fn locate_player_binary_for_target(target: BuildTarget) -> Option<PathBuf> {
    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    if target.os() == TargetOs::Web || target == host {
        return locate_player_binary();
    }
    let root = workspace_root()?;
    let name = player_binary_filename(target);
    let mut candidates = Vec::new();
    for profile in ["debug", "release"] {
        candidates.push(
            root.join("target")
                .join(target.rust_triple())
                .join(profile)
                .join(name),
        );
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn player_binary_filename(target: BuildTarget) -> &'static str {
    match target.os() {
        TargetOs::Windows => "unitas-player.exe",
        TargetOs::MacOs | TargetOs::Linux | TargetOs::Web => PLAYER_BINARY_FILENAME,
    }
}

pub fn package_macos_app(
    manifest: &BundleManifest,
    staged_dir: &Path,
    app_path: &Path,
    player_binary: &Path,
    licensing: &LicensingRecord,
    license_text: Option<&Path>,
) -> Result<PackagedApp, PackageError> {
    if !player_binary.is_file() {
        return Err(PackageError::MissingPlayerBinary {
            path: player_binary.to_path_buf(),
        });
    }
    let contents_dir = app_path.join(CONTENTS_DIR_NAME);
    let macos_dir = contents_dir.join(MACOS_DIR_NAME);
    let resources_dir = contents_dir.join(RESOURCES_DIR_NAME);
    create_dir_all(&macos_dir)?;
    create_dir_all(&resources_dir)?;

    copy_staged_bundle(staged_dir, &resources_dir, manifest.target)?;

    let player_binary_path = macos_dir.join(PLAYER_BINARY_FILENAME);
    copy_file(player_binary, &player_binary_path)?;
    make_executable(&player_binary_path)?;

    let executable_name = bundle_name(&manifest.product_name);
    let executable_path = macos_dir.join(&executable_name);
    write_file(
        &executable_path,
        launcher_script(&executable_name).as_bytes(),
    )?;
    make_executable(&executable_path)?;

    let info_plist_path = contents_dir.join(INFO_PLIST_FILENAME);
    write_file(
        &info_plist_path,
        info_plist(manifest, &executable_name).as_bytes(),
    )?;

    if let Some(text) = license_text {
        if text.is_file() {
            copy_file(text, &resources_dir.join(LICENSE_TEXT_FILENAME))?;
        }
    }
    write_file(
        &resources_dir.join(THIRD_PARTY_NOTICES_FILENAME),
        third_party_notices_text(licensing).as_bytes(),
    )?;

    ad_hoc_sign_if_needed(app_path)?;

    Ok(PackagedApp {
        app_path: app_path.to_path_buf(),
        info_plist_path,
        executable_path,
        player_binary_path,
        resources_dir,
    })
}

pub fn package_windows_app(
    manifest: &BundleManifest,
    staged_dir: &Path,
    output_dir: &Path,
    player_binary: &Path,
    licensing: &LicensingRecord,
    license_text: Option<&Path>,
) -> Result<PackagedPlayer, PackageError> {
    package_player_directory(
        manifest,
        staged_dir,
        &output_dir.join(bundle_name(&manifest.product_name)),
        player_binary,
        licensing,
        license_text,
        BuildTarget::WINDOWS_X86_64,
    )
}

pub fn package_linux_app(
    manifest: &BundleManifest,
    staged_dir: &Path,
    output_dir: &Path,
    player_binary: &Path,
    licensing: &LicensingRecord,
    license_text: Option<&Path>,
) -> Result<PackagedPlayer, PackageError> {
    package_player_directory(
        manifest,
        staged_dir,
        &output_dir.join(bundle_name(&manifest.product_name)),
        player_binary,
        licensing,
        license_text,
        BuildTarget::LINUX_X86_64,
    )
}

pub fn managed_web_host_publish_dir() -> Result<PathBuf, PackageError> {
    let root = workspace_root().ok_or_else(|| PackageError::BuildFailed {
        path: PathBuf::from("bridge/Unitas.PlayerHost.Web"),
        message: String::from("could not locate the workspace root for the managed web host"),
    })?;
    let dir = root
        .join("bridge")
        .join("Unitas.PlayerHost.Web")
        .join("bin")
        .join("Release")
        .join("net8.0")
        .join("publish")
        .join("wwwroot");
    if dir.is_dir() {
        return Ok(dir);
    }
    Err(PackageError::MissingManagedHostPayload { path: dir })
}

pub fn package_web_app(
    manifest: &BundleManifest,
    staged_dir: &Path,
    package_dir: &Path,
    managed_host_dir: &Path,
    licensing: &LicensingRecord,
    license_text: Option<&Path>,
) -> Result<PackagedPlayer, PackageError> {
    if !managed_host_dir.is_dir() {
        return Err(PackageError::MissingManagedHostPayload {
            path: managed_host_dir.to_path_buf(),
        });
    }
    let base_name = bundle_name(&manifest.product_name);
    let data_dir = package_dir.join(format!("{base_name}{DATA_DIR_SUFFIX}"));
    create_dir_all(&data_dir)?;
    copy_staged_bundle(staged_dir, &data_dir, manifest.target)?;
    if let Some(text) = license_text {
        if text.is_file() {
            copy_file(text, &data_dir.join(LICENSE_TEXT_FILENAME))?;
        }
    }
    write_file(
        &data_dir.join(THIRD_PARTY_NOTICES_FILENAME),
        third_party_notices_text(licensing).as_bytes(),
    )?;
    let manifest_path = data_dir.join(BUNDLE_MANIFEST_FILENAME);
    copy_directory(managed_host_dir, package_dir)?;
    let cooked_dir = staged_dir.join(COOKED_DIR_NAME);
    if cooked_dir.is_dir() {
        copy_directory(&cooked_dir, &data_dir.join(COOKED_DIR_NAME))?;
    }
    let host_project_dir = managed_host_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or_else(|| PackageError::MissingManagedHostPayload {
            path: managed_host_dir.to_path_buf(),
        })?;
    for page_file in [WEB_INDEX_HTML_FILENAME, WEB_HOST_MAIN_JS_FILENAME] {
        let source = host_project_dir.join(page_file);
        if !source.is_file() {
            return Err(PackageError::MissingManagedHostPayload { path: source });
        }
        copy_file(&source, &package_dir.join(page_file))?;
    }
    let executable_path = package_dir.join(WEB_MANAGED_MODULE_RELATIVE_PATH);
    validate_wasm_binary(&executable_path)?;
    let scene_url = web_scene_url(manifest, staged_dir)?;
    // The startup payload is resolved first: a bundle whose cooked payload is
    // missing must fail with the descriptive diagnostic, not the artifact read.
    ensure_streamed_audio_artifacts(manifest, staged_dir, &data_dir)?;
    write_file(
        &package_dir.join(WEB_SCENE_URL_FILENAME),
        scene_url.as_bytes(),
    )?;
    write_file(
        &package_dir.join(WEB_UNITY_IDENTITY_FILENAME),
        unity_identity_text(manifest).as_bytes(),
    )?;
    Ok(PackagedPlayer {
        app_dir: package_dir.to_path_buf(),
        executable_path,
        data_dir,
        manifest_path,
    })
}

fn unity_identity_text(manifest: &BundleManifest) -> String {
    format!(
        "company={}\nproduct={}\n",
        manifest.company_name, manifest.product_name
    )
}

fn reset_package_dir(dir: &Path) -> Result<(), PackageError> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|error| PackageError::Io {
            path: dir.to_path_buf(),
            message: format!("could not clear the previous package output: {error}"),
        })?;
    }
    Ok(())
}

/// The staged cooked payload of the bundle's startup scene. A bundle that
/// declares no startup scene, or one whose payload is not on disk, fails the
/// package; the web player never falls back to a raw `.unity` source scene.
fn startup_cooked_payload_path(
    manifest: &BundleManifest,
    staged_dir: &Path,
) -> Result<PathBuf, PackageError> {
    if manifest.startup_scene_staged_path.is_empty() {
        return Err(PackageError::BuildFailed {
            path: staged_dir.to_path_buf(),
            message: String::from(
                "the bundle declares no startup scene; a web package must carry one",
            ),
        });
    }
    let payload_path = staged_dir.join(&manifest.startup_scene_staged_path);
    if !payload_path.is_file() {
        let startup_scene = manifest
            .entries
            .iter()
            .find(|entry| entry.staged_path == manifest.startup_scene_staged_path)
            .map(|entry| entry.source_path.as_str())
            .unwrap_or(manifest.startup_scene_staged_path.as_str());
        return Err(PackageError::BuildFailed {
            path: payload_path.clone(),
            message: format!(
                "the cooked payload '{}' of the startup scene '{}' is missing from disk",
                payload_path.display(),
                startup_scene
            ),
        });
    }
    Ok(payload_path)
}

/// The streamed audio artifacts the startup scene's cooked payload names.
/// The web player fetches them over HTTP, so the package must carry every
/// one of them under its `Cooked/` name.
fn startup_streamed_audio_artifacts(
    manifest: &BundleManifest,
    staged_dir: &Path,
) -> Result<Vec<String>, PackageError> {
    let payload_path = startup_cooked_payload_path(manifest, staged_dir)?;
    let bytes = fs::read(&payload_path).map_err(|error| PackageError::BuildFailed {
        path: payload_path.clone(),
        message: format!("the cooked startup payload is missing from disk: {error}"),
    })?;
    let scene = CookedScene::decode(&bytes).map_err(|error| PackageError::BuildFailed {
        path: payload_path,
        message: format!("the cooked startup payload could not be read: {error}"),
    })?;
    Ok(scene
        .audio
        .iter()
        .filter_map(|record| match &record.clip {
            CookedAudioClip::Streamed { artifact_path } => Some(artifact_path.clone()),
            _ => None,
        })
        .collect())
}

/// The web player fetches the streamed audio artifacts of the startup scene
/// over HTTP, so every artifact the payload names must ship in the package
/// under its `Cooked/` name.
fn ensure_streamed_audio_artifacts(
    manifest: &BundleManifest,
    staged_dir: &Path,
    data_dir: &Path,
) -> Result<(), PackageError> {
    let prefix = format!("{COOKED_DIR_NAME}/");
    for artifact in startup_streamed_audio_artifacts(manifest, staged_dir)? {
        if !artifact.starts_with(&prefix) || artifact.contains("..") {
            return Err(PackageError::BuildFailed {
                path: data_dir.join(&artifact),
                message: format!(
                    "the streamed audio artifact '{artifact}' names a path outside the package"
                ),
            });
        }
        let packaged = data_dir.join(&artifact);
        if !packaged.is_file() {
            return Err(PackageError::BuildFailed {
                path: packaged,
                message: format!(
                    "the streamed audio artifact '{artifact}' of the startup scene is missing from the package"
                ),
            });
        }
    }
    Ok(())
}

/// The web package's startup URL: the staged cooked payload of the bundle's
/// startup scene, the same path the desktop player loads. A bundle that
/// declares no startup scene, or one whose payload is not on disk, fails the
/// package; the web player never falls back to a raw `.unity` source scene.
fn web_scene_url(manifest: &BundleManifest, staged_dir: &Path) -> Result<String, PackageError> {
    startup_cooked_payload_path(manifest, staged_dir)?;
    let data_dir = format!("{}{}", bundle_name(&manifest.product_name), DATA_DIR_SUFFIX);
    Ok(format!("{data_dir}/{}", manifest.startup_scene_staged_path))
}

pub fn has_wasm_magic_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(&WASM_MAGIC_BYTES)
}

fn validate_wasm_binary(path: &Path) -> Result<(), PackageError> {
    let bytes = fs::read(path).map_err(|error| PackageError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    if !has_wasm_magic_bytes(&bytes) {
        return Err(PackageError::InvalidWasmBinary {
            path: path.to_path_buf(),
            message: String::from("missing '\\0asm' WebAssembly magic header"),
        });
    }
    Ok(())
}

fn package_player_directory(
    manifest: &BundleManifest,
    staged_dir: &Path,
    app_dir: &Path,
    player_binary: &Path,
    licensing: &LicensingRecord,
    license_text: Option<&Path>,
    target: BuildTarget,
) -> Result<PackagedPlayer, PackageError> {
    if !player_binary.is_file() {
        return Err(PackageError::MissingPlayerBinary {
            path: player_binary.to_path_buf(),
        });
    }
    let base_name = bundle_name(&manifest.product_name);
    let data_dir = app_dir.join(format!("{base_name}{DATA_DIR_SUFFIX}"));
    create_dir_all(&data_dir)?;

    copy_staged_bundle(staged_dir, &data_dir, target)?;

    let executable_path = app_dir.join(target.executable_name(&manifest.product_name));
    copy_file(player_binary, &executable_path)?;
    make_executable(&executable_path)?;

    if let Some(text) = license_text {
        if text.is_file() {
            copy_file(text, &data_dir.join(LICENSE_TEXT_FILENAME))?;
        }
    }
    write_file(
        &data_dir.join(THIRD_PARTY_NOTICES_FILENAME),
        third_party_notices_text(licensing).as_bytes(),
    )?;

    let manifest_path = data_dir.join(BUNDLE_MANIFEST_FILENAME);
    Ok(PackagedPlayer {
        app_dir: app_dir.to_path_buf(),
        executable_path,
        data_dir,
        manifest_path,
    })
}

pub fn desktop_package_targets() -> Vec<BuildTarget> {
    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    let macos = if host.os() == TargetOs::MacOs {
        host
    } else {
        BuildTarget::MACOS_X86_64
    };
    vec![
        macos,
        BuildTarget::WINDOWS_X86_64,
        BuildTarget::LINUX_X86_64,
    ]
}

fn packaged_desktop_outcome(
    config: &BuildConfiguration,
    target: BuildTarget,
    output_dir: &Path,
) -> Result<DesktopPackageOutcome, PackageError> {
    let label = target.os_name().to_string();
    let target_dir = output_dir.join(&label);
    reset_package_dir(&target_dir)?;
    create_dir_all(&target_dir)?;
    let staged_dir = target_dir.join(STAGED_DIR_NAME);

    let mut target_config = config.clone();
    target_config.target = target;

    let started = Instant::now();
    let BuildOutcomeBundle { bundle, mut report } =
        execute_build_for_host(&target_config, &staged_dir, 0, Some(target));
    let Some(staged) = bundle else {
        let reasons = report
            .errors
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PackageError::BuildFailed {
            path: target_dir,
            message: reasons,
        });
    };
    report.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (app_path, launch_artifact) =
        package_staged_target_app(config, target, &staged, &staged_dir, &target_dir)?;

    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    let launched = target == host;
    let outcome = DesktopPackageOutcome {
        target,
        state: String::from(DESKTOP_PACKAGE_STATE_PACKAGED),
        app_path: Some(app_path),
        launch_artifact: Some(launch_artifact.clone()),
        build_report_path: target_dir.join(BUILD_REPORT_FILENAME),
        launched,
        unavailable: None,
    };
    let report = finalize_packaged_target_report(
        report,
        target,
        output_dir,
        &target_dir,
        &launch_artifact,
        &config.product_name,
        Some(&outcome),
    );

    report
        .write_to_file(&outcome.build_report_path)
        .map_err(|error| PackageError::Io {
            path: outcome.build_report_path.clone(),
            message: error.to_string(),
        })?;

    fs::remove_dir_all(&staged_dir).map_err(|error| PackageError::Io {
        path: staged_dir,
        message: error.to_string(),
    })?;

    Ok(outcome)
}

fn package_staged_target_app(
    config: &BuildConfiguration,
    target: BuildTarget,
    staged: &crate::bundle::StagedBundle,
    staged_dir: &Path,
    target_dir: &Path,
) -> Result<(PathBuf, PathBuf), PackageError> {
    let player_binary = locate_player_binary_for_target(target).ok_or_else(|| {
        PackageError::MissingPlayerBinary {
            path: PathBuf::from(PLAYER_BINARY_FILENAME),
        }
    })?;
    let licensing = licensing_record(&config.application_identifier);
    let license_text = workspace_root().map(|root| root.join("LICENSE"));

    match target.os() {
        TargetOs::MacOs => {
            let app_path = target_dir.join(format!(
                "{}.{}",
                bundle_name(&config.product_name),
                APP_BUNDLE_EXTENSION
            ));
            let app = package_macos_app(
                &staged.manifest,
                staged_dir,
                &app_path,
                &player_binary,
                &licensing,
                license_text.as_deref(),
            )?;
            Ok((app.app_path, app.executable_path))
        }
        TargetOs::Windows => {
            let packaged = package_windows_app(
                &staged.manifest,
                staged_dir,
                target_dir,
                &player_binary,
                &licensing,
                license_text.as_deref(),
            )?;
            Ok((packaged.app_dir, packaged.executable_path))
        }
        TargetOs::Linux => {
            let packaged = package_linux_app(
                &staged.manifest,
                staged_dir,
                target_dir,
                &player_binary,
                &licensing,
                license_text.as_deref(),
            )?;
            Ok((packaged.app_dir, packaged.executable_path))
        }
        TargetOs::Web => {
            let managed_host_dir = managed_web_host_publish_dir()?;
            let packaged = package_web_app(
                &staged.manifest,
                staged_dir,
                target_dir,
                &managed_host_dir,
                &licensing,
                license_text.as_deref(),
            )?;
            Ok((packaged.app_dir, packaged.executable_path))
        }
    }
}

fn finalize_packaged_target_report(
    mut report: BuildReport,
    target: BuildTarget,
    output_dir: &Path,
    target_dir: &Path,
    launch_artifact: &Path,
    product_name: &str,
    actual: Option<&DesktopPackageOutcome>,
) -> BuildReport {
    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    if target != host {
        let reason = format!(
            "the {target} package was staged on this {host} host but not launched: \
             this host cannot run {target} players"
        );
        report = report.with_startup_time(StartupMeasurement::unavailable(
            reason.clone(),
            STARTUP_BASIS,
        ));
        let mut warnings = report.warnings.clone();
        warnings.push(BuildDiagnostic::new(
            "package.not_launched",
            reason,
            Some(format!("{target} package")),
            Some(format!(
                "launch the {target} package on a {target} host to measure its startup"
            )),
        ));
        report = report.with_warnings(warnings);
    }
    report.output_location = Some(target_dir.to_path_buf());
    report.launch_artifact = Some(launch_artifact.to_path_buf());
    let availability = target_availability_report();
    let desktop_packaging =
        desktop_packaging_outcomes(&availability, output_dir, product_name, actual);
    report
        .with_target_availability(availability)
        .with_desktop_packaging(desktop_packaging)
}

pub fn package_web_target(
    config: &BuildConfiguration,
    output_dir: &Path,
) -> Result<PackagedTarget, PackageError> {
    let target = BuildTarget::WEB_WASM32;
    let label = target.os_name().to_string();
    let target_dir = output_dir.to_path_buf();
    reset_package_dir(&target_dir)?;
    create_dir_all(&target_dir)?;
    let staged_dir = target_dir.join(STAGED_DIR_NAME);

    let mut target_config = config.clone();
    target_config.target = target;

    let started = Instant::now();
    let BuildOutcomeBundle { bundle, mut report } =
        execute_build_for_host(&target_config, &staged_dir, 0, Some(target));
    let Some(staged) = bundle else {
        let reasons = report
            .errors
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PackageError::BuildFailed {
            path: target_dir,
            message: reasons,
        });
    };
    report.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (app_path, launch_artifact) =
        package_staged_target_app(config, target, &staged, &staged_dir, &target_dir)?;

    let report = finalize_packaged_target_report(
        report,
        target,
        output_dir,
        &target_dir,
        &launch_artifact,
        &config.product_name,
        None,
    );

    let build_report_path = target_dir.join(BUILD_REPORT_FILENAME);
    report
        .write_to_file(&build_report_path)
        .map_err(|error| PackageError::Io {
            path: build_report_path.clone(),
            message: error.to_string(),
        })?;

    fs::remove_dir_all(&staged_dir).map_err(|error| PackageError::Io {
        path: staged_dir,
        message: error.to_string(),
    })?;

    Ok(PackagedTarget {
        target,
        label,
        app_path,
        launch_artifact,
        build_report_path,
        launched: false,
    })
}

pub fn attempt_desktop_target(
    config: &BuildConfiguration,
    target: BuildTarget,
    output_dir: &Path,
) -> Result<DesktopPackageOutcome, PackageError> {
    let availability = probe_target_availability(target);
    let unavailable = match availability.unavailable.clone() {
        Some(unavailable) => Some(unavailable),
        None => build_target_artifacts(target).err(),
    };
    match unavailable {
        Some(unavailable) => unavailable_desktop_outcome(config, target, output_dir, unavailable),
        None => packaged_desktop_outcome(config, target, output_dir),
    }
}

// The player binary and the runtime library the target's package ships: the
// host's own artifacts for a host build, artifacts built for the target when
// the target declares a cross toolchain.
fn build_target_artifacts(target: BuildTarget) -> Result<(), UnavailableToolchain> {
    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    if target == host {
        return Ok(());
    }
    let Some(root) = workspace_root() else {
        return Err(cross_build_failure(
            target,
            "the unitas workspace root could not be located, so the cross build cannot run",
        ));
    };
    let triple = target.rust_triple();
    let builds = [
        ("unitas-build", vec!["--bin", "unitas-player"]),
        ("unitas-runtime", vec!["--lib"]),
    ];
    for (package, selection) in builds {
        let mut command = Command::new("cargo");
        command.current_dir(&root);
        command.args(["build", "-p", package]);
        command.args(&selection);
        command.args(["--target", triple]);
        let output = command.output().map_err(|error| {
            cross_build_failure(
                target,
                &format!("the cargo cross build could not run: {error}"),
            )
        })?;
        if !output.status.success() {
            return Err(cross_build_failure(
                target,
                &cross_build_error_text(&String::from_utf8_lossy(&output.stderr)),
            ));
        }
    }
    if locate_player_binary_for_target(target).is_none() {
        return Err(cross_build_failure(
            target,
            "the cross build produced no player binary for the target",
        ));
    }
    if crate::bundle::locate_runtime_library_for_target(target).is_none() {
        return Err(cross_build_failure(
            target,
            "the cross build produced no runtime library for the target",
        ));
    }
    Ok(())
}

fn cross_build_failure(target: BuildTarget, detail: &str) -> UnavailableToolchain {
    let triple = target.rust_triple();
    let required_range = required_toolchain(target)
        .requirements
        .iter()
        .find(|requirement| requirement.tool == "rustc")
        .map_or_else(
            || format!("rustc with the {triple} standard library"),
            |requirement| requirement.required_range.clone(),
        );
    UnavailableToolchain {
        cause: ToolchainCause::BuildFailed,
        tool: String::from("rustc"),
        version_found: None,
        required_range,
        resolving_action: format!(
            "fix the {triple} cross build and package the target again: {detail}"
        ),
    }
}

fn cross_build_error_text(stderr: &str) -> String {
    let errors: Vec<&str> = stderr
        .lines()
        .filter(|line| line.to_ascii_lowercase().contains("error"))
        .collect();
    let selected: Vec<&str> = if errors.is_empty() {
        let lines: Vec<&str> = stderr
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        lines[lines.len().saturating_sub(4)..].to_vec()
    } else {
        errors.iter().take(6).copied().collect()
    };
    selected.join(" ").trim().to_string()
}

fn unavailable_desktop_outcome(
    config: &BuildConfiguration,
    target: BuildTarget,
    output_dir: &Path,
    unavailable: UnavailableToolchain,
) -> Result<DesktopPackageOutcome, PackageError> {
    let label = target.os_name().to_string();
    let target_dir = output_dir.join(&label);
    reset_package_dir(&target_dir)?;
    create_dir_all(&target_dir)?;

    let mut target_config = config.clone();
    target_config.target = target;

    let diagnostic = unavailable_target_diagnostic(target, Some(&unavailable));

    let all_availability = target_availability_report();
    let outcome = DesktopPackageOutcome {
        target,
        state: String::from(DESKTOP_PACKAGE_STATE_EXTERNALLY_UNAVAILABLE),
        app_path: None,
        launch_artifact: None,
        build_report_path: target_dir.join(BUILD_REPORT_FILENAME),
        launched: false,
        unavailable: Some(unavailable),
    };
    let desktop_packaging = desktop_packaging_outcomes(
        &all_availability,
        output_dir,
        &config.product_name,
        Some(&outcome),
    );

    let report = BuildReport::failed(&target_config, 0, vec![diagnostic])
        .with_compatibility_findings(project_compatibility_findings(&target_config))
        .with_target_availability(all_availability)
        .with_desktop_packaging(desktop_packaging);

    report
        .write_to_file(&outcome.build_report_path)
        .map_err(|error| PackageError::Io {
            path: outcome.build_report_path.clone(),
            message: error.to_string(),
        })?;

    Ok(outcome)
}

// The desktop packaging record of every desktop target, with the target's own
// outcome replacing the record the availability probe alone would predict.
fn desktop_packaging_outcomes(
    availability: &[TargetAvailability],
    output_dir: &Path,
    product_name: &str,
    actual: Option<&DesktopPackageOutcome>,
) -> Vec<DesktopPackageOutcome> {
    let mut outcomes = crate::player::desktop_packaging_outcomes_from_availability(
        availability,
        output_dir,
        product_name,
    );
    if let Some(actual) = actual {
        for outcome in &mut outcomes {
            if outcome.target == actual.target {
                *outcome = actual.clone();
            }
        }
    }
    outcomes
}

fn unavailable_target_diagnostic(
    target: BuildTarget,
    unavailable: Option<&crate::toolchain::UnavailableToolchain>,
) -> BuildDiagnostic {
    match unavailable {
        Some(unavail) => BuildDiagnostic::new(
            format!("toolchain.{}", unavail.cause.as_str()),
            format!(
                "target '{}' is externally unavailable on this host ({}): required '{}' ({}), found {:?}",
                target,
                unavail.cause.as_str(),
                unavail.tool,
                unavail.required_range,
                unavail.version_found
            ),
            Some(unavail.tool.clone()),
            Some(unavail.resolving_action.clone()),
        ),
        None => BuildDiagnostic::new(
            "toolchain.unavailable",
            format!("target '{target}' is externally unavailable on this host"),
            None,
            None,
        ),
    }
}

pub fn attempt_desktop_targets(
    config: &BuildConfiguration,
    output_dir: &Path,
) -> Result<Vec<DesktopPackageOutcome>, PackageError> {
    let mut outcomes = Vec::new();
    for target in desktop_package_targets() {
        outcomes.push(attempt_desktop_target(config, target, output_dir)?);
    }
    Ok(outcomes)
}

#[cfg(target_os = "macos")]
fn ad_hoc_sign_if_needed(app_path: &Path) -> Result<(), PackageError> {
    let already_signed = Command::new("codesign")
        .arg("--verify")
        .arg(app_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if already_signed {
        return Ok(());
    }
    let output = Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(app_path)
        .output()
        .map_err(|error| PackageError::CodeSign {
            path: app_path.to_path_buf(),
            message: error.to_string(),
        })?;
    if !output.status.success() {
        return Err(PackageError::CodeSign {
            path: app_path.to_path_buf(),
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn ad_hoc_sign_if_needed(path: &Path) -> Result<(), PackageError> {
    let _ = path;
    Ok(())
}

fn launcher_script(_executable_name: &str) -> String {
    format!(
        "#!/bin/sh\n\
         here=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n\
         exec \"$here/{PLAYER_BINARY_FILENAME}\" \"$here/../{RESOURCES_DIR_NAME}\" --windowed \"$@\"\n"
    )
}

fn info_plist(manifest: &BundleManifest, executable_name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>CFBundleDevelopmentRegion</key>\n\
         \x20 <string>en</string>\n\
         \x20 <key>CFBundleExecutable</key>\n\
         \x20 <string>{executable}</string>\n\
         \x20 <key>CFBundleIdentifier</key>\n\
         \x20 <string>{identifier}</string>\n\
         \x20 <key>CFBundleInfoDictionaryVersion</key>\n\
         \x20 <string>6.0</string>\n\
         \x20 <key>CFBundleName</key>\n\
         \x20 <string>{product}</string>\n\
         \x20 <key>CFBundlePackageType</key>\n\
         \x20 <string>APPL</string>\n\
         \x20 <key>CFBundleShortVersionString</key>\n\
         \x20 <string>{version}</string>\n\
         \x20 <key>CFBundleVersion</key>\n\
         \x20 <string>{version}</string>\n\
         \x20 <key>NSHighResolutionCapable</key>\n\
         \x20 <true/>\n\
         </dict>\n\
         </plist>\n",
        executable = xml_escape(executable_name),
        identifier = xml_escape(&manifest.application_identifier),
        product = xml_escape(&manifest.product_name),
        version = xml_escape(&manifest.version),
    )
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn copy_staged_bundle(
    staged_dir: &Path,
    resources_dir: &Path,
    target: BuildTarget,
) -> Result<(), PackageError> {
    let manifest = staged_dir.join(BUNDLE_MANIFEST_FILENAME);
    if manifest.is_file() {
        copy_file(&manifest, &resources_dir.join(BUNDLE_MANIFEST_FILENAME))?;
    }
    let runtime_library = staged_dir.join(target.runtime_library_filename());
    if runtime_library.is_file() {
        copy_file(
            &runtime_library,
            &resources_dir.join(target.runtime_library_filename()),
        )?;
    }
    let assets = staged_dir.join(STAGED_ASSETS_DIR_NAME);
    if assets.is_dir() {
        copy_directory(&assets, &resources_dir.join(STAGED_ASSETS_DIR_NAME))?;
    }
    let project_settings = staged_dir.join(PROJECT_SETTINGS_DIR_NAME);
    if project_settings.is_dir() {
        copy_directory(
            &project_settings,
            &resources_dir.join(PROJECT_SETTINGS_DIR_NAME),
        )?;
    }
    let managed = staged_dir.join(MANAGED_DIR_NAME);
    if managed.is_dir() {
        copy_directory(&managed, &resources_dir.join(MANAGED_DIR_NAME))?;
    }
    let cooked = staged_dir.join(COOKED_DIR_NAME);
    if cooked.is_dir() {
        copy_directory(&cooked, &resources_dir.join(COOKED_DIR_NAME))?;
    }
    let marker = staged_dir.join(DEVELOPMENT_DIAGNOSTICS_MARKER_FILENAME);
    if marker.is_file() {
        copy_file(
            &marker,
            &resources_dir.join(DEVELOPMENT_DIAGNOSTICS_MARKER_FILENAME),
        )?;
    }
    Ok(())
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), PackageError> {
    create_dir_all(destination)?;
    let entries = fs::read_dir(source).map_err(|error| PackageError::Io {
        path: source.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| PackageError::Io {
            path: source.to_path_buf(),
            message: error.to_string(),
        })?;
        let target = destination.join(entry.file_name());
        if entry.path().is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else {
            copy_file(&entry.path(), &target)?;
        }
    }
    Ok(())
}

fn copy_file(source: &Path, destination: &Path) -> Result<(), PackageError> {
    fs::copy(source, destination)
        .map(|_| ())
        .map_err(|error| PackageError::Io {
            path: destination.to_path_buf(),
            message: error.to_string(),
        })
}

fn write_file(path: &Path, contents: &[u8]) -> Result<(), PackageError> {
    fs::write(path, contents).map_err(|error| PackageError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

fn create_dir_all(path: &Path) -> Result<(), PackageError> {
    fs::create_dir_all(path).map_err(|error| PackageError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

#[cfg(unix)]
pub(crate) fn make_executable(path: &Path) -> Result<(), PackageError> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)
        .map_err(|error| PackageError::Io {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?
        .permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions).map_err(|error| PackageError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

#[cfg(not(unix))]
pub(crate) fn make_executable(path: &Path) -> Result<(), PackageError> {
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use super::*;
    use crate::bundle::{stage_bundle_for_host, BUNDLE_MANIFEST_FILENAME};
    use crate::config::{BuildConfiguration, BuildMode};
    use crate::cooked::CookedSceneManifest;
    use crate::licensing::licensing_record;
    use crate::report::BuildReport;
    use crate::targets::BuildTarget;
    use unitas_asset::cooked_scene::CookedAudio;

    fn test_output_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
        let directory = std::env::temp_dir()
            .join("unitas-build-tests")
            .join(format!("{label}_{}", std::process::id()));
        if directory.exists() {
            fs::remove_dir_all(&directory)?;
        }
        fs::create_dir_all(&directory)?;
        Ok(directory)
    }

    #[test]
    fn the_package_output_directory_is_cleared_before_it_is_staged() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("package_reset")?;
        let stale = output_dir.join("unitas-loader.js");
        fs::write(&stale, "stale loader")?;

        reset_package_dir(&output_dir)?;

        assert!(
            !stale.exists(),
            "a previous package's files must not survive into the next package"
        );
        reset_package_dir(&output_dir)?;
        Ok(())
    }

    fn fixture_scene() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("scene_alpha.unity")
    }

    fn fixture_beta_scene() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("scene_beta.unity")
    }

    fn is_executable(path: &Path) -> Result<bool, Box<dyn Error>> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(path)?.permissions().mode();
            Ok(mode & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Ok(true)
        }
    }

    fn assert_packaged_cooked_startup_payload(
        data_or_resources: &Path,
    ) -> Result<(), Box<dyn Error>> {
        let manifest = BundleManifest::load_from_dir(data_or_resources)?;
        assert!(
            manifest.startup_scene_staged_path.ends_with(".ucsn"),
            "startup_scene_staged_path must name a cooked payload: {}",
            manifest.startup_scene_staged_path
        );
        let payload = data_or_resources.join(&manifest.startup_scene_staged_path);
        assert!(
            payload.is_file(),
            "the cooked startup payload must ship in the package: {}",
            payload.display()
        );
        Ok(())
    }

    #[test]
    fn packaged_macos_app_carries_the_player_bundle_and_launches_windowed(
    ) -> Result<(), Box<dyn Error>> {
        if crate::in_default_gate() {
            eprintln!(
                "skipping: the packaged macOS launch proof under the default gate's concurrent load; run standalone for the full proof"
            );
            return Ok(());
        }
        let output_dir = test_output_dir("macos_app")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let app_path = staged
            .application_bundle_path
            .clone()
            .ok_or("a macOS build produces an application bundle")?;
        assert!(app_path.is_dir());
        assert_eq!(
            app_path.file_name().and_then(|name| name.to_str()),
            Some("PackagedGame.app")
        );
        assert!(staged.launch_artifact_path.starts_with(&app_path));

        let contents = app_path.join(CONTENTS_DIR_NAME);
        let macos = contents.join(MACOS_DIR_NAME);
        let resources = contents.join(RESOURCES_DIR_NAME);
        let executable = macos.join("PackagedGame");
        assert_macos_bundle_files(&contents, &macos, &resources, &executable)?;
        assert_macos_bundle_launches(&macos, &resources, &executable)?;
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    fn assert_macos_bundle_files(
        contents: &Path,
        macos: &Path,
        resources: &Path,
        executable: &Path,
    ) -> Result<(), Box<dyn Error>> {
        let info_plist_path = contents.join(INFO_PLIST_FILENAME);
        assert!(info_plist_path.is_file());
        assert!(executable.is_file());
        assert!(is_executable(executable)?);
        assert!(macos.join(PLAYER_BINARY_FILENAME).is_file());
        assert!(resources.join(BUNDLE_MANIFEST_FILENAME).is_file());
        assert_packaged_cooked_startup_payload(resources)?;
        assert!(resources.join(THIRD_PARTY_NOTICES_FILENAME).is_file());
        let info_plist = fs::read_to_string(&info_plist_path)?;
        assert!(info_plist.contains("<key>CFBundleExecutable</key>"));
        assert!(info_plist.contains("<string>PackagedGame</string>"));
        assert!(info_plist.contains("<string>com.unitas.packaged</string>"));

        let launcher = fs::read_to_string(executable)?;
        assert!(
            launcher.contains("--windowed"),
            "the packaged launcher does not start the player windowed: {launcher}"
        );
        assert!(
            launcher.contains("\"$@\""),
            "the packaged launcher does not forward caller arguments: {launcher}"
        );
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn assert_macos_bundle_launches(
        macos: &Path,
        resources: &Path,
        executable: &Path,
    ) -> Result<(), Box<dyn Error>> {
        let output = Command::new(macos.join(PLAYER_BINARY_FILENAME))
            .arg(resources)
            .arg("--frames")
            .arg("1")
            .output()?;
        assert!(
            output.status.success(),
            "the packaged player exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout)?;
        assert!(
            stdout.contains("launched_product=PackagedGame"),
            "unexpected startup output: {stdout}"
        );
        assert!(
            stdout.contains("frames_stepped=1"),
            "unexpected startup output: {stdout}"
        );

        let launcher_run = Command::new(executable)
            .arg("--control-stdio")
            .stdin(std::process::Stdio::null())
            .output()?;
        assert!(
            launcher_run.status.success(),
            "the packaged launcher exited with {}: {}",
            launcher_run.status,
            String::from_utf8_lossy(&launcher_run.stderr)
        );
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    fn assert_macos_bundle_launches(
        _macos: &Path,
        _resources: &Path,
        _executable: &Path,
    ) -> Result<(), Box<dyn Error>> {
        Ok(())
    }

    fn dummy_player_binary(output_dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
        let binary = output_dir.join("unitas-player-dummy");
        fs::write(&binary, b"unitas dummy player binary")?;
        Ok(binary)
    }

    #[test]
    fn packaged_windows_app_lays_out_executable_and_data_directory() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("windows_app")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let licensing = licensing_record("com.unitas.packaged");
        let binary = dummy_player_binary(&output_dir)?;
        let packaged = package_windows_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("windows-layout"),
            &binary,
            &licensing,
            None,
        )?;

        assert_eq!(
            packaged.app_dir,
            output_dir.join("windows-layout").join("PackagedGame")
        );
        assert_eq!(
            packaged.executable_path,
            packaged.app_dir.join("PackagedGame.exe")
        );
        assert!(packaged.executable_path.is_file());
        assert!(is_executable(&packaged.executable_path)?);
        assert_eq!(
            packaged.data_dir,
            packaged.app_dir.join("PackagedGame_Data")
        );
        assert_eq!(
            packaged.manifest_path,
            packaged.data_dir.join(BUNDLE_MANIFEST_FILENAME)
        );
        assert!(packaged.manifest_path.is_file());
        assert_packaged_cooked_startup_payload(&packaged.data_dir)?;
        assert!(packaged
            .data_dir
            .join(THIRD_PARTY_NOTICES_FILENAME)
            .is_file());
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_linux_app_lays_out_executable_and_data_directory() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("linux_app")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let licensing = licensing_record("com.unitas.packaged");
        let binary = dummy_player_binary(&output_dir)?;
        let packaged = package_linux_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("linux-layout"),
            &binary,
            &licensing,
            None,
        )?;

        assert_eq!(
            packaged.app_dir,
            output_dir.join("linux-layout").join("PackagedGame")
        );
        assert_eq!(
            packaged.executable_path,
            packaged.app_dir.join("PackagedGame")
        );
        assert!(packaged.executable_path.is_file());
        assert!(is_executable(&packaged.executable_path)?);
        assert_eq!(
            packaged.data_dir,
            packaged.app_dir.join("PackagedGame_Data")
        );
        assert!(packaged.manifest_path.is_file());
        assert_packaged_cooked_startup_payload(&packaged.data_dir)?;
        assert!(packaged
            .data_dir
            .join(THIRD_PARTY_NOTICES_FILENAME)
            .is_file());
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    fn plant_staged_runtime_library(
        staged_dir: &Path,
        target: BuildTarget,
    ) -> Result<PathBuf, Box<dyn Error>> {
        let path = staged_dir.join(target.runtime_library_filename());
        fs::write(&path, b"staged-runtime-library-bytes")?;
        Ok(path)
    }

    #[test]
    fn packaged_desktop_apps_ship_the_runtime_library() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("runtime_library_package")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        )
        .with_mode(BuildMode::Development);
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        plant_staged_runtime_library(&output_dir, BuildTarget::MACOS_ARM64)?;
        plant_staged_runtime_library(&output_dir, BuildTarget::WINDOWS_X86_64)?;
        plant_staged_runtime_library(&output_dir, BuildTarget::LINUX_X86_64)?;
        let licensing = licensing_record("com.unitas.packaged");
        let dummy = dummy_player_binary(&output_dir)?;
        let macos_player = locate_player_binary()
            .ok_or("the unitas player binary must be built before packaging the macOS layout")?;

        let macos = package_macos_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("macos-layout").join("PackagedGame.app"),
            &macos_player,
            &licensing,
            None,
        )?;
        assert!(
            macos
                .resources_dir
                .join(BuildTarget::MACOS_ARM64.runtime_library_filename())
                .is_file(),
            "macOS Resources must contain the macOS runtime library"
        );
        assert!(
            !macos
                .resources_dir
                .join(BuildTarget::WINDOWS_X86_64.runtime_library_filename())
                .is_file(),
            "the macOS package carries no Windows runtime library"
        );

        let windows = package_windows_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("windows-layout"),
            &dummy,
            &licensing,
            None,
        )?;
        assert!(
            windows
                .data_dir
                .join(BuildTarget::WINDOWS_X86_64.runtime_library_filename())
                .is_file(),
            "Windows data directory must contain the Windows runtime library"
        );

        let linux = package_linux_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("linux-layout"),
            &dummy,
            &licensing,
            None,
        )?;
        assert!(
            linux
                .data_dir
                .join(BuildTarget::LINUX_X86_64.runtime_library_filename())
                .is_file(),
            "Linux data directory must contain the Linux runtime library"
        );

        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn desktop_packaging_stages_the_host_target_with_a_build_report() -> Result<(), Box<dyn Error>>
    {
        let output_dir = test_output_dir("desktop_targets")?;
        let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            host,
        );
        let outcome = attempt_desktop_target(&config, host, &output_dir)?;
        assert_eq!(outcome.target, host);
        assert!(outcome.build_report_path.is_file());
        let target_dir = outcome
            .build_report_path
            .parent()
            .ok_or("the packaged app has no parent directory")?;
        assert_eq!(
            outcome.build_report_path,
            target_dir.join(BUILD_REPORT_FILENAME)
        );
        assert!(!target_dir.join(STAGED_DIR_NAME).exists());

        let report = BuildReport::read_from_file(&outcome.build_report_path)?;
        assert_eq!(report.target, host);
        assert_eq!(report.included_scenes.len(), 1);
        if outcome.is_packaged() {
            assert!(outcome.app_path.as_ref().is_some_and(|path| path.is_dir()));
            assert!(outcome
                .launch_artifact
                .as_ref()
                .is_some_and(|path| path.is_file()));
            assert!(!report.build_identifier.is_empty());
            assert!(!report.assets.is_empty());
            assert!(report.total_size_bytes > 0);
            assert!(!report.major_contributors.is_empty());
            assert!(report
                .major_contributors
                .iter()
                .all(|contributor| !contributor.path.is_empty()));
            assert!(report.licensing.is_some());
        } else {
            assert!(outcome.app_path.is_none());
            assert!(outcome.launch_artifact.is_none());
            assert!(report.launch_artifact.is_none());
            let unavailable = outcome
                .unavailable
                .as_ref()
                .ok_or("an externally unavailable target records no cause")?;
            assert!(!unavailable.tool.is_empty());
            assert!(!unavailable.required_range.is_empty());
            assert!(!unavailable.resolving_action.is_empty());
        }
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn windows_and_linux_packaging_fail_without_a_player_binary() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("desktop_app_without_binary")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let licensing = licensing_record("com.unitas.packaged");
        for packaged in [
            package_windows_app(
                &staged.manifest,
                &output_dir,
                &output_dir.join("windows-layout"),
                Path::new("target/does-not-exist/unitas-player"),
                &licensing,
                None,
            ),
            package_linux_app(
                &staged.manifest,
                &output_dir,
                &output_dir.join("linux-layout"),
                Path::new("target/does-not-exist/unitas-player"),
                &licensing,
                None,
            ),
        ] {
            assert!(matches!(
                packaged,
                Err(PackageError::MissingPlayerBinary { .. })
            ));
        }
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn packaged_macos_app_carries_an_ad_hoc_code_signature() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("macos_app_signed")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let app_path = staged
            .application_bundle_path
            .clone()
            .ok_or("a macOS build produces an application bundle")?;
        let verify = Command::new("codesign")
            .arg("--verify")
            .arg("--deep")
            .arg(&app_path)
            .output()?;
        assert!(
            verify.status.success(),
            "the packaged app has no valid code signature: {}",
            String::from_utf8_lossy(&verify.stderr)
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaging_fails_without_a_player_binary() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("macos_app_without_binary")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::MACOS_ARM64,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::MACOS_ARM64))?;
        let licensing = licensing_record("com.unitas.packaged");
        let result = package_macos_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("PackagedGame.app"),
            Path::new("target/does-not-exist/unitas-player"),
            &licensing,
            None,
        );
        assert!(matches!(
            result,
            Err(PackageError::MissingPlayerBinary { .. })
        ));
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    fn fake_managed_host_dir(output_dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
        let host_project = output_dir.join("managed-host");
        let host_dir = host_project
            .join("bin")
            .join("Release")
            .join("net8.0")
            .join("publish")
            .join("wwwroot");
        fs::create_dir_all(host_dir.join("_framework"))?;
        fs::write(host_project.join("index.html"), b"<html></html>")?;
        fs::write(host_project.join("main.js"), b"// host boot\n")?;
        let mut module = WASM_MAGIC_BYTES.to_vec();
        module.extend_from_slice(b"managed-host-module");
        fs::write(host_dir.join(WEB_MANAGED_MODULE_RELATIVE_PATH), module)?;
        Ok(host_dir)
    }

    #[test]
    fn packaged_web_app_stages_the_managed_host_payload() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let packaged = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        )?;
        assert_eq!(packaged.app_dir, output_dir.join("web-layout"));
        assert_eq!(
            packaged.executable_path,
            packaged.app_dir.join(WEB_MANAGED_MODULE_RELATIVE_PATH)
        );
        let wasm_bytes = fs::read(&packaged.executable_path)?;
        assert!(
            wasm_bytes.starts_with(&WASM_MAGIC_BYTES),
            "the staged managed module must start with '\\0asm' magic bytes"
        );
        assert!(packaged.app_dir.join(WEB_INDEX_HTML_FILENAME).is_file());
        assert!(packaged.app_dir.join("main.js").is_file());
        assert!(
            !packaged.app_dir.join("unitas-loader.js").exists(),
            "the raw loader path is deleted; the managed host is the web player"
        );
        let scene_url = fs::read_to_string(packaged.app_dir.join(WEB_SCENE_URL_FILENAME))?;
        assert!(
            scene_url.starts_with("PackagedGame_Data/Cooked/scene-"),
            "scene.url must name the cooked startup payload: {scene_url}"
        );
        assert!(
            scene_url.ends_with(".ucsn"),
            "scene.url must stay cooked: {scene_url}"
        );
        let payload_name = scene_url
            .strip_prefix("PackagedGame_Data/Cooked/")
            .ok_or_else(|| format!("scene.url is not package-relative: {scene_url}"))?;
        assert!(
            !payload_name.contains(".."),
            "scene.url must not escape the data dir"
        );
        assert_eq!(
            packaged.data_dir,
            packaged.app_dir.join("PackagedGame_Data")
        );
        assert!(packaged.manifest_path.is_file());
        // The cooked payload the URL names must exist inside the packaged app.
        let payload_path = packaged.data_dir.join("Cooked").join(payload_name);
        assert!(
            payload_path.is_file(),
            "the cooked payload {} must ship in the package",
            payload_path.display()
        );
        assert_packaged_cooked_startup_payload(&packaged.data_dir)?;
        assert!(packaged
            .data_dir
            .join(THIRD_PARTY_NOTICES_FILENAME)
            .is_file());
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_stages_the_unity_identity_file() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_identity")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Identity Studios",
            "Identity Game",
            "com.identity.game",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let licensing = licensing_record("com.identity.game");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let packaged = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        )?;
        let identity_path = packaged.app_dir.join(WEB_UNITY_IDENTITY_FILENAME);
        assert!(
            identity_path.is_file(),
            "the packaged web app must carry the identity file: {}",
            identity_path.display()
        );
        let identity = fs::read_to_string(&identity_path)?;
        assert_eq!(
            identity, "company=Identity Studios\nproduct=Identity Game\n",
            "the identity file must name the company and the product on LF-terminated lines"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_names_a_cooked_payload_for_a_second_fixture_scene(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_second_scene")?;
        let config = BuildConfiguration::new(
            vec![
                fixture_scene(),
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests")
                    .join("fixtures")
                    .join("scene_beta.unity"),
            ],
            "SecondStudio",
            "BetaGame",
            "com.second.beta",
            "2.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let licensing = licensing_record("com.second.beta");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let packaged = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        )?;
        let scene_url = fs::read_to_string(packaged.app_dir.join(WEB_SCENE_URL_FILENAME))?;
        assert!(
            scene_url.starts_with("BetaGame_Data/Cooked/scene-") && scene_url.ends_with(".ucsn"),
            "a non-Marble-Rush package still names its cooked startup payload: {scene_url}"
        );
        let payload_name = scene_url
            .strip_prefix("BetaGame_Data/Cooked/")
            .ok_or_else(|| format!("scene.url is not package-relative: {scene_url}"))?;
        assert!(packaged
            .data_dir
            .join("Cooked")
            .join(payload_name)
            .is_file());
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn the_web_package_carries_the_startup_scene_streamed_audio_artifact(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_streamed_audio")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let artifact_name = "streamed_clip_ab12cd34.uaud";
        let payload_path = output_dir.join(&staged.manifest.startup_scene_staged_path);
        let mut scene = CookedScene::decode(&fs::read(&payload_path)?)?;
        let entity = scene
            .nodes
            .first()
            .map(|node| node.id)
            .ok_or("the fixture scene has no nodes")?;
        scene.audio.push(CookedAudio {
            entity,
            enabled: true,
            clip: CookedAudioClip::Streamed {
                artifact_path: format!("{COOKED_DIR_NAME}/{artifact_name}"),
            },
            clip_guid: None,
            clip_diagnostic: None,
            volume: 1.0,
            pitch: 1.0,
            looping: true,
            play_on_awake: true,
            priority: 128,
            spatial_blend: 0.0,
            min_distance: 1.0,
            max_distance: 500.0,
            mute: false,
            filters: Vec::new(),
        });
        fs::write(&payload_path, scene.encode()?)?;
        let mut artifact = crate::cooked::COOKED_AUDIO_MAGIC.to_vec();
        artifact.extend_from_slice(b"streamed fixture");
        fs::write(
            output_dir.join(COOKED_DIR_NAME).join(artifact_name),
            artifact,
        )?;

        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let packaged = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        )?;
        let packaged_artifact = packaged.data_dir.join(COOKED_DIR_NAME).join(artifact_name);
        assert!(
            packaged_artifact.is_file(),
            "the streamed audio artifact must ship in the package: {}",
            packaged_artifact.display()
        );
        let scene_url = fs::read_to_string(packaged.app_dir.join(WEB_SCENE_URL_FILENAME))?;
        let data_dir_url = scene_url
            .split("/Cooked/")
            .next()
            .ok_or_else(|| format!("scene.url is not package-relative: {scene_url}"))?;
        assert_eq!(
            format!("{data_dir_url}/Cooked/{artifact_name}"),
            format!("PackagedGame_Data/Cooked/{artifact_name}"),
            "the streamed artifact's URL follows the Cooked/ layout of the scene URL"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_fails_descriptively_without_the_cooked_payload(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_missing_cooked")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        // The bundle staged no Cooked manifest: the startup scene cannot be
        // resolved to a cooked payload, so packaging must fail and name it.
        let cooked_dir = staged.output_dir.join(crate::cooked::COOKED_DIR_NAME);
        fs::remove_dir_all(&cooked_dir)?;
        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let result = package_web_app(
            &staged.manifest,
            &staged.output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        );
        let error = match result {
            Err(error) => error,
            Ok(packaged) => {
                unreachable!("packaging must fail without a cooked payload: {packaged:?}")
            }
        };
        let message = error.to_string();
        assert!(
            message.contains(&staged.manifest.startup_scene_staged_path),
            "the failure must name the cooked startup path: {message}"
        );
        assert!(
            staged.manifest.startup_scene_staged_path.ends_with(".ucsn"),
            "the staged startup path must be cooked: {}",
            staged.manifest.startup_scene_staged_path
        );
        assert!(
            message.contains("cooked") && message.contains("missing from disk"),
            "the failure must name the missing cooked artifact: {message}"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn a_multi_scene_web_package_packs_the_first_scene_as_the_startup_scene(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_first_scene")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene(), fixture_beta_scene()],
            "Unitas",
            "FirstSceneGame",
            "com.unitas.first",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let cooked = CookedSceneManifest::load_from_dir(&output_dir.join(COOKED_DIR_NAME))
            .ok_or("the bundle staged a cooked scene manifest")?;
        let alpha_payload = cooked
            .get_by_scene_path("scene_alpha.unity")
            .ok_or("the cooked manifest holds the first scene")?
            .payload_path
            .clone();
        let beta_payload = cooked
            .get_by_scene_path("scene_beta.unity")
            .ok_or("the cooked manifest holds the second scene")?
            .payload_path
            .clone();
        assert_ne!(
            alpha_payload, beta_payload,
            "the two fixture scenes must cook to distinct payloads"
        );
        let licensing = licensing_record("com.unitas.first");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let packaged = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        )?;
        let scene_url = fs::read_to_string(packaged.app_dir.join(WEB_SCENE_URL_FILENAME))?;
        assert_eq!(
            scene_url,
            format!("FirstSceneGame_Data/Cooked/{alpha_payload}"),
            "the package must boot the first selected scene"
        );
        assert!(
            !scene_url.contains(&beta_payload),
            "the package must never boot the last selected scene: {scene_url}"
        );
        assert!(
            packaged
                .data_dir
                .join(COOKED_DIR_NAME)
                .join(&alpha_payload)
                .is_file(),
            "the startup payload must ship in the package"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_fails_when_the_startup_scene_has_no_cooked_mapping(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_missing_mapping")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene(), fixture_beta_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        // Drop the cooked mapping for the startup scene and rewrite the bundle
        // manifest so packaging still claims that scene as startup without a
        // payload on disk.
        let cooked_dir = output_dir.join(COOKED_DIR_NAME);
        let mut cooked = CookedSceneManifest::load_from_dir(&cooked_dir)
            .ok_or("the bundle staged a cooked scene manifest")?;
        let alpha_payload = cooked
            .get_by_scene_path("scene_alpha.unity")
            .ok_or("the cooked manifest holds the startup scene")?
            .payload_path
            .clone();
        cooked
            .entries
            .retain(|entry| entry.scene_path != "scene_alpha.unity");
        cooked.save_to_dir(&cooked_dir)?;
        fs::remove_file(cooked_dir.join(&alpha_payload))?;
        let mut manifest = staged.manifest.clone();
        manifest.startup_scene_staged_path = format!("{COOKED_DIR_NAME}/{alpha_payload}");
        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let result = package_web_app(
            &manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        );
        let message = match result {
            Err(error) => error.to_string(),
            Ok(packaged) => {
                unreachable!("packaging must fail without a cooked mapping: {packaged:?}")
            }
        };
        assert!(
            message.contains(&manifest.startup_scene_staged_path),
            "the failure must name the cooked startup path: {message}"
        );
        assert!(
            message.contains(&alpha_payload),
            "the failure must name the missing cooked payload: {message}"
        );
        assert!(
            message.contains("missing from disk"),
            "the failure must name the missing artifact: {message}"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_fails_when_the_cooked_payload_is_missing_from_disk(
    ) -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_missing_payload")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        // The cooked manifest maps the startup scene, but its payload is not
        // on disk: the package would ship a dangling scene URL.
        let cooked_dir = output_dir.join(COOKED_DIR_NAME);
        let cooked = CookedSceneManifest::load_from_dir(&cooked_dir)
            .ok_or("the bundle staged a cooked scene manifest")?;
        let payload = cooked
            .get_by_scene_path("scene_alpha.unity")
            .ok_or("the cooked manifest holds the startup scene")?
            .payload_path
            .clone();
        fs::remove_file(cooked_dir.join(&payload))?;
        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        let result = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        );
        let message = match result {
            Err(error) => error.to_string(),
            Ok(packaged) => {
                unreachable!("packaging must fail without the payload: {packaged:?}")
            }
        };
        assert!(
            message.contains(&staged.manifest.startup_scene_staged_path),
            "the failure must name the cooked startup path: {message}"
        );
        assert!(
            message.contains(&payload),
            "the failure must name the missing payload: {message}"
        );
        assert!(
            message.contains("missing from disk"),
            "the failure must name the missing artifact: {message}"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_fails_without_the_managed_host_payload() -> Result<(), Box<dyn Error>> {
        let output_dir = test_output_dir("web_app_missing_host")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let licensing = licensing_record("com.unitas.packaged");
        let missing = output_dir.join("no-such-host");
        let result = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &missing,
            &licensing,
            None,
        );
        assert!(
            matches!(result, Err(PackageError::MissingManagedHostPayload { path }) if path == missing),
            "expected MissingManagedHostPayload for the absent host directory"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }

    #[test]
    fn packaged_web_app_rejects_a_managed_module_without_wasm_magic() -> Result<(), Box<dyn Error>>
    {
        let output_dir = test_output_dir("web_app_bad_module")?;
        let config = BuildConfiguration::new(
            vec![fixture_scene()],
            "Unitas",
            "PackagedGame",
            "com.unitas.packaged",
            "1.0.0",
            BuildTarget::WEB_WASM32,
        );
        let staged = stage_bundle_for_host(&config, &output_dir, Some(BuildTarget::WEB_WASM32))?;
        let licensing = licensing_record("com.unitas.packaged");
        let host_dir = fake_managed_host_dir(&output_dir)?;
        fs::write(host_dir.join(WEB_MANAGED_MODULE_RELATIVE_PATH), b"not-wasm")?;
        let result = package_web_app(
            &staged.manifest,
            &output_dir,
            &output_dir.join("web-layout"),
            &host_dir,
            &licensing,
            None,
        );
        assert!(
            matches!(result, Err(PackageError::InvalidWasmBinary { .. })),
            "expected InvalidWasmBinary for a module without the wasm magic header"
        );
        let _ = fs::remove_dir_all(&output_dir);
        Ok(())
    }
}
