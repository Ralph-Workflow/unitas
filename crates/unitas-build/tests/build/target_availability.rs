use std::error::Error;
use std::path::PathBuf;

use unitas_build::package::PackageError;
use unitas_build::toolchain::{
    evaluate_availability, packaging_targets, probe_target_availability, required_toolchain,
    target_availability_report, web_runtime_wasm32_gaps, ToolPresence, ToolchainCause,
    ToolchainRequirement, WebRuntimeCompileGap,
};
use unitas_build::{
    attempt_desktop_target, build_project, BuildConfiguration, BuildReport, StartupStatus,
};

use unitas_build::targets::{BuildTarget, TargetArch, TargetOs};

type TestResult = Result<(), Box<dyn Error>>;

fn fixture_scene() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("scene_alpha.unity")
}

fn host_config() -> BuildConfiguration {
    BuildConfiguration::new(
        vec![fixture_scene()],
        "Unitas",
        "AvailabilityGame",
        "com.unitas.availability",
        "1.0.0",
        BuildTarget::host(),
    )
}

fn in_default_gate() -> bool {
    std::env::var_os("UNITAS_GATE_ROOT_PID").is_some()
}

#[test]
fn build_report_carries_build_identifier_licensing_record_and_startup_time() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: stage/cook proof under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let workspace = std::env::temp_dir().join(format!(
        "unitas_build_availability_report_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&workspace)?;
    let output_dir = workspace.join("out");
    let config = host_config();
    let (staged, report) = match build_project(&config, &output_dir, 11) {
        Ok(pair) => pair,
        Err(boxed) => return Err(Box::new(boxed.0)),
    };

    assert!(
        !report.build_identifier.is_empty(),
        "the build report carries no build identifier"
    );
    let licensing = report
        .licensing
        .as_ref()
        .ok_or("the build report carries no licensing record")?;
    assert!(!licensing.governing_license.is_empty());
    assert!(!licensing.license_texts.is_empty());
    assert_startup_time_record(&staged, &report)?;

    let json = report.to_json();
    assert!(json.contains("\"startup_time\""));
    assert!(json.contains("\"target_availability\""));
    let parsed = BuildReport::from_json(&json)?;
    assert_eq!(parsed, report);
    std::fs::remove_dir_all(&workspace)?;
    Ok(())
}

fn assert_startup_time_record(
    staged: &unitas_build::StagedBundle,
    report: &BuildReport,
) -> TestResult {
    assert!(
        !report.startup_time.basis.is_empty(),
        "the build report carries no startup measurement basis"
    );
    match report.startup_time.status {
        StartupStatus::Measured => {
            let duration = report
                .startup_time
                .duration_ms
                .ok_or("a measured startup time carries no duration")?;
            assert!(duration > 0, "a measured startup time is not positive");
            assert!(report.startup_time.reason.is_none());
        }
        StartupStatus::Unavailable => {
            assert!(
                report.startup_time.duration_ms.is_none(),
                "an unavailable startup time carries a duration"
            );
            let reason = report
                .startup_time
                .reason
                .as_deref()
                .ok_or("an unavailable startup time carries no reason")?;
            assert!(!reason.is_empty());
        }
    }
    if staged.application_bundle_path.is_some() {
        assert!(
            staged.launch_artifact_path.is_file(),
            "a packaged application bundle carries no launch artifact at '{}'",
            staged.launch_artifact_path.display()
        );
        let reason = report.startup_time.reason.as_deref().unwrap_or_default();
        assert!(
            !reason.contains("produced no launchable player"),
            "a packaged player on this host is launchable, so the build measured its startup: {reason}"
        );
    }
    Ok(())
}

#[test]
fn every_reported_target_carries_a_complete_packaging_record() -> TestResult {
    let availability = target_availability_report();
    assert!(
        !availability.is_empty(),
        "the packaging slice reports on no target"
    );
    for entry in &availability {
        assert!(
            !entry.tools.is_empty(),
            "the target '{}' reports no required tool",
            entry.target
        );
        for tool in &entry.tools {
            assert!(!tool.tool.is_empty());
            assert!(!tool.required_range.is_empty());
            assert!(!tool.purpose.is_empty());
        }
        match &entry.unavailable {
            None => assert_eq!(entry.state(), "available"),
            Some(unavailable) => {
                assert_eq!(entry.state(), "externally_unavailable");
                assert!(!unavailable.tool.is_empty());
                assert!(!unavailable.required_range.is_empty());
                assert!(!unavailable.resolving_action.is_empty());
                assert!(
                    matches!(
                        unavailable.cause,
                        ToolchainCause::CurrentHost | ToolchainCause::MissingToolchain
                    ),
                    "the unavailable record carries an unknown cause"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_missing_cross_toolchain_is_recorded_with_the_tool_the_range_and_the_fix() -> TestResult {
    let requirement = ToolchainRequirement {
        tool: String::from("unitas-absent-cross-compiler"),
        required_range: String::from("test cross toolchain 1.0 or newer"),
        purpose: String::from("cross compiler that builds the player binary"),
        presence: ToolPresence::Command {
            program: String::from("unitas-absent-cross-compiler"),
            args: vec![String::from("--version")],
        },
        version: None,
    };
    let availability = evaluate_availability(
        BuildTarget::WINDOWS_X86_64,
        &[requirement],
        "install the absent cross toolchain",
    );

    assert!(!availability.is_available());
    let unavailable = availability
        .unavailable
        .as_ref()
        .ok_or("an absent tool leaves the target externally unavailable")?;
    assert_eq!(unavailable.cause, ToolchainCause::MissingToolchain);
    assert_eq!(unavailable.tool, "unitas-absent-cross-compiler");
    assert_eq!(
        unavailable.required_range,
        "test cross toolchain 1.0 or newer"
    );
    assert_eq!(
        unavailable.resolving_action,
        "install the absent cross toolchain"
    );
    assert!(unavailable.version_found.is_none());
    Ok(())
}

#[test]
fn a_cross_target_with_its_declared_toolchain_is_available_and_a_target_without_one_is_not(
) -> TestResult {
    let forced_windows = required_toolchain(BuildTarget::WINDOWS_X86_64)
        .requirements
        .iter()
        .map(|requirement| ToolchainRequirement {
            presence: ToolPresence::Present,
            ..requirement.clone()
        })
        .collect::<Vec<_>>();
    let availability = evaluate_availability(
        BuildTarget::WINDOWS_X86_64,
        &forced_windows,
        "install the windows cross toolchain",
    );
    assert!(
        availability.is_available(),
        "a windows target whose declared toolchain is installed is cross-buildable, not externally unavailable: {:?}",
        availability.unavailable
    );
    assert!(availability.unavailable.is_none());
    assert_eq!(availability.state(), "available");

    let macos = macos_target_without_cross_toolchain();
    let forced_macos = required_toolchain(macos)
        .requirements
        .iter()
        .map(|requirement| ToolchainRequirement {
            presence: ToolPresence::Present,
            ..requirement.clone()
        })
        .collect::<Vec<_>>();
    let availability = evaluate_availability(
        macos,
        &forced_macos,
        "run the packaging on the target's own host",
    );
    assert!(!availability.is_available());
    let unavailable = availability
        .unavailable
        .as_ref()
        .ok_or("a target without a declared cross toolchain records no cause")?;
    assert_eq!(unavailable.cause, ToolchainCause::CurrentHost);
    assert!(!unavailable.tool.is_empty());
    assert!(!unavailable.required_range.is_empty());
    assert!(!unavailable.resolving_action.is_empty());
    Ok(())
}

// The macOS target that is not this host: the platform whose toolchain the
// product declares for its own hosts only, never as a cross toolchain.
fn macos_target_without_cross_toolchain() -> BuildTarget {
    if BuildTarget::current_host() == Some(BuildTarget::MACOS_ARM64) {
        BuildTarget::MACOS_X86_64
    } else {
        BuildTarget::MACOS_ARM64
    }
}

#[test]
fn windows_and_linux_packaging_name_the_cross_toolchain_each_target_requires() -> TestResult {
    let windows = required_toolchain(BuildTarget::WINDOWS_X86_64);
    let windows_tools: Vec<&str> = windows
        .requirements
        .iter()
        .map(|requirement| requirement.tool.as_str())
        .collect();
    assert!(windows_tools.contains(&"x86_64-w64-mingw32-gcc"));
    assert!(windows_tools.contains(&"x86_64-w64-mingw32-windres"));
    assert!(windows_tools.contains(&"dotnet-runtime-pack-win-x64"));
    assert_eq!(windows.target.rust_triple(), "x86_64-pc-windows-gnu");
    assert_eq!(windows.target.dotnet_runtime_identifier(), "win-x64");
    assert!(windows
        .resolving_action
        .contains("rustup target add x86_64-pc-windows-gnu"));

    let linux = required_toolchain(BuildTarget::LINUX_X86_64);
    let linux_tools: Vec<&str> = linux
        .requirements
        .iter()
        .map(|requirement| requirement.tool.as_str())
        .collect();
    assert!(linux_tools.contains(&"x86_64-linux-gnu-gcc"));
    assert!(linux_tools.contains(&"dotnet-runtime-pack-linux-x64"));
    assert_eq!(linux.target.rust_triple(), "x86_64-unknown-linux-gnu");
    assert_eq!(linux.target.dotnet_runtime_identifier(), "linux-x64");
    assert!(linux
        .resolving_action
        .contains("rustup target add x86_64-unknown-linux-gnu"));

    let targets = packaging_targets();
    assert!(targets.contains(&BuildTarget::WINDOWS_X86_64));
    assert!(targets.contains(&BuildTarget::LINUX_X86_64));
    if let Some(host) = BuildTarget::current_host() {
        assert!(targets.contains(&host));
    }
    Ok(())
}

#[test]
fn desktop_packaging_outcome_builds_supported_target_and_records_externally_unavailable_cross_targets(
) -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: stage/cook proof under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let workspace = std::env::temp_dir().join(format!(
        "unitas_build_multi_target_outcome_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&workspace);
    std::fs::create_dir_all(&workspace)?;
    let config = unitas_build::marble_rush_build_configuration(None)?;
    let results = unitas_build::package::attempt_desktop_targets(&config, &workspace)?;
    assert_eq!(results.len(), 3);

    for outcome in &results {
        assert_desktop_packaging_outcome(outcome)?;
        assert_packaged_artifacts_are_target_true(outcome, &config.product_name)?;
    }

    let (_, host_report) = match unitas_build::build_project_for_host(
        &config,
        &workspace.join("host_build"),
        10,
        None,
    ) {
        Ok(pair) => pair,
        Err(boxed) => return Err(Box::new(boxed.0)),
    };
    assert_eq!(host_report.desktop_packaging.len(), 3);
    let json = host_report.to_json();
    assert!(json.contains("\"desktop_packaging\""));
    let round_trip = BuildReport::from_json(&json)?;
    assert_eq!(round_trip.desktop_packaging, host_report.desktop_packaging);

    std::fs::remove_dir_all(&workspace)?;
    Ok(())
}

fn assert_desktop_packaging_outcome(outcome: &unitas_build::DesktopPackageOutcome) -> TestResult {
    if outcome.is_packaged() {
        assert_eq!(outcome.state, "packaged");
        assert!(outcome.app_path.as_ref().is_some_and(|p| p.is_dir()));
        assert!(outcome
            .launch_artifact
            .as_ref()
            .is_some_and(|p| p.is_file()));
        assert!(outcome.unavailable.is_none());
    } else {
        assert_eq!(outcome.state, "externally_unavailable");
        let unavailable = outcome
            .unavailable
            .as_ref()
            .ok_or("externally unavailable target must record precise cause")?;
        assert!(!unavailable.tool.is_empty());
        assert!(!unavailable.required_range.is_empty());
        assert!(!unavailable.resolving_action.is_empty());
        assert!(outcome.app_path.is_none());
        assert!(outcome.launch_artifact.is_none());
    }
    assert!(outcome.build_report_path.is_file());
    let target_report = BuildReport::read_from_file(&outcome.build_report_path)?;
    assert_eq!(target_report.target, outcome.target);
    assert_eq!(target_report.desktop_packaging.len(), 3);
    Ok(())
}

// The artifact a desktop package ships must be the target's own artifact: the
// target's executable format, the target's runtime library, and no artifact at
// all for a target the host cannot build.
fn assert_packaged_artifacts_are_target_true(
    outcome: &unitas_build::DesktopPackageOutcome,
    product_name: &str,
) -> TestResult {
    let target = outcome.target;
    let host = BuildTarget::current_host().unwrap_or_else(BuildTarget::host);
    let target_library = target.runtime_library_filename();
    if !outcome.is_packaged() {
        assert!(outcome.app_path.is_none());
        assert!(outcome.launch_artifact.is_none());
        let unavailable = outcome
            .unavailable
            .as_ref()
            .ok_or("an externally unavailable target records no cause")?;
        assert!(!unavailable.tool.is_empty());
        assert!(!unavailable.required_range.is_empty());
        assert!(!unavailable.resolving_action.is_empty());
        let target_dir = outcome
            .build_report_path
            .parent()
            .ok_or("the build report has no parent directory")?;
        for entry in std::fs::read_dir(target_dir)? {
            let entry = entry?;
            assert!(
                !entry.path().is_dir(),
                "an externally unavailable target stages no application directory at '{}'",
                entry.path().display()
            );
        }
        return Ok(());
    }

    let app_path = outcome
        .app_path
        .as_ref()
        .ok_or("a packaged target records no application directory")?;
    let launch_artifact = outcome
        .launch_artifact
        .as_ref()
        .ok_or("a packaged target records no launch artifact")?;
    assert!(app_path.is_dir());
    assert!(launch_artifact.is_file());

    let executable = packaged_executable(app_path, target, product_name)
        .ok_or("the packaged target carries no player executable")?;
    assert_executable_matches_target(&executable, target)?;

    for foreign in [
        BuildTarget::WINDOWS_X86_64,
        BuildTarget::MACOS_ARM64,
        BuildTarget::LINUX_X86_64,
    ] {
        if foreign == target {
            continue;
        }
        let foreign_library = foreign.runtime_library_filename();
        assert!(
            !package_carries(app_path, foreign_library),
            "the {} package must carry no foreign runtime library '{}'",
            target.os_name(),
            foreign_library
        );
    }
    if target != host || unitas_build::bundle::locate_runtime_library_for_target(target).is_some() {
        assert!(
            package_carries(app_path, target_library),
            "the {} package must carry the target's runtime library '{}'",
            target.os_name(),
            target_library
        );
    }
    Ok(())
}

fn packaged_executable(
    app_path: &std::path::Path,
    target: BuildTarget,
    product_name: &str,
) -> Option<PathBuf> {
    match target.os() {
        TargetOs::MacOs => Some(
            app_path
                .join("Contents")
                .join("MacOS")
                .join("unitas-player"),
        ),
        TargetOs::Windows => Some(app_path.join(format!("{product_name}.exe"))),
        TargetOs::Linux => Some(app_path.join(product_name)),
        TargetOs::Web => None,
    }
}

fn package_carries(app_path: &std::path::Path, file_name: &str) -> bool {
    fn search(directory: &std::path::Path, file_name: &str) -> bool {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return false;
        };
        entries.flatten().any(|entry| {
            let path = entry.path();
            if path.is_dir() {
                search(&path, file_name)
            } else {
                path.file_name().and_then(|name| name.to_str()) == Some(file_name)
            }
        })
    }
    search(app_path, file_name)
}

fn assert_executable_matches_target(path: &std::path::Path, target: BuildTarget) -> TestResult {
    let bytes = std::fs::read(path)?;
    let matches = match target.os() {
        TargetOs::Windows => bytes.starts_with(b"MZ"),
        TargetOs::Linux => bytes.starts_with(&[0x7f, b'E', b'L', b'F']),
        TargetOs::MacOs => {
            bytes.len() >= 4
                && matches!(
                    &bytes[0..4],
                    [0xcf | 0xce, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe]
                )
        }
        TargetOs::Web => true,
    };
    assert!(
        matches,
        "the packaged executable at '{}' does not carry the {} binary format",
        path.display(),
        target.os_name()
    );
    Ok(())
}

#[test]
fn web_target_probes_wasm32_rust_target_and_chrome_and_reports_unavailable_when_a_web_tool_is_missing(
) -> TestResult {
    assert_web_target_properties();
    assert_web_toolchain_requirements();

    let availability = probe_target_availability(BuildTarget::WEB_WASM32);
    let rustc_probe = availability
        .tools
        .iter()
        .find(|probe| probe.tool == "rustc")
        .ok_or("web target availability must probe the rustc wasm32-unknown-unknown standard library, the toolchain the web lane actually invokes via 'cargo build -p unitas-runtime --target wasm32-unknown-unknown'")?;
    assert!(rustc_probe
        .required_range
        .contains("wasm32-unknown-unknown"));
    let chrome_probe = availability
        .tools
        .iter()
        .find(|probe| probe.tool == "chrome")
        .ok_or("web target availability must probe the Chrome browser (CHROME_PATH, then /Applications/Google Chrome.app) that runs the packaged wasm player in the web play lane")?;

    if !(rustc_probe.present && chrome_probe.present) {
        assert!(!availability.is_available());
        assert_eq!(availability.state(), "externally_unavailable");
        let unavailable = availability.unavailable.as_ref().ok_or(
            "a missing web toolchain component must mark the web target externally unavailable",
        )?;
        assert_eq!(unavailable.cause, ToolchainCause::MissingToolchain);
        let expected_tool = if !rustc_probe.present {
            "rustc"
        } else {
            "chrome"
        };
        assert_eq!(unavailable.tool, expected_tool);
        assert!(
            unavailable.resolving_action.contains("CHROME_PATH"),
            "the resolving action must explain how to point unitas at Chrome"
        );
        assert!(
            !unavailable.resolving_action.contains("emcc")
                && !unavailable.resolving_action.contains("emsdk"),
            "the resolving action must not name Emscripten: the web build runs 'cargo build -p unitas-runtime --target wasm32-unknown-unknown' and never invokes emcc, so the old emsdk instruction encoded a toolchain the build does not use"
        );
    }

    assert_web_attempt_outcome(rustc_probe.present, chrome_probe.present)?;

    let gaps: &[WebRuntimeCompileGap] = web_runtime_wasm32_gaps();
    assert_eq!(
        gaps.len(),
        4,
        "the wasm32 runtime compiles cleanly, but the four runtime capability gaps that remain on web must stay recorded: managed script compilation does not reach the browser, video decode reports PlatformLimited, the zero-elapsed clock stub is confined to the non-shipping wasm32-unknown-unknown triple, and the raw wasm32 staticlib has no page glue: {gaps:?}"
    );
    for gap in gaps {
        assert!(!gap.crate_name.is_empty());
        assert!(!gap.version.is_empty());
        assert!(!gap.dependency_chain.is_empty());
        assert!(!gap.failure_summary.is_empty());
    }
    assert_eq!(
        gaps[0].dependency_chain,
        "managed scripting on web; bridge/Unitas.PlayerHost.Web/Unitas.PlayerHost.Web.csproj drops the Roslyn-backed Unitas.PlayerHost reference under -p:UnitasWebHost=true and compiles only PlayerHostStage.cs, so bridge/Unitas.Scripting is not shipped to the browser",
        "the managed scripting gap must name the browser host publish that drops the Roslyn compiler"
    );
    assert_eq!(
        gaps[0].failure_summary,
        "the .NET runtime hosts in the browser through the .NET WebAssembly player host in bridge/Unitas.PlayerHost.Web, which loads the packaged script payload (Assembly-CSharp.dll and Unitas.Generated.dll), initializes scene-bound MonoBehaviours (Awake, OnEnable, Start) and drives their per-frame callbacks (FixedUpdate, Update, LateUpdate) and contact callbacks (Collision, Trigger), advances the managed clock (Time.Advance per frame), installs the Input, Physics 3D and 2D, CharacterController, and runtime-object providers, materializes a Rigidbody on a scene-bound script whose entity holds a simulated body and seeds it from that body, and pumps coroutines and Invoke every frame; runtime Roslyn script compilation is not shipped to the web target, the browser gamepad wiring (the page polls navigator.getGamepads and hands the managed host the connected, button, and axis changes), the OnApplicationFocus and OnApplicationPause delivery (the browser page reports the window focus and the document visibility to the managed host, and the desktop player forwards the window focus through the script-host entry table), and the keyboard focus and capture UX (the page keeps the game keys from scrolling and focuses the canvas on a click) are delivered, and the remaining web limitations are collider component materialization, the audio, UI, scene, and application providers, touch JavaScript wiring (multi-touch is unimplemented), and video decode (PlatformLimited)",
        "the managed scripting gap must record that the .NET runtime hosts in the browser while project script compilation does not reach the web target"
    );
    assert_eq!(
        gaps[3].dependency_chain,
        "browser host route; bridge/Unitas.PlayerHost.Web/Host.cs calls UnitasWebPresent and the unitas_runtime_input_* ABI, crates/unitas-runtime/src/web_presenter.rs presents frames through the wgpu GL/GLES path in crates/unitas-render/src/web.rs, and crates/unitas-audio/src/web_output.rs holds the ScriptProcessorNode audio ring",
        "the present, input, and audio gap must name the browser host route that carries them"
    );
    assert_eq!(
        gaps[3].failure_summary,
        "rendering, input, and audio output are wired through the browser host in bridge/Unitas.PlayerHost.Web: it presents frames through crates/unitas-runtime/src/web_presenter.rs, reads browser input, and mixes audio through the ScriptProcessorNode ring in crates/unitas-audio/src/web_output.rs; the raw unitas-web-module wasm32 staticlib carries no page glue and boots headlessly on its own",
        "the present, input, and audio gap must record that the browser host wires them and that only the page glue around the raw staticlib is missing"
    );
    Ok(())
}

fn assert_web_target_properties() {
    assert_eq!(BuildTarget::WEB_WASM32.os(), TargetOs::Web);
    assert_eq!(BuildTarget::WEB_WASM32.arch(), TargetArch::Wasm32);
    assert_eq!(BuildTarget::WEB_WASM32.identifier(), "web-wasm32");
    assert_eq!(
        BuildTarget::WEB_WASM32.rust_triple(),
        "wasm32-unknown-unknown"
    );
    assert_eq!(BuildTarget::WEB_WASM32.primary_linker(), "rust-lld");
    assert_eq!(
        BuildTarget::from_env("web", "wasm32"),
        Some(BuildTarget::WEB_WASM32)
    );
    assert_eq!(
        BuildTarget::from_env("webgl", "wasm32"),
        Some(BuildTarget::WEB_WASM32)
    );
}

fn assert_web_toolchain_requirements() {
    let web_toolchain = required_toolchain(BuildTarget::WEB_WASM32);
    let web_tools: Vec<&str> = web_toolchain
        .requirements
        .iter()
        .map(|req| req.tool.as_str())
        .collect();
    assert!(web_tools.contains(&"rustc"));
    assert!(
        web_tools.contains(&"chrome"),
        "the web toolchain must probe the Chrome browser that runs the packaged wasm player"
    );
    assert!(
        !web_tools.contains(&"emcc"),
        "the web toolchain must not require emcc: the web lane builds with 'cargo build -p unitas-runtime --target wasm32-unknown-unknown' and never invokes emcc, so the old emcc requirement encoded a toolchain the build does not use"
    );
    assert!(web_toolchain
        .resolving_action
        .contains("rustup target add wasm32-unknown-unknown"));
    assert!(web_toolchain.resolving_action.contains("CHROME_PATH"));
    assert!(
        !web_toolchain.resolving_action.contains("emsdk"),
        "the resolving action must not send users to the Emscripten SDK: the web build never invokes emcc"
    );

    let targets = packaging_targets();
    assert!(targets.contains(&BuildTarget::WEB_WASM32));
}

fn assert_web_attempt_outcome(rustc_present: bool, chrome_present: bool) -> TestResult {
    let workspace = std::env::temp_dir().join(format!(
        "unitas_build_web_target_outcome_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&workspace);
    std::fs::create_dir_all(&workspace)?;
    let mut web_config = host_config();
    web_config.target = BuildTarget::WEB_WASM32;
    if !(rustc_present && chrome_present) {
        // The web package needs the published managed host, and the web lane owns
        // publishing it; only the missing-tool outcome is asserted here.
        let outcome = match attempt_desktop_target(&web_config, BuildTarget::WEB_WASM32, &workspace)
        {
            Ok(outcome) => outcome,
            Err(error @ PackageError::MissingManagedHostPayload { .. }) => {
                let message = error.to_string();
                assert!(
                    message.contains("publish bridge/Unitas.PlayerHost.Web"),
                    "the missing managed web host must name the publish step the web lane owns, got: {message}"
                );
                std::fs::remove_dir_all(&workspace)?;
                return Ok(());
            }
            Err(error) => return Err(Box::new(error)),
        };
        assert_eq!(outcome.state, "externally_unavailable");
        let unavailable = outcome
            .unavailable
            .as_ref()
            .ok_or("web package outcome must record the missing web toolchain component")?;
        assert_eq!(unavailable.cause, ToolchainCause::MissingToolchain);
        let expected_tool = if !rustc_present { "rustc" } else { "chrome" };
        assert_eq!(unavailable.tool, expected_tool);
        assert!(
            !unavailable.resolving_action.contains("emcc")
                && !unavailable.resolving_action.contains("emsdk"),
            "the outcome must not direct users to Emscripten: the web build never invokes emcc"
        );
        assert!(outcome.build_report_path.is_file());
        let report_text = std::fs::read_to_string(&outcome.build_report_path)?;
        assert!(report_text.contains("\"target\": \"web-wasm32\""));
        assert!(report_text.contains("\"architecture\": \"wasm32\""));
        assert!(report_text.contains("toolchain.missing_toolchain"));
    }
    std::fs::remove_dir_all(&workspace)?;
    Ok(())
}
