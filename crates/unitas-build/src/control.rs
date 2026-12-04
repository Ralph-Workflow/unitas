use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use unitas_render::{CaptureFrame, CaptureObject};
use unitas_runtime::{
    control_tools::{describe_tools, invoke_tool, SessionInfo, ToolContext, ToolError},
    set_runtime_quality_level, unitas_runtime_display_set_quality_level, Runtime,
};

use crate::bundle::{
    BundleManifest, BUNDLE_MANIFEST_FILENAME, MANAGED_DIR_NAME, PLAYER_HOST_ASSEMBLY_FILENAME,
    SCRIPT_COMPILE_HASH_FILENAME,
};
use crate::player::{PlayerStartupError, ScriptHost};
use crate::scripted::{boot_script_host, EditTaskExecutor, ScriptedPlayer};

use unitas_dotnet::DotnetHost;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionState {
    Playing,
    Paused,
    Stopped,
}

impl SessionState {
    fn as_str(self) -> &'static str {
        match self {
            SessionState::Playing => "playing",
            SessionState::Paused => "paused",
            SessionState::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum InjectedInput {
    Key { key: u32, pressed: bool },
    MouseButton { button: u32, pressed: bool },
    PointerMove { x: f64, y: f64 },
}

impl InjectedInput {
    fn apply(self, player: &mut ScriptedPlayer) {
        match self {
            InjectedInput::Key { key, pressed } => {
                player.inject_input(0, u64::from(key), pressed, 0.0, 0.0);
            }
            InjectedInput::MouseButton { button, pressed } => {
                player.inject_input(1, u64::from(button), pressed, 0.0, 0.0);
            }
            InjectedInput::PointerMove { x, y } => {
                player.inject_input(2, 0, false, x, y);
            }
        }
    }
}

/// The source of a scenario document: a file on disk or a document that
/// travels with the request.
#[derive(Debug, Clone, PartialEq)]
enum ScenarioSource {
    Path(String),
    Document(Value),
}

#[derive(Debug, Clone, PartialEq)]
enum Request {
    Play,
    Pause,
    Stop,
    State,
    Step {
        frames: u64,
    },
    InjectInput {
        events: Vec<InjectedInput>,
    },
    Capture {
        width: u32,
        height: u32,
        id_map: bool,
    },
    Logs {
        severity: i32,
        after_frame: i64,
        limit: u32,
    },
    Quality {
        level: i32,
    },
    ToolsDescribe,
    ToolInvoke {
        name: String,
        arguments: Value,
    },
    Scenario {
        source: ScenarioSource,
        base_directory: Option<String>,
        repeat: u32,
        frame_rates: Option<Vec<f64>>,
        editor_ops: Option<Vec<Value>>,
    },
    ProfileStart,
    ProfileStop,
    ProfileRead,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    InvalidRequest,
    UnknownCommand,
    InvalidStep,
    InvalidInputEvent,
    InvalidCapture,
    InvalidLogs,
    LogsFailed(String),
    InvalidQualityLevel,
    UnknownTool(String),
    ToolFailed(String),
    NotPlaying,
    CaptureWithoutIdMap,
    CaptureFailed(String),
    FrameFailed(String),
    SessionStartFailed(String),
    ScenarioFailed(String),
    ProfileFailed(String),
}

impl ProtocolError {
    pub fn outcome(&self) -> String {
        match self {
            ProtocolError::InvalidRequest => String::from("invalid request"),
            ProtocolError::UnknownCommand => String::from("unknown command"),
            ProtocolError::InvalidStep => String::from("invalid step request"),
            ProtocolError::InvalidInputEvent => String::from("invalid input event"),
            ProtocolError::InvalidCapture => String::from("invalid capture request"),
            ProtocolError::InvalidLogs => String::from("invalid logs request"),
            ProtocolError::LogsFailed(message) => format!("logs failed: {message}"),
            ProtocolError::InvalidQualityLevel => String::from("invalid quality level"),
            ProtocolError::UnknownTool(name) => format!("unknown tool: {name}"),
            ProtocolError::ToolFailed(message) => format!("tool failed: {message}"),
            ProtocolError::NotPlaying => String::from("not playing"),
            ProtocolError::CaptureWithoutIdMap => String::from("capture requires an id map"),
            ProtocolError::CaptureFailed(message) => format!("capture failed: {message}"),
            ProtocolError::FrameFailed(message) => format!("frame failed: {message}"),
            ProtocolError::SessionStartFailed(message) => {
                format!("session start failed: {message}")
            }
            ProtocolError::ScenarioFailed(message) => format!("scenario failed: {message}"),
            ProtocolError::ProfileFailed(message) => format!("profile failed: {message}"),
        }
    }
}

pub struct ControlSession {
    bundle_dir: PathBuf,
    startup_scene_path: PathBuf,
    player: Option<ScriptedPlayer>,
    fallback_runtime: Option<Runtime>,
    /// The CoreCLR host this session booted. The CLR runtime is process-wide
    /// and cannot be initialized twice, so the session keeps the host across
    /// the world restarts it performs.
    host: Option<DotnetHost>,
    state: SessionState,
    frames: u64,
    delta_seconds: f64,
    random_seed: u64,
    scenario_runs: u64,
    /// The wall milliseconds the most recently completed frame took.
    frame_millis: f64,
    /// Whether this session started a frame-profiler capture.
    profile_started: bool,
    /// The script compile the staged bundle runs, when the bundle names one.
    scripts_hash: Option<String>,
}

impl ControlSession {
    pub fn start(
        bundle_dir: &Path,
        startup_scene_path: &Path,
        delta_seconds: f64,
        random_seed: u64,
    ) -> Result<Self, ProtocolError> {
        std::env::set_var("UNITAS_MANAGED_LOG_TO_STDERR", "1");
        let (player, fallback_runtime, host) =
            boot_session_hosts(bundle_dir, startup_scene_path, None)?;
        let scripts_hash = read_script_compile_hash(bundle_dir);
        Ok(Self {
            bundle_dir: bundle_dir.to_path_buf(),
            startup_scene_path: startup_scene_path.to_path_buf(),
            player,
            fallback_runtime,
            host,
            state: SessionState::Paused,
            frames: 0,
            delta_seconds,
            random_seed,
            scenario_runs: 0,
            frame_millis: 0.0,
            profile_started: false,
            scripts_hash,
        })
    }

    fn dispatch(&mut self, request: &Request) -> Result<Value, ProtocolError> {
        match request {
            Request::Play => {
                self.play()?;
                Ok(self.state_payload())
            }
            Request::Pause => {
                self.pause()?;
                Ok(self.state_payload())
            }
            Request::Stop => {
                self.stop();
                Ok(self.state_payload())
            }
            Request::State => Ok(self.state_payload()),
            Request::Step { frames } => {
                self.advance(*frames)?;
                Ok(self.state_payload())
            }
            Request::InjectInput { events } => {
                self.inject(events)?;
                Ok(self.state_payload())
            }
            Request::Capture {
                width,
                height,
                id_map,
            } => self.capture(*width, *height, *id_map),
            Request::Logs {
                severity,
                after_frame,
                limit,
            } => self.logs(*severity, *after_frame, *limit),
            Request::Quality { level } => {
                self.set_quality(*level)?;
                Ok(json!({ "ok": true, "quality_level": *level }))
            }
            Request::ToolsDescribe => Ok(json!({ "ok": true, "tools": described_tools() })),
            Request::ToolInvoke { name, arguments } => self.run_tool(name, arguments),
            Request::Scenario {
                source,
                base_directory,
                repeat,
                frame_rates,
                editor_ops,
            } => self.run_scenario(
                source,
                base_directory.as_deref(),
                *repeat,
                frame_rates.as_deref(),
                editor_ops.as_deref(),
            ),
            Request::ProfileStart => {
                self.start_profile()?;
                Ok(json!({ "ok": true }))
            }
            Request::ProfileStop => {
                self.stop_profile()?;
                Ok(json!({ "ok": true }))
            }
            Request::ProfileRead => self.read_profile(),
        }
    }

    /// Runs one scenario document inside the player host and answers with the
    /// scenario report. The document runs in the managed player host, so the
    /// lane never drives an engine process of its own. The document comes
    /// either from a path on disk or from the request itself; both forms run
    /// through this one path.
    fn run_scenario(
        &mut self,
        source: &ScenarioSource,
        base_directory: Option<&str>,
        repeat: u32,
        frame_rates: Option<&[f64]>,
        editor_ops: Option<&[Value]>,
    ) -> Result<Value, ProtocolError> {
        let (document, base_directory) = resolve_scenario_source(source, base_directory)?;
        self.scenario_runs += 1;
        let run = self.scenario_runs;
        let Some(executor) = self.edit_task_executor() else {
            return Err(ProtocolError::NotPlaying);
        };
        let report_path = std::env::temp_dir().join(format!(
            "unitas-scenario-{}-{}.json",
            std::process::id(),
            run
        ));
        let mut answer = run_scenario_in_host(
            executor,
            &document,
            &base_directory,
            repeat,
            frame_rates,
            editor_ops,
            &report_path,
        )?;
        // The scenario mutates the hosted world. Refresh is best-effort: CoreCLR
        // may refuse a same-process hostfxr re-init after the managed run, and
        // the samples lane boots a fresh player per scenario anyway. A failed
        // refresh must not discard a completed report.
        if let Err(error) = self.reset_session() {
            self.stop();
            answer["session_reset"] = json!({
                "ok": false,
                "error": error.outcome(),
            });
        }
        Ok(answer)
    }

    /// Restarts the hosted world after a scenario run: the managed host is
    /// torn down and booted again, so the live player owns a clean world.
    fn reset_session(&mut self) -> Result<(), ProtocolError> {
        self.stop();
        self.state = SessionState::Paused;
        self.restart()
    }

    /// The edit task seam of the live player. A session without a CoreCLR
    /// host has no managed world to run an edit task in.
    fn edit_task_executor(&self) -> Option<&dyn EditTaskExecutor> {
        self.player
            .as_ref()
            .map(|player| player as &dyn EditTaskExecutor)
    }

    fn play(&mut self) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            self.restart()?;
        }
        self.state = SessionState::Playing;
        Ok(())
    }

