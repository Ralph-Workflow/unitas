#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::gpu::Renderer;
use crate::image::Rgba8;

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const TARGET_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The identity of one render target of the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderTargetHandle(u64);

impl RenderTargetHandle {
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub fn raw(self) -> u64 {
        self.0
    }
}

/// The target a camera pass renders into. A camera without a target renders
/// into the frame of the display, exactly as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderCameraParams {
    pub target: Option<RenderTargetHandle>,
}

struct RenderTarget {
    width: u32,
    height: u32,
    clear: [f32; 4],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    frame: Option<Arc<Rgba8>>,
}

/// The attachments one camera pass draws into when it renders into a target.
pub struct RenderTargetAttachment {
    pub width: u32,
    pub height: u32,
    pub clear: [f32; 4],
    pub color: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
}

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

#[cfg(not(target_arch = "wasm32"))]
static TARGETS: OnceLock<Mutex<HashMap<u64, RenderTarget>>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
fn target_map() -> &'static Mutex<HashMap<u64, RenderTarget>> {
    TARGETS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(not(target_arch = "wasm32"))]
fn locked_targets() -> MutexGuard<'static, HashMap<u64, RenderTarget>> {
    match target_map().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static TARGETS: RefCell<HashMap<u64, RenderTarget>> = RefCell::new(HashMap::new());
}

#[cfg(not(target_arch = "wasm32"))]
fn with_targets<R>(f: impl FnOnce(&mut HashMap<u64, RenderTarget>) -> R) -> R {
    let mut targets = locked_targets();
    f(&mut targets)
}

#[cfg(target_arch = "wasm32")]
fn with_targets<R>(f: impl FnOnce(&mut HashMap<u64, RenderTarget>) -> R) -> R {
    TARGETS.with(|cell| {
        let mut targets = cell.borrow_mut();
        f(&mut targets)
    })
}

impl Renderer {
    /// Creates a render target of a fixed size. The clear colour is the
    /// colour the target holds until a camera pass draws into it.
    pub fn create_render_target(
        &self,
        width: u32,
        height: u32,
        clear: [f32; 4],
    ) -> RenderTargetHandle {
        let width = width.max(1);
        let height = height.max(1);
        let color = self.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("render-target-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = self.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("render-target-depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let handle = RenderTargetHandle(NEXT_HANDLE.fetch_add(1, Ordering::Relaxed));
        with_targets(|targets| {
            targets.insert(
                handle.0,
                RenderTarget {
                    width,
                    height,
                    clear,
                    color,
                    color_view,
                    depth_view,
                    frame: None,
                },
            );
        });
        handle
    }

    /// Releases the target and the frame it holds.
    pub fn destroy_render_target(&self, handle: RenderTargetHandle) {
        with_targets(|targets| {
            targets.remove(&handle.0);
        });
    }

    /// The target the camera pass renders into, when the target is live.
    pub fn camera_pass_target(&self, params: &RenderCameraParams) -> Option<RenderTargetHandle> {
        let handle = params.target?;
        with_targets(|targets| targets.contains_key(&handle.0).then_some(handle))
    }

    /// The latest frame of the target.
    pub fn render_texture_rgba(&self, handle: RenderTargetHandle) -> Option<Arc<Rgba8>> {
        render_target_frame(handle)
    }
}

pub fn render_target_attachment(handle: RenderTargetHandle) -> Option<RenderTargetAttachment> {
    with_targets(|targets| {
        let target = targets.get(&handle.0)?;
        Some(RenderTargetAttachment {
            width: target.width,
            height: target.height,
            clear: target.clear,
            color: target.color.clone(),
            color_view: target.color_view.clone(),
            depth_view: target.depth_view.clone(),
        })
    })
}

pub fn publish_render_target_frame(handle: RenderTargetHandle, frame: Rgba8) {
    with_targets(|targets| {
        if let Some(target) = targets.get_mut(&handle.0) {
            target.frame = Some(Arc::new(frame));
        }
    });
}

pub fn render_target_frame(handle: RenderTargetHandle) -> Option<Arc<Rgba8>> {
    with_targets(|targets| {
        targets
            .get(&handle.0)
            .and_then(|target| target.frame.clone())
    })
}

pub fn render_target_size(handle: RenderTargetHandle) -> Option<(u32, u32)> {
    with_targets(|targets| {
        targets
            .get(&handle.0)
            .map(|target| (target.width, target.height))
    })
}
