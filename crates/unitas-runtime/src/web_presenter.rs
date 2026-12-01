use std::cell::RefCell;
use std::sync::Arc;

use crate::presenter::{FrameInfo, GpuFramePresenter};
use crate::runtime::Runtime;

pub const WEB_PRESENT_OK: i32 = 0;
pub const WEB_PRESENT_NO_RUNTIME: i32 = -1;
pub const WEB_PRESENT_NOT_READY: i32 = -2;
pub const WEB_PRESENT_FAILED: i32 = -3;
pub const WEB_ATTACH_INVALID_ID: i32 = -4;
pub const WEB_ATTACH_FAILED: i32 = -5;
pub const WEB_AUDIO_OK: i32 = 0;
pub const WEB_AUDIO_UNSUPPORTED: i32 = -6;
pub const WEB_AUDIO_FAILED: i32 = -7;
pub const WEB_AUDIO_NO_RUNTIME: i32 = -8;

/// Mixes one produced frame into the browser producer's reused output buffer.
///
/// The browser producer keeps one output buffer across frames and mixes every
/// produced frame into it, so a steady frame budget performs no allocator
/// event per produced frame.
#[cfg(any(test, target_arch = "wasm32", target_os = "emscripten"))]
pub(crate) fn mix_web_frame_into_reused_buffer(
    buffer: &mut Vec<f32>,
    sample_count: usize,
    runtime: &mut Runtime,
) {
    buffer.resize(sample_count, 0.0);
    runtime.audio_mut().mix_into(buffer);
}

pub const CANVAS_ID_CAPACITY: usize = 64;

/// The frames the web mixer renders for one frame before the ring drops them.
#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
const MAX_AUDIO_FRAMES: usize = 4096;

thread_local! {
    static CANVAS_ID_BUFFER: RefCell<[u8; CANVAS_ID_CAPACITY]> = const {
        RefCell::new([0; CANVAS_ID_CAPACITY])
    };
}

struct WebState {
    canvas_id: Option<String>,
    presenter: Option<GpuFramePresenter<'static>>,
    #[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
    audio: Option<unitas_audio::web_output::WebAudioOutput>,
    #[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
    mixed_samples: Vec<f32>,
}

thread_local! {
    static STATE: RefCell<WebState> = const {
        RefCell::new(WebState {
            canvas_id: None,
            presenter: None,
            #[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
            audio: None,
            #[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
            mixed_samples: Vec::new(),
        })
    };
}

pub fn canvas_id_buffer() -> *const u8 {
    CANVAS_ID_BUFFER.with(|cell| cell.as_ptr().cast::<u8>())
}

pub fn canvas_id_capacity() -> usize {
    CANVAS_ID_CAPACITY
}

pub fn canvas_id() -> Option<String> {
    STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|state| state.canvas_id.clone())
    })
}

fn read_canvas_id(canvas_id_ptr: *const u8, canvas_id_len: usize) -> Option<String> {
    if canvas_id_len == 0 || canvas_id_len > CANVAS_ID_CAPACITY {
        return None;
    }
    CANVAS_ID_BUFFER.with(|cell| {
        let buffer = cell.borrow();
        let start = buffer.as_ptr() as usize;
        let address = canvas_id_ptr as usize;
        let target_end = address.checked_add(canvas_id_len)?;
        if address < start || target_end > start + CANVAS_ID_CAPACITY {
            return None;
        }
        let offset = address - start;
        let text = std::str::from_utf8(&buffer[offset..offset + canvas_id_len]).ok()?;
        if text.is_empty() {
            return None;
        }
        Some(text.to_string())
    })
}

pub fn attach_canvas(canvas_id_ptr: *const u8, canvas_id_len: usize) -> i32 {
    let Some(canvas_id) = read_canvas_id(canvas_id_ptr, canvas_id_len) else {
        return WEB_ATTACH_INVALID_ID;
    };
    STATE.with(|cell| {
        if let Ok(mut state) = cell.try_borrow_mut() {
            state.canvas_id = Some(canvas_id.clone());
        }
    });
    if attach_render_canvas(&canvas_id).is_err() {
        return WEB_ATTACH_FAILED;
    }
    WEB_PRESENT_OK
}

fn attach_render_canvas(canvas_id: &str) -> Result<(), unitas_render::gpu::RenderError> {
    let result = attach_render_canvas_inner(canvas_id);
    if let Err(error) = &result {
        eprintln!("unitas-canvas-attach-error {error}");
    }
    result
}