    fn pause(&mut self) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        self.state = SessionState::Paused;
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(player) = self.player.as_mut() {
            let _ = player.shutdown();
        }
        self.player = None;
        if let Some(runtime) = self.fallback_runtime.as_mut() {
            let _ = runtime.shutdown();
        }
        self.fallback_runtime = None;
        self.state = SessionState::Stopped;
    }

    fn restart(&mut self) -> Result<(), ProtocolError> {
        let (player, fallback_runtime, host) =
            boot_session_hosts(&self.bundle_dir, &self.startup_scene_path, self.host.take())?;
        self.player = player;
        self.fallback_runtime = fallback_runtime;
        self.host = host;
        self.frames = 0;
        Ok(())
    }

    fn advance(&mut self, frames: u64) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        for _ in 0..frames {
            let started = std::time::Instant::now();
            if let Some(player) = self.player.as_mut() {
                player
                    .tick(self.delta_seconds)
                    .map_err(|error| ProtocolError::FrameFailed(error.to_string()))?;
            } else if let Some(runtime) = self.fallback_runtime.as_mut() {
                runtime
                    .tick(self.delta_seconds)
                    .map_err(|error| ProtocolError::FrameFailed(error.to_string()))?;
            }
            self.frames += 1;
            self.frame_millis = started.elapsed().as_secs_f64() * 1000.0;
        }
        Ok(())
    }

    fn inject(&mut self, events: &[InjectedInput]) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        if let Some(player) = self.player.as_mut() {
            for event in events {
                event.apply(player);
            }
        } else if let Some(runtime) = self.fallback_runtime.as_mut() {
            for event in events {
                match *event {
                    InjectedInput::Key { key, pressed } => runtime.input_key_event(key, pressed),
                    InjectedInput::MouseButton { button, pressed } => {
                        runtime.input_mouse_button_event(button, pressed);
                    }
                    InjectedInput::PointerMove { x, y } => runtime.input_pointer_move(x, y),
                }
            }
        }
        Ok(())
    }

    fn capture(&mut self, width: u32, height: u32, id_map: bool) -> Result<Value, ProtocolError> {
        if !id_map {
            return Err(ProtocolError::CaptureWithoutIdMap);
        }
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        let frame = if let Some(player) = self.player.as_ref() {
            player
                .capture_scene(width, height)
                .map_err(|error| ProtocolError::CaptureFailed(error.to_string()))?
        } else if let Some(runtime) = self.fallback_runtime.as_mut() {
            runtime
                .capture_scene_frame(width, height)
                .map_err(|error| ProtocolError::CaptureFailed(error.to_string()))?
        } else {
            return Err(ProtocolError::NotPlaying);
        };
        Ok(capture_frame_json(&frame))
    }

    fn logs(&self, severity: i32, after_frame: i64, limit: u32) -> Result<Value, ProtocolError> {
        let entries = match self.player.as_ref() {
            Some(player) => player
                .collect_logs(severity, after_frame, limit)
                .map_err(|error| ProtocolError::LogsFailed(error.to_string()))?,
            None => json!([]),
        };
        Ok(json!({ "ok": true, "entries": entries }))
    }

    fn set_quality(&mut self, level: i32) -> Result<(), ProtocolError> {
        let index = usize::try_from(level).map_err(|_| ProtocolError::InvalidQualityLevel)?;
        if let Some(runtime) = self.fallback_runtime.as_mut() {
            if set_runtime_quality_level(runtime, index).is_none() {
                return Err(ProtocolError::InvalidQualityLevel);
            }
        }
        let pending = u32::try_from(index).map_err(|_| ProtocolError::InvalidQualityLevel)?;
        unitas_runtime_display_set_quality_level(pending);
        Ok(())
    }

    fn run_tool(&mut self, name: &str, arguments: &Value) -> Result<Value, ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        let session = SessionInfo {
            frames: self.frames,
            state: String::from(self.state.as_str()),
            delta_seconds: self.delta_seconds,
        };
        let Some(runtime) = self.fallback_runtime.as_mut() else {
            let Some(player) = self.player.as_ref() else {
                return Err(ProtocolError::ToolFailed(String::from(
                    "the session has no live runtime",
                )));
            };
            let state_code = match self.state {
                SessionState::Playing => 0,
                SessionState::Paused => 1,
                SessionState::Stopped => 2,
            };
            let payload = player
                .invoke_tool(
                    name,
                    arguments,
                    session.frames,
                    session.delta_seconds,
                    state_code,
                )
                .map_err(|error| ProtocolError::ToolFailed(error.to_string()))?;
            return parse_tool_payload(name, &payload);
        };
        let mut context = ToolContext {
            runtime,
            session: Some(&session),
        };
        match invoke_tool(name, &mut context, arguments) {
            Ok(result) => Ok(json!({ "ok": true, "result": result })),
            Err(ToolError::UnknownTool(tool)) => Err(ProtocolError::UnknownTool(tool)),
            Err(error) => Err(ProtocolError::ToolFailed(error.message())),
        }
    }

    fn state_payload(&self) -> Value {
        let script_host = if self.player.is_some() {
            ScriptHost::CoreClr.as_str()
        } else {
            ScriptHost::None.as_str()
        };
        json!({
            "ok": true,
            "state": self.state.as_str(),
            "frames": self.frames,
            "delta_seconds": self.delta_seconds,
            "random_seed": self.random_seed,
            "script_host": script_host,
            "frames_ms": self.frame_millis,
            "scripts_hash": self.scripts_hash,
        })
    }
    /// Starts a frame-profiler capture in the runtime image the session
    /// ticks, so the capture holds the markers of the frames that follow.
    fn start_profile(&mut self) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        if let Some(player) = self.player.as_ref() {
            player.profiler_start_capture();
        } else if self.fallback_runtime.is_some() {
            Runtime::profiler_start_capture();
        } else {
            return Err(ProtocolError::NotPlaying);
        }
        self.profile_started = true;
        Ok(())
    }
    /// Stops the frame-profiler capture. The capture keeps its markers, so a
    /// read after the stop still answers the frames it recorded.
    fn stop_profile(&mut self) -> Result<(), ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        if let Some(player) = self.player.as_ref() {
            player.profiler_stop_capture();
        } else if self.fallback_runtime.is_some() {
            Runtime::profiler_stop_capture();
        } else {
            return Err(ProtocolError::NotPlaying);
        }
        Ok(())
    }
    /// Reads the captured frames of the runtime image the session ticks.
    fn read_profile(&mut self) -> Result<Value, ProtocolError> {
        if self.state == SessionState::Stopped {
            return Err(ProtocolError::NotPlaying);
        }
        if !self.profile_started {
            return Err(ProtocolError::ProfileFailed(String::from(
                "no capture was started; call profile.start first",
            )));
        }
        let bytes = if let Some(player) = self.player.as_ref() {
            player.profiler_capture_bytes()
        } else if self.fallback_runtime.is_some() {
            Runtime::profiler_capture_bytes()
        } else {
            return Err(ProtocolError::NotPlaying);
        };
        let capture = decode_capture(&bytes).map_err(ProtocolError::ProfileFailed)?;
        Ok(json!({
            "ok": true,
            "frames": capture.frames,
            "frames_ms": self.frame_millis,
            "truncated": capture.truncated,
            "retained_nodes": capture.retained_nodes,
            "dropped_ms": capture.dropped_ns as f64 / 1_000_000.0,
        }))
    }
}

/// The script compile a staged bundle records beside its manifest. A bundle
/// without the sidecar names no compilation, and an unreadable sidecar does
/// not fail the session.
fn read_script_compile_hash(bundle_dir: &Path) -> Option<String> {
    let content = fs::read_to_string(bundle_dir.join(SCRIPT_COMPILE_HASH_FILENAME)).ok()?;
    let hash = content.trim();
    if hash.is_empty() {
        None
    } else {
        Some(hash.to_string())
    }
}

/// Rewrites the checkpoint reference images of a scenario document into
/// absolute paths. A reference is written relative to the document that
/// declares it, while the scene paths of the same document resolve against
/// the base directory, so the two roots differ.
fn resolve_reference_paths(document: &mut Value, base: &Path) {
    let Some(checkpoints) = document
        .get_mut("checkpoints")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for checkpoint in checkpoints {
        let Some(map) = checkpoint.as_object_mut() else {
            continue;
        };
        let Some(Value::String(reference)) = map.get("reference") else {
            continue;
        };
        if Path::new(reference).is_absolute() {
            continue;
        }
        let resolved = base.join(reference).to_string_lossy().into_owned();
        map.insert("reference".to_string(), Value::String(resolved));
    }
}

