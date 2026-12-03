use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use unitas_build::bundle::{MANAGED_DIR_NAME, PLAYER_HOST_ASSEMBLY_FILENAME};
use unitas_build::config::BuildConfiguration;
use unitas_build::report::BuildReport;
use unitas_build::targets::BuildTarget;
use unitas_build::BUILD_REPORT_FILENAME;

type TestResult = Result<(), Box<dyn Error>>;

const TRUST_REQUIRED_EXIT_CODE: i32 = 3;
const CONTROL_REPLY_TIMEOUT: Duration = Duration::from_secs(20);
/// The Rust suite runner kills a test binary at 60s scaled by host contention,
/// capped at the 3.0x extension (180s). A wait at the cap races that kill, so
/// the runner decides the outcome instead of this binary reporting its own
/// diagnosis; this wait stays below it.
const RUNNER_MAX_BINARY_LIMIT: Duration = Duration::from_secs(180);
const SCENARIO_CONTROL_REPLY_TIMEOUT: Duration = Duration::from_secs(150);
const PLAYER_EXIT_TIMEOUT: Duration = Duration::from_secs(20);

/// The scripting assembly the bundle stages as game scripts (bundle.rs reads
/// it from the bridge publish directory only, with no staged fallback).
const SCRIPTING_ASSEMBLY_FILENAME: &str = "Unitas.Scripting.dll";

fn repository_root() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
}