#[cfg(target_os = "emscripten")]
fn attach_render_canvas_inner(canvas_id: &str) -> Result<(), unitas_render::gpu::RenderError> {
    unitas_render::web::attach_canvas_with_surface_builder(canvas_id, |instance| {
        create_emscripten_surface(instance)
    })
}

#[cfg(not(target_os = "emscripten"))]
fn attach_render_canvas_inner(canvas_id: &str) -> Result<(), unitas_render::gpu::RenderError> {
    unitas_render::web::attach_canvas(canvas_id)
}

#[cfg(target_os = "emscripten")]
struct EmscriptenSurface;

#[cfg(target_os = "emscripten")]
impl wgpu::rwh::HasWindowHandle for EmscriptenSurface {
    fn window_handle(&self) -> Result<wgpu::rwh::WindowHandle<'_>, wgpu::rwh::HandleError> {
        let handle = wgpu::rwh::RawWindowHandle::Web(wgpu::rwh::WebWindowHandle::new(0));
        // SAFETY: the web window handle carries only canvas id 0 and owns no pointer data, so the borrow cannot dangle.
        Ok(unsafe { wgpu::rwh::WindowHandle::borrow_raw(handle) })
    }
}

#[cfg(target_os = "emscripten")]
impl wgpu::rwh::HasDisplayHandle for EmscriptenSurface {
    fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
        Ok(wgpu::rwh::DisplayHandle::web())
    }
}

#[cfg(target_os = "emscripten")]
fn create_emscripten_surface(
    instance: &wgpu::Instance,
) -> Result<wgpu::Surface<'static>, unitas_render::gpu::RenderError> {
    instance
        .create_surface(EmscriptenSurface)
        .map_err(|error| unitas_render::gpu::RenderError::SurfaceUnavailable(error.to_string()))
}

pub fn attach_audio() -> i32 {
    attach_audio_output()
}

#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
fn attach_audio_output() -> i32 {
    STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return WEB_AUDIO_FAILED;
        };
        if state.audio.is_none() {
            match unitas_audio::web_output::WebAudioOutput::start() {
                Ok(output) => state.audio = Some(output),
                Err(_) => return WEB_AUDIO_FAILED,
            }
        }
        WEB_AUDIO_OK
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "emscripten")))]
fn attach_audio_output() -> i32 {
    WEB_AUDIO_UNSUPPORTED
}

/// Starts the browser audio output and points the mixer at the rate the
/// browser context runs.
pub fn start_audio_output(runtime: &mut Runtime) -> i32 {
    let status = attach_audio();
    if status != WEB_AUDIO_OK {
        return status;
    }
    if let Some(sample_rate) = audio_sample_rate() {
        runtime.audio_mut().set_device_sample_rate(sample_rate);
    }
    WEB_AUDIO_OK
}

#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
fn audio_sample_rate() -> Option<u32> {
    STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|state| state.audio.as_ref().map(|output| output.sample_rate()))
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "emscripten")))]
fn audio_sample_rate() -> Option<u32> {
    None
}

/// Mixes the runtime audio for the frame and hands it to the browser output.
pub fn mix_and_push_audio(runtime: &mut Runtime, delta_seconds: f64) -> i32 {
    mix_and_push_audio_output(runtime, delta_seconds)
}

#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
fn mix_and_push_audio_output(runtime: &mut Runtime, delta_seconds: f64) -> i32 {
    let delta = if delta_seconds.is_finite() && delta_seconds > 0.0 {
        delta_seconds
    } else {
        1.0 / 60.0
    };
    STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return WEB_AUDIO_FAILED;
        };
        let Some(output) = state.audio.as_ref() else {
            return WEB_AUDIO_UNSUPPORTED;
        };
        // A context the autoplay policy suspended does not drain the ring, so
        // the mixer holds its frames back instead of filling the ring and
        // stalling the frame loop.
        if !output.is_running() {
            return WEB_AUDIO_OK;
        }
        let frames =
            ((delta * f64::from(output.sample_rate())).round() as usize).clamp(1, MAX_AUDIO_FRAMES);
        let sample_count = frames * unitas_audio::OUTPUT_CHANNELS;
        mix_web_frame_into_reused_buffer(&mut state.mixed_samples, sample_count, runtime);
        if let Some(output) = state.audio.as_ref() {
            output.push_mixed(&state.mixed_samples);
        }
        WEB_AUDIO_OK
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "emscripten")))]
fn mix_and_push_audio_output(_runtime: &mut Runtime, _delta_seconds: f64) -> i32 {
    WEB_AUDIO_UNSUPPORTED
}