/// Resolves the scenario document and the base directory the managed host
/// resolves relative paths against. A path reads the document from disk and
/// derives the base directory from the path; an inline document never touches
/// the filesystem and takes the base directory of the request.
fn resolve_scenario_source(
    source: &ScenarioSource,
    base_directory: Option<&str>,
) -> Result<(Value, String), ProtocolError> {
    match source {
        ScenarioSource::Path(path) => {
            let scenario_path = PathBuf::from(path);
            let document_text = std::fs::read_to_string(&scenario_path).map_err(|error| {
                ProtocolError::ScenarioFailed(format!(
                    "the scenario document '{}' could not be read: {error}",
                    scenario_path.display()
                ))
            })?;
            let document: Value = serde_json::from_str(&document_text).map_err(|error| {
                ProtocolError::ScenarioFailed(format!(
                    "the scenario document '{}' is not valid JSON: {error}",
                    scenario_path.display()
                ))
            })?;
            let mut document = document;
            let scenario_directory = scenario_path
                .parent()
                .map(|parent| parent.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            resolve_reference_paths(&mut document, &scenario_directory);
            let parent = base_directory
                .map(|directory| directory.to_string())
                .unwrap_or_else(|| {
                    scenario_path
                        .parent()
                        .map(|parent| parent.to_string_lossy().into_owned())
                        .unwrap_or_default()
                });
            Ok((document, parent))
        }
        ScenarioSource::Document(document) => Ok((
            document.clone(),
            base_directory.unwrap_or_default().to_string(),
        )),
    }
}

/// Runs the scenario in the managed host and answers with the report the host
/// wrote. The editor-operation timings of the request travel to the host
/// verbatim; a request without them carries no editor operations.
fn run_scenario_in_host(
    executor: &dyn EditTaskExecutor,
    document: &Value,
    base_directory: &str,
    repeat: u32,
    frame_rates: Option<&[f64]>,
    editor_ops: Option<&[Value]>,
    report_path: &Path,
) -> Result<Value, ProtocolError> {
    let mut request = json!({
        "kind": "scenario",
        "document": document,
        "base_directory": base_directory,
        "repeat": repeat,
        "report_path": report_path.to_string_lossy(),
    });
    if let Some(rates) = frame_rates {
        request["frame_rates"] = json!(rates);
    }
    if let Some(ops) = editor_ops {
        request["editor_ops"] = json!(ops);
    }
    let response = executor
        .execute_edit_task(&request)
        .map_err(ProtocolError::ScenarioFailed)?;
    if response.get("ok").and_then(Value::as_bool) != Some(true) {
        let detail = response
            .get("error")
            .map(|error| match error {
                Value::String(message) => message.clone(),
                other => other.to_string(),
            })
            .unwrap_or_else(|| String::from("the player host reported no scenario result"));
        return Err(ProtocolError::ScenarioFailed(detail));
    }
    let report_text = std::fs::read_to_string(report_path).map_err(|error| {
        ProtocolError::ScenarioFailed(format!(
            "the scenario report '{}' could not be read: {error}",
            report_path.display()
        ))
    })?;
    let _ = std::fs::remove_file(report_path);
    let report: Value = serde_json::from_str(&report_text).map_err(|error| {
        ProtocolError::ScenarioFailed(format!("the scenario report is not valid JSON: {error}"))
    })?;
    let mut answer = json!({ "ok": true, "report": report });
    if let Some(sweep) = response.get("sweep") {
        answer["sweep"] = sweep.clone();
    }
    Ok(answer)
}

/// The magic the runtime profiler writes at the head of a capture.
const CAPTURE_MAGIC: u32 = 0x5052_4643;
/// The capture layout the runtime profiler writes.
const CAPTURE_VERSION: u32 = 2;
/// The header flag that tells the reader the capture dropped its tree.
const CAPTURE_FLAG_TRUNCATED: u32 = 1;
/// One marker of a capture, in the order the runtime wrote it.
struct CaptureNode {
    name: String,
    duration_ns: u64,
    depth: u32,
}
/// A capture the runtime profiler wrote: the frame tree it holds and the
/// retention metadata the capture carries about itself.
struct DecodedCapture {
    frames: Value,
    truncated: bool,
    retained_nodes: u64,
    dropped_ns: u64,
}
/// Decodes the capture bytes the runtime profiler wrote into the frame tree
/// and the retention metadata the control protocol answers with. The layout
/// is the runtime's own: a magic, a version, the number of markers the
/// capture retains, the retention flags, the measured time the retained tree
/// no longer holds, the root duration and name, and then the markers in the
/// order they were written, each carrying its depth in the tree.
fn decode_capture(bytes: &[u8]) -> Result<DecodedCapture, String> {
    let mut cursor = 0usize;
    let magic = read_capture_u32(bytes, &mut cursor)?;
    if magic != CAPTURE_MAGIC {
        return Err(format!(
            "the capture carries the unknown magic {magic:#010x}"
        ));
    }
    let version = read_capture_u32(bytes, &mut cursor)?;
    if version != CAPTURE_VERSION {
        return Err(format!(
            "the capture carries the unsupported version {version}"
        ));
    }
    let retained_nodes = u64::from(read_capture_u32(bytes, &mut cursor)?);
    let flags = read_capture_u32(bytes, &mut cursor)?;
    let dropped_ns = read_capture_u64(bytes, &mut cursor)?;
    let _root_duration_ns = read_capture_u64(bytes, &mut cursor)?;
    let root_name_length = read_capture_u32(bytes, &mut cursor)? as usize;
    skip_capture_bytes(bytes, &mut cursor, root_name_length)?;
    let mut nodes = Vec::new();
    while cursor < bytes.len() {
        let depth = read_capture_u32(bytes, &mut cursor)?;
        let duration_ns = read_capture_u64(bytes, &mut cursor)?;
        let name_length = read_capture_u32(bytes, &mut cursor)? as usize;
        let end = cursor
            .checked_add(name_length)
            .ok_or("the capture marker name length overflows")?;
        if end > bytes.len() {
            return Err(String::from(
                "the capture marker name runs past the end of the capture",
            ));
        }
        let name = std::str::from_utf8(&bytes[cursor..end])
            .map_err(|error| format!("the capture marker name is not valid UTF-8: {error}"))?
            .to_string();
        cursor = end;
        nodes.push(CaptureNode {
            name,
            duration_ns,
            depth,
        });
    }
    // The first marker is the capture root; the frames hang below it.
    let mut index = usize::from(!nodes.is_empty() && nodes[0].depth == 0);
    let frames = collect_capture_children(&nodes, &mut index, 1);
    Ok(DecodedCapture {
        frames: Value::Array(frames),
        truncated: flags & CAPTURE_FLAG_TRUNCATED != 0,
        retained_nodes,
        dropped_ns,
    })
}
/// Collects the markers at one depth and the markers nested below them.
fn collect_capture_children(nodes: &[CaptureNode], index: &mut usize, depth: u32) -> Vec<Value> {
    let mut children = Vec::new();
    while *index < nodes.len() && nodes[*index].depth == depth {
        let node = &nodes[*index];
        *index += 1;
        let nested = collect_capture_children(nodes, index, depth + 1);
        children.push(json!({
            "name": node.name,
            "durationNs": node.duration_ns,
            "children": nested,
        }));
    }
    children
}
fn read_capture_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32, String> {
    let end = cursor
        .checked_add(4)
        .ok_or("the capture cursor overflows")?;
    if end > bytes.len() {
        return Err(String::from("the capture ends before its header does"));
    }
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&bytes[*cursor..end]);
    *cursor = end;
    Ok(u32::from_le_bytes(raw))
}
fn read_capture_u64(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let end = cursor
        .checked_add(8)
        .ok_or("the capture cursor overflows")?;
    if end > bytes.len() {
        return Err(String::from("the capture ends before its marker does"));
    }
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[*cursor..end]);
    *cursor = end;
    Ok(u64::from_le_bytes(raw))
}
/// Skips the bytes of the capture the reader does not need.
fn skip_capture_bytes(bytes: &[u8], cursor: &mut usize, length: usize) -> Result<(), String> {
    let end = cursor
        .checked_add(length)
        .ok_or("the capture cursor overflows")?;
    if end > bytes.len() {
        return Err(String::from("the capture ends before its root name does"));
    }
    *cursor = end;
    Ok(())
}
fn parse_tool_payload(name: &str, payload: &str) -> Result<Value, ProtocolError> {
    let parsed: Value = match serde_json::from_str(payload) {
        Ok(value) => value,
        Err(error) => {
            return Err(ProtocolError::ToolFailed(format!(
                "tool result is not valid JSON: {error}"
            )));
        }
    };
    match parsed.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(json!({ "ok": true, "result": parsed.get("result") })),
        _ => match parsed.get("code").and_then(Value::as_str) {
            Some("unknown_tool") => Err(ProtocolError::UnknownTool(String::from(name))),
            _ => {
                let message = parsed
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("tool invocation failed");
                Err(ProtocolError::ToolFailed(String::from(message)))
            }
        },
    }
}

fn described_tools() -> Vec<Value> {
    describe_tools()
        .into_iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "input_schema": spec.input_schema,
            })
        })
        .collect()
}

/// The failure a session reports when the bundle carries no managed player
/// host payload: the managed world cannot start without it.
fn script_payload_missing(bundle_dir: &Path) -> ProtocolError {
    ProtocolError::SessionStartFailed(
        PlayerStartupError::ScriptPayloadMissing {
            bundle_dir: bundle_dir.to_path_buf(),
            expected_path: bundle_dir
                .join(MANAGED_DIR_NAME)
                .join(PLAYER_HOST_ASSEMBLY_FILENAME),
        }
        .to_string(),
    )
}

/// The hosts a session runs: the scripted player, the fallback runtime for a
/// bundle without a managed host, and the CoreCLR host the session keeps
/// across its world restarts.
type SessionHosts = (Option<ScriptedPlayer>, Option<Runtime>, Option<DotnetHost>);

/// Boots the session's hosts. The CoreCLR host is process-wide: the caller
/// passes the host it already booted and the session keeps it, so a world
/// restart never initializes the CLR runtime a second time.
fn boot_session_hosts(
    bundle_dir: &Path,
    startup_scene_path: &Path,
    host: Option<DotnetHost>,
) -> Result<SessionHosts, ProtocolError> {
    let manifest_path = bundle_dir.join(BUNDLE_MANIFEST_FILENAME);
    let required_host = if manifest_path.is_file() {
        Some(
            BundleManifest::load_from_file(&manifest_path)
                .map_err(|source| {
                    ProtocolError::SessionStartFailed(
                        PlayerStartupError::ManifestLoad {
                            bundle_dir: bundle_dir.to_path_buf(),
                            source,
                        }
                        .to_string(),
                    )
                })?
                .script_host,
        )
    } else {
        None
    };

    match required_host {
        Some(ScriptHost::CoreClr) => {
            let host = match host {
                Some(host) => host,
                None => boot_script_host(bundle_dir)
                    .map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?
                    .ok_or_else(|| script_payload_missing(bundle_dir))?,
            };
            let player = ScriptedPlayer::boot_with_host(bundle_dir, startup_scene_path, &host)
                .map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?
                .ok_or_else(|| script_payload_missing(bundle_dir))?;
            Ok((Some(player), None, Some(host)))
        }
        Some(ScriptHost::None) => {
            Ok((None, Some(load_fallback_runtime(startup_scene_path)?), host))
        }
        None => {
            let host = match host {
                Some(host) => Some(host),
                None => boot_script_host(bundle_dir)
                    .map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?,
            };
            let player = match host.as_ref() {
                Some(host) => ScriptedPlayer::boot_with_host(bundle_dir, startup_scene_path, host)
                    .map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?,
                None => None,
            };
            let fallback_runtime = if player.is_none() {
                Some(load_fallback_runtime(startup_scene_path)?)
            } else {
                None
            };
            Ok((player, fallback_runtime, host))
        }
    }
}

fn load_fallback_runtime(scene_path: &Path) -> Result<Runtime, ProtocolError> {
    let mut runtime =
        Runtime::new().map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?;
    // A control session is a development session, so it may activate the
    // network simulator.
    runtime.network.set_development_build(true);
    // A control session runs a host world, so the scene path may be a staged
    // cooked payload or a Unity source scene: the runtime cooks the source
    // and materializes both through the same path.
    runtime
        .load_cooked_scene_file(scene_path)
        .map(|_: usize| ())
        .map_err(|error| ProtocolError::SessionStartFailed(error.to_string()))?;
    Ok(runtime)
}

fn capture_frame_json(frame: &CaptureFrame) -> Value {
    let objects: Vec<Value> = frame.objects.iter().map(capture_object_json).collect();
    json!({
        "ok": true,
        "width": frame.image.width,
        "height": frame.image.height,
        "image": base64_encode(frame.image.as_bytes()),
        "id_map": frame.id_map,
        "objects": objects,
    })
}

