use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_dotnet::DotnetHost;
use unitas_runtime::{RuntimeDylib, RuntimeDylibError};

use crate::bundle::{
    MANAGED_DIR_NAME, PLAYER_HOST_ASSEMBLY_FILENAME, PLAYER_HOST_RUNTIME_CONFIG_FILENAME,
    RUNTIME_LIBRARY_FILENAME,
};
use crate::player::PlayerStartupError;

const PLAYER_HOST_ENTRY_TYPE: &str = "Unitas.PlayerHost.PlayerHostEntry";
const RUNTIME_LIBRARY_ENVIRONMENT_VARIABLE: &str = "UNITAS_RUNTIME_LIBRARY";

type InitEntry = extern "C" fn(u64, *const u8, *const u8, *const u8) -> i32;
type TickEntry = extern "C" fn(f64) -> i32;
type ShutdownEntry = extern "C" fn() -> i32;
type InjectInputEntry = extern "C" fn(u64, u64, u8, f64, f64) -> i32;
type SetFocusEntry = extern "C" fn(u8) -> i32;
type SetPausedEntry = extern "C" fn(u8) -> i32;
type CollectLogsEntry = extern "C" fn(i32, i64, i32, *mut u8, i32, *mut i32) -> i32;

/// The managed edit task entry: it answers one JSON request with one JSON
/// response and never throws.
pub type EditTaskEntry = extern "C" fn(*const u8, *mut u8, i32, *mut i32) -> i32;

// Matches PlayerHostStage.BufferTooSmall: the managed side reports the required
// byte count through the written out-parameter instead of copying.
const LOGS_BUFFER_TOO_SMALL: i32 = 9;

/// The managed edit task response is bounded well below this capacity: the
/// managed side truncates every text it echoes.
const EDIT_TASK_RESPONSE_CAPACITY: usize = 64 * 1024;

/// Executes one edit task in the live player world. The worker protocol
/// layer talks to this seam, so the managed entry stays behind one
/// boundary and the protocol layer stays testable without a player.
pub trait EditTaskExecutor {
    fn execute_edit_task(&self, request: &serde_json::Value) -> Result<serde_json::Value, String>;
}

struct ScriptHostEntries {
    init: InitEntry,
    tick: TickEntry,
    shutdown: ShutdownEntry,
    inject_input: InjectInputEntry,
    set_focus: SetFocusEntry,
    set_paused: SetPausedEntry,
    collect_logs: CollectLogsEntry,
    edit_task: EditTaskEntry,
}

fn load_runtime_dylib(library_path: &Path) -> Result<RuntimeDylib, PlayerStartupError> {
    RuntimeDylib::load(library_path).map_err(|error| PlayerStartupError::ScriptHostBootFailed {
        message: error.to_string(),
    })
}

fn boot_dotnet_host(runtime_config_path: &Path) -> Result<DotnetHost, PlayerStartupError> {
    DotnetHost::boot(runtime_config_path).map_err(|error| {
        PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        }
    })
}

/// Boots the CoreCLR host for the bundle's managed payload. The CLR runtime
/// is process-wide and can be initialized only once per process, so the
/// caller keeps this host and hands it to every later session boot instead
/// of initializing the runtime again.
pub fn boot_script_host(bundle_dir: &Path) -> Result<Option<DotnetHost>, PlayerStartupError> {
    let runtime_config_path = bundle_dir
        .join(MANAGED_DIR_NAME)
        .join(PLAYER_HOST_RUNTIME_CONFIG_FILENAME);
    if !runtime_config_path.is_file() {
        return Ok(None);
    }
    Ok(Some(boot_dotnet_host(&runtime_config_path)?))
}

fn prepare_persist_root() -> Result<PathBuf, PlayerStartupError> {
    let persist_root = persist_root_directory();
    fs::create_dir_all(&persist_root).map_err(|error| {
        PlayerStartupError::ScriptHostBootFailed {
            message: format!(
                "the persistent data directory '{}' could not be created: {error}",
                persist_root.display()
            ),
        }
    })?;
    Ok(persist_root)
}