pub fn present(runtime: &Runtime) -> i32 {
    let Some(renderer) = unitas_render::web::renderer() else {
        return WEB_PRESENT_NOT_READY;
    };
    let (width, height) = unitas_render::web::canvas_size();
    if width == 0 || height == 0 {
        return WEB_PRESENT_NOT_READY;
    }
    let frame = FrameInfo {
        frame_index: 0,
        width,
        height,
        delta_seconds: 0.0,
    };
    STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return WEB_PRESENT_FAILED;
        };
        if state.presenter.is_none() {
            let mut presenter = GpuFramePresenter::new(Arc::clone(&renderer));
            presenter.set_surface_render_hook(Box::new(|renderer, frame| {
                unitas_render::web::present(renderer, frame)
            }));
            presenter.bind_scene(runtime);
            state.presenter = Some(presenter);
        }
        let Some(presenter) = state.presenter.as_mut() else {
            return WEB_PRESENT_FAILED;
        };
        presenter.present_window_frame(runtime, &frame);
        if presenter.take_last_error().is_some() {
            WEB_PRESENT_FAILED
        } else {
            WEB_PRESENT_OK
        }
    })
}

/// Presents the runtime the handle names. An unknown handle reports
/// WEB_PRESENT_NO_RUNTIME; a runtime without a renderer reports
/// WEB_PRESENT_NOT_READY.
pub fn present_for_handle(handle: u64) -> i32 {
    match crate::abi::with_runtime_state(handle, |state| present(&state.runtime)) {
        Ok(code) => code,
        Err(_) => WEB_PRESENT_NO_RUNTIME,
    }
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_attach_canvas(canvas_id_ptr: *const u8, canvas_id_len: usize) -> i32 {
    attach_canvas(canvas_id_ptr, canvas_id_len)
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_canvas_id_buffer() -> *const u8 {
    canvas_id_buffer()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_canvas_id_capacity() -> usize {
    canvas_id_capacity()
}
}

#[cfg(target_arch = "wasm32")]
ffi_export! {
pub extern "C" fn unitas_web_present(handle: u64) -> i32 {
    present_for_handle(handle)
}
}

#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
ffi_export! {
pub extern "C" fn unitas_web_attach_audio() -> i32 {
    attach_audio()
}
}

/// The browser frame producer's per-frame audio push: claims the frame's
/// transport mix, mixes the delta-derived budget at the browser rate, and
/// hands it to the audio worklet ring. `runtime_handle` is the live
/// `unitas_runtime_new` handle the managed host already owns. Returns one of
/// the WEB_AUDIO_* codes; a suspended context or absent output mixes nothing
/// and leaves the runtime's own UpdateAudio mix in charge of the clock.
#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
pub fn web_frame_audio(runtime_handle: u64, delta_seconds: f64) -> i32 {
    let delta = if delta_seconds.is_finite() && delta_seconds > 0.0 {
        delta_seconds
    } else {
        1.0 / 60.0
    };
    STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return WEB_AUDIO_FAILED;
        };
        let Some(output) = state.audio.as_ref() else {
            return WEB_AUDIO_UNSUPPORTED;
        };
        // A context the autoplay policy suspended does not drain the ring, so
        // the mixer holds its frames back instead of filling the ring and
        // stalling the frame loop.
        if !output.is_running() {
            return WEB_AUDIO_OK;
        }
        let rate = output.sample_rate();
        let Ok(frames) = usize::try_from(
            ((delta * f64::from(rate)).round() as u64).clamp(1, MAX_AUDIO_FRAMES as u64),
        ) else {
            return WEB_AUDIO_FAILED;
        };
        let sample_count = frames * unitas_audio::OUTPUT_CHANNELS;
        // This producer owns the frame budget: release the UpdateAudio
        // deferral, mix once at the browser rate, and re-defer for the next
        // frame's runtime tick.
        let mixed = &mut state.mixed_samples;
        let claimed = crate::abi::with_runtime_state(runtime_handle, |runtime_state| {
            runtime_state
                .runtime
                .audio_mut()
                .set_device_sample_rate(rate);
            runtime_state.runtime.audio_mut().set_audio_deferred(false);
            mix_web_frame_into_reused_buffer(mixed, sample_count, &mut runtime_state.runtime);
            runtime_state.runtime.defer_audio_to_producer();
        });
        if claimed.is_err() {
            return WEB_AUDIO_NO_RUNTIME;
        }
        if let Some(output) = state.audio.as_ref() {
            output.push_mixed(&state.mixed_samples);
        }
        WEB_AUDIO_OK
    })
}