fn capture_object_json(object: &CaptureObject) -> Value {
    json!({
        "id": object.id,
        "name": object.name,
        "bounds": {
            "x": object.bounds.x,
            "y": object.bounds.y,
            "width": object.bounds.width,
            "height": object.bounds.height,
        },
    })
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map_or(0, u32::from);
        let third = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (first << 16) | (second << 8) | third;
        encoded.push(ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        encoded.push(ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        encoded.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            ALPHABET[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

fn parse_request(line: &str) -> Result<Request, ProtocolError> {
    let value: Value = serde_json::from_str(line).map_err(|_| ProtocolError::InvalidRequest)?;
    let object = value.as_object().ok_or(ProtocolError::InvalidRequest)?;
    let command = object
        .get("cmd")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidRequest)?;
    match command {
        "play" => Ok(Request::Play),
        "pause" => Ok(Request::Pause),
        "stop" => Ok(Request::Stop),
        "state" => Ok(Request::State),
        "step" => {
            let frames = object
                .get("frames")
                .and_then(Value::as_u64)
                .ok_or(ProtocolError::InvalidStep)?;
            Ok(Request::Step { frames })
        }
        "inject_input" => parse_inject_input_request(object),
        "capture" => parse_capture_request(object),
        "logs" => parse_logs_request(object),
        "quality" => {
            let level = object
                .get("level")
                .and_then(Value::as_i64)
                .and_then(|value| i32::try_from(value).ok())
                .ok_or(ProtocolError::InvalidQualityLevel)?;
            Ok(Request::Quality { level })
        }
        "tools_describe" => Ok(Request::ToolsDescribe),
        "tool_invoke" => parse_tool_invoke_request(object),
        "scenario" => parse_scenario_request(object),
        "profile.start" => Ok(Request::ProfileStart),
        "profile.stop" => Ok(Request::ProfileStop),
        "profile.read" => Ok(Request::ProfileRead),
        _ => Err(ProtocolError::UnknownCommand),
    }
}

fn parse_scenario_request(object: &Map<String, Value>) -> Result<Request, ProtocolError> {
    let source = parse_scenario_source(object)?;
    let base_directory = match object.get("base_directory") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or(ProtocolError::InvalidRequest)?
                .to_string(),
        ),
    };
    let repeat = match object.get("repeat") {
        None => 1,
        Some(value) => {
            let raw = value.as_u64().ok_or(ProtocolError::InvalidRequest)?;
            u32::try_from(raw).map_err(|_| ProtocolError::InvalidRequest)?
        }
    };
    let frame_rates = match object.get("frame_rates") {
        None => None,
        Some(Value::Array(entries)) => {
            let mut rates = Vec::with_capacity(entries.len());
            for entry in entries {
                let rate = entry.as_f64().ok_or(ProtocolError::InvalidRequest)?;
                if !(rate.is_finite() && rate > 0.0) {
                    return Err(ProtocolError::InvalidRequest);
                }
                rates.push(rate);
            }
            if rates.is_empty() {
                return Err(ProtocolError::InvalidRequest);
            }
            Some(rates)
        }
        Some(_) => return Err(ProtocolError::InvalidRequest),
    };
    let editor_ops = parse_editor_ops(object)?;
    Ok(Request::Scenario {
        source,
        base_directory,
        repeat,
        frame_rates,
        editor_ops,
    })
}

/// The document source of a scenario request: exactly one of a path and an
/// inline document.
fn parse_scenario_source(object: &Map<String, Value>) -> Result<ScenarioSource, ProtocolError> {
    match (object.contains_key("path"), object.contains_key("document")) {
        (true, true) => Err(ProtocolError::InvalidRequest),
        (true, false) => Ok(ScenarioSource::Path(
            object
                .get("path")
                .and_then(Value::as_str)
                .ok_or(ProtocolError::InvalidRequest)?
                .to_string(),
        )),
        (false, true) => Ok(ScenarioSource::Document(
            object
                .get("document")
                .cloned()
                .ok_or(ProtocolError::InvalidRequest)?,
        )),
        (false, false) => Err(ProtocolError::InvalidRequest),
    }
}

/// The editor-operation timings of a scenario request. The entries travel to
/// the managed host verbatim, so the worker only proves their shape.
fn parse_editor_ops(object: &Map<String, Value>) -> Result<Option<Vec<Value>>, ProtocolError> {
    match object.get("editor_ops") {
        None => Ok(None),
        Some(Value::Array(entries)) => {
            for entry in entries {
                validate_editor_op(entry)?;
            }
            Ok(Some(entries.clone()))
        }
        Some(_) => Err(ProtocolError::InvalidRequest),
    }
}

/// One editor-operation timing: the operation, how long it took and whether
/// it succeeded.
fn validate_editor_op(entry: &Value) -> Result<(), ProtocolError> {
    let object = entry.as_object().ok_or(ProtocolError::InvalidRequest)?;
    let op = object
        .get("op")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidRequest)?;
    if op.is_empty() {
        return Err(ProtocolError::InvalidRequest);
    }
    let duration = object
        .get("duration_ms")
        .and_then(Value::as_f64)
        .ok_or(ProtocolError::InvalidRequest)?;
    if !(duration.is_finite() && duration >= 0.0) {
        return Err(ProtocolError::InvalidRequest);
    }
    if object.get("ok").and_then(Value::as_bool).is_none() {
        return Err(ProtocolError::InvalidRequest);
    }
    Ok(())
}

fn parse_inject_input_request(object: &Map<String, Value>) -> Result<Request, ProtocolError> {
    let events = object
        .get("events")
        .and_then(Value::as_array)
        .ok_or(ProtocolError::InvalidInputEvent)?;
    let parsed = events
        .iter()
        .map(parse_input_event)
        .collect::<Result<Vec<InjectedInput>, ProtocolError>>()?;
    Ok(Request::InjectInput { events: parsed })
}

fn parse_capture_request(object: &Map<String, Value>) -> Result<Request, ProtocolError> {
    let width = object
        .get("width")
        .and_then(Value::as_u64)
        .ok_or(ProtocolError::InvalidCapture)?;
    let height = object
        .get("height")
        .and_then(Value::as_u64)
        .ok_or(ProtocolError::InvalidCapture)?;
    let width = u32::try_from(width).map_err(|_| ProtocolError::InvalidCapture)?;
    let height = u32::try_from(height).map_err(|_| ProtocolError::InvalidCapture)?;
    if width == 0 || height == 0 {
        return Err(ProtocolError::InvalidCapture);
    }
    let id_map = object
        .get("id_map")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok(Request::Capture {
        width,
        height,
        id_map,
    })
}

const DEFAULT_LOG_LIMIT: u32 = 100;
const MAX_LOG_LIMIT: u32 = 1000;

fn parse_logs_request(object: &Map<String, Value>) -> Result<Request, ProtocolError> {
    let severity = match object.get("severity") {
        None => -1,
        Some(Value::String(text)) => match text.as_str() {
            "info" => 0,
            "warning" => 1,
            "error" => 2,
            _ => return Err(ProtocolError::InvalidLogs),
        },
        Some(_) => return Err(ProtocolError::InvalidLogs),
    };
    let after_frame = match object.get("after_frame") {
        None => -1,
        Some(value) => {
            let raw = value.as_u64().ok_or(ProtocolError::InvalidLogs)?;
            i64::try_from(raw).map_err(|_| ProtocolError::InvalidLogs)?
        }
    };
    let limit = match object.get("limit") {
        None => DEFAULT_LOG_LIMIT,
        Some(value) => {
            let raw = value.as_u64().ok_or(ProtocolError::InvalidLogs)?;
            let parsed = u32::try_from(raw).map_err(|_| ProtocolError::InvalidLogs)?;
            parsed.clamp(1, MAX_LOG_LIMIT)
        }
    };
    Ok(Request::Logs {
        severity,
        after_frame,
        limit,
    })
}

fn parse_tool_invoke_request(object: &Map<String, Value>) -> Result<Request, ProtocolError> {
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidRequest)?;
    let arguments = object
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    Ok(Request::ToolInvoke {
        name: String::from(name),
        arguments,
    })
}

// --- edit-task request family -----------------------------------------
//
// The edit_task family is the worker's protocol for editor-driven edit
// tasks: versioned requests, capability discovery, and structured failure
// kinds instead of free-text-only errors. It sits beside the legacy play
// envelope (plain string errors) without touching it, exposes no MCP API,
// and does not duplicate the editor command pipeline. A task kind the
// worker cannot actually execute answers an unsupported_task failure and
// never a fabricated success; later units migrate real execution onto
// this family using the existing hosted scripting and cooked-world
// facilities.

/// Wire version of the edit_task request family. Bump on a breaking change
/// and keep the editor's mirrored copy
/// (EditTaskWorkerManager.ProtocolVersion) in sync.
pub const EDIT_TASK_PROTOCOL_VERSION: u64 = 1;

/// Task kinds this worker can really execute today. A kind outside this list
/// answers unsupported_task, which keeps capability discovery honest while
/// real execution paths land.
const EXECUTABLE_EDIT_TASKS: &[&str] = &["execute_method"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTaskErrorKind {
    UnsupportedTask,
    TaskFailed,
    InvalidRequest,
    WorkerUnavailable,
}

impl EditTaskErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EditTaskErrorKind::UnsupportedTask => "unsupported_task",
            EditTaskErrorKind::TaskFailed => "task_failed",
            EditTaskErrorKind::InvalidRequest => "invalid_request",
            EditTaskErrorKind::WorkerUnavailable => "worker_unavailable",
        }
    }
}

/// A structured edit_task failure: a machine-readable kind plus a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditTaskFailure {
    pub kind: EditTaskErrorKind,
    pub message: String,
}

impl EditTaskFailure {
    fn new(kind: EditTaskErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn response(&self) -> Value {
        json!({
            "ok": false,
            "error": { "kind": self.kind.as_str(), "message": self.message }
        })
    }
}

/// A parsed edit_task execute request. The project and argument fields are
/// validated on the wire; the handler reports on the task kind and the
/// project name and forwards the arguments to the managed side.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EditTaskRequest {
    task: String,
    project_name: Option<String>,
    args: Value,
}

fn invalid_edit_task(message: impl Into<String>) -> EditTaskFailure {
    EditTaskFailure::new(EditTaskErrorKind::InvalidRequest, message)
}

fn require_edit_task_version(object: &Map<String, Value>) -> Result<(), EditTaskFailure> {
    let version = object
        .get("v")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid_edit_task("edit_task requires a numeric protocol version 'v'"))?;
    if version != EDIT_TASK_PROTOCOL_VERSION {
        return Err(invalid_edit_task(format!(
            "unsupported edit_task protocol version {version}; this worker speaks version {EDIT_TASK_PROTOCOL_VERSION}"
        )));
    }
    Ok(())
}