fn load_script_host_entries(
    host: &DotnetHost,
    assembly_path: &Path,
) -> Result<ScriptHostEntries, PlayerStartupError> {
    let init = host
        .load_function::<InitEntry>(assembly_path, PLAYER_HOST_ENTRY_TYPE, "UnitasPlayerInit")
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let tick = host
        .load_function::<TickEntry>(assembly_path, PLAYER_HOST_ENTRY_TYPE, "UnitasPlayerTick")
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let shutdown = host
        .load_function::<ShutdownEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerShutdown",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let inject_input = host
        .load_function::<InjectInputEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerInjectInput",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let set_focus = host
        .load_function::<SetFocusEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerSetFocus",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let set_paused = host
        .load_function::<SetPausedEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerSetPaused",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let collect_logs = host
        .load_function::<CollectLogsEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerCollectLogs",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    let edit_task = host
        .load_function::<EditTaskEntry>(
            assembly_path,
            PLAYER_HOST_ENTRY_TYPE,
            "UnitasPlayerEditTask",
        )
        .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
            message: error.to_string(),
        })?;
    Ok(ScriptHostEntries {
        init,
        tick,
        shutdown,
        inject_input,
        set_focus,
        set_paused,
        collect_logs,
        edit_task,
    })
}

/// Calls the managed edit task entry with one JSON request and returns the
/// JSON response the managed side produced. A transport failure is reported
/// as a detail string; a task failure is reported inside the response.
pub fn call_edit_task_entry(
    entry: EditTaskEntry,
    request: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let payload = request.to_string();
    let request_bytes = CString::new(payload.as_bytes())
        .map_err(|_| String::from("the edit task request holds an interior NUL byte"))?;
    let mut buffer = vec![0_u8; EDIT_TASK_RESPONSE_CAPACITY];
    let mut written: i32 = 0;
    let capacity = i32::try_from(EDIT_TASK_RESPONSE_CAPACITY).unwrap_or(i32::MAX);
    let stage = entry(
        request_bytes.as_ptr().cast::<u8>(),
        buffer.as_mut_ptr(),
        capacity,
        &raw mut written,
    );
    if stage != 0 {
        return Err(format!(
            "the managed edit task entry reported stage {stage}"
        ));
    }

    let length = usize::try_from(written).unwrap_or(0).min(buffer.len());
    serde_json::from_slice(&buffer[..length])
        .map_err(|error| format!("the managed edit task response is not valid JSON: {error}"))
}
pub struct ScriptedPlayer {
    runtime: RuntimeDylib,
    handle: u64,
    tick: TickEntry,
    shutdown: ShutdownEntry,
    inject_input: InjectInputEntry,
    set_focus: SetFocusEntry,
    set_paused: SetPausedEntry,
    collect_logs: CollectLogsEntry,
    edit_task: EditTaskEntry,
    persist_root: PathBuf,
}

pub struct ScriptedLaunch {
    pub loaded_scene_count: usize,
    pub root_object_count: usize,
    pub frames_stepped: usize,
}

impl ScriptedPlayer {
    /// Boots the scripted player and initializes the CLR runtime for this
    /// process. A process that already holds a CoreCLR host boots through
    /// [`ScriptedPlayer::boot_with_host`] instead: the CLR runtime cannot be
    /// initialized twice.
    pub fn boot(
        bundle_dir: &Path,
        startup_scene_path: &Path,
    ) -> Result<Option<Self>, PlayerStartupError> {
        let managed_dir = bundle_dir.join(MANAGED_DIR_NAME);
        let assembly_path = managed_dir.join(PLAYER_HOST_ASSEMBLY_FILENAME);
        let runtime_config_path = managed_dir.join(PLAYER_HOST_RUNTIME_CONFIG_FILENAME);
        if !assembly_path.is_file() || !runtime_config_path.is_file() {
            return Ok(None);
        }
        let host = boot_dotnet_host(&runtime_config_path)?;
        ScriptedPlayer::boot_with_host(bundle_dir, startup_scene_path, &host)
    }

    /// Boots the scripted player against an already initialized CoreCLR host.
    /// The CLR runtime cannot be initialized twice in one process, so a
    /// session that restarts its world reuses the host it already booted.
    pub fn boot_with_host(
        bundle_dir: &Path,
        startup_scene_path: &Path,
        host: &DotnetHost,
    ) -> Result<Option<Self>, PlayerStartupError> {
        let managed_dir = bundle_dir.join(MANAGED_DIR_NAME);
        let assembly_path = managed_dir.join(PLAYER_HOST_ASSEMBLY_FILENAME);
        if !assembly_path.is_file() {
            return Ok(None);
        }

        let bundle_root = absolute_path(bundle_dir);
        let library_path = resolve_runtime_library(&bundle_root)?;
        let runtime = load_runtime_dylib(&library_path)?;
        let handle = runtime.new_handle();
        if handle == 0 {
            return Err(PlayerStartupError::ScriptHostBootFailed {
                message: String::from("the runtime library did not create a runtime handle"),
            });
        }

        let ScriptHostEntries {
            init,
            tick,
            shutdown,
            inject_input,
            set_focus,
            set_paused,
            collect_logs,
            edit_task,
        } = load_script_host_entries(host, &assembly_path)?;
        let persist_root = prepare_persist_root()?;
        let bundle_root_argument = nul_terminated(&bundle_root)?;
        let persist_root_argument = nul_terminated(&persist_root)?;
        let scene_argument = nul_terminated(&absolute_path(startup_scene_path))?;

        let stage = init(
            handle,
            bundle_root_argument.as_ptr().cast::<u8>(),
            persist_root_argument.as_ptr().cast::<u8>(),
            scene_argument.as_ptr().cast::<u8>(),
        );
        if stage != 0 {
            let _ = runtime.destroy(handle);
            let _ = fs::remove_dir_all(&persist_root);
            return Err(PlayerStartupError::ScriptHostInitFailed { stage });
        }

        Ok(Some(Self {
            runtime,
            handle,
            tick,
            shutdown,
            inject_input,
            set_focus,
            set_paused,
            collect_logs,
            edit_task,
            persist_root,
        }))
    }

