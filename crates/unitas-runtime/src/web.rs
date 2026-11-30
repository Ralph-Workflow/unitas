use std::cell::RefCell;

use crate::error::RuntimeError;
use crate::runtime::{LoadSceneMode, Runtime};

pub const WEB_BOOT_OK: i32 = 0;
pub const WEB_BOOT_FAILED: i32 = -1;
pub const WEB_STATE_UNAVAILABLE: i32 = -2;
pub const WEB_NOT_BOOTED: i32 = -3;
pub const WEB_TICK_FAILED: i32 = -4;
pub const WEB_SCENE_LOAD_FAILED: i32 = -5;
pub const WEB_INPUT_EVENT_FAILED: i32 = -6;

pub const WEB_INPUT_EVENT_KEY: i32 = 0;
pub const WEB_INPUT_EVENT_POINTER_BUTTON: i32 = 1;
pub const WEB_INPUT_EVENT_POINTER_MOVE: i32 = 2;

pub struct WebRuntime {
    runtime: Runtime,
    frame_count: u64,
    input_event_count: u64,
    scene_buffer: Vec<u8>,
}

impl WebRuntime {
    pub fn new() -> Result<Self, RuntimeError> {
        Ok(Self {
            runtime: Runtime::new()?,
            frame_count: 0,
            input_event_count: 0,
            scene_buffer: Vec::new(),
        })
    }

    pub fn tick(&mut self, delta_seconds: f64) -> Result<(), RuntimeError> {
        self.runtime.tick(delta_seconds)?;
        self.frame_count += 1;
        Ok(())
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    pub fn scene_buffer_address(&mut self, len: usize) -> i32 {
        self.scene_buffer.clear();
        self.scene_buffer.resize(len, 0);
        self.scene_buffer.as_ptr() as usize as i32
    }

    pub fn scene_buffer_matches(&self, address: usize, len: usize) -> bool {
        self.scene_buffer.len() == len && self.scene_buffer.as_ptr() as usize == address
    }

    pub fn load_scene(&mut self) -> Result<usize, RuntimeError> {
        let WebRuntime {
            runtime,
            scene_buffer,
            ..
        } = self;
        // The staged buffer holds a cooked artifact: the decoder rejects
        // anything that is not one, so a Unity scene never reaches the
        // world.
        runtime.load_cooked_scene_bytes_with_hook(
            scene_buffer.as_slice(),
            LoadSceneMode::Single,
            |_, f| f(),
        )
    }

    pub fn scene_object_count(&self) -> i32 {
        self.runtime
            .scene_graph()
            .map_or(0, |graph| graph.len() as i32)
    }

    pub fn scene_ready(&self) -> bool {
        self.runtime.scene_count() > 0
    }

    pub fn input_event(&mut self, kind: i32, code: i32, value: f32) -> i32 {
        match kind {
            WEB_INPUT_EVENT_KEY => {
                let Ok(key) = u32::try_from(code) else {
                    return WEB_INPUT_EVENT_FAILED;
                };
                self.runtime.input_key_event(key, value != 0.0);
            }
            WEB_INPUT_EVENT_POINTER_BUTTON => {
                let Ok(button) = u32::try_from(code) else {
                    return WEB_INPUT_EVENT_FAILED;
                };
                self.runtime.input_mouse_button_event(button, value != 0.0);
            }
            WEB_INPUT_EVENT_POINTER_MOVE => {
                self.runtime
                    .input_pointer_move(f64::from(code), f64::from(value));
            }
            _ => return WEB_INPUT_EVENT_FAILED,
        }
        self.input_event_count += 1;
        WEB_BOOT_OK
    }

    pub fn input_state(&self) -> f32 {
        self.input_event_count as f32
    }
}

thread_local! {
    static SLOT: RefCell<Option<WebRuntime>> = const { RefCell::new(None) };
}

pub fn boot() -> i32 {
    SLOT.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return WEB_STATE_UNAVAILABLE;
        };
        if slot.is_some() {
            return WEB_BOOT_OK;
        }
        match WebRuntime::new() {
            Ok(runtime) => {
                *slot = Some(runtime);
                WEB_BOOT_OK
            }
            Err(_) => WEB_BOOT_FAILED,
        }
    })
}