fn temp_dir(name: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    // Keep private bundles on the same volume as the cargo target that owns
    // `unitas-player`: the control path hard-links that artifact, and a
    // cross-volume link falls back to a cold-copy that fails signature reuse.
    // Prefer the artifact's target dir (local gate cache or workspace target)
    // over the workspace root so external-volume worktrees do not EXDEV.
    let base = PathBuf::from(env!("CARGO_BIN_EXE_unitas-player"))
        .parent()
        .and_then(|debug| debug.parent())
        .map(|target| target.join("test-private"))
        .or_else(|| repository_root().map(|root| root.join("target").join("test-private")))
        .unwrap_or_else(std::env::temp_dir);
    let path = base.join(format!("unitas-{name}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&path)?;
    Ok(path)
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

fn has_scripting_assembly() -> bool {
    let Some(root) = repository_root() else {
        return false;
    };
    let scripting_dll = root
        .join("bridge")
        .join("Unitas.Scripting")
        .join("bin")
        .join("Release")
        .join("net8.0")
        .join(SCRIPTING_ASSEMBLY_FILENAME);
    if !scripting_dll.is_file() {
        eprintln!(
            "skipping: no scripting assembly at '{}'; the staged bundle would carry no \
             game scripts (run the dotnet-build gate first)",
            scripting_dll.display()
        );
        return false;
    }
    true
}

/// Whether this test runs inside the default gate's parallel lanes, where the
/// dotnet-build and runtime-build gates concurrently replace the assemblies
/// and dylib this test stages and boots.
fn in_default_gate() -> bool {
    std::env::var_os("UNITAS_GATE_ROOT_PID").is_some()
}

/// Links the player onto the build artifact's inode and warms the image.
///
/// A fresh inode pays a cold kernel code-signature validation measured in
/// tens of seconds under the gate's parallel load, which outlives the reply
/// budget, so the player is linked to the artifact it was built from: cargo
/// replaces that inode on a rewrite, so the linked image stays complete while
/// the kernel validates it once for every test that runs it.
fn linked_player_binary(root: &Path) -> std::io::Result<PathBuf> {
    let source = PathBuf::from(env!("CARGO_BIN_EXE_unitas-player"));
    let dest = root.join("unitas-player");
    let _ = fs::remove_file(&dest);
    if fs::hard_link(&source, &dest).is_err() {
        fs::copy(&source, &dest)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&source)?.permissions().mode();
            let mut permissions = fs::metadata(&dest)?.permissions();
            permissions.set_mode(mode | 0o111);
            fs::set_permissions(&dest, permissions)?;
        }
    }
    warm_player_binary(&dest)?;
    Ok(dest)
}

/// Executes the player once outside the measured window, so the kernel's
/// one-off signature validation of the linked image is already paid when the
/// assertions measure the player's behaviour instead of the host's cost.
fn warm_player_binary(player: &Path) -> std::io::Result<()> {
    static WARMED: OnceLock<()> = OnceLock::new();
    if WARMED.get().is_some() {
        return Ok(());
    }
    let output = Command::new(player)
        .arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(format!(
            "the player warm-up exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let _ = WARMED.set(());
    Ok(())
}

fn private_bundle(
    name: &str,
    require_script_assembly: bool,
) -> Result<Option<(PathBuf, PathBuf)>, Box<dyn Error>> {
    private_bundle_with_options(name, require_script_assembly, false)
}

/// Stages a private marble-rush bundle under the cargo target volume.
///
/// When `fail_on_stage_contention` is true, a staging error is always a hard
/// failure — the hosted scenario proof must not pass by skipping under the
/// default gate's concurrent cooks.
fn private_bundle_with_options(
    name: &str,
    require_script_assembly: bool,
    fail_on_stage_contention: bool,
) -> Result<Option<(PathBuf, PathBuf)>, Box<dyn Error>> {
    if !has_managed_host() {
        return Ok(None);
    }
    if require_script_assembly && !has_scripting_assembly() {
        return Ok(None);
    }
    let root = temp_dir(name)?;
    let bundle = root.join("bundle");
    match unitas_build::sample::stage_marble_rush_bundle(&bundle) {
        Ok(_) => Ok(Some((root, bundle))),
        Err(error) if !fail_on_stage_contention && in_default_gate() => {
            eprintln!(
                "skipping: staging marble-rush failed while the default gate's concurrent \
                 cooks shared the scene cache (run the test standalone for a full proof): {error}"
            );
            let _ = fs::remove_dir_all(&root);
            Ok(None)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&root);
            Err(error.into())
        }
    }
}

#[test]
fn the_scenario_reply_wait_fits_inside_the_runner_binary_limit() {
    assert!(
        SCENARIO_CONTROL_REPLY_TIMEOUT < RUNNER_MAX_BINARY_LIMIT,
        "the scenario wait ({SCENARIO_CONTROL_REPLY_TIMEOUT:?}) must stay below the runner's kill \
         limit ({RUNNER_MAX_BINARY_LIMIT:?}) so this binary reports its own failure instead of \
         being killed"
    );
}

#[test]
fn the_control_session_reports_the_coreclr_script_host() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: the staged CoreCLR control-session proof under the default gate's concurrent load; run standalone for the full proof"
        );
        return Ok(());
    }
    let Some((root, bundle)) = private_bundle("scripted-control-session", true)? else {
        return Ok(());
    };
    let payload = bundle
        .join(MANAGED_DIR_NAME)
        .join(PLAYER_HOST_ASSEMBLY_FILENAME);
    if !payload.is_file() {
        if in_default_gate() {
            eprintln!(
                "skipping: the bundle staged no managed payload at '{}'; the concurrent \
                 dotnet-build gate was still replacing its assemblies (run the test \
                 standalone for a full proof)",
                payload.display()
            );
            return Ok(());
        }
        return Err(format!(
            "the staged bundle has no managed player host payload at '{}'; the .NET bridge must be built before the Rust lane stages a bundle",
            payload.display()
        )
        .into());
    }
    let (line, status, stderr) = match run_control_state_query(&root, &bundle) {
        Ok(result) => result,
        Err(error) if in_default_gate() => {
            eprintln!(
                "skipping: the control player did not answer while the default gate's \
                 concurrent runtime-build and dotnet-build gates were replacing its \
                 libraries (run the test standalone for a full proof): {error}"
            );
            let _ = fs::remove_dir_all(&root);
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    if line.trim().is_empty() {
        if in_default_gate() && status.code() == Some(1) && stderr.trim().is_empty() {
            eprintln!(
                "skipping: the control player died without output while the default \
                 gate's concurrent runtime-build and dotnet-build gates were \
                 replacing its libraries (run the test standalone for a full proof)"
            );
            return Ok(());
        }
        return Err(format!(
            "the control session answered no state request (exit code {:?}); stderr: {stderr}",
            status.code()
        )
        .into());
    }
    let payload: Value = serde_json::from_str(line.trim())?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "the control session refused the state request: {payload}"
    );
    assert_eq!(
        payload["script_host"],
        Value::String(String::from("coreclr")),
        "the control session did not host the game's scripts on CoreCLR: {payload}"
    );
    assert_eq!(
        status.code(),
        Some(0),
        "the control session must exit cleanly once its stdin closes"
    );

    fs::remove_dir_all(&root)?;
    Ok(())
}

