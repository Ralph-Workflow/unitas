macro_rules! ffi_export {
    (pub extern "C" fn $name:ident($($arg:ident : $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C" fn $name($($arg : $arg_ty),*) $(-> $ret)? {
            #[used]
            static KEEP: extern "C" fn($($arg_ty),*) $(-> $ret)? = $name;
            $body
        }
    };
}

#[path = "abi_animator.rs"]
mod abi_animator;
#[path = "abi_articulation.rs"]
mod abi_articulation;
#[path = "abi_audio.rs"]
mod abi_audio;
#[path = "abi_cloth.rs"]
mod abi_cloth;
#[path = "abi_control_tools.rs"]
mod abi_control_tools;
#[path = "abi_effectors2d.rs"]
pub mod abi_effectors2d;
#[path = "abi_input.rs"]
mod abi_input;
#[path = "abi_jobs.rs"]
mod abi_jobs;
#[path = "abi_joints.rs"]
pub mod abi_joints;
#[path = "abi_local_physics.rs"]
mod abi_local_physics;
#[path = "abi_navigation.rs"]
mod abi_navigation;
#[path = "abi_particles.rs"]
mod abi_particles;
#[path = "abi_physics2d.rs"]
mod abi_physics2d;
#[path = "abi_physics3d.rs"]
mod abi_physics3d;
#[path = "abi_playable.rs"]
mod abi_playable;
#[path = "abi_player_loop.rs"]
mod abi_player_loop;
#[path = "abi_queries.rs"]
mod abi_queries;
#[path = "abi_render.rs"]
mod abi_render;
#[path = "abi_simulation.rs"]
mod abi_simulation;
#[path = "abi_skinning.rs"]
mod abi_skinning;
#[path = "abi_terrain.rs"]
mod abi_terrain;
#[path = "abi_trails.rs"]
mod abi_trails;
#[path = "abi_ui.rs"]
mod abi_ui;
#[path = "abi_ui_toolkit.rs"]
pub(crate) mod abi_ui_toolkit;
#[cfg(test)]
#[path = "abi_ui_toolkit_tests.rs"]
mod abi_ui_toolkit_tests;
#[path = "abi_wheel.rs"]
mod abi_wheel;

pub use abi_animator::*;
pub use abi_articulation::*;
pub use abi_audio::*;
pub use abi_cloth::*;
pub use abi_control_tools::*;
pub use abi_effectors2d::*;
pub use abi_input::*;
pub use abi_jobs::*;
pub use abi_joints::*;
pub use abi_local_physics::*;
pub use abi_navigation::*;
pub use abi_particles::*;
pub use abi_physics2d::*;
pub use abi_physics3d::*;
pub use abi_playable::*;
pub use abi_player_loop::*;
pub use abi_queries::*;
pub use abi_render::*;
pub use abi_simulation::*;
pub use abi_skinning::*;
pub use abi_terrain::*;
pub use abi_trails::*;
pub use abi_ui::*;
pub use abi_ui_toolkit::*;
pub use abi_wheel::*;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use unitas_animation::decode_controller_binary;
use unitas_audio::{AudioClip, AudioMixerGroup};
use unitas_core::EntityId;
use unitas_jobs::JobHandle;
use unitas_physics::trails::TrailSettings;
use unitas_physics::two_d::body::{
    BodyDesc2D, BodyType2D, CollisionDetectionMode2D, RigidbodyInterpolation2D,
};
use unitas_physics::two_d::{
    ColliderDesc2D, ColliderId2D, ContactFilter2D, PlatformEffector2D, SurfaceEffector2D,
};
use unitas_physics::{CollisionDetectionMode3D, CollisionPayload, ForceMode};
use unitas_render::Vec3;

use crate::error::RuntimeError;
use crate::jobs::job_system;
use crate::physics::CollisionPayload2D;
use crate::player_loop::{self, CustomSystemPosition};
pub use crate::runtime::CharacterMoveRequest;
use crate::runtime::{LoadSceneMode, QueryRecord, QueryRecord2D, RenderCameraParams, Runtime};

const QUERY_RECORD_SIZE: usize = 64;
const QUERY_RECORD_2D_SIZE: usize = 32;
const ANIMATOR_STATE_INFO_SIZE: usize = 80;
const CAMERA_BLOB_SIZE: usize = 48;
const CAMERA_BLOB_FLOATS: usize = 12;
/// The bytes one transform blob needs: the position, the rotation and the
/// scale, each a double.
const TRANSFORM_BLOB_SIZE: usize = 80;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbiCharacterMoveInput {
    pub entity_id: u64,
    pub position: [f64; 3],
    pub motion: [f64; 3],
    pub radius: f64,
    pub height: f64,
    pub center: [f64; 3],
    pub slope_limit_deg: f64,
    pub step_offset: f64,
    pub skin_width: f64,
    pub min_move_distance: f64,
    pub delta_seconds: f64,
    pub layer_mask: u32,
    pub enabled: u8,
    pub reserved: [u8; 3],
}

impl Default for AbiCharacterMoveInput {
    fn default() -> Self {
        Self {
            entity_id: 0,
            position: [0.0; 3],
            motion: [0.0; 3],
            radius: 0.5,
            height: 2.0,
            center: [0.0; 3],
            slope_limit_deg: 45.0,
            step_offset: 0.3,
            skin_width: 0.08,
            min_move_distance: 0.001,
            delta_seconds: 0.0,
            layer_mask: u32::MAX,
            enabled: 1,
            reserved: [0; 3],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AbiCharacterMoveOutput {
    pub position: [f64; 3],
    pub ground_entity_id: u64,
    pub collision_flags: u32,
    pub is_grounded: u8,
    pub reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionSummary {
    pub impulse: f32,
    pub relative_velocity: [f32; 3],
    pub contact_count: u32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionContactPoint {
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub impulse: f32,
}

/// The 2D collision summary the managed `Collision2D` reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionSummary2D {
    pub impulse: f32,
    pub relative_velocity: [f32; 2],
    pub contact_count: u32,
    pub point: [f32; 2],
    pub normal: [f32; 2],
}

/// One 2D contact point the managed `ContactPoint2D` reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionContactPoint2D {
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub impulse: f32,
}

pub struct RuntimeState {
    pub runtime: Runtime,
    pub path_buffer: Vec<u8>,
    pub query_buffer: Vec<u8>,
    pub query_buffer_2d: Vec<u8>,
    pub render_buffer: Vec<u8>,
    pub tool_arguments_buffer: Vec<u8>,
    pub player_loop_buffer: Vec<u8>,
    pub query_records: Vec<QueryRecord>,
    pub query_records_2d: Vec<QueryRecord2D>,
    pub last_error: Option<Vec<u8>>,
}

impl RuntimeState {
    pub fn new(runtime: Runtime) -> Self {
        Self {
            runtime,
            path_buffer: Vec::new(),
            query_buffer: Vec::new(),
            query_buffer_2d: Vec::new(),
            render_buffer: Vec::new(),
            tool_arguments_buffer: Vec::new(),
            player_loop_buffer: Vec::new(),
            query_records: Vec::new(),
            query_records_2d: Vec::new(),
            last_error: None,
        }
    }

    pub fn set_error(&mut self, message: &str) {
        let mut bytes = message.as_bytes().to_vec();
        bytes.push(0);
        self.last_error = Some(bytes);
    }

    pub fn clear_error(&mut self) {
        self.last_error = None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
const REGISTRY_SHARDS: usize = 64;

#[cfg(not(target_arch = "wasm32"))]
static REGISTRY: [Mutex<BTreeMap<u64, RuntimeState>>; REGISTRY_SHARDS] =
    [const { Mutex::new(BTreeMap::new()) }; REGISTRY_SHARDS];

#[cfg(target_arch = "wasm32")]
thread_local! {
    static REGISTRY: RefCell<BTreeMap<u64, RuntimeState>> = const { RefCell::new(BTreeMap::new()) };
}

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static INVALID_HANDLE_ERROR_TARGET: AtomicU64 = AtomicU64::new(0);
const INVALID_HANDLE_MESSAGE: &[u8] = b"runtime handle not found\0";

thread_local! {
    // Lifetime-scoped entries pointing at the RuntimeState owned by the
    // run_reentrant_operation caller frame while that operation runs managed
    // code; see run_reentrant_operation and ActiveStateEntry for the
    // aliasing/lifetime/reentrancy invariants (registered unitas-runtime
    // unsafe zone).
    static ACTIVE_STATES: RefCell<Vec<(u64, *mut RuntimeState)>> =
        const { RefCell::new(Vec::new()) };
}

/// Pushes the caller-frame state onto the active stack for the duration of one
/// reentrant operation and pops it again on every exit path, including unwind.
struct ActiveStateEntry {
    handle: u64,
}

impl ActiveStateEntry {
    fn push(handle: u64, state: &mut RuntimeState) -> Self {
        let pointer = state as *mut RuntimeState;
        ACTIVE_STATES.with(|cell| {
            cell.borrow_mut().push((handle, pointer));
        });
        Self { handle }
    }
}

impl Drop for ActiveStateEntry {
    fn drop(&mut self) {
        // Restores the stack exactly once per push; guards drop in reverse
        // construction order, so this pops this entry's own record.
        let popped = ACTIVE_STATES.with(|cell| cell.borrow_mut().pop());
        debug_assert_eq!(popped.map(|(handle, _)| handle), Some(self.handle));
    }
}

enum RegistryError {
    Unavailable,
}

#[cfg(not(target_arch = "wasm32"))]
fn shard_index(handle: u64) -> usize {
    (handle % REGISTRY_SHARDS as u64) as usize
}

#[cfg(not(target_arch = "wasm32"))]
fn with_registry<T>(
    handle: Option<u64>,
    mut action: impl FnMut(&mut BTreeMap<u64, RuntimeState>) -> Option<T>,
) -> Result<Option<T>, RegistryError> {
    match handle {
        Some(handle) => {
            let mut map = REGISTRY[shard_index(handle)]
                .lock()
                .map_err(|_| RegistryError::Unavailable)?;
            Ok(action(&mut map))
        }
        None => {
            for shard in &REGISTRY {
                let mut map = shard.lock().map_err(|_| RegistryError::Unavailable)?;
                if let Some(value) = action(&mut map) {
                    return Ok(Some(value));
                }
            }
            Ok(None)
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn with_registry<T>(
    _handle: Option<u64>,
    mut action: impl FnMut(&mut BTreeMap<u64, RuntimeState>) -> Option<T>,
) -> Result<Option<T>, RegistryError> {
    REGISTRY.with(|cell| {
        let mut map = cell
            .try_borrow_mut()
            .map_err(|_| RegistryError::Unavailable)?;
        Ok(action(&mut map))
    })
}

ffi_export! {
pub extern "C" fn unitas_runtime_new() -> u64 {
    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(_) => return 0,
    };
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let mut runtime = Some(runtime);
    match with_registry(Some(handle), |map| {
        let runtime = runtime.take()?;
        map.insert(handle, RuntimeState::new(runtime));
        Some(handle)
    }) {
        Ok(Some(handle)) => handle,
        _ => return 0,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_path_buffer(handle: u64, capacity: u64) -> usize {
    if capacity == 0 {
        return 0;
    }
    let cap = match usize::try_from(capacity) {
        Ok(c) => c,
        Err(_) => return 0,
    };
    with_runtime_state(handle, |state| {
        if state.path_buffer.len() < cap {
            state.path_buffer.resize(cap, 0);
        }
        state.path_buffer.as_ptr() as usize
    })
    .unwrap_or_default()
}
}

ffi_export! {
// Cook a Unity scene path (or load a staged .ucsn path) then materialize.
// Hosts that still hand a filesystem path use this entrypoint; packaged
// players prefer unitas_runtime_load_cooked_scene_bytes.
pub extern "C" fn unitas_runtime_load_scene(handle: u64, address: usize, length: u64) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let path_str = match read_path_argument(handle, address, len) {
        Ok(text) => text,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        load_scene_path_with_hook(runtime, Path::new(&path_str), LoadSceneMode::Single, hook)
    })
}
}

ffi_export! {
// Reject raw Unity YAML bytes: memory loads must be cooked UCSN payloads.
pub extern "C" fn unitas_runtime_load_scene_bytes(handle: u64, address: usize, length: u64) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let bytes = match read_scene_bytes(handle, address, len) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    if !bytes.starts_with(&unitas_asset::cooked_scene::COOKED_SCENE_MAGIC) {
        return match with_runtime_state(handle, |state| {
            state.set_error("scene bytes must be a cooked UCSN payload");
            -4
        }) {
            Ok(code) => code,
            Err(code) => code,
        };
    }
    run_scene_operation(handle, |runtime, hook| {
        runtime
            .load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Single, hook)
            .map(|_| ())
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_load_cooked_scene_bytes(handle: u64, address: usize, length: u64) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    // The caller passes the cooked payload itself: the decoder validates the
    // artifact and the runtime materializes the world from it.
    let bytes = match read_scene_bytes(handle, address, len) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        runtime
            .load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Single, hook)
            .map(|_| ())
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_load_scene_mode(
    handle: u64,
    address: usize,
    length: u64,
    mode: u32,
) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let load_mode = match mode {
        0 => LoadSceneMode::Single,
        1 => LoadSceneMode::Additive,
        _ => {
            return match with_runtime_state(handle, |state| {
                state.set_error("unknown load scene mode");
                -2
            }) {
                Ok(code) => code,
                Err(code) => code,
            };
        }
    };
    let path_str = match read_path_argument(handle, address, len) {
        Ok(text) => text,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        load_scene_path_with_hook(runtime, Path::new(&path_str), load_mode, hook)
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_load_cooked_scene_bytes_mode(
    handle: u64,
    address: usize,
    length: u64,
    mode: u32,
) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let load_mode = match mode {
        0 => LoadSceneMode::Single,
        1 => LoadSceneMode::Additive,
        _ => {
            return match with_runtime_state(handle, |state| {
                state.set_error("unknown load scene mode");
                -2
            }) {
                Ok(code) => code,
                Err(code) => code,
            };
        }
    };
    // The caller passes the cooked payload itself: the decoder validates
    // the artifact before the scene set changes.
    let bytes = match read_scene_bytes(handle, address, len) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        runtime
            .load_cooked_scene_bytes_with_hook(&bytes, load_mode, hook)
            .map(|_| ())
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_load_cooked_scene_file(handle: u64, address: usize, length: u64) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    // The caller passes a scene source path: the runtime cooks it with the
    // production importer and loads the cooked payload.
    let path_str = match read_path_argument(handle, address, len) {
        Ok(text) => text,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        runtime
            .load_cooked_scene_file_with_hook(Path::new(&path_str), LoadSceneMode::Single, hook)
            .map(|_| ())
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_load_cooked_scene_file_mode(
    handle: u64,
    address: usize,
    length: u64,
    mode: u32,
) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let load_mode = match mode {
        0 => LoadSceneMode::Single,
        1 => LoadSceneMode::Additive,
        _ => {
            return match with_runtime_state(handle, |state| {
                state.set_error("unknown load scene mode");
                -2
            }) {
                Ok(code) => code,
                Err(code) => code,
            };
        }
    };
    // The caller passes a scene source path: the runtime cooks it with the
    // production importer and loads the cooked payload.
    let path_str = match read_path_argument(handle, address, len) {
        Ok(text) => text,
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        runtime
            .load_cooked_scene_file_with_hook(Path::new(&path_str), load_mode, hook)
            .map(|_| ())
    })
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_unload_scene(handle: u64, address:  usize, length: u64) -> i32 {
    let len = match usize::try_from(length) {
        Ok(l) => l,
        Err(_) => return -2,
    };
    let name = match read_path_argument(handle, address, len) {
        Ok(text) => scene_name_from_input(&text),
        Err(code) => return code,
    };
    run_scene_operation(handle, |runtime, hook| {
        runtime.unload_scene_with_hook(&name, hook)?;
        // The unloaded scene's bodies are destroyed; their bindings must not survive.
        abi_physics3d::prune_missing_body_bindings(handle, runtime);
        Ok(())
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_scene_count(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        match i32::try_from(state.runtime.scene_count()) {
            Ok(count) => count,
            Err(_) => {
                state.set_error("scene count exceeds supported range");
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_root_count(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let roots = state.runtime.scene_graph().map_or(0, |graph| graph.roots().len());
        match i32::try_from(roots) {
            Ok(count) => count,
            Err(_) => {
                state.set_error("root object count exceeds supported range");
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_scene_name(handle: u64, index: u32) -> i32 {
    match with_runtime_state(handle, |state| {
        let name = match state.runtime.scene_name(index as usize) {
            Some(name) => name.to_string(),
            None => {
                state.set_error("scene index out of range");
                return -4;
            }
        };
        write_string_to_path_buffer(state, &name, "scene name exceeds supported length")
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_company_name(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let name = match state.runtime.company_name() {
            Some(name) => name.to_string(),
            None => {
                state.set_error("company name not available");
                return -4;
            }
        };
        write_string_to_path_buffer(state, &name, "company name exceeds supported length")
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_product_name(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let name = match state.runtime.product_name() {
            Some(name) => name.to_string(),
            None => {
                state.set_error("product name not available");
                return -4;
            }
        };
        write_string_to_path_buffer(state, &name, "product name exceeds supported length")
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_project_version(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        let version = match state.runtime.project_version() {
            Some(version) => version.to_string(),
            None => {
                state.set_error("project version not available");
                return -4;
            }
        };
        write_string_to_path_buffer(state, &version, "project version exceeds supported length")
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

/// Writes a value through the caller-owned output pointer an export
/// declares.
fn write_float_output(out: *mut f32, value: f32) -> bool {
    if out.is_null() {
        return false;
    }
    // SAFETY: the export contract makes the caller pass a pointer to a writable f32 it
    // owns; the value is written once and the pointer is not retained.
    unsafe { out.write(value) };
    true
}
fn write_string_to_path_buffer(state: &mut RuntimeState, value: &str, overflow_error: &str) -> i32 {
    let bytes = value.as_bytes();
    let needed = bytes.len() + 1;
    if state.path_buffer.len() < needed {
        state.path_buffer.resize(needed, 0);
    }
    state.path_buffer[..bytes.len()].copy_from_slice(bytes);
    state.path_buffer[bytes.len()] = 0;
    match i32::try_from(bytes.len()) {
        Ok(length) => {
            state.clear_error();
            length
        }
        Err(_) => {
            state.set_error(overflow_error);
            -4
        }
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_set_active_scene(handle: u64, index: u32) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.set_active_scene(index as usize) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_active_scene_index(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| match state.runtime.active_scene_index() {
        Some(index) => match i32::try_from(index) {
            Ok(value) => value,
            Err(_) => {
                state.set_error("scene index exceeds supported range");
                -4
            }
        },
        None => -1,
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_dont_destroy_on_load(handle: u64, entity: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.dont_destroy_on_load(EntityId::new(entity)) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_create(
    handle: u64,
    name_address: u64,
    name_length: u64,
) -> u64 {
    let Ok(len) = usize::try_from(name_length) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        let name = if len == 0 {
            String::from("GameObject")
        } else {
            let Ok(text) = read_path_buffer(state, name_address as usize, len) else {
                return 0;
            };
            text
        };
        match state.runtime.create_runtime_object(&name) {
            Ok(entity) => {
                state.clear_error();
                entity.as_u64()
            }
            Err(err) => {
                state.set_error(&err.to_string());
                0
            }
        }
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_set_parent(
    handle: u64,
    child: u64,
    parent: u64,
) -> i32 {
    if child == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        match state
            .runtime
            .set_runtime_object_parent(EntityId::new(child), EntityId::new(parent))
        {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_parent(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state.runtime.runtime_object_parent(EntityId::new(entity))
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_attach_script(
    handle: u64,
    entity: u64,
    guid_hi: u64,
    guid_lo: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    if with_active_state(handle, |_| ()).is_some() {
        let mut active_callbacks = None;
        let _ = with_active_state(handle, |state| {
            let scene_index = state
                .runtime
                .scenes
                .iter()
                .position(|scene| scene.graph.contains(EntityId::new(entity)));
            let is_persistent = state
                .runtime
                .persistent_entities
                .contains(&EntityId::new(entity));
            if scene_index.is_some() || is_persistent {
                active_callbacks = Some((state.runtime.callbacks, scene_index));
            } else {
                state.set_error(&RuntimeError::EntityNotFound(EntityId::new(entity)).to_string());
            }
        });
        let Some((callbacks, scene_index)) = active_callbacks else {
            return -4;
        };
        let script_handle = match callbacks {
            Some(cb) => (cb.create_script)(entity, guid_hi, guid_lo),
            None => 0,
        };
        let instance = crate::runtime::ScriptInstance {
            entity: EntityId::new(entity),
            guid: format!("{guid_hi:016x}{guid_lo:016x}"),
            guid_hi,
            guid_lo,
            script_handle,
            awake_called: false,
            on_enable_called: false,
            start_called: false,
        };
        let mut attached = false;
        let _ = with_active_state(handle, |state| {
            if let Some(index) = scene_index {
                if let Some(scene) = state.runtime.scenes.get_mut(index) {
                    scene.scripts.push(instance);
                    attached = true;
                }
            } else {
                state.runtime.persistent.push(instance);
                attached = true;
            }
            if attached {
                state.runtime.refresh_script_view();
                state.clear_error();
            }
        });
        return if attached { 0 } else { -4 };
    }
    let mut state = match take_from_registry(handle) {
        Some(s) => s,
        None => return -1,
    };
    let result = run_reentrant_operation(handle, &mut state, |runtime, hook| {
        runtime.attach_runtime_script_with_hook(EntityId::new(entity), guid_hi, guid_lo, hook)
    });
    let code = match result {
        Ok(()) => {
            state.clear_error();
            0
        }
        Err(err) => {
            state.set_error(&err.to_string());
            -4
        }
    };
    if !restore_to_registry(handle, state) {
        return -1;
    }
    code
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_get_transform(
    handle: u64,
    entity: u64,
    out_buffer: usize,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let out = out_buffer;
    if out == 0 {
        return -2;
    }
    with_runtime_state(handle, |state| {
        if out != state.path_buffer.as_ptr() as usize {
            state.set_error("the output buffer does not match the runtime buffer");
            return -2;
        }
        if state.path_buffer.len() < TRANSFORM_BLOB_SIZE {
            state.set_error("the output buffer is too small for the transform");
            return -2;
        }
        let transform = state
            .runtime
            .scenes
            .iter()
            .find_map(|scene| scene.graph.transform(EntityId::new(entity)).cloned());
        let Some(transform) = transform else {
            state.set_error("the entity is not in a scene");
            return -4;
        };
        let values = [
            f64::from(transform.translation[0]),
            f64::from(transform.translation[1]),
            f64::from(transform.translation[2]),
            f64::from(transform.rotation[0]),
            f64::from(transform.rotation[1]),
            f64::from(transform.rotation[2]),
            f64::from(transform.rotation[3]),
            f64::from(transform.scale[0]),
            f64::from(transform.scale[1]),
            f64::from(transform.scale[2]),
        ];
        for (index, value) in values.iter().enumerate() {
            let start = index * 8;
            state.path_buffer[start..start + 8].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    })
    .unwrap_or(-1)
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_object_set_transform(
    handle: u64,
    entity: u64,
    position_x: f64,
    position_y: f64,
    position_z: f64,
    rotation_x: f64,
    rotation_y: f64,
    rotation_z: f64,
    rotation_w: f64,
    scale_x: f64,
    scale_y: f64,
    scale_z: f64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        match state.runtime.set_runtime_object_transform(
            EntityId::new(entity),
            [position_x, position_y, position_z],
            [rotation_x, rotation_y, rotation_z, rotation_w],
            [scale_x, scale_y, scale_z],
        ) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_create_body(
    handle: u64,
    entity: u64,
    shape: u32,
    radius: f64,
    half_x: f64,
    half_y: f64,
    half_z: f64,
    height: f64,
    is_trigger: u32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if shape > 2 {
            state.set_error("invalid runtime body shape");
            return -2;
        }
        match state.runtime.create_runtime_body(
            EntityId::new(entity),
            shape,
            radius,
            [half_x, half_y, half_z],
            height,
            is_trigger != 0,
        ) {
            Ok(()) => {
                // The body this entity had before was destroyed; its bindings must not survive.
                abi_physics3d::remove_body_bindings(handle, entity);
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_object_create_mesh_body(
    handle: u64,
    entity: u64,
    mesh: u64,
    convex: u32,
    is_trigger: u32,
) -> i32 {
    if entity == 0 || mesh == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        match state.runtime.create_runtime_mesh_body(
            EntityId::new(entity),
            mesh,
            convex != 0,
            is_trigger != 0,
        ) {
            Ok(()) => {
                abi_physics3d::remove_body_bindings(handle, entity);
                state.clear_error();
                0
            }
            Err(err) => {
                state.set_error(&err.to_string());
                -4
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

pub const SCRIPT_CALLBACK_SLOT_CREATE: u32 = 0;
pub const SCRIPT_CALLBACK_SLOT_AWAKE: u32 = 1;
pub const SCRIPT_CALLBACK_SLOT_ON_ENABLE: u32 = 2;
pub const SCRIPT_CALLBACK_SLOT_START: u32 = 3;
pub const SCRIPT_CALLBACK_SLOT_FIXED_UPDATE: u32 = 4;
pub const SCRIPT_CALLBACK_SLOT_UPDATE: u32 = 5;
pub const SCRIPT_CALLBACK_SLOT_LATE_UPDATE: u32 = 6;
pub const SCRIPT_CALLBACK_SLOT_ON_DISABLE: u32 = 7;
pub const SCRIPT_CALLBACK_SLOT_DESTROY: u32 = 8;
pub const SCRIPT_CALLBACK_SLOT_COLLISION: u32 = 9;
pub const SCRIPT_CALLBACK_SLOT_TRIGGER: u32 = 10;

ffi_export! {
pub extern "C" fn unitas_runtime_set_script_callback(
    handle: u64,
    slot: u32,
    callback: usize,
) -> i32 {
    match with_runtime_state(handle, |state| {
        fn fn_ptr<T: Copy>(addr: usize) -> T {
            #[repr(C)]
            union FnPtr<T: Copy> {
                addr: usize,
                func: T,
            }
            // SAFETY: registered unitas-runtime unsafe zone; caller passes a non-null C-ABI function pointer matching T.
            unsafe { FnPtr { addr }.func }
        }
        if callback == 0 {
            return -2;
        }
        let callbacks = state
            .runtime
            .callbacks
            .get_or_insert_with(crate::runtime::Callbacks::default);
        match slot {
            0 => callbacks.create_script = fn_ptr(callback),
            1 => callbacks.awake = fn_ptr(callback),
            2 => callbacks.on_enable = fn_ptr(callback),
            3 => callbacks.start = fn_ptr(callback),
            4 => callbacks.fixed_update = fn_ptr(callback),
            5 => callbacks.update = fn_ptr(callback),
            6 => callbacks.late_update = fn_ptr(callback),
            7 => callbacks.on_disable = fn_ptr(callback),
            8 => callbacks.destroy = fn_ptr(callback),
            9 => callbacks.collision = fn_ptr(callback),
            10 => callbacks.trigger = fn_ptr(callback),
            _ => return -2,
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_set_script_batch_dispatch(
    runtime: u64,
    cb: extern "C" fn(u32, usize, usize, u64),
) -> i32 {
    match with_runtime_state(runtime, |state| {
        state.runtime.set_script_batch_dispatch(cb);
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_tick(handle: u64, delta_seconds: f64) -> i32 {
    let mut state = match take_from_registry(handle) {
        Some(s) => s,
        None => return -1,
    };
    let result: Result<(), RuntimeError> =
        run_reentrant_operation(handle, &mut state, |runtime, hook| {
            runtime.tick_with_hook(delta_seconds, hook)?;
            // Bodies destroyed between ticks leave their bindings behind; drop them.
            abi_physics3d::prune_missing_body_bindings(handle, runtime);
            Ok(())
        });
    let code = match result {
        Ok(()) => {
            state.clear_error();
            0
        }
        Err(err) => {
            state.set_error(&err.to_string());
            -5
        }
    };
    if !restore_to_registry(handle, state) {
        return -1;
    }
    code
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_destroy(handle: u64) -> i32 {
    let mut state = match take_from_registry(handle) {
        Some(s) => s,
        None => return -1,
    };
    match run_reentrant_operation(handle, &mut state, |runtime, hook| {
        runtime.shutdown_with_hook(hook)
    }) {
        Ok(()) => {
            // The runtime's bodies are destroyed with it; their bindings must not survive.
            abi_physics3d::remove_handle_bindings(handle);
            0
        }
        Err(_) => -6,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_error_message(handle: u64) -> usize {
    if let Some(result) = with_active_state(handle, |state| {
        state
            .last_error
            .as_ref()
            .map_or(0, |bytes| bytes.as_ptr() as usize)
    }) {
        return result;
    }
    match with_registry(Some(handle), |map| {
        let state = map.get(&handle)?;
        Some(match state.last_error.as_ref() {
            Some(bytes) => bytes.as_ptr() as usize,
            None => 0,
        })
    }) {
        Ok(Some(result)) => result,
        Ok(None) => {
            if handle != 0 && INVALID_HANDLE_ERROR_TARGET.load(Ordering::Relaxed) == handle {
                return INVALID_HANDLE_MESSAGE.as_ptr() as usize;
            }
            0
        }
        Err(_) => return 0,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_fixed_timestep(handle: u64) -> f64 {
    match with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.fixed_timestep()
    }) {
        Ok(val) => val,
        Err(_) => {
            INVALID_HANDLE_ERROR_TARGET.store(handle, Ordering::Relaxed);
            0.0
        }
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_set_time_scale(handle: u64, time_scale: f64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.set_time_scale(time_scale);
        state.clear_error();
    }) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_set_fixed_timestep(handle: u64, seconds: f64) -> i32 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 1;
    }
    match with_runtime_state(handle, |state| {
        state.runtime.set_fixed_timestep(seconds);
        state.clear_error();
    }) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_time_scale(handle: u64) -> f64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.time_scale()
    })
    .unwrap_or(0.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_set_maximum_delta_time(handle: u64, seconds: f64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.set_maximum_delta_time(seconds);
        state.clear_error();
    }) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_maximum_delta_time(handle: u64) -> f64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.maximum_delta_time()
    })
    .unwrap_or(0.0)
}
}

fn to_f32(vector: [f64; 3]) -> [f32; 3] {
    [vector[0] as f32, vector[1] as f32, vector[2] as f32]
}

fn write_output<T>(out: *mut T, value: T) -> bool {
    if out.is_null() {
        return false;
    }
    // SAFETY: the caller owns the memory the pointer names and passes a pointer to a
    // writable value of the same repr(C) type the export declares.
    unsafe { out.write(value) };
    true
}

fn with_collision_payload<T>(
    first: u64,
    second: u64,
    action: &impl Fn(&CollisionPayload) -> T,
) -> Option<T> {
    if let Some(value) =
        with_active_runtime(|runtime| runtime.collision_payload(first, second).map(action))
    {
        return Some(value);
    }
    with_registered_runtime(|runtime| runtime.collision_payload(first, second).map(action))
}

fn with_active_runtime<T>(action: impl Fn(&mut Runtime) -> Option<T>) -> Option<T> {
    ACTIVE_STATES.with(|cell| {
        let mut stack = cell.borrow_mut();
        for (_, state) in stack.iter_mut().rev() {
            // SAFETY: registered unitas-runtime unsafe zone; the entry points
            // at the caller-frame RuntimeState owned by run_reentrant_operation,
            // which outlives this access and is not moved while the entry is
            // active; only the callback path derives this &mut, and the
            // operation's own borrow of the same state is not used while a
            // callback runs, so at most one live alias exists at any moment.
            let state = unsafe { &mut **state };
            if let Some(value) = action(&mut state.runtime) {
                return Some(value);
            }
        }
        None
    })
}

fn with_registered_runtime<T>(action: impl Fn(&mut Runtime) -> Option<T>) -> Option<T> {
    with_registry(None, |map| {
        for state in map.values_mut() {
            if let Some(value) = action(&mut state.runtime) {
                return Some(value);
            }
        }
        None
    })
    .ok()
    .flatten()
}

fn read_vec3_from_path_buffer(state: &RuntimeState, in_buffer: usize) -> Option<[f64; 3]> {
    if in_buffer == 0
        || in_buffer != state.path_buffer.as_ptr() as usize
        || state.path_buffer.len() < 24
    {
        return None;
    }
    let x_bytes: [u8; 8] = state.path_buffer[0..8].try_into().ok()?;
    let y_bytes: [u8; 8] = state.path_buffer[8..16].try_into().ok()?;
    let z_bytes: [u8; 8] = state.path_buffer[16..24].try_into().ok()?;
    Some([
        f64::from_le_bytes(x_bytes),
        f64::from_le_bytes(y_bytes),
        f64::from_le_bytes(z_bytes),
    ])
}

fn read_vec4_from_path_buffer(state: &RuntimeState, in_buffer: usize) -> Option<[f64; 4]> {
    if in_buffer == 0
        || in_buffer != state.path_buffer.as_ptr() as usize
        || state.path_buffer.len() < 32
    {
        return None;
    }
    let x_bytes: [u8; 8] = state.path_buffer[0..8].try_into().ok()?;
    let y_bytes: [u8; 8] = state.path_buffer[8..16].try_into().ok()?;
    let z_bytes: [u8; 8] = state.path_buffer[16..24].try_into().ok()?;
    let w_bytes: [u8; 8] = state.path_buffer[24..32].try_into().ok()?;
    Some([
        f64::from_le_bytes(x_bytes),
        f64::from_le_bytes(y_bytes),
        f64::from_le_bytes(z_bytes),
        f64::from_le_bytes(w_bytes),
    ])
}

fn read_force_from_path_buffer(
    state: &RuntimeState,
    in_buffer: usize,
) -> Option<([f64; 3], ForceMode)> {
    if in_buffer == 0
        || in_buffer != state.path_buffer.as_ptr() as usize
        || state.path_buffer.len() < 32
    {
        return None;
    }
    let x_bytes: [u8; 8] = state.path_buffer[0..8].try_into().ok()?;
    let y_bytes: [u8; 8] = state.path_buffer[8..16].try_into().ok()?;
    let z_bytes: [u8; 8] = state.path_buffer[16..24].try_into().ok()?;
    let mode_bytes: [u8; 8] = state.path_buffer[24..32].try_into().ok()?;
    let mode = match f64::from_le_bytes(mode_bytes) {
        0.0 => ForceMode::Force,
        1.0 => ForceMode::Impulse,
        2.0 => ForceMode::Acceleration,
        3.0 => ForceMode::VelocityChange,
        _ => return None,
    };
    Some((
        [
            f64::from_le_bytes(x_bytes),
            f64::from_le_bytes(y_bytes),
            f64::from_le_bytes(z_bytes),
        ],
        mode,
    ))
}

pub fn test_write_path_buffer(handle: u64, data: &[u8]) -> Result<(), RuntimeError> {
    match with_runtime_state_err(handle, |state| {
        if data.len() > state.path_buffer.len() {
            return Err(RuntimeError::InvalidAddress);
        }
        state.path_buffer[..data.len()].copy_from_slice(data);
        Ok(())
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

pub fn test_cooked_scene_bytes(handle: u64, path: &Path) -> Result<Vec<u8>, RuntimeError> {
    let _ = handle;
    let cooked = unitas_asset::cooked_scene::cook_scene_file(path, None)
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
    cooked
        .encode()
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))
}

pub fn test_is_persistent_entity(handle: u64, entity: u64) -> Result<bool, RuntimeError> {
    match with_runtime_state_err(handle, |state| {
        Ok(state.runtime.is_persistent(EntityId::new(entity)))
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

pub fn test_read_animator_goal_position(
    handle: u64,
    entity: u64,
    goal: u32,
) -> Result<Option<[f32; 3]>, RuntimeError> {
    let Some(goal) = crate::animation::AvatarIkGoal::from_u32(goal) else {
        return Err(RuntimeError::InvalidAddress);
    };
    match with_runtime_state_err(handle, |state| {
        Ok(state
            .runtime
            .animation()
            .ik_position(EntityId::new(entity), goal))
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

pub fn test_read_path_buffer(handle: u64, data: &mut [u8]) -> Result<(), RuntimeError> {
    match with_runtime_state_err(handle, |state| {
        if data.len() > state.path_buffer.len() {
            return Err(RuntimeError::InvalidAddress);
        }
        data.copy_from_slice(&state.path_buffer[..data.len()]);
        Ok(())
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

fn read_runtime_bytes(state: &RuntimeState, address: usize, length: usize) -> Option<Vec<u8>> {
    if address == 0 {
        return None;
    }
    let start = address;
    let base = state.path_buffer.as_ptr() as usize;
    let offset = start.checked_sub(base)?;
    let end = offset.checked_add(length)?;
    if end > state.path_buffer.len() {
        return None;
    }
    Some(state.path_buffer[offset..end].to_vec())
}

pub fn test_read_error_message(handle: u64) -> Result<String, RuntimeError> {
    match with_runtime_state_err(handle, |state| {
        Ok(state.last_error.as_ref().map_or_else(String::new, |bytes| {
            let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
            String::from_utf8_lossy(trimmed).to_string()
        }))
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

pub fn test_read_render_buffer(handle: u64, data: &mut [u8]) -> Result<(), RuntimeError> {
    match with_runtime_state_err(handle, |state| {
        let length = data.len().min(state.render_buffer.len());
        data[..length].copy_from_slice(&state.render_buffer[..length]);
        Ok(())
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

pub fn test_read_query_buffer(handle: u64, data: &mut [u8]) -> Result<(), RuntimeError> {
    if !data.len().is_multiple_of(QUERY_RECORD_SIZE) {
        return Err(RuntimeError::InvalidAddress);
    }
    match with_runtime_state_err(handle, |state| {
        let length = data.len().min(state.query_buffer.len());
        data[..length].copy_from_slice(&state.query_buffer[..length]);
        Ok(())
    }) {
        Ok(res) => res,
        Err(err) => Err(err),
    }
}

fn run_reentrant_operation<T, F>(handle: u64, state: &mut RuntimeState, op: F) -> T
where
    F: FnOnce(&mut Runtime, &mut dyn FnMut(&mut Runtime, &mut dyn FnMut())) -> T,
{
    // SAFETY: registered unitas-runtime unsafe zone; the entry points at the
    // caller-owned `state`, which outlives `op` and is never moved while the
    // entry is active. The raw pointer aliases the &mut RuntimeState borrow
    // held by this call, so the invariants that keep the alias exclusive are:
    // (1) the state is owned by the exported operation's stack frame for the
    // whole operation and no other thread touches it (per-thread stack); (2)
    // managed callbacks reach the state only through the entry stack, after
    // the most recent use of this call's own borrow has returned, so at most
    // one live &mut alias exists at any instant; (3) the entry is popped
    // before this call's borrow is used again, on every path including
    // unwinding, by the guard below.
    let entry = ActiveStateEntry::push(handle, state);
    let mut hook = |_runtime: &mut Runtime, callback: &mut dyn FnMut()| {
        callback();
    };
    let result = op(&mut state.runtime, &mut hook);
    drop(entry);
    result
}

fn with_active_state<T>(handle: u64, action: impl FnOnce(&mut RuntimeState) -> T) -> Option<T> {
    ACTIVE_STATES.with(|cell| {
        let mut stack = cell.borrow_mut();
        for (active_handle, state) in stack.iter_mut().rev() {
            if *active_handle == handle {
                // SAFETY: registered unitas-runtime unsafe zone; see the
                // aliasing invariants on run_reentrant_operation; the entry
                // points at the caller-frame state, which outlives this
                // access, and this &mut is the only live alias while it is
                // held.
                let state_ref = unsafe { &mut **state };
                return Some(action(state_ref));
            }
        }
        None
    })
}

fn take_from_registry(handle: u64) -> Option<RuntimeState> {
    with_registry(Some(handle), |map| map.remove(&handle))
        .ok()
        .flatten()
}

fn read_path_argument(handle: u64, address: usize, length: usize) -> Result<String, i32> {
    match with_runtime_state(handle, |state| read_path_buffer(state, address, length)) {
        Ok(result) => result,
        Err(code) => Err(code),
    }
}

fn read_scene_bytes(handle: u64, address: usize, length: usize) -> Result<Vec<u8>, i32> {
    match with_runtime_state(handle, |state| {
        if address == 0 || address != state.path_buffer.as_ptr() as usize {
            state.set_error("buffer address mismatch");
            return Err(-2);
        }
        if length > state.path_buffer.len() {
            state.set_error("buffer length exceeds capacity");
            return Err(-2);
        }
        Ok(state.path_buffer[..length].to_vec())
    }) {
        Ok(result) => result,
        Err(code) => Err(code),
    }
}

fn load_scene_path_with_hook(
    runtime: &mut Runtime,
    path: &Path,
    mode: LoadSceneMode,
    hook: &mut dyn FnMut(&mut Runtime, &mut dyn FnMut()),
) -> Result<(), RuntimeError> {
    let bytes = std::fs::read(path).map_err(RuntimeError::Io)?;
    if bytes.starts_with(&unitas_asset::cooked_scene::COOKED_SCENE_MAGIC) {
        return runtime
            .load_cooked_scene_bytes_with_hook(&bytes, mode, |rt, f| hook(rt, f))
            .map(|_| ());
    }
    let cooked = unitas_asset::cooked_scene::cook_scene_file(path, None)
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
    let cooked_bytes = cooked
        .encode()
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
    runtime
        .load_cooked_scene_bytes_with_hook(&cooked_bytes, mode, |rt, f| hook(rt, f))
        .map(|_| ())
}

fn run_scene_operation(
    handle: u64,
    op: impl FnOnce(
        &mut Runtime,
        &mut dyn FnMut(&mut Runtime, &mut dyn FnMut()),
    ) -> Result<(), RuntimeError>,
) -> i32 {
    if with_active_state(handle, |_| ()).is_some() {
        let _ = with_active_state(handle, |state| {
            state.set_error("scene operations cannot run inside a runtime callback");
        });
        return -5;
    }
    let mut state = match take_from_registry(handle) {
        Some(state) => state,
        None => return -1,
    };
    let result = run_reentrant_operation(handle, &mut state, |runtime, hook| op(runtime, hook));
    let code = match result {
        Ok(()) => {
            state.clear_error();
            0
        }
        Err(err) => {
            state.set_error(&err.to_string());
            -4
        }
    };
    if !restore_to_registry(handle, state) {
        return -1;
    }
    code
}

fn restore_to_registry(handle: u64, state: RuntimeState) -> bool {
    let mut state = Some(state);
    matches!(
        with_registry(Some(handle), |map| {
            let state = state.take()?;
            map.insert(handle, state);
            Some(())
        }),
        Ok(Some(()))
    )
}

fn scene_name_from_input(text: &str) -> String {
    let path_like = text.contains('/') || text.contains('\\') || text.ends_with(".unity");
    if !path_like {
        return text.to_string();
    }
    Path::new(text)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(text)
        .to_string()
}

fn read_path_buffer(
    state: &mut RuntimeState,
    address: usize,
    length: usize,
) -> Result<String, i32> {
    if address == 0 || address != state.path_buffer.as_ptr() as usize {
        state.set_error("buffer address mismatch");
        return Err(-2);
    }
    if length > state.path_buffer.len() {
        state.set_error("buffer length exceeds capacity");
        return Err(-2);
    }
    match std::str::from_utf8(&state.path_buffer[..length]) {
        Ok(text) => Ok(text.trim_end_matches('\0').to_string()),
        Err(err) => {
            let msg = err.to_string();
            state.set_error(&msg);
            Err(-3)
        }
    }
}

/// The mutable-state accessor the skinned-mesh bindings use; `with_runtime_state`
/// already hands out `&mut RuntimeState`, so this is the same accessor under the
/// name the mutating ABI modules call it by.
pub(crate) fn with_runtime_state_mut<T>(
    handle: u64,
    action: impl FnOnce(&mut RuntimeState) -> T,
) -> Result<T, i32> {
    with_runtime_state(handle, action)
}

pub(crate) fn with_runtime_state<T>(
    handle: u64,
    action: impl FnOnce(&mut RuntimeState) -> T,
) -> Result<T, i32> {
    let mut action_opt = Some(action);
    if let Some(result) = ACTIVE_STATES.with(|cell| {
        let mut stack = cell.borrow_mut();
        for (active_handle, state) in stack.iter_mut().rev() {
            if *active_handle == handle
                && let Some(f) = action_opt.take()
            {
                // SAFETY: registered unitas-runtime unsafe zone; see the
                // aliasing invariants on run_reentrant_operation; the entry
                // points at the caller-frame state, which outlives this
                // access, and this &mut is the only live alias while it is
                // held.
                let state_ref = unsafe { &mut **state };
                crate::video::set_current_video_owner(state_ref.runtime.video_owner());
                return Some(f(state_ref));
            }
        }
        None
    }) {
        return Ok(result);
    }
    match with_registry(Some(handle), |map| {
        let state = map.get_mut(&handle)?;
        let f = action_opt.take()?;
        crate::video::set_current_video_owner(state.runtime.video_owner());
        Some(f(state))
    }) {
        Ok(Some(result)) => Ok(result),
        _ => Err(-1),
    }
}

fn with_runtime_state_err<T>(
    handle: u64,
    action: impl FnOnce(&mut RuntimeState) -> Result<T, RuntimeError>,
) -> Result<Result<T, RuntimeError>, RuntimeError> {
    let mut action_opt = Some(action);
    if let Some(result) = ACTIVE_STATES.with(|cell| {
        let mut stack = cell.borrow_mut();
        for (active_handle, state) in stack.iter_mut().rev() {
            if *active_handle == handle
                && let Some(f) = action_opt.take()
            {
                // SAFETY: registered unitas-runtime unsafe zone; see the
                // aliasing invariants on run_reentrant_operation; the entry
                // points at the caller-frame state, which outlives this
                // access, and this &mut is the only live alias while it is
                // held.
                let state_ref = unsafe { &mut **state };
                return Some(f(state_ref));
            }
        }
        None
    }) {
        return Ok(result);
    }
    match with_registry(Some(handle), |map| {
        let state = map.get_mut(&handle)?;
        let f = action_opt.take()?;
        Some(f(state))
    }) {
        Ok(Some(result)) => Ok(result),
        Ok(None) => Err(RuntimeError::NotFound),
        Err(_) => Err(RuntimeError::Poisoned),
    }
}

fn store_query_records(state: &mut RuntimeState, records: Vec<QueryRecord>) -> i32 {
    let count = records.len();
    state.query_records = records;
    write_query_records(state);
    let Ok(count_value) = i32::try_from(count) else {
        return -1;
    };
    count_value
}

fn write_query_records(state: &mut RuntimeState) {
    state.query_buffer.fill(0);
    let capacity = state.query_buffer.len() / QUERY_RECORD_SIZE;
    let count = state.query_records.len().min(capacity);
    for (index, record) in state.query_records.iter().take(count).enumerate() {
        let offset = index * QUERY_RECORD_SIZE;
        let fields = [
            record.entity.to_le_bytes(),
            record.distance.to_le_bytes(),
            record.point[0].to_le_bytes(),
            record.point[1].to_le_bytes(),
            record.point[2].to_le_bytes(),
            record.normal[0].to_le_bytes(),
            record.normal[1].to_le_bytes(),
            record.normal[2].to_le_bytes(),
        ];
        for (slot, field) in fields.iter().enumerate() {
            let start = offset + slot * 8;
            state.query_buffer[start..start + 8].copy_from_slice(field);
        }
    }
}

fn buffer_offset(base: usize, length: usize, address: usize, size: usize) -> Option<usize> {
    let end = base.checked_add(length)?;
    let target_end = address.checked_add(size)?;
    if address < base || target_end > end {
        return None;
    }
    Some(address - base)
}

fn path_buffer_offset(state: &RuntimeState, address: usize, size: usize) -> Option<usize> {
    buffer_offset(
        state.path_buffer.as_ptr() as usize,
        state.path_buffer.len(),
        address,
        size,
    )
}

fn read_f32_le(bytes: &[u8], offset: usize) -> f32 {
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&bytes[offset..offset + 4]);
    f32::from_le_bytes(raw)
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&bytes[offset..offset + 4]);
    u32::from_le_bytes(raw)
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::input::{STATE_DOWN, STATE_PRESSED};

    const CONCURRENT_CALLS: usize = 1_000_000;
    const WATCHDOG: Duration = Duration::from_secs(120);
    const FIRST_KEY: u32 = 32;
    const SECOND_KEY: u32 = 33;

    fn count_wrong_key_states(handle: u64, key: u32, expected: u32) -> usize {
        let mut wrong = 0;
        for _ in 0..CONCURRENT_CALLS {
            if unitas_runtime_input_key_state(handle, key) != expected {
                wrong += 1;
            }
        }
        wrong
    }

    #[test]
    fn concurrent_runtime_handles_serve_input_state_calls_from_separate_threads()
    -> Result<(), Box<dyn Error>> {
        let first = unitas_runtime_new();
        let second = unitas_runtime_new();
        assert_ne!(first, 0);
        assert_ne!(second, 0);
        assert_ne!(first, second);

        assert_eq!(unitas_runtime_tick(first, 0.0), 0);
        assert_eq!(unitas_runtime_tick(second, 0.0), 0);
        assert_eq!(unitas_runtime_input_key_event(first, FIRST_KEY, 1), 0);
        assert_eq!(unitas_runtime_input_key_event(second, SECOND_KEY, 1), 0);
        assert_eq!(unitas_runtime_tick(first, 0.1), 0);
        assert_eq!(unitas_runtime_tick(second, 0.1), 0);

        let expected = STATE_DOWN | STATE_PRESSED;
        assert_eq!(unitas_runtime_input_key_state(first, FIRST_KEY), expected);
        assert_eq!(unitas_runtime_input_key_state(second, SECOND_KEY), expected);
        assert_eq!(unitas_runtime_input_key_state(first, SECOND_KEY), 0);
        assert_eq!(unitas_runtime_input_key_state(second, FIRST_KEY), 0);

        let (sender, receiver) = mpsc::channel();
        let second_sender = sender.clone();
        let first_worker = thread::spawn(move || {
            let _ = sender.send(count_wrong_key_states(first, FIRST_KEY, expected));
        });
        let second_worker = thread::spawn(move || {
            let _ = second_sender.send(count_wrong_key_states(second, SECOND_KEY, expected));
        });

        let first_wrong = receiver.recv_timeout(WATCHDOG);
        let second_wrong = receiver.recv_timeout(WATCHDOG);
        let (Ok(first_wrong), Ok(second_wrong)) = (first_wrong, second_wrong) else {
            return Err("a worker thread did not finish within the watchdog".into());
        };
        let _ = first_worker.join();
        let _ = second_worker.join();
        assert_eq!(
            first_wrong, 0,
            "the first handle reported a wrong key state"
        );
        assert_eq!(
            second_wrong, 0,
            "the second handle reported a wrong key state"
        );

        assert_eq!(unitas_runtime_destroy(first), 0);
        assert_eq!(unitas_runtime_destroy(second), 0);
        Ok(())
    }
}