    pub fn tick(&mut self, delta_seconds: f64) -> Result<(), PlayerStartupError> {
        let stage = (self.tick)(delta_seconds);
        if stage != 0 {
            return Err(PlayerStartupError::ScriptHostTickFailed { frame: 0, stage });
        }
        Ok(())
    }

    pub fn inject_input(&mut self, kind: u64, code: u64, pressed: bool, x: f64, y: f64) {
        let _ = (self.inject_input)(kind, code, u8::from(pressed), x, y);
    }

    /// Tells the managed scripts that the player window gained or lost the
    /// focus. A player without a script host never calls this.
    pub fn set_focus(&mut self, focused: bool) {
        let _ = (self.set_focus)(u8::from(focused));
    }

    /// Tells the managed scripts that the player paused or resumed. A player
    /// without a script host never calls this.
    pub fn set_paused(&mut self, paused: bool) {
        let _ = (self.set_paused)(u8::from(paused));
    }

    pub fn collect_logs(
        &self,
        severity: i32,
        after_frame: i64,
        limit: u32,
    ) -> Result<serde_json::Value, PlayerStartupError> {
        let limit = i32::try_from(limit).unwrap_or(i32::MAX);
        let mut needed: i32 = 0;
        let stage = (self.collect_logs)(
            severity,
            after_frame,
            limit,
            std::ptr::null_mut(),
            0,
            &raw mut needed,
        );
        if stage != 0 && stage != LOGS_BUFFER_TOO_SMALL {
            return Err(PlayerStartupError::ScriptHostLogsFailed {
                detail: format!("stage {stage}"),
            });
        }
        let mut buffer = vec![0_u8; usize::try_from(needed).unwrap_or(0)];
        let mut written: i32 = 0;
        let stage = (self.collect_logs)(
            severity,
            after_frame,
            limit,
            buffer.as_mut_ptr(),
            needed,
            &raw mut written,
        );
        if stage != 0 {
            return Err(PlayerStartupError::ScriptHostLogsFailed {
                detail: format!("stage {stage}"),
            });
        }
        let length = usize::try_from(written).unwrap_or(0).min(buffer.len());
        serde_json::from_slice(&buffer[..length]).map_err(|error| {
            PlayerStartupError::ScriptHostLogsFailed {
                detail: format!("malformed log payload: {error}"),
            }
        })
    }

    pub fn handle(&self) -> u64 {
        self.handle
    }

    /// Starts a frame-profiler capture in the runtime image this player
    /// ticks, so the capture holds the markers of the frames that follow.
    pub fn profiler_start_capture(&self) {
        self.runtime.profiler_start_capture();
    }

    /// Stops the frame-profiler capture and keeps its markers readable.
    pub fn profiler_stop_capture(&self) {
        self.runtime.profiler_stop_capture();
    }

    /// The captured marker tree of the runtime image this player ticks.
    pub fn profiler_capture_bytes(&self) -> Vec<u8> {
        self.runtime.profiler_capture_bytes()
    }

    pub fn defer_audio_to_producer(&self) -> Result<(), RuntimeDylibError> {
        self.runtime.audio_set_deferred(self.handle, true)
    }