fn parse_edit_task_request(
    object: &Map<String, Value>,
) -> Result<EditTaskRequest, EditTaskFailure> {
    require_edit_task_version(object)?;
    let task = object
        .get("task")
        .and_then(Value::as_str)
        .filter(|task| !task.is_empty())
        .ok_or_else(|| invalid_edit_task("edit_task requires a non-empty 'task' kind"))?
        .to_string();
    let project = object.get("project");
    if let Some(value) = project {
        if value.as_object().is_none() {
            return Err(invalid_edit_task("edit_task 'project' must be an object"));
        }
    }
    if let Some(args) = object.get("args") {
        if args.as_object().is_none() {
            return Err(invalid_edit_task("edit_task 'args' must be an object"));
        }
    }
    let project_name = project
        .and_then(|value| value.get("name"))
        .map(|name| {
            name.as_str()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| {
                    invalid_edit_task("edit_task 'project.name' must be a non-empty string")
                })
        })
        .transpose()?
        .map(String::from);
    if let Some(root) = project.and_then(|value| value.get("root")) {
        if root.as_str().is_none() {
            return Err(invalid_edit_task(
                "edit_task 'project.root' must be a string",
            ));
        }
    }
    let args = object
        .get("args")
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    Ok(EditTaskRequest {
        task,
        project_name,
        args,
    })
}

fn parse_edit_task_describe_request(object: &Map<String, Value>) -> Result<(), EditTaskFailure> {
    require_edit_task_version(object)
}

/// The capability catalog: every known kind with its honest support flag.
fn edit_task_catalog() -> Value {
    let tasks: Vec<Value> = EXECUTABLE_EDIT_TASKS
        .iter()
        .map(|kind| json!({ "kind": kind, "supported": true }))
        .collect();
    json!({ "ok": true, "version": EDIT_TASK_PROTOCOL_VERSION, "tasks": tasks })
}

fn handle_edit_task(executor: Option<&dyn EditTaskExecutor>, request: &EditTaskRequest) -> Value {
    if !EXECUTABLE_EDIT_TASKS.contains(&request.task.as_str()) {
        let project = match &request.project_name {
            Some(name) => format!(" on project '{name}'"),
            None => String::new(),
        };
        return EditTaskFailure::new(
            EditTaskErrorKind::UnsupportedTask,
            format!(
                "edit task '{}'{project} is not supported by this worker (edit_task protocol version {EDIT_TASK_PROTOCOL_VERSION})",
                request.task
            ),
        )
        .response();
    }

    let Some(executor) = executor else {
        return EditTaskFailure::new(
            EditTaskErrorKind::WorkerUnavailable,
            format!(
                "edit task '{}' needs a live player worker; this session runs without one",
                request.task
            ),
        )
        .response();
    };

    let managed_request = json!({ "kind": request.task, "args": request.args });
    match executor.execute_edit_task(&managed_request) {
        Ok(response) => managed_edit_task_response(response),
        Err(detail) => EditTaskFailure::new(EditTaskErrorKind::TaskFailed, detail).response(),
    }
}

/// Maps the managed answer onto the edit_task response shape: a success
/// carries the managed result, a failure carries the structured kind the
/// managed side reported.
fn managed_edit_task_response(response: Value) -> Value {
    if response.get("ok").and_then(Value::as_bool) == Some(true) {
        return response;
    }

    let error = response.get("error");
    let kind = error
        .and_then(|error| error.get("kind"))
        .and_then(Value::as_str)
        .unwrap_or("task_failed");
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("the managed edit task failed");
    EditTaskFailure::new(edit_task_error_kind(kind), message).response()
}

fn edit_task_error_kind(kind: &str) -> EditTaskErrorKind {
    match kind {
        "invalid_request" => EditTaskErrorKind::InvalidRequest,
        "unsupported_task" => EditTaskErrorKind::UnsupportedTask,
        _ => EditTaskErrorKind::TaskFailed,
    }
}

/// Routes edit_task-family lines ahead of the legacy play protocol. Returns
/// None for any other command so the legacy envelope and its error strings
/// stay byte-identical.
fn parse_edit_task_line(executor: Option<&dyn EditTaskExecutor>, line: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(line).ok()?;
    let object = value.as_object()?;
    match object.get("cmd").and_then(Value::as_str)? {
        "edit_task" => Some(match parse_edit_task_request(object) {
            Ok(request) => handle_edit_task(executor, &request),
            Err(failure) => failure.response(),
        }),
        "edit_task_describe" => Some(match parse_edit_task_describe_request(object) {
            Ok(()) => edit_task_catalog(),
            Err(failure) => failure.response(),
        }),
        _ => None,
    }
}

fn parse_input_event(value: &Value) -> Result<InjectedInput, ProtocolError> {
    let object = value.as_object().ok_or(ProtocolError::InvalidInputEvent)?;
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidInputEvent)?;
    match kind {
        "key" => Ok(InjectedInput::Key {
            key: parse_u32(object, "key")?,
            pressed: parse_bool(object, "pressed")?,
        }),
        "mouse_button" => Ok(InjectedInput::MouseButton {
            button: parse_u32(object, "button")?,
            pressed: parse_bool(object, "pressed")?,
        }),
        "pointer_move" => Ok(InjectedInput::PointerMove {
            x: parse_f64(object, "x")?,
            y: parse_f64(object, "y")?,
        }),
        _ => Err(ProtocolError::InvalidInputEvent),
    }
}

fn parse_u32(object: &Map<String, Value>, key: &str) -> Result<u32, ProtocolError> {
    object
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(ProtocolError::InvalidInputEvent)
}

fn parse_f64(object: &Map<String, Value>, key: &str) -> Result<f64, ProtocolError> {
    object
        .get(key)
        .and_then(Value::as_f64)
        .ok_or(ProtocolError::InvalidInputEvent)
}

fn parse_bool(object: &Map<String, Value>, key: &str) -> Result<bool, ProtocolError> {
    object
        .get(key)
        .and_then(Value::as_bool)
        .ok_or(ProtocolError::InvalidInputEvent)
}