pub fn tick(delta_seconds: f64) -> i32 {
    SLOT.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return WEB_STATE_UNAVAILABLE;
        };
        let Some(runtime) = slot.as_mut() else {
            return WEB_NOT_BOOTED;
        };
        match runtime.tick(delta_seconds) {
            Ok(()) => WEB_BOOT_OK,
            Err(_) => WEB_TICK_FAILED,
        }
    })
}

pub fn frame_count() -> f64 {
    SLOT.with(|cell| {
        let Ok(slot) = cell.try_borrow() else {
            return 0.0;
        };
        slot.as_ref()
            .map_or(0.0, |runtime| runtime.frame_count() as f64)
    })
}

pub fn scene_buffer_address(len: usize) -> i32 {
    SLOT.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return WEB_STATE_UNAVAILABLE;
        };
        let Some(runtime) = slot.as_mut() else {
            return WEB_NOT_BOOTED;
        };
        runtime.scene_buffer_address(len)
    })
}

pub fn load_scene(ptr: *const u8, len: usize) -> i32 {
    SLOT.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return WEB_STATE_UNAVAILABLE;
        };
        let Some(runtime) = slot.as_mut() else {
            return WEB_NOT_BOOTED;
        };
        if !runtime.scene_buffer_matches(ptr as usize, len) {
            return WEB_SCENE_LOAD_FAILED;
        }
        match runtime.load_scene() {
            Ok(_) => WEB_BOOT_OK,
            Err(_) => WEB_SCENE_LOAD_FAILED,
        }
    })
}

pub fn scene_object_count() -> i32 {
    SLOT.with(|cell| {
        let Ok(slot) = cell.try_borrow() else {
            return 0;
        };
        slot.as_ref().map_or(0, WebRuntime::scene_object_count)
    })
}

pub fn scene_ready() -> i32 {
    SLOT.with(|cell| {
        let Ok(slot) = cell.try_borrow() else {
            return 0;
        };
        i32::from(slot.as_ref().is_some_and(WebRuntime::scene_ready))
    })
}

pub fn input_event(kind: i32, code: i32, value: f32) -> i32 {
    SLOT.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return WEB_STATE_UNAVAILABLE;
        };
        let Some(runtime) = slot.as_mut() else {
            return WEB_NOT_BOOTED;
        };
        runtime.input_event(kind, code, value)
    })
}