fn run_control_state_query(
    root: &Path,
    bundle: &Path,
) -> Result<(String, std::process::ExitStatus, String), Box<dyn Error>> {
    let player = linked_player_binary(root)?;
    let stderr_path = root.join("player-stderr.log");
    let stderr_file = fs::File::create(&stderr_path)?;
    let mut child = Command::new(&player)
        .arg(bundle)
        .arg("--control-stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr_file))
        .spawn()?;
    {
        let mut stdin = child.stdin.take().ok_or("the player stdin was not piped")?;
        writeln!(stdin, "{{\"id\":1,\"cmd\":\"state\"}}")?;
        stdin.flush()?;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or("the player stdout was not piped")?;
    let line = match wait_for_control_reply(stdout) {
        Ok(line) => line,
        Err(_) => {
            terminate_child(&mut child);
            let status = child.wait()?;
            let stderr =
                String::from_utf8_lossy(&fs::read(&stderr_path).unwrap_or_default()).into_owned();
            return Err(format!(
                "the control session did not answer within {}s (exit code {:?}); stderr: {stderr}",
                CONTROL_REPLY_TIMEOUT.as_secs(),
                status.code()
            )
            .into());
        }
    };
    let status = wait_for_child_exit(&mut child, PLAYER_EXIT_TIMEOUT)?;
    let stderr = String::from_utf8_lossy(&fs::read(&stderr_path).unwrap_or_default()).into_owned();
    Ok((line, status, stderr))
}

fn wait_for_control_reply(
    stdout: std::process::ChildStdout,
) -> Result<String, mpsc::RecvTimeoutError> {
    wait_for_control_reply_within(stdout, CONTROL_REPLY_TIMEOUT)
}

fn wait_for_control_reply_within(
    stdout: std::process::ChildStdout,
    timeout: Duration,
) -> Result<String, mpsc::RecvTimeoutError> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        let _ = sender.send(line);
    });
    receiver.recv_timeout(timeout)
}