    pub fn mix_audio_frame(
        &mut self,
        sample_rate: u32,
        frames: usize,
        output: &mut [f32],
    ) -> Result<(), RuntimeDylibError> {
        if self.runtime.scene_count(self.handle).is_err() {
            // The script host disposes its runtime when the session ends, and
            // the audio device keeps asking for frames: a mix against a
            // runtime that is gone has nothing to mix, so the frame stays
            // silent instead of failing the session.
            output.fill(0.0);
            return Ok(());
        }
        self.runtime
            .audio_set_device_sample_rate(self.handle, sample_rate)?;
        self.runtime.audio_set_deferred(self.handle, false)?;
        let mixed = self.runtime.audio_mix_into(self.handle, frames, output);
        self.runtime.audio_set_deferred(self.handle, true)?;
        match mixed {
            Ok(()) => Ok(()),
            Err(error) => {
                if self.runtime.scene_count(self.handle).is_err() {
                    // The runtime went away between the check and the mix.
                    output.fill(0.0);
                    Ok(())
                } else {
                    Err(error)
                }
            }
        }
    }

    pub fn invoke_tool(
        &self,
        name: &str,
        arguments: &serde_json::Value,
        frames: u64,
        delta_seconds: f64,
        state_code: i32,
    ) -> Result<String, RuntimeDylibError> {
        let arguments = arguments.to_string();
        self.runtime.invoke_tool(
            self.handle,
            name,
            &arguments,
            frames,
            delta_seconds,
            state_code,
        )
    }

    pub fn loaded_scene_count(&self) -> Result<usize, PlayerStartupError> {
        self.runtime.scene_count(self.handle).map_err(|error| {
            PlayerStartupError::ScriptHostBootFailed {
                message: error.to_string(),
            }
        })
    }

    pub fn root_object_count(&self) -> Result<usize, PlayerStartupError> {
        self.runtime.root_count(self.handle).map_err(|error| {
            PlayerStartupError::ScriptHostBootFailed {
                message: error.to_string(),
            }
        })
    }

    pub fn capture_scene(
        &self,
        width: u32,
        height: u32,
    ) -> Result<unitas_render::CaptureFrame, PlayerStartupError> {
        self.runtime
            .capture_scene(self.handle, width, height)
            .map_err(|error| PlayerStartupError::ScriptHostBootFailed {
                message: error.to_string(),
            })
    }

    /// The managed edit task entry of the live player.
    pub fn edit_task_entry(&self) -> EditTaskEntry {
        self.edit_task
    }

    pub fn shutdown(&mut self) -> Result<(), PlayerStartupError> {
        let stage = (self.shutdown)();
        let _ = self.runtime.destroy(self.handle);
        let _ = fs::remove_dir_all(&self.persist_root);
        if stage != 0 {
            return Err(PlayerStartupError::ScriptHostShutdownFailed { stage });
        }
        Ok(())
    }
}

impl EditTaskExecutor for ScriptedPlayer {
    fn execute_edit_task(&self, request: &serde_json::Value) -> Result<serde_json::Value, String> {
        call_edit_task_entry(self.edit_task, request)
    }
}

pub fn launch_scripted(
    bundle_dir: &Path,
    startup_scene_path: &Path,
    frames: usize,
    delta_seconds: f64,
) -> Result<Option<ScriptedLaunch>, PlayerStartupError> {
    let Some(mut player) = ScriptedPlayer::boot(bundle_dir, startup_scene_path)? else {
        return Ok(None);
    };

    for frame in 0..frames {
        if let Err(error) = player.tick(delta_seconds) {
            if let PlayerStartupError::ScriptHostTickFailed { stage, .. } = error {
                let _ = player.shutdown();
                return Err(PlayerStartupError::ScriptHostTickFailed { frame, stage });
            }

            return Err(error);
        }
    }

    let loaded_scene_count = player.loaded_scene_count()?;
    let root_object_count = player.root_object_count()?;
    player.shutdown()?;

    Ok(Some(ScriptedLaunch {
        loaded_scene_count,
        root_object_count,
        frames_stepped: frames,
    }))
}

fn resolve_runtime_library(bundle_root: &Path) -> Result<PathBuf, PlayerStartupError> {
    let override_path = std::env::var_os(RUNTIME_LIBRARY_ENVIRONMENT_VARIABLE)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let path = match override_path {
        Some(path) => path,
        None => bundle_root.join(RUNTIME_LIBRARY_FILENAME),
    };
    if !path.is_file() {
        return Err(PlayerStartupError::RuntimeLibraryUnavailable { path });
    }
    Ok(path)
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map_or_else(|_| path.to_path_buf(), |directory| directory.join(path))
}

fn persist_root_directory() -> PathBuf {
    std::env::temp_dir().join(format!("unitas-player-persist-{}", std::process::id()))
}

fn nul_terminated(path: &Path) -> Result<CString, PlayerStartupError> {
    CString::new(path.to_string_lossy().as_bytes()).map_err(|_| {
        PlayerStartupError::ScriptHostBootFailed {
            message: format!("the path '{}' holds an interior NUL byte", path.display()),
        }
    })
}
