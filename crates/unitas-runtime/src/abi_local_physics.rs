//! Local physics scenes: a scene loaded with a local physics mode owns a
//! world of its own and simulates apart from the default physics scene.

use crate::error::RuntimeError;
use crate::physics::LocalPhysicsMode;
use crate::runtime::Runtime;

use super::{
    restore_to_registry, run_reentrant_operation, take_from_registry, with_active_state,
    with_runtime_state,
};

/// The local physics mode a host asks for.
fn decode_local_mode(mode: u32) -> Option<LocalPhysicsMode> {
    match mode {
        0 => Some(LocalPhysicsMode::None),
        1 => Some(LocalPhysicsMode::Physics2D),
        2 => Some(LocalPhysicsMode::Physics3D),
        3 => Some(LocalPhysicsMode::Physics2D3D),
        _ => None,
    }
}

ffi_export! {
// Creates a local physics scene and binds it to the next scene load. The
// returned handle is the one the host simulates the scene with.
pub extern "C" fn unitas_runtime_local_physics_begin_scene(handle: u64, mode: u32) -> i32 {
    let Some(local_mode) = decode_local_mode(mode) else {
        return with_runtime_state(handle, |state| {
            state.set_error("unknown local physics mode");
            -2
        })
        .unwrap_or_else(|code| code);
    };
    if local_mode != LocalPhysicsMode::None && local_mode != LocalPhysicsMode::Physics3D {
        return with_runtime_state(handle, |state| {
            state.set_error("a local 2D physics scene is not supported yet");
            -2
        })
        .unwrap_or_else(|code| code);
    }
    with_runtime_state(handle, |state| {
        let id = state.runtime.create_local_physics_scene(local_mode);
        if !state.runtime.set_pending_local_physics_scene(id) {
            state.set_error("failed to bind the local physics scene");
            return -4;
        }
        state.clear_error();
        id as i32
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
// Drops a local physics scene, for a scene load that failed before the
// local world was filled.
pub extern "C" fn unitas_runtime_local_physics_discard_scene(handle: u64, scene_id: u32) -> i32 {
    with_runtime_state(handle, |state| {
        state.runtime.remove_local_physics_scene(scene_id);
        state.clear_error();
        0
    })
    .unwrap_or_else(|code| code)
}
}

ffi_export! {
// Advances a local physics scene by one step, on the world it owns.
pub extern "C" fn unitas_runtime_local_physics_simulate(
    handle: u64,
    scene_id: u32,
    step_seconds: f64,
) -> i32 {
    if !step_seconds.is_finite() || step_seconds <= 0.0 {
        return with_runtime_state(handle, |state| {
            state.set_error("simulation step must be positive and finite");
            -2
        })
        .unwrap_or_else(|code| code);
    }
    run_local_simulation_operation(handle, |runtime, hook| {
        runtime.simulate_local_physics_scene(scene_id, step_seconds, hook)
    })
}
}

/// Runs a simulation step with the runtime taken out of the registry, so the
/// collision callbacks the step delivers can re-enter the runtime.
fn run_local_simulation_operation(
    handle: u64,
    op: impl FnOnce(
        &mut Runtime,
        &mut dyn FnMut(&mut Runtime, &mut dyn FnMut()),
    ) -> Result<(), RuntimeError>,
) -> i32 {
    if with_active_state(handle, |_| ()).is_some() {
        let mut nested_hook = |_runtime: &mut Runtime, callback: &mut dyn FnMut()| {
            callback();
        };
        return with_active_state(handle, |state| {
            match op(&mut state.runtime, &mut nested_hook) {
                Ok(()) => {
                    state.clear_error();
                    0
                }
                Err(err) => {
                    state.set_error(&err.to_string());
                    -4
                }
            }
        })
        .unwrap_or(-1);
    }
    let Some(mut state) = take_from_registry(handle) else {
        return -1;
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