#[cfg(any(target_arch = "wasm32", target_os = "emscripten"))]
ffi_export! {
pub extern "C" fn unitas_web_frame_audio(runtime_handle: u64, delta_seconds: f64) -> i32 {
    web_frame_audio(runtime_handle, delta_seconds)
}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_canvas_id(id: &[u8]) {
        CANVAS_ID_BUFFER.with(|cell| {
            let mut buffer = cell.borrow_mut();
            buffer[..id.len()].copy_from_slice(id);
        });
    }

    #[test]
    fn attach_rejects_a_canvas_id_that_is_not_in_the_runtime_buffer() {
        assert_eq!(attach_canvas(std::ptr::null(), 4), WEB_ATTACH_INVALID_ID);
        assert_eq!(attach_canvas(std::ptr::null(), 0), WEB_ATTACH_INVALID_ID);
        assert_eq!(
            attach_canvas(
                CANVAS_ID_BUFFER.with(|cell| cell.as_ptr().cast_const().cast::<u8>()),
                0
            ),
            WEB_ATTACH_INVALID_ID
        );
        assert_eq!(
            attach_canvas(
                CANVAS_ID_BUFFER.with(|cell| cell.as_ptr().cast_const().cast::<u8>()),
                CANVAS_ID_CAPACITY + 1
            ),
            WEB_ATTACH_INVALID_ID
        );
    }

    #[test]
    fn attach_accepts_the_canvas_id_the_runtime_buffer_carries() {
        let id = b"unitas-canvas";
        write_canvas_id(id);
        let pointer = CANVAS_ID_BUFFER.with(|cell| cell.as_ptr().cast_const().cast::<u8>());
        let code = attach_canvas(pointer, id.len());
        assert_ne!(code, WEB_ATTACH_INVALID_ID);
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert_eq!(code, WEB_ATTACH_FAILED);
            assert_eq!(canvas_id().as_deref(), Some("unitas-canvas"));
        }
    }

    #[test]
    fn present_for_an_unknown_handle_reports_no_runtime() {
        assert_eq!(present_for_handle(0), WEB_PRESENT_NO_RUNTIME);
        assert_eq!(present_for_handle(u64::MAX), WEB_PRESENT_NO_RUNTIME);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn present_for_a_live_handle_without_a_web_renderer_reports_not_ready() {
        let handle = crate::abi::unitas_runtime_new();
        if handle == 0 {
            return;
        }
        assert_eq!(present_for_handle(handle), WEB_PRESENT_NOT_READY);
        crate::abi::unitas_runtime_destroy(handle);
    }

    #[test]
    fn present_without_a_web_renderer_reports_not_ready() {
        let Ok(runtime) = Runtime::new() else {
            return;
        };
        assert_eq!(present(&runtime), WEB_PRESENT_NOT_READY);
    }

    #[test]
    fn the_web_audio_surface_reports_the_platform_capability() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert_eq!(attach_audio(), WEB_AUDIO_UNSUPPORTED);
            let Ok(mut runtime) = Runtime::new() else {
                return;
            };
            assert_eq!(start_audio_output(&mut runtime), WEB_AUDIO_UNSUPPORTED);
            assert_eq!(
                mix_and_push_audio(&mut runtime, 0.016),
                WEB_AUDIO_UNSUPPORTED
            );
        }
        #[cfg(target_arch = "wasm32")]
        {
            assert_ne!(attach_audio(), WEB_AUDIO_UNSUPPORTED);
        }
    }

    #[test]
    fn the_canvas_id_buffer_reports_its_own_address() {
        let pointer = canvas_id_buffer();
        assert!(!pointer.is_null());
        assert_eq!(canvas_id_capacity(), CANVAS_ID_CAPACITY);
    }
}