pub fn handle_line(session: &mut ControlSession, line: &str) -> String {
    if let Some(edit_task_response) = parse_edit_task_line(session.edit_task_executor(), line) {
        return edit_task_response.to_string();
    }
    let outcome = match parse_request(line) {
        Ok(request) => session.dispatch(&request),
        Err(error) => Err(error),
    };
    match outcome {
        Ok(payload) => payload.to_string(),
        Err(error) => json!({ "ok": false, "error": error.outcome() }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// The frame-profiler capture lives in the process-global state of the
    /// runtime image, so two sessions that capture at the same time read each
    /// other's markers. The tests that capture take this lock so that each one
    /// owns the capture while it runs.
    static PROFILE_CAPTURE_LOCK: Mutex<()> = Mutex::new(());

    fn profile_capture_guard() -> std::sync::MutexGuard<'static, ()> {
        PROFILE_CAPTURE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn fixture_scene() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("scene_alpha.unity")
    }

    fn sample_scene() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/marble-rush/Assets/Scenes/MarbleRush.unity")
    }

    fn session(random_seed: u64) -> Result<ControlSession, String> {
        ControlSession::start(&fixture_scene(), &fixture_scene(), 1.0 / 60.0, random_seed)
            .map_err(|error| error.outcome())
    }

    fn scripts_hash_bundle_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "unitas_control_scripts_hash_{label}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_state_payload_reports_the_staged_script_compile_hash(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bundle_dir = scripts_hash_bundle_dir("present");
        std::fs::create_dir_all(&bundle_dir)?;
        let hash = "a1b2c3d4".repeat(8);
        std::fs::write(bundle_dir.join(SCRIPT_COMPILE_HASH_FILENAME), &hash)?;
        let session = ControlSession::start(&bundle_dir, &fixture_scene(), 1.0 / 60.0, 11)
            .map_err(|error| error.outcome())?;
        let payload = session.state_payload();
        assert_eq!(payload["scripts_hash"], json!(hash));
        let _ = std::fs::remove_dir_all(&bundle_dir);
        Ok(())
    }

    #[test]
    fn the_state_payload_reports_no_script_compile_hash_without_the_sidecar(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bundle_dir = scripts_hash_bundle_dir("absent");
        std::fs::create_dir_all(&bundle_dir)?;
        let session = ControlSession::start(&bundle_dir, &fixture_scene(), 1.0 / 60.0, 13)
            .map_err(|error| error.outcome())?;
        let payload = session.state_payload();
        assert!(payload["scripts_hash"].is_null());
        let _ = std::fs::remove_dir_all(&bundle_dir);
        Ok(())
    }

    #[test]
    fn every_command_form_parses() {
        assert_eq!(parse_request("{\"cmd\":\"play\"}"), Ok(Request::Play));
        assert_eq!(parse_request("{\"cmd\":\"pause\"}"), Ok(Request::Pause));
        assert_eq!(parse_request("{\"cmd\":\"stop\"}"), Ok(Request::Stop));
        assert_eq!(parse_request("{\"cmd\":\"state\"}"), Ok(Request::State));
        assert_eq!(
            parse_request("{\"cmd\":\"step\",\"frames\":3}"),
            Ok(Request::Step { frames: 3 })
        );
        assert_eq!(
            parse_request(
                "{\"cmd\":\"inject_input\",\"events\":[{\"kind\":\"key\",\"key\":97,\"pressed\":true}]}"
            ),
            Ok(Request::InjectInput {
                events: vec![InjectedInput::Key {
                    key: 97,
                    pressed: true
                }]
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"capture\",\"width\":16,\"height\":8,\"id_map\":true}"),
            Ok(Request::Capture {
                width: 16,
                height: 8,
                id_map: true
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"quality\",\"level\":1}"),
            Ok(Request::Quality { level: 1 })
        );
        assert_eq!(
            parse_request(
                "{\"cmd\":\"logs\",\"severity\":\"warning\",\"after_frame\":3,\"limit\":5}"
            ),
            Ok(Request::Logs {
                severity: 1,
                after_frame: 3,
                limit: 5
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"logs\"}"),
            Ok(Request::Logs {
                severity: -1,
                after_frame: -1,
                limit: 100
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"logs\",\"limit\":99999}"),
            Ok(Request::Logs {
                severity: -1,
                after_frame: -1,
                limit: 1000
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"logs\",\"severity\":\"debug\"}"),
            Err(ProtocolError::InvalidLogs)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"profile.start\"}"),
            Ok(Request::ProfileStart)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"profile.stop\"}"),
            Ok(Request::ProfileStop)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"profile.read\"}"),
            Ok(Request::ProfileRead)
        );
    }
    #[test]
    fn the_profile_commands_capture_the_frames_of_the_fixture_session() -> Result<(), String> {
        let _capture = profile_capture_guard();
        let mut session = session(83)?;
        // A read before a start answers a clean error instead of crashing.
        let response: Value =
            serde_json::from_str(&handle_line(&mut session, "{\"cmd\":\"profile.read\"}"))
                .map_err(|error| error.to_string())?;
        assert_eq!(response["ok"], json!(false));
        assert!(
            response["error"]
                .as_str()
                .unwrap_or_default()
                .contains("profile.start"),
            "the refusal does not name the command that starts a capture: {response}"
        );
        session
            .dispatch(&Request::ProfileStart)
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::Step { frames: 3 })
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::ProfileStop)
            .map_err(|error| error.outcome())?;
        let payload = session
            .dispatch(&Request::ProfileRead)
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        let frames = payload["frames"]
            .as_array()
            .ok_or("the capture carries no frame list")?;
        assert!(
            !frames.is_empty(),
            "the capture carries no frames: {payload}"
        );
        assert_eq!(frames[0]["name"], json!("Frame"));
        let phases = frames[0]["children"]
            .as_array()
            .ok_or("the captured frame carries no phase list")?;
        assert!(
            !phases.is_empty(),
            "the captured frame carries no phases: {payload}"
        );
        assert!(
            phases[0]["name"].as_str().is_some(),
            "the captured phase carries no name: {payload}"
        );
        Ok(())
    }
    #[test]
    fn a_long_profile_read_discloses_the_truncation_of_the_capture() -> Result<(), String> {
        // The runtime keeps at most 1024 markers in a capture, so a capture
        // that runs this many frames outgrows its bound and is truncated.
        const RETAINED_NODE_BOUND: u64 = 1024;
        let _capture = profile_capture_guard();
        let mut session = session(91)?;
        session
            .dispatch(&Request::ProfileStart)
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::Step { frames: 200 })
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::ProfileStop)
            .map_err(|error| error.outcome())?;
        let payload = session
            .dispatch(&Request::ProfileRead)
            .map_err(|error| error.outcome())?;
        assert_eq!(
            payload["truncated"],
            json!(true),
            "the read discloses that the capture dropped its retained tree: {payload}"
        );
        let retained_nodes = payload["retained_nodes"]
            .as_u64()
            .ok_or("the read carries no retained node count")?;
        assert!(
            retained_nodes < RETAINED_NODE_BOUND,
            "the retained tree stays smaller than its bound: {payload}"
        );
        Ok(())
    }
    #[test]
    fn the_state_carries_the_wall_time_of_the_last_frame() -> Result<(), String> {
        let mut session = session(89)?;
        session
            .dispatch(&Request::Step { frames: 2 })
            .map_err(|error| error.outcome())?;
        let payload = session
            .dispatch(&Request::State)
            .map_err(|error| error.outcome())?;
        let frames_ms = payload["frames_ms"]
            .as_f64()
            .ok_or("the state carries no frame wall time")?;
        assert!(
            frames_ms >= 0.0,
            "the frame wall time is negative: {frames_ms}"
        );
        Ok(())
    }

    #[test]
    fn logs_without_a_script_host_returns_an_empty_entry_list() -> Result<(), String> {
        let mut session = session(37)?;
        let payload = session
            .dispatch(&Request::Logs {
                severity: -1,
                after_frame: -1,
                limit: 10,
            })
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["entries"], json!([]));
        Ok(())
    }

    #[test]
    fn project_tool_commands_parse() {
        assert_eq!(
            parse_request("{\"cmd\":\"tools_describe\"}"),
            Ok(Request::ToolsDescribe)
        );
        assert_eq!(
            parse_request(
                "{\"cmd\":\"tool_invoke\",\"name\":\"spawn\",\"arguments\":{\"count\":2}}"
            ),
            Ok(Request::ToolInvoke {
                name: String::from("spawn"),
                arguments: json!({"count": 2})
            })
        );
        assert_eq!(
            parse_request("{\"cmd\":\"tool_invoke\"}"),
            Err(ProtocolError::InvalidRequest)
        );
    }

    #[test]
    fn tools_describe_lists_the_session_info_tool() -> Result<(), String> {
        let mut session = session(31)?;
        let payload = session
            .dispatch(&Request::ToolsDescribe)
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        let tools = payload["tools"]
            .as_array()
            .ok_or("tools_describe returned no tool list")?;
        assert!(
            tools
                .iter()
                .any(|tool| tool["name"] == json!("session.info")),
            "tools_describe did not list session.info: {payload}"
        );
        assert_eq!(
            session.dispatch(&Request::ToolInvoke {
                name: String::from("spawn"),
                arguments: json!({})
            }),
            Err(ProtocolError::UnknownTool(String::from("spawn")))
        );
        Ok(())
    }

    #[test]
    fn tool_invoke_reports_the_running_session() -> Result<(), String> {
        let mut session = session(43)?;
        session
            .dispatch(&Request::Play)
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::Step { frames: 2 })
            .map_err(|error| error.outcome())?;
        let payload = session
            .dispatch(&Request::ToolInvoke {
                name: String::from("session.info"),
                arguments: json!({}),
            })
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["result"]["frames"], json!(2));
        assert_eq!(payload["result"]["state"], json!("playing"));
        assert_eq!(payload["result"]["delta_seconds"], json!(1.0 / 60.0));
        Ok(())
    }

    #[test]
    fn a_stopped_session_refuses_tool_invocations() -> Result<(), String> {
        let mut session = session(45)?;
        session
            .dispatch(&Request::Stop)
            .map_err(|error| error.outcome())?;
        assert_eq!(
            session.dispatch(&Request::ToolInvoke {
                name: String::from("session.info"),
                arguments: json!({}),
            }),
            Err(ProtocolError::NotPlaying)
        );
        Ok(())
    }

    #[test]
    fn input_events_cover_the_managed_host_injection_calls() {
        let request = parse_request(
            "{\"cmd\":\"inject_input\",\"events\":[\
            {\"kind\":\"key\",\"key\":97,\"pressed\":true},\
            {\"kind\":\"mouse_button\",\"button\":0,\"pressed\":false},\
            {\"kind\":\"pointer_move\",\"x\":1.5,\"y\":2.5}]}",
        );
        assert_eq!(
            request,
            Ok(Request::InjectInput {
                events: vec![
                    InjectedInput::Key {
                        key: 97,
                        pressed: true
                    },
                    InjectedInput::MouseButton {
                        button: 0,
                        pressed: false
                    },
                    InjectedInput::PointerMove { x: 1.5, y: 2.5 },
                ]
            })
        );
    }

    #[test]
    fn a_scroll_event_is_refused_because_the_managed_host_has_no_scroll_kind() {
        assert_eq!(
            parse_request(
                "{\"cmd\":\"inject_input\",\"events\":[{\"kind\":\"scroll\",\"x\":0.0,\"y\":1.0}]}"
            ),
            Err(ProtocolError::InvalidInputEvent)
        );
    }

    #[test]
    fn unknown_and_malformed_requests_produce_named_outcomes() {
        assert_eq!(
            parse_request("{\"cmd\":\"rewind\"}"),
            Err(ProtocolError::UnknownCommand)
        );
        assert_eq!(
            ProtocolError::UnknownCommand.outcome(),
            String::from("unknown command")
        );
        assert_eq!(
            parse_request("not json at all"),
            Err(ProtocolError::InvalidRequest)
        );
        assert_eq!(
            parse_request("{\"cmd\":42}"),
            Err(ProtocolError::InvalidRequest)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"step\"}"),
            Err(ProtocolError::InvalidStep)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"inject_input\",\"events\":[{\"kind\":\"key\"}]}"),
            Err(ProtocolError::InvalidInputEvent)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"inject_input\",\"events\":[{\"kind\":\"joystick\"}]}"),
            Err(ProtocolError::InvalidInputEvent)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"capture\",\"width\":0,\"height\":8}"),
            Err(ProtocolError::InvalidCapture)
        );
    }

    #[test]
    fn play_pause_step_and_stop_drive_the_session_state() -> Result<(), String> {
        let mut session = session(7)?;
        assert_eq!(session.state, SessionState::Paused);

        session
            .dispatch(&Request::Play)
            .map_err(|error| error.outcome())?;
        assert_eq!(session.state, SessionState::Playing);

        session
            .dispatch(&Request::Pause)
            .map_err(|error| error.outcome())?;
        assert_eq!(session.state, SessionState::Paused);

        session
            .dispatch(&Request::Step { frames: 4 })
            .map_err(|error| error.outcome())?;
        assert_eq!(session.frames, 4);
        assert_eq!(session.state, SessionState::Paused);

        session
            .dispatch(&Request::Stop)
            .map_err(|error| error.outcome())?;
        assert_eq!(session.state, SessionState::Stopped);
        assert_eq!(session.frames, 4);
        Ok(())
    }

    #[test]
    fn a_stopped_session_refuses_further_work() -> Result<(), String> {
        let mut session = session(9)?;
        session
            .dispatch(&Request::Stop)
            .map_err(|error| error.outcome())?;
        assert_eq!(
            session.dispatch(&Request::Pause),
            Err(ProtocolError::NotPlaying)
        );
        assert_eq!(
            session.dispatch(&Request::Step { frames: 1 }),
            Err(ProtocolError::NotPlaying)
        );
        assert_eq!(
            session.dispatch(&Request::InjectInput {
                events: vec![InjectedInput::Key {
                    key: 97,
                    pressed: true
                }]
            }),
            Err(ProtocolError::NotPlaying)
        );
        assert_eq!(
            ProtocolError::NotPlaying.outcome(),
            String::from("not playing")
        );
        Ok(())
    }

    #[test]
    fn injected_input_reaches_the_scripted_session() -> Result<(), String> {
        let mut session = session(13)?;
        session
            .dispatch(&Request::InjectInput {
                events: vec![InjectedInput::Key {
                    key: 97,
                    pressed: true,
                }],
            })
            .map_err(|error| error.outcome())?;
        session
            .dispatch(&Request::Step { frames: 2 })
            .map_err(|error| error.outcome())?;
        assert_eq!(session.frames, 2);
        Ok(())
    }

    #[test]
    fn capture_without_an_id_map_is_refused() -> Result<(), String> {
        let mut session = session(17)?;
        assert_eq!(
            session.dispatch(&Request::Capture {
                width: 8,
                height: 8,
                id_map: false
            }),
            Err(ProtocolError::CaptureWithoutIdMap)
        );
        Ok(())
    }

    #[test]
    fn capture_on_a_stopped_session_is_refused() -> Result<(), String> {
        let mut session = session(19)?;
        session
            .dispatch(&Request::Stop)
            .map_err(|error| error.outcome())?;
        assert_eq!(
            session.dispatch(&Request::Capture {
                width: 8,
                height: 8,
                id_map: true
            }),
            Err(ProtocolError::NotPlaying)
        );
        Ok(())
    }

    #[test]
    fn capture_returns_offscreen_image_id_map_and_objects() -> Result<(), String> {
        let mut session = session(23)?;
        let payload = session
            .dispatch(&Request::Capture {
                width: 16,
                height: 8,
                id_map: true,
            })
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["width"], json!(16));
        assert_eq!(payload["height"], json!(8));
        assert_eq!(payload["id_map"].as_array().map(Vec::len), Some(128));
        assert!(payload["image"].as_str().is_some());
        assert!(payload["objects"].as_array().is_some());
        Ok(())
    }

    #[test]
    fn the_quality_request_switches_the_runtime_quality_level(
    ) -> Result<(), Box<dyn std::error::Error>> {
        if crate::in_default_gate() {
            eprintln!(
                "skipping: the live-runtime quality proof under the default gate's concurrent load; run standalone for the full proof"
            );
            return Ok(());
        }
        let scene = sample_scene();
        let mut session = ControlSession::start(&scene, &scene, 1.0 / 60.0, 43)
            .map_err(|error| std::io::Error::other(error.outcome()))?;
        let runtime = session
            .fallback_runtime
            .as_ref()
            .ok_or("the session has no fallback runtime")?;
        assert_eq!(runtime.quality_settings().current_quality, 2);
        let payload = session
            .dispatch(&Request::Quality { level: 0 })
            .map_err(|error| std::io::Error::other(error.outcome()))?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["quality_level"], json!(0));
        let runtime = session
            .fallback_runtime
            .as_ref()
            .ok_or("the session has no fallback runtime")?;
        assert_eq!(runtime.quality_settings().current_quality, 0);
        assert_eq!(
            session.dispatch(&Request::Quality { level: -1 }),
            Err(ProtocolError::InvalidQualityLevel)
        );
        Ok(())
    }
    #[test]
    fn two_sessions_do_not_share_frame_counts_or_random_state() -> Result<(), String> {
        let mut first = session(101)?;
        let mut second = session(202)?;

        first
            .dispatch(&Request::InjectInput {
                events: vec![InjectedInput::Key {
                    key: 97,
                    pressed: true,
                }],
            })
            .map_err(|error| error.outcome())?;
        first
            .dispatch(&Request::Step { frames: 3 })
            .map_err(|error| error.outcome())?;
        second
            .dispatch(&Request::Step { frames: 1 })
            .map_err(|error| error.outcome())?;

        assert_eq!(first.frames, 3);
        assert_eq!(second.frames, 1);
        assert_ne!(first.random_seed, second.random_seed);
        Ok(())
    }

    #[test]
    fn the_state_payload_reports_the_script_host_and_the_session_state(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut session = session(41)?;
        let payload = session
            .dispatch(&Request::State)
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["script_host"], json!("none"));

        session
            .dispatch(&Request::Step { frames: 2 })
            .map_err(|error| error.outcome())?;
        let payload = session
            .dispatch(&Request::State)
            .map_err(|error| error.outcome())?;
        assert_eq!(payload["frames"], json!(2));
        Ok(())
    }

    #[test]
    fn each_request_produces_one_json_response_object() -> Result<(), Box<dyn std::error::Error>> {
        let mut session = session(29)?;
        let response = handle_line(&mut session, "{\"cmd\":\"play\"}");
        let payload: Value = serde_json::from_str(&response)?;
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["state"], json!("playing"));
        assert_eq!(payload["frames"], json!(0));

        let response = handle_line(&mut session, "{\"cmd\":\"rewind\"}");
        let payload: Value = serde_json::from_str(&response)?;
        assert_eq!(payload["ok"], json!(false));
        assert_eq!(payload["error"], json!("unknown command"));
        Ok(())
    }

    #[test]
    fn edit_task_family_serves_the_pinned_contract() -> Result<(), Box<dyn std::error::Error>> {
        let mut session = session(59)?;
        // Schema round-trip: execute request parses and answers the pinned shape.
        let response: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"bake_nav\",\
             \"project\":{\"name\":\"MarbleRush\",\"root\":\"/projects/marble\"},\
             \"args\":{\"quality\":2}}",
        ))?;
        assert_eq!(response["ok"], json!(false));
        assert_eq!(response["error"]["kind"], json!("unsupported_task"));
        assert!(response["error"]["message"].as_str().is_some());

        // Unknown-but-well-formed kinds answer unsupported_task, never fake success.
        let object: Map<String, Value> = serde_json::from_str("{\"v\":1,\"task\":\"cook_world\"}")?;
        let request = match parse_edit_task_request(&object) {
            Ok(request) => request,
            Err(failure) => return Err(failure.message.into()),
        };
        assert_eq!(
            handle_edit_task(None, &request)["error"]["kind"],
            json!("unsupported_task")
        );

        // Capability discovery reports the protocol version and honest support flags.
        let describe: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"edit_task_describe\",\"v\":1}",
        ))?;
        assert_eq!(describe["ok"], json!(true));
        assert_eq!(describe["version"], json!(EDIT_TASK_PROTOCOL_VERSION));
        assert!(describe["tasks"].as_array().is_some());
        Ok(())
    }

    /// The managed side of the edit-task protocol, faked: it answers like the
    /// player host does, so the worker mapping is proven without a player.
    struct FakeEditTaskExecutor;

    impl EditTaskExecutor for FakeEditTaskExecutor {
        fn execute_edit_task(&self, request: &Value) -> Result<Value, String> {
            if request["args"]["type"] == json!("Missing.Type") {
                return Ok(json!({
                    "ok": false,
                    "error": {
                        "kind": "task_failed",
                        "message": "type 'Missing.Type' was not found in the project assemblies",
                    },
                }));
            }

            Ok(json!({ "ok": true, "result": { "request": request.clone() } }))
        }
    }

    fn edit_task_request(line: &str) -> Result<EditTaskRequest, Box<dyn std::error::Error>> {
        let object: Map<String, Value> = serde_json::from_str(line)?;
        match parse_edit_task_request(&object) {
            Ok(request) => Ok(request),
            Err(failure) => Err(failure.message.into()),
        }
    }

    #[test]
    fn execute_method_runs_in_the_managed_world_and_maps_its_failures(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // A type the project does not carry is a task failure, never a
        // crash of the worker.
        let request = edit_task_request(
            "{\"v\":1,\"task\":\"execute_method\",\"args\":{\"type\":\"Missing.Type\",\"method\":\"Run\",\"arguments\":[]}}",
        )?;
        let response = handle_edit_task(Some(&FakeEditTaskExecutor), &request);
        assert_eq!(response["ok"], json!(false));
        assert_eq!(response["error"]["kind"], json!("task_failed"));

        // A task the managed side runs answers the managed result, and the
        // request reaches the managed side with the pinned shape.
        let request = edit_task_request(
            "{\"v\":1,\"task\":\"execute_method\",\"args\":{\"type\":\"Game.Spawner\",\"method\":\"Spawn\",\"arguments\":[3]}}",
        )?;
        let response = handle_edit_task(Some(&FakeEditTaskExecutor), &request);
        assert_eq!(response["ok"], json!(true));
        assert_eq!(
            response["result"]["request"]["kind"],
            json!("execute_method")
        );
        assert_eq!(
            response["result"]["request"]["args"]["type"],
            json!("Game.Spawner")
        );
        assert_eq!(
            response["result"]["request"]["args"]["arguments"],
            json!([3])
        );

        // A kind the worker cannot execute never reaches the managed side.
        let request = edit_task_request("{\"v\":1,\"task\":\"bake_nav\"}")?;
        let response = handle_edit_task(Some(&FakeEditTaskExecutor), &request);
        assert_eq!(response["error"]["kind"], json!("unsupported_task"));

        // A session without a managed world reports the worker as
        // unavailable instead of pretending the task ran.
        let mut session = session(67)?;
        let response: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"execute_method\",\"args\":{\"type\":\"Game.Spawner\",\"method\":\"Spawn\"}}",
        ))?;
        assert_eq!(response["error"]["kind"], json!("worker_unavailable"));
        Ok(())
    }

    #[test]
    fn edit_task_describe_advertises_the_registered_kinds() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut session = session(71)?;
        let describe: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"edit_task_describe\",\"v\":1}",
        ))?;
        assert_eq!(describe["ok"], json!(true));
        assert_eq!(describe["version"], json!(EDIT_TASK_PROTOCOL_VERSION));
        assert_eq!(describe["version"], json!(1));
        let kinds: Vec<&str> = describe["tasks"]
            .as_array()
            .ok_or("the task catalog must be an array")?
            .iter()
            .filter_map(|task| task["kind"].as_str())
            .collect();
        assert_eq!(kinds, vec!["execute_method"]);
        assert_eq!(describe["tasks"][0]["supported"], json!(true));
        Ok(())
    }

    #[test]
    fn edit_task_rejects_wrong_versions_and_malformed_requests_with_invalid_request(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut session = session(61)?;
        for (line, expected_kind) in [
            (
                "{\"cmd\":\"edit_task\",\"v\":99,\"task\":\"x\"}",
                "invalid_request",
            ),
            ("{\"cmd\":\"edit_task\",\"task\":\"x\"}", "invalid_request"),
            ("{\"cmd\":\"edit_task\",\"v\":1}", "invalid_request"),
            (
                "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"\"}",
                "invalid_request",
            ),
            (
                "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"x\",\"project\":\"not-an-object\"}",
                "invalid_request",
            ),
            (
                "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"x\",\"args\":[]}",
                "invalid_request",
            ),
            (
                "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"x\",\"project\":{\"name\":\"\"}}",
                "invalid_request",
            ),
            (
                "{\"cmd\":\"edit_task\",\"v\":1,\"task\":\"x\",\"project\":{\"root\":7}}",
                "invalid_request",
            ),
            (
                "{\"cmd\":\"edit_task_describe\",\"v\":3}",
                "invalid_request",
            ),
        ] {
            let response: Value = serde_json::from_str(&handle_line(&mut session, line))?;
            assert_eq!(
                response["error"]["kind"],
                json!(expected_kind),
                "line: {line}"
            );
        }
        Ok(())
    }

    #[test]
    fn edit_task_lines_do_not_leak_into_the_legacy_envelope() {
        // A legacy unknown command keeps its plain-string outcome; the edit_task
        // router only claims its own two command names.
        assert_eq!(parse_edit_task_line(None, "{\"cmd\":\"rewind\"}"), None);
        assert_eq!(parse_edit_task_line(None, "not json at all"), None);
        assert_eq!(
            parse_edit_task_line(None, "{\"cmd\":\"edit_task_describe\"}"),
            Some(
                EditTaskFailure::new(
                    EditTaskErrorKind::InvalidRequest,
                    "edit_task requires a numeric protocol version 'v'"
                )
                .response()
            )
        );
    }

    #[test]
    fn control_session_refuses_to_start_when_coreclr_bundle_lost_its_managed_payload(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::bundle::stage_bundle_for_host;
        use crate::config::BuildConfiguration;
        use crate::targets::BuildTarget;
        use std::fs;

        if crate::in_default_gate() {
            eprintln!(
                "skipping: the staged CoreCLR-bundle proof under the default gate's concurrent load; run standalone for the full proof"
            );
            return Ok(());
        }

        let workspace = std::env::temp_dir().join(format!(
            "unitas_control_missing_managed_{}_{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let _ = fs::remove_dir_all(&workspace);

        let project_root = workspace.join("Project");
        let scenes_dir = project_root.join("Assets").join("Scenes");
        let scripts_dir = project_root.join("Assets").join("Scripts");
        fs::create_dir_all(&scenes_dir)?;
        fs::create_dir_all(&scripts_dir)?;
        let scene_path = scenes_dir.join("Main.unity");
        fs::copy(fixture_scene(), &scene_path)?;
        fs::write(scripts_dir.join("Game.cs"), "public class Game { }\n")?;

        let bundle_dir = workspace.join("bundle");
        let config = BuildConfiguration::for_host(vec![scene_path], "ControlMissingPayload");
        let staged = stage_bundle_for_host(&config, &bundle_dir, BuildTarget::current_host())?;
        assert_eq!(staged.manifest.script_host, ScriptHost::CoreClr);

        let managed_dir = bundle_dir.join(MANAGED_DIR_NAME);
        if managed_dir.exists() {
            fs::remove_dir_all(&managed_dir)?;
        }

        let startup_scene = bundle_dir.join(&staged.manifest.startup_scene_staged_path);
        let expected_host_dll = managed_dir.join(PLAYER_HOST_ASSEMBLY_FILENAME);
        let expected_error = PlayerStartupError::ScriptPayloadMissing {
            bundle_dir: bundle_dir.clone(),
            expected_path: expected_host_dll.clone(),
        };
        let outcome = match ControlSession::start(&bundle_dir, &startup_scene, 1.0 / 60.0, 53) {
            Ok(_) => return Err("expected ControlSession::start to fail".into()),
            Err(error) => error,
        };
        assert_eq!(
            outcome,
            ProtocolError::SessionStartFailed(expected_error.to_string())
        );
        assert!(outcome
            .outcome()
            .contains(&bundle_dir.display().to_string()));
        assert!(outcome
            .outcome()
            .contains(&expected_host_dll.display().to_string()));

        fs::remove_dir_all(&workspace)?;
        Ok(())
    }

    /// The managed side of the scenario protocol, faked: it records the
    /// request the worker built and writes the report the worker reads back.
    struct FakeScenarioHost {
        request: std::cell::RefCell<Option<Value>>,
        report: Value,
    }

    impl FakeScenarioHost {
        fn new(report: Value) -> Self {
            Self {
                request: std::cell::RefCell::new(None),
                report,
            }
        }
    }

    impl EditTaskExecutor for FakeScenarioHost {
        fn execute_edit_task(&self, request: &Value) -> Result<Value, String> {
            *self.request.borrow_mut() = Some(request.clone());
            let report_path = request
                .get("report_path")
                .and_then(Value::as_str)
                .ok_or("the scenario request carries no report path")?;
            let report = serde_json::to_string(&self.report)
                .map_err(|error| format!("the report could not be written: {error}"))?;
            std::fs::write(report_path, report)
                .map_err(|error| format!("the report could not be written: {error}"))?;
            Ok(json!({ "ok": true }))
        }
    }

    /// Runs a scenario request against the faked managed host and answers with
    /// the request the host saw and the answer the worker gave.
    fn run_against_fake_host(
        request: &Request,
        label: &str,
    ) -> Result<(Value, Value), Box<dyn std::error::Error>> {
        let Request::Scenario {
            source,
            base_directory,
            repeat,
            frame_rates,
            editor_ops,
        } = request
        else {
            return Err("the request is not a scenario request".into());
        };
        let (document, base_directory) = resolve_scenario_source(source, base_directory.as_deref())
            .map_err(|error| error.outcome())?;
        let host = FakeScenarioHost::new(json!({ "scenario": "fake", "passed": true }));
        let report_path = std::env::temp_dir().join(format!(
            "unitas-fake-scenario-{}-{label}.json",
            std::process::id()
        ));
        let answer = run_scenario_in_host(
            &host,
            &document,
            &base_directory,
            *repeat,
            frame_rates.as_deref(),
            editor_ops.as_deref(),
            &report_path,
        )
        .map_err(|error| error.outcome())?;
        let seen = host
            .request
            .borrow()
            .clone()
            .ok_or("the managed host saw no scenario request")?;
        Ok((seen, answer))
    }

    /// A base directory that does not exist on disk, so a document that
    /// reaches the managed host cannot have been read from it.
    fn missing_base_directory() -> String {
        let path = std::env::temp_dir().join("unitas-missing-base-directory");
        let _ = std::fs::remove_dir_all(&path);
        assert!(!path.exists());
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn an_inline_scenario_document_reaches_the_managed_host(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let base_directory = missing_base_directory();
        let request = parse_request(&format!(
            "{{\"cmd\":\"scenario\",\"document\":{{\"steps\":[{{\"action\":\"wait\"}}]}},\
             \"base_directory\":{base_directory:?},\"repeat\":2,\
             \"editor_ops\":[{{\"op\":\"open\",\"duration_ms\":12.5,\"ok\":true}}]}}"
        ))
        .map_err(|_| "the inline scenario request did not parse")?;
        let (seen, answer) = run_against_fake_host(&request, "inline")?;
        assert_eq!(seen["kind"], json!("scenario"));
        assert_eq!(seen["document"], json!({"steps":[{"action":"wait"}]}));
        assert_eq!(seen["base_directory"], json!(base_directory));
        assert_eq!(seen["repeat"], json!(2));
        assert_eq!(
            seen["editor_ops"],
            json!([{"op":"open","duration_ms":12.5,"ok":true}])
        );
        assert_eq!(answer["ok"], json!(true));
        assert_eq!(answer["report"]["passed"], json!(true));
        Ok(())
    }

    #[test]
    fn a_scenario_request_without_a_document_source_is_rejected(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            parse_request("{\"cmd\":\"scenario\"}"),
            Err(ProtocolError::InvalidRequest)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"scenario\",\"repeat\":2}"),
            Err(ProtocolError::InvalidRequest)
        );
        let mut session = session(103)?;
        let response: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"scenario\",\"repeat\":2}",
        ))?;
        assert_eq!(response["ok"], json!(false));
        assert_eq!(response["error"], json!("invalid request"));
        Ok(())
    }

    #[test]
    fn a_scenario_request_with_two_document_sources_is_rejected(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            parse_request("{\"cmd\":\"scenario\",\"path\":\"a.json\",\"document\":{}}"),
            Err(ProtocolError::InvalidRequest)
        );
        assert_eq!(
            parse_request("{\"cmd\":\"scenario\",\"path\":7,\"document\":{}}"),
            Err(ProtocolError::InvalidRequest)
        );
        Ok(())
    }

    #[test]
    fn malformed_editor_ops_are_rejected() {
        for line in [
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"\",\"duration_ms\":1,\"ok\":true}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"duration_ms\":1,\"ok\":true}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"open\",\"ok\":true}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"open\",\"duration_ms\":-1,\"ok\":true}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"open\",\"duration_ms\":\"fast\",\"ok\":true}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"open\",\"duration_ms\":1}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[{\"op\":\"open\",\"duration_ms\":1,\"ok\":\"yes\"}]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":[7]}",
            "{\"cmd\":\"scenario\",\"document\":{},\"editor_ops\":{}}",
        ] {
            assert_eq!(
                parse_request(line),
                Err(ProtocolError::InvalidRequest),
                "line: {line}"
            );
        }
    }

    #[test]
    fn editor_ops_travel_verbatim_into_the_managed_request(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let request = parse_request(
            "{\"cmd\":\"scenario\",\"document\":{},\
             \"editor_ops\":[{\"op\":\"open\",\"duration_ms\":12,\"ok\":true},\
             {\"op\":\"save\",\"duration_ms\":0,\"ok\":false}]}",
        )
        .map_err(|_| "the scenario request did not parse")?;
        let (seen, _answer) = run_against_fake_host(&request, "editor-ops")?;
        assert_eq!(
            seen["editor_ops"],
            json!([
                {"op":"open","duration_ms":12,"ok":true},
                {"op":"save","duration_ms":0,"ok":false}
            ])
        );

        let request = parse_request("{\"cmd\":\"scenario\",\"document\":{}}")
            .map_err(|_| "the scenario request did not parse")?;
        let (seen, _answer) = run_against_fake_host(&request, "no-editor-ops")?;
        assert!(seen.get("editor_ops").is_none());
        Ok(())
    }

    #[test]
    fn the_path_form_of_a_scenario_request_still_works() -> Result<(), Box<dyn std::error::Error>> {
        let workspace =
            std::env::temp_dir().join(format!("unitas-scenario-path-{}", std::process::id()));
        std::fs::create_dir_all(&workspace)?;
        let document_path = workspace.join("scenario.json");
        std::fs::write(&document_path, "{\"steps\":[{\"action\":\"wait\"}]}")?;
        let request = parse_request(&format!(
            "{{\"cmd\":\"scenario\",\"path\":{:?}}}",
            document_path.to_string_lossy()
        ))
        .map_err(|_| "the path scenario request did not parse")?;
        assert_eq!(
            request,
            Request::Scenario {
                source: ScenarioSource::Path(document_path.to_string_lossy().into_owned()),
                base_directory: None,
                repeat: 1,
                frame_rates: None,
                editor_ops: None,
            }
        );
        let (seen, answer) = run_against_fake_host(&request, "path")?;
        assert_eq!(seen["document"], json!({"steps":[{"action":"wait"}]}));
        assert_eq!(
            seen["base_directory"],
            json!(workspace.to_string_lossy().into_owned())
        );
        assert!(seen.get("editor_ops").is_none());
        assert_eq!(answer["ok"], json!(true));
        std::fs::remove_dir_all(&workspace)?;
        Ok(())
    }

    #[test]
    fn a_scenario_without_a_managed_host_is_refused() -> Result<(), String> {
        let mut session = session(101)?;
        let response: Value = serde_json::from_str(&handle_line(
            &mut session,
            "{\"cmd\":\"scenario\",\"document\":{\"steps\":[]}}",
        ))
        .map_err(|error| error.to_string())?;
        assert_eq!(response["ok"], json!(false));
        assert_eq!(response["error"], json!("not playing"));
        Ok(())
    }
}
