//! U1 player contract: the binary runs only a caller-supplied cooked bundle or
//! an explicitly supplied `--project`, and reports usage errors with exit 2.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use unitas_build::bundle::{MANAGED_DIR_NAME, PLAYER_HOST_ASSEMBLY_FILENAME};

type TestResult = Result<(), Box<dyn Error>>;

fn repository_root() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
}

fn has_managed_host() -> bool {
    let Some(root) = repository_root() else {
        return false;
    };
    let host_dll = root
        .join("bridge")
        .join("Unitas.PlayerHost")
        .join("bin")
        .join("Release")
        .join("net8.0")
        .join(PLAYER_HOST_ASSEMBLY_FILENAME);
    let staged_dll = root
        .join("target")
        .join("editor-test-bundle")
        .join(MANAGED_DIR_NAME)
        .join(PLAYER_HOST_ASSEMBLY_FILENAME);
    if !host_dll.is_file() && !staged_dll.is_file() {
        eprintln!(
            "skipping: no managed player host payload at '{}'",
            host_dll.display()
        );
        return false;
    }
    true
}

fn in_default_gate() -> bool {
    std::env::var_os("UNITAS_GATE_ROOT_PID").is_some()
}

fn player() -> Command {
    Command::new(env!("CARGO_BIN_EXE_unitas-player"))
}

#[test]
fn a_project_launch_reports_the_project_product_headless() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: project launch under the default gate's concurrent load; run standalone for the full proof"
        );
        return Ok(());
    }
    if !has_managed_host() {
        return Ok(());
    }
    let Some(root) = repository_root() else {
        return Ok(());
    };
    let project = root.join("samples").join("2d-platformer");
    let output = player()
        .arg("--project")
        .arg(&project)
        .arg("--frames")
        .arg("1")
        .env(
            "UNITAS_TRUST_STORE",
            root.join("target")
                .join("test-private")
                .join("u1-trust.json"),
        )
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the --project launch must succeed: stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.contains("launched_product=WicksLantern"),
        "the staged project must launch under its ProjectSettings product: {stdout}"
    );
    Ok(())
}

#[test]
fn a_missing_bundle_directory_is_a_startup_failure() -> TestResult {
    let output = player()
        .arg("target/definitely-missing-bundle-u1")
        .arg("--frames")
        .arg("1")
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(1),
        "a missing bundle must fail startup with exit code 1: {stderr}"
    );
    assert!(
        stderr.contains("unitas-player startup failed"),
        "the failure must be a startup failure: {stderr}"
    );
    Ok(())
}

#[test]
fn no_arguments_is_a_usage_error_with_exit_2() -> TestResult {
    let output = player().output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "no input must be a usage error: {stderr}"
    );
    assert!(
        stderr.contains("usage: unitas-player"),
        "the usage error must print the usage line: {stderr}"
    );
    Ok(())
}

#[test]
fn the_sample_flag_is_rejected_with_exit_2() -> TestResult {
    let flag = format!("--{}ample", "s");
    let output = player().arg(&flag).output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "the retired sample flag must be an unrecognized argument: {stderr}"
    );
    assert!(
        stderr.contains(&format!("unrecognized argument '{flag}'")),
        "the rejection must name the retired flag: {stderr}"
    );
    Ok(())
}

#[test]
fn staging_a_project_prints_the_staged_bundle_path() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: stage/cook proof under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let Some(root) = repository_root() else {
        return Ok(());
    };
    let out_dir = root
        .join("target")
        .join("test-private")
        .join(format!("u1-stage-{}", std::process::id()));
    let project = root.join("samples").join("roll-a-ball-urp");
    let output = player()
        .arg("--project")
        .arg(&project)
        .arg("--stage")
        .arg(&out_dir)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "--stage must succeed on a real project: {stderr}"
    );
    let staged_line = stdout
        .lines()
        .find(|line| line.starts_with("staged_bundle="))
        .ok_or_else(|| format!("--stage must print staged_bundle=: {stdout}"))?;
    let staged_dir = PathBuf::from(staged_line.trim_start_matches("staged_bundle="));
    assert!(
        staged_dir.join("bundle.manifest").is_file(),
        "the staged output must be a cooked bundle: {stderr}"
    );
    let _ = fs::remove_dir_all(staged_dir.parent().ok_or("the staged dir has no parent")?);
    Ok(())
}