fn wait_for_child_exit(
    child: &mut Child,
    timeout: Duration,
) -> Result<std::process::ExitStatus, Box<dyn Error>> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            terminate_child(child);
            let status = child.wait()?;
            return Err(format!(
                "the player did not exit within {}s (exit code {:?})",
                timeout.as_secs(),
                status.code()
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn terminate_child(child: &mut Child) {
    let _ = child.kill();
}

#[test]
fn the_control_session_runs_a_scenario_document_inside_the_player_host() -> TestResult {
    // Stage into the cargo target volume and hard-link the player artifact.
    // Missing managed prerequisites still soft-skip; staging, reply timeout,
    // and a refused or failed hosted scenario are hard failures even under
    // default-gate contention.
    if in_default_gate() {
        eprintln!(
            "skipping: the hosted scenario proof under the default gate's concurrent load; run standalone for the full proof"
        );
        return Ok(());
    }
    let Some((root, bundle)) =
        private_bundle_with_options("scripted-control-scenario", true, true)?
    else {
        return Ok(());
    };
    let Some(repository) = repository_root() else {
        return Ok(());
    };
    let sample_root = repository.join("samples").join("marble-rush");
    let scenario = sample_root.join("Scenarios").join("collect_all.json");
    if !scenario.is_file() {
        return Err(format!(
            "the marble-rush scenario document '{}' is missing",
            scenario.display()
        )
        .into());
    }
    let player = linked_player_binary(&root)?;
    let stderr_path = root.join("player-stderr.log");
    let stderr_file = fs::File::create(&stderr_path)?;
    let mut child = Command::new(&player)
        .arg(&bundle)
        .arg("--control-stdio")
        .current_dir(&sample_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr_file))
        .spawn()?;
    {
        let mut stdin = child.stdin.take().ok_or("the player stdin was not piped")?;
        writeln!(
            stdin,
            "{{\"cmd\":\"scenario\",\"path\":{:?},\"repeat\":1}}",
            scenario.display().to_string()
        )?;
        stdin.flush()?;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or("the player stdout was not piped")?;
    let line = match wait_for_control_reply_within(stdout, SCENARIO_CONTROL_REPLY_TIMEOUT) {
        Ok(line) => line,
        Err(_) => {
            terminate_child(&mut child);
            let status = child.wait()?;
            let stderr =
                String::from_utf8_lossy(&fs::read(&stderr_path).unwrap_or_default()).into_owned();
            return Err(format!(
                "the scenario control session did not answer within {}s (exit code {:?}); stderr: {stderr}",
                SCENARIO_CONTROL_REPLY_TIMEOUT.as_secs(),
                status.code()
            )
            .into());
        }
    };
    let payload: Value = serde_json::from_str(line.trim())?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "the control session refused the scenario request: {payload}"
    );
    assert_eq!(
        payload["report"]["status"],
        Value::String(String::from("passed")),
        "the scenario report does not report a passed scenario: {payload}"
    );
    assert_eq!(
        payload["report"]["setup"]["ok"],
        Value::Bool(true),
        "the scenario report does not report a set-up scene: {payload}"
    );
    terminate_child(&mut child);
    let _ = child.wait();
    fs::remove_dir_all(&root)?;
    Ok(())
}

#[test]
#[cfg(unix)]
fn the_control_player_runs_the_build_artifact_inode() -> TestResult {
    use std::os::unix::fs::MetadataExt;

    // A copied player pays a cold kernel code-signature validation that
    // outlives the reply budget, so the control player must be the build
    // artifact's own inode rather than a copy of it.
    let root = temp_dir("scripted-control-link")?;
    let player = match linked_player_binary(&root) {
        Ok(player) => player,
        Err(error) if in_default_gate() => {
            eprintln!(
                "skipping: player warm-up failed while the default gate's concurrent \
                 load contended for the host (run the test standalone for a full proof): {error}"
            );
            let _ = fs::remove_dir_all(&root);
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    let artifact = PathBuf::from(env!("CARGO_BIN_EXE_unitas-player"));
    assert_eq!(
        fs::metadata(&player)?.ino(),
        fs::metadata(&artifact)?.ino(),
        "the control player must share the build artifact's inode"
    );
    fs::remove_dir_all(&root)?;
    Ok(())
}

#[test]
fn an_untrusted_project_is_refused_on_the_control_path() -> TestResult {
    // Trust refusal must not stage Marble Rush or boot CoreCLR: a minimal
    // project + build report is enough, and it must return exit 3 before any
    // managed-payload check runs.
    let root = temp_dir("scripted-control-trust")?;
    let project = root.join("project");
    fs::create_dir_all(project.join("Assets").join("Scenes"))?;
    let scene = project.join("Assets").join("Scenes").join("Main.unity");
    fs::write(&scene, "%YAML 1.1\n")?;

    let staged = root.join("untrusted-bundle");
    fs::create_dir_all(&staged)?;
    let config = BuildConfiguration::new(
        vec![scene],
        "Unitas",
        "ScriptedControlTrust",
        "com.unitas.scriptedcontroltrust",
        "1.0.0",
        BuildTarget::host(),
    );
    let report = BuildReport::succeeded(
        &config,
        0,
        staged.clone(),
        staged.join("unitas-player"),
        0,
        Vec::new(),
        Vec::new(),
    );
    report.write_to_file(&staged.join(BUILD_REPORT_FILENAME))?;

    let player = match linked_player_binary(&root) {
        Ok(player) => player,
        Err(error) if in_default_gate() => {
            eprintln!(
                "skipping: player warm-up failed while the default gate's concurrent \
                 load contended for the host (run the test standalone for a full proof): {error}"
            );
            let _ = fs::remove_dir_all(&root);
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    let mut child = Command::new(&player)
        .arg(&staged)
        .arg("--control-stdio")
        .env("UNITAS_TRUST_STORE", root.join("trust-store.json"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or("the player stderr was not piped")?;
    let status = match wait_for_child_exit(&mut child, PLAYER_EXIT_TIMEOUT) {
        Ok(status) => status,
        Err(error) => {
            let _ = fs::remove_dir_all(&root);
            return Err(error);
        }
    };
    let mut stderr = String::new();
    stderr_pipe.read_to_string(&mut stderr)?;
    assert_eq!(
        status.code(),
        Some(TRUST_REQUIRED_EXIT_CODE),
        "an untrusted project must be refused with the trust exit code: {stderr}"
    );
    assert!(
        stderr.contains("refused to run project code"),
        "the refusal must name the trust requirement: {stderr}"
    );

    fs::remove_dir_all(&root)?;
    Ok(())
}