pub fn input_state() -> f32 {
    SLOT.with(|cell| {
        let Ok(slot) = cell.try_borrow() else {
            return 0.0;
        };
        slot.as_ref().map_or(0.0, WebRuntime::input_state)
    })
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_boot() -> i32 {
    boot()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_tick(delta_seconds: f64) -> i32 {
    tick(delta_seconds)
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_frame_count() -> f64 {
    frame_count()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_scene_buffer(len: usize) -> i32 {
    scene_buffer_address(len)
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_load_scene(ptr: *const u8, len: usize) -> i32 {
    load_scene(ptr, len)
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_scene_object_count() -> i32 {
    scene_object_count()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_scene_ready() -> i32 {
    scene_ready()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_input_event(kind: i32, code: i32, value: f32) -> i32 {
    input_event(kind, code, value)
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_input_state() -> f32 {
    input_state()
}
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE_YAML: &str = concat!(
        "%YAML 1.1\n",
        "%TAG !u! tag:unity3d.com,2011:\n",
        "--- !u!1 &779000001\n",
        "GameObject:\n",
        "  m_ObjectHideFlags: 0\n",
        "  m_CorrespondingSourceObject: {fileID: 0}\n",
        "  m_PrefabInstance: {fileID: 0}\n",
        "  m_PrefabAsset: {fileID: 0}\n",
        "  serializedVersion: 6\n",
        "  m_Component:\n",
        "  - component: {fileID: 779000002}\n",
        "  m_Layer: 0\n",
        "  m_Name: WebObject\n",
        "  m_TagString: Untagged\n",
        "  m_Icon: {fileID: 0}\n",
        "  m_NavMeshLayer: 0\n",
        "  m_StaticEditorFlags: 0\n",
        "  m_IsActive: 1\n",
        "--- !u!4 &779000002\n",
        "Transform:\n",
        "  m_ObjectHideFlags: 0\n",
        "  m_CorrespondingSourceObject: {fileID: 0}\n",
        "  m_PrefabInstance: {fileID: 0}\n",
        "  m_PrefabAsset: {fileID: 0}\n",
        "  m_GameObject: {fileID: 779000001}\n",
        "  serializedVersion: 2\n",
        "  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n",
        "  m_LocalPosition: {x: 0, y: 0, z: 0}\n",
        "  m_LocalScale: {x: 1, y: 1, z: 1}\n",
        "  m_Children: []\n",
        "  m_Father: {fileID: 0}\n",
    );

    fn reset() {
        SLOT.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                *slot = None;
            }
        });
    }

    fn stage_scene(bytes: &[u8]) -> i32 {
        let pointer = SLOT.with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                return None;
            };
            let runtime = slot.as_mut()?;
            runtime.scene_buffer.clear();
            runtime.scene_buffer.extend_from_slice(bytes);
            Some(runtime.scene_buffer.as_ptr() as usize)
        });
        match pointer {
            Some(pointer) => load_scene(std::ptr::without_provenance(pointer), bytes.len()),
            None => WEB_STATE_UNAVAILABLE,
        }
    }

    #[test]
    fn boot_is_idempotent_and_keeps_the_running_session() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(tick(0.016), WEB_BOOT_OK);
        assert_eq!(frame_count(), 1.0);
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(frame_count(), 1.0);
    }

    #[test]
    fn tick_before_boot_fails() {
        reset();
        assert_eq!(tick(0.016), WEB_NOT_BOOTED);
        assert_eq!(frame_count(), 0.0);
    }

    #[test]
    fn every_completed_tick_increments_the_frame_count() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(frame_count(), 0.0);
        assert_eq!(tick(0.016), WEB_BOOT_OK);
        assert_eq!(tick(0.016), WEB_BOOT_OK);
        assert_eq!(frame_count(), 2.0);
    }

    #[test]
    fn a_fresh_runtime_starts_without_frames() {
        let runtime = match WebRuntime::new() {
            Ok(runtime) => runtime,
            Err(_) => return,
        };
        assert_eq!(runtime.frame_count(), 0);
    }

    #[test]
    fn a_fresh_web_runtime_reports_no_scene() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(scene_ready(), 0);
        assert_eq!(scene_object_count(), 0);
    }

    #[test]
    fn scene_bytes_load_into_the_runtime_and_simulate() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(stage_scene(SCENE_YAML.as_bytes()), WEB_BOOT_OK);
        assert_eq!(scene_ready(), 1);
        assert!(scene_object_count() > 0);
        assert_eq!(tick(0.016), WEB_BOOT_OK);
        assert_eq!(frame_count(), 1.0);
    }

    #[test]
    fn malformed_scene_bytes_fail_to_load() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(stage_scene(b"not a unity scene"), WEB_SCENE_LOAD_FAILED);
        assert_eq!(scene_ready(), 0);
        assert_eq!(scene_object_count(), 0);
    }

    #[test]
    fn a_scene_load_that_never_staged_bytes_fails() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(
            load_scene(std::ptr::without_provenance(16usize), 4),
            WEB_SCENE_LOAD_FAILED
        );
        assert_eq!(scene_ready(), 0);
    }

    #[test]
    fn injecting_an_input_event_changes_the_input_state() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(input_state(), 0.0);
        assert_eq!(input_event(WEB_INPUT_EVENT_KEY, 32, 1.0), WEB_BOOT_OK);
        assert_eq!(input_state(), 1.0);
        assert_eq!(tick(0.016), WEB_BOOT_OK);
        assert_eq!(input_event(WEB_INPUT_EVENT_KEY, 32, 0.0), WEB_BOOT_OK);
        assert_eq!(input_state(), 2.0);
    }

    #[test]
    fn an_unknown_input_event_kind_is_rejected() {
        reset();
        assert_eq!(boot(), WEB_BOOT_OK);
        assert_eq!(input_event(99, 0, 0.0), WEB_INPUT_EVENT_FAILED);
        assert_eq!(input_state(), 0.0);
    }
}
