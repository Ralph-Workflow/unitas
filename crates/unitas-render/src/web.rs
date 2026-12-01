use std::sync::Arc;

use crate::gpu::{RenderError, Renderer, SurfaceFrame};

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

#[cfg(target_arch = "wasm32")]
use web_sys::HtmlCanvasElement;

#[cfg(target_arch = "wasm32")]
struct WebState {
    renderer: Option<Arc<Renderer>>,
    surface: Option<wgpu::Surface<'static>>,
    size: (u32, u32),
    configured: Option<(u32, u32)>,
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static STATE: RefCell<WebState> = const {
        RefCell::new(WebState {
            renderer: None,
            surface: None,
            size: (0, 0),
            configured: None,
        })
    };
}

#[cfg(target_os = "emscripten")]
const WEB_BACKENDS: wgpu::Backends = wgpu::Backends::GL;

#[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
const WEB_BACKENDS: wgpu::Backends = wgpu::Backends::BROWSER_WEBGPU;

#[cfg(target_arch = "wasm32")]
pub fn web_instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = WEB_BACKENDS;
    wgpu::Instance::new(descriptor)
}

#[cfg(target_arch = "wasm32")]
pub fn canvas_element(canvas_id: &str) -> Option<HtmlCanvasElement> {
    let document = web_sys::window()?.document()?;
    let element = document.get_element_by_id(canvas_id)?;
    element.dyn_into::<HtmlCanvasElement>().ok()
}

#[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
pub fn attach_canvas(canvas_id: &str) -> Result<(), RenderError> {
    let canvas = canvas_element(canvas_id).ok_or_else(|| {
        RenderError::SurfaceUnavailable(format!("the canvas {canvas_id} is not in the document"))
    })?;
    let size = (canvas.width(), canvas.height());
    let instance = web_instance();
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| RenderError::SurfaceUnavailable(error.to_string()))?;
    let renderer_instance = instance.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(renderer) = Renderer::create(renderer_instance).await {
            STATE.with(|cell| {
                if let Ok(mut state) = cell.try_borrow_mut() {
                    state.renderer = Some(Arc::new(renderer));
                }
            });
        }
    });
    STATE.with(|cell| {
        if let Ok(mut state) = cell.try_borrow_mut() {
            state.surface = Some(surface);
            state.size = size;
            state.configured = None;
        }
    });
    Ok(())
}

#[cfg(target_os = "emscripten")]
pub fn attach_canvas(canvas_id: &str) -> Result<(), RenderError> {
    let canvas = canvas_element(canvas_id).ok_or_else(|| {
        RenderError::SurfaceUnavailable(format!("the canvas {canvas_id} is not in the document"))
    })?;
    let size = (canvas.width(), canvas.height());
    let instance = web_instance();
    let surface = create_emscripten_surface(&instance)?;
    let renderer = pollster::block_on(Renderer::create(instance))?;
    STATE.with(|cell| {
        if let Ok(mut state) = cell.try_borrow_mut() {
            state.renderer = Some(Arc::new(renderer));
            state.surface = Some(surface);
            state.size = size;
            state.configured = None;
        }
    });
    Ok(())
}

#[cfg(target_os = "emscripten")]
struct EmscriptenSurface;

#[cfg(target_os = "emscripten")]
impl wgpu::rwh::HasWindowHandle for EmscriptenSurface {
    fn window_handle(&self) -> Result<wgpu::rwh::WindowHandle<'_>, wgpu::rwh::HandleError> {
        Ok(wgpu::rwh::WindowHandle::new(wgpu::rwh::RawWindowHandle::Web(
            wgpu::rwh::WebWindowHandle::new(0),
        )))
    }
}

#[cfg(target_os = "emscripten")]
impl wgpu::rwh::HasDisplayHandle for EmscriptenSurface {
    fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
        Ok(wgpu::rwh::DisplayHandle::new(wgpu::rwh::RawDisplayHandle::Web(
            wgpu::rwh::WebDisplayHandle::new(),
        )))
    }
}

#[cfg(target_os = "emscripten")]
fn create_emscripten_surface(instance: &wgpu::Instance) -> Result<wgpu::Surface<'static>, RenderError> {
    instance
        .create_surface(wgpu::SurfaceTarget::DisplayAndWindow(Box::new(
            EmscriptenSurface,
        )))
        .map_err(|error| RenderError::SurfaceUnavailable(error.to_string()))
}

#[cfg(target_arch = "wasm32")]
pub fn renderer() -> Option<Arc<Renderer>> {
    STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|state| state.renderer.clone())
    })
}

#[cfg(target_arch = "wasm32")]
pub fn canvas_size() -> (u32, u32) {
    STATE.with(|cell| cell.try_borrow().map_or((0, 0), |state| state.size))
}

#[cfg(target_arch = "wasm32")]
pub fn present(renderer: &Renderer, frame: &SurfaceFrame<'_>) -> Result<(), RenderError> {
    let (surface, configured) = STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return (None, None);
        };
        (state.surface.take(), state.configured)
    });
    let Some(surface) = surface else {
        return Err(RenderError::SurfaceNotConfigured);
    };
    let v_sync_count = renderer.v_sync_count();
    let mut next_configured = configured;
    let result = if configured == Some((frame.size.0, frame.size.1)) {
        renderer.render_surface_frame_post(&surface, frame)
    } else {
        match renderer.configure_surface_with_v_sync(
            &surface,
            frame.size.0,
            frame.size.1,
            v_sync_count,
        ) {
            Ok(_) => {
                next_configured = Some((frame.size.0, frame.size.1));
                renderer.render_surface_frame_post(&surface, frame)
            }
            Err(error) => Err(error),
        }
    };
    STATE.with(|cell| {
        if let Ok(mut state) = cell.try_borrow_mut() {
            state.surface = Some(surface);
            state.configured = next_configured;
        }
    });
    result
}

#[cfg(not(target_arch = "wasm32"))]
pub fn attach_canvas(_canvas_id: &str) -> Result<(), RenderError> {
    Err(RenderError::SurfaceUnavailable(String::from(
        "the browser canvas needs the wasm32 target",
    )))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn renderer() -> Option<Arc<Renderer>> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn canvas_size() -> (u32, u32) {
    (0, 0)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn present(_renderer: &Renderer, _frame: &SurfaceFrame<'_>) -> Result<(), RenderError> {
    Err(RenderError::SurfaceNotConfigured)
}
