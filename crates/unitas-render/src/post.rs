use std::collections::HashMap;

use crate::render_graph::PostPassKind;

use super::gpu_pipelines::{
    PostPipelines, create_post_layout, create_post_pipelines, create_post_sampler,
    create_post_shader,
};
use super::{Pipelines, RenderError, Renderer, SurfaceFrame, lock};

pub const POST_SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const POST_PARAMS_SIZE: u64 = 128;
pub const BLOOM_THRESHOLD: f32 = 0.8;
pub const BLOOM_INTENSITY: f32 = 0.35;
pub const EXPOSURE: f32 = 1.0;
/// The chain composites the frame without a tone curve.
pub const TONEMAPPING_NONE: u32 = 0;
/// The neutral tone curve `c / (1 + c)`.
pub const TONEMAPPING_NEUTRAL: u32 = 1;
/// The ACES fitted tone curve.
pub const TONEMAPPING_ACES: u32 = 2;
pub const BLUR_WEIGHTS: [f32; 5] = [
    0.227_027_03,
    0.194_594_6,
    0.121_621_62,
    0.054_054_05,
    0.016_216_22,
];

const BLOOM_DIVISOR: u32 = 2;
const PARAM_SLOT_SIZE: u64 = 256;
const PARAM_SLOTS: u64 = 6;

const SLOT_BRIGHT: u64 = 0;
const SLOT_BLUR_HORIZONTAL: u64 = 1;
const SLOT_BLUR_VERTICAL: u64 = 2;
const SLOT_TONEMAP: u64 = 3;
const SLOT_COLOUR: u64 = 4;
const SLOT_VIGNETTE: u64 = 5;

/// Target textures and output format for `Renderer::encode_post_chain`.
pub(super) struct PostChainTarget<'a> {
    pub(super) source: &'a wgpu::TextureView,
    pub(super) output: &'a wgpu::TextureView,
    pub(super) output_format: wgpu::TextureFormat,
    pub(super) size: (u32, u32),
    /// The region of the output the chain writes. `None` writes all of it.
    pub(super) scissor: Option<[u32; 4]>,
}

/// The post settings of one camera. Every field but `enabled` keeps the
/// identity value of an untouched frame, so the default settings render the
/// frame of today.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PostSettings {
    pub enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_intensity: f32,
    pub exposure: f32,
    /// The tone curve of the chain: 0 = none, 1 = neutral, 2 = ACES.
    pub tonemapping_mode: u32,
    /// The per-channel colour multiplier.
    pub color_filter: [f32; 3],
    /// The contrast around the mid grey.
    pub contrast: f32,
    /// The exposure the colour adjustments apply.
    pub post_exposure: f32,
    /// The white balance temperature, a positive value warms the image.
    pub white_balance_temperature: f32,
    /// The white balance tint, a positive value pushes the image towards green.
    pub white_balance_tint: f32,
    /// The per-channel lift of the colour adjustments.
    pub lift: [f32; 3],
    /// The per-channel gamma of the colour adjustments.
    pub gamma: [f32; 3],
    /// The per-channel gain of the colour adjustments.
    pub gain: [f32; 3],
    /// The strength of the vignette at the corners of the frame.
    pub vignette_intensity: f32,
    /// The width of the vignette falloff.
    pub vignette_smoothness: f32,
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            bloom_threshold: BLOOM_THRESHOLD,
            bloom_intensity: BLOOM_INTENSITY,
            exposure: EXPOSURE,
            tonemapping_mode: TONEMAPPING_ACES,
            color_filter: [1.0, 1.0, 1.0],
            contrast: 1.0,
            post_exposure: 1.0,
            white_balance_temperature: 0.0,
            white_balance_tint: 0.0,
            lift: [1.0, 1.0, 1.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            vignette_intensity: 0.0,
            vignette_smoothness: 0.0,
        }
    }
}

impl PostSettings {
    /// The colour adjustments and the white balance run only when the group
    /// leaves the neutral setting.
    pub fn colour_adjust_active(&self) -> bool {
        self.contrast != 1.0
            || self.color_filter != [1.0, 1.0, 1.0]
            || self.post_exposure != 1.0
            || self.white_balance_temperature != 0.0
            || self.white_balance_tint != 0.0
            || self.lift != [1.0, 1.0, 1.0]
            || self.gamma != [1.0, 1.0, 1.0]
            || self.gain != [1.0, 1.0, 1.0]
    }

    /// The vignette runs only when it darkens the frame.
    pub fn vignette_active(&self) -> bool {
        self.vignette_intensity != 0.0
    }

    /// The tone curve runs only when a mode is selected.
    pub fn tonemapping_active(&self) -> bool {
        self.tonemapping_mode != TONEMAPPING_NONE
    }
}

pub fn luminance(color: [f32; 3]) -> f32 {
    0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2]
}

pub fn bright_pass(color: [f32; 3], threshold: f32) -> [f32; 3] {
    if luminance(color) <= threshold {
        [0.0, 0.0, 0.0]
    } else {
        color
    }
}

const fn aces_fit_raw(value: f32) -> f32 {
    (value * (value + 0.024_578_6) - 0.000_090_537)
        / (value * (0.983_729 * value + 0.432_951) + 0.238_081)
}

const ACES_FIT_WHITE: f32 = aces_fit_raw(1.0);

pub fn aces_fit(value: f32) -> f32 {
    (aces_fit_raw(value) / ACES_FIT_WHITE).max(0.0)
}

pub fn tonemap(color: [f32; 3], exposure: f32) -> [f32; 3] {
    [
        aces_fit(color[0] * exposure),
        aces_fit(color[1] * exposure),
        aces_fit(color[2] * exposure),
    ]
}

/// The neutral tone curve: `c / (1 + c)`.
pub fn neutral_tonemap(color: [f32; 3]) -> [f32; 3] {
    [
        color[0] / (1.0 + color[0]),
        color[1] / (1.0 + color[1]),
        color[2] / (1.0 + color[2]),
    ]
}

/// The contrast around the mid grey: `(c - 0.5) * contrast + 0.5`.
pub fn contrast_adjust(color: [f32; 3], contrast: f32) -> [f32; 3] {
    [
        (color[0] - 0.5) * contrast + 0.5,
        (color[1] - 0.5) * contrast + 0.5,
        (color[2] - 0.5) * contrast + 0.5,
    ]
}

/// The colour filter scales every channel: `c * color_filter`.
pub fn color_filter_apply(color: [f32; 3], filter: [f32; 3]) -> [f32; 3] {
    [
        color[0] * filter[0],
        color[1] * filter[1],
        color[2] * filter[2],
    ]
}

/// The post exposure scales the colour: `c * post_exposure`.
pub fn post_exposure_apply(color: [f32; 3], exposure: f32) -> [f32; 3] {
    [
        color[0] * exposure,
        color[1] * exposure,
        color[2] * exposure,
    ]
}

/// The white balance scale: the temperature warms the image and the tint
/// pushes it towards green against magenta.
pub fn white_balance_scale(temperature: f32, tint: f32) -> [f32; 3] {
    let warm = temperature * 0.1;
    let green = tint * 0.1;
    [
        (1.0 + warm) * (1.0 - 0.5 * green),
        1.0 + green,
        (1.0 - warm) * (1.0 - 0.5 * green),
    ]
}

/// The white balance scales every channel.
pub fn white_balance_apply(color: [f32; 3], temperature: f32, tint: f32) -> [f32; 3] {
    let scale = white_balance_scale(temperature, tint);
    [
        color[0] * scale[0],
        color[1] * scale[1],
        color[2] * scale[2],
    ]
}

/// The lift, the gamma and the gain of a colour:
/// `pow(max(lift * c * gain, 0), 1 / gamma)`.
pub fn lift_gamma_gain_apply(
    color: [f32; 3],
    lift: [f32; 3],
    gamma: [f32; 3],
    gain: [f32; 3],
) -> [f32; 3] {
    [
        lift_gamma_gain_channel(color[0], lift[0], gamma[0], gain[0]),
        lift_gamma_gain_channel(color[1], lift[1], gamma[1], gain[1]),
        lift_gamma_gain_channel(color[2], lift[2], gamma[2], gain[2]),
    ]
}

fn lift_gamma_gain_channel(color: f32, lift: f32, gamma: f32, gain: f32) -> f32 {
    let value = (lift * color * gain).max(0.0);
    value.powf(1.0 / gamma.max(0.0001))
}

/// The vignette factor of a uv:
/// `1 - intensity * smoothstep(1 - smoothness, 1, len(uv * 2 - 1))`.
pub fn vignette_factor(uv: [f32; 2], intensity: f32, smoothness: f32) -> f32 {
    let x = uv[0] * 2.0 - 1.0;
    let y = uv[1] * 2.0 - 1.0;
    let distance = (x * x + y * y).sqrt();
    let edge = 1.0 - smoothness.clamp(0.0, 1.0);
    let t = ((distance - edge) / (1.0 - edge).max(0.0001)).clamp(0.0, 1.0);
    1.0 - intensity * (t * t * (3.0 - 2.0 * t))
}

/// The colour adjustment group of one camera: the white balance, the colour
/// filter, the post exposure, the contrast and the lift, gamma and gain.
pub fn colour_adjust(color: [f32; 3], settings: &PostSettings) -> [f32; 3] {
    let balanced = white_balance_apply(
        color,
        settings.white_balance_temperature,
        settings.white_balance_tint,
    );
    let filtered = color_filter_apply(balanced, settings.color_filter);
    let exposed = post_exposure_apply(filtered, settings.post_exposure);
    let contrasted = contrast_adjust(exposed, settings.contrast);
    lift_gamma_gain_apply(contrasted, settings.lift, settings.gamma, settings.gain)
}

#[derive(Debug, Clone, Copy)]
#[repr(C)]
struct PostParams {
    threshold: f32,
    intensity: f32,
    exposure: f32,
    texel_x: f32,
    texel_y: f32,
    direction_x: f32,
    direction_y: f32,
    reserved: f32,
    tonemap_mode: f32,
    contrast: f32,
    post_exposure: f32,
    white_balance_temperature: f32,
    white_balance_tint: f32,
    vignette_intensity: f32,
    vignette_smoothness: f32,
    reserved2: f32,
    color_filter: [f32; 4],
    lift: [f32; 4],
    gamma: [f32; 4],
    gain: [f32; 4],
}

impl PostParams {
    fn floats(self) -> [f32; 32] {
        [
            self.threshold,
            self.intensity,
            self.exposure,
            self.texel_x,
            self.texel_y,
            self.direction_x,
            self.direction_y,
            self.reserved,
            self.tonemap_mode,
            self.contrast,
            self.post_exposure,
            self.white_balance_temperature,
            self.white_balance_tint,
            self.vignette_intensity,
            self.vignette_smoothness,
            self.reserved2,
            self.color_filter[0],
            self.color_filter[1],
            self.color_filter[2],
            self.color_filter[3],
            self.lift[0],
            self.lift[1],
            self.lift[2],
            self.lift[3],
            self.gamma[0],
            self.gamma[1],
            self.gamma[2],
            self.gamma[3],
            self.gain[0],
            self.gain[1],
            self.gain[2],
            self.gain[3],
        ]
    }

    fn bytes(self) -> [u8; POST_PARAMS_SIZE as usize] {
        bytemuck::cast(self.floats())
    }
}

#[derive(Clone)]
struct PostTargets {
    size: (u32, u32),
    bloom_size: (u32, u32),
    scene_view: wgpu::TextureView,
    bloom_views: [wgpu::TextureView; 2],
}

/// The full size textures the effects of the chain read and write.
#[derive(Clone, Copy)]
enum EffectTexture {
    Graded,
    Tonemapped,
}

impl EffectTexture {
    fn label(self) -> &'static str {
        match self {
            EffectTexture::Graded => "post-graded",
            EffectTexture::Tonemapped => "post-tonemapped",
        }
    }
}

#[derive(Clone)]
struct EffectView {
    size: (u32, u32),
    view: wgpu::TextureView,
}

pub(super) struct PostState {
    settings: PostSettings,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    shader: wgpu::ShaderModule,
    pipelines: HashMap<wgpu::TextureFormat, PostPipelines>,
    scene_pipelines: Option<Pipelines>,
    targets: Option<PostTargets>,
    graded: Option<EffectView>,
    tonemapped: Option<EffectView>,
}

impl PostState {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            settings: PostSettings::default(),
            sampler: create_post_sampler(device),
            layout: create_post_layout(device),
            params: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("post-params"),
                size: PARAM_SLOT_SIZE * PARAM_SLOTS,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            shader: create_post_shader(device),
            pipelines: HashMap::new(),
            scene_pipelines: None,
            targets: None,
            graded: None,
            tonemapped: None,
        }
    }

    fn pipelines_for(
        &mut self,
        device: &wgpu::Device,
        output_format: wgpu::TextureFormat,
    ) -> PostPipelines {
        let entry = self.pipelines.entry(output_format).or_insert_with(|| {
            create_post_pipelines(
                device,
                &self.layout,
                &self.shader,
                output_format,
                POST_SCENE_FORMAT,
            )
        });
        entry.clone()
    }

    fn ensure_targets(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> Result<PostTargets, RenderError> {
        if size.0 == 0 || size.1 == 0 {
            return Err(RenderError::InvalidSize(size.0, size.1));
        }
        if let Some(targets) = &self.targets
            && targets.size == size
        {
            return Ok(targets.clone());
        }
        let bloom_size = (
            (size.0 / BLOOM_DIVISOR).max(1),
            (size.1 / BLOOM_DIVISOR).max(1),
        );
        let scene = post_texture(device, size, POST_SCENE_FORMAT, "post-scene");
        let scene_view = scene.create_view(&wgpu::TextureViewDescriptor::default());
        let bloom = [
            post_texture(device, bloom_size, POST_SCENE_FORMAT, "post-bloom"),
            post_texture(device, bloom_size, POST_SCENE_FORMAT, "post-bloom"),
        ];
        let bloom_views = [
            bloom[0].create_view(&wgpu::TextureViewDescriptor::default()),
            bloom[1].create_view(&wgpu::TextureViewDescriptor::default()),
        ];
        let targets = PostTargets {
            size,
            bloom_size,
            scene_view,
            bloom_views,
        };
        self.targets = Some(targets.clone());
        Ok(targets)
    }

    /// The full size texture an effect of the chain reads or writes.
    fn effect_view(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        texture: EffectTexture,
    ) -> wgpu::TextureView {
        let slot = match texture {
            EffectTexture::Graded => &mut self.graded,
            EffectTexture::Tonemapped => &mut self.tonemapped,
        };
        if let Some(effect) = slot
            && effect.size == size
        {
            return effect.view.clone();
        }
        let view = post_texture(device, size, POST_SCENE_FORMAT, texture.label())
            .create_view(&wgpu::TextureViewDescriptor::default());
        *slot = Some(EffectView {
            size,
            view: view.clone(),
        });
        view
    }

    fn bind_group(
        &self,
        device: &wgpu::Device,
        source: &wgpu::TextureView,
        bloom: &wgpu::TextureView,
        slot: u64,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.params,
                        offset: slot * PARAM_SLOT_SIZE,
                        size: wgpu::BufferSize::new(POST_PARAMS_SIZE),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(bloom),
                },
            ],
        })
    }

    fn post_param_slots(settings: PostSettings, texel_x: f32, texel_y: f32) -> [PostParams; 6] {
        let base = PostParams {
            threshold: 0.0,
            intensity: 0.0,
            exposure: settings.exposure,
            texel_x,
            texel_y,
            direction_x: 0.0,
            direction_y: 0.0,
            reserved: 0.0,
            tonemap_mode: settings.tonemapping_mode as f32,
            contrast: settings.contrast,
            post_exposure: settings.post_exposure,
            white_balance_temperature: settings.white_balance_temperature,
            white_balance_tint: settings.white_balance_tint,
            vignette_intensity: settings.vignette_intensity,
            vignette_smoothness: settings.vignette_smoothness,
            reserved2: 0.0,
            color_filter: [
                settings.color_filter[0],
                settings.color_filter[1],
                settings.color_filter[2],
                0.0,
            ],
            lift: [settings.lift[0], settings.lift[1], settings.lift[2], 0.0],
            gamma: [settings.gamma[0], settings.gamma[1], settings.gamma[2], 0.0],
            gain: [settings.gain[0], settings.gain[1], settings.gain[2], 0.0],
        };
        let bright = PostParams {
            threshold: settings.bloom_threshold,
            intensity: settings.bloom_intensity,
            ..base
        };
        let blur_horizontal = PostParams {
            direction_x: 1.0,
            ..base
        };
        let blur_vertical = PostParams {
            direction_y: 1.0,
            ..base
        };
        let tonemap = PostParams {
            intensity: settings.bloom_intensity,
            ..base
        };
        [bright, blur_horizontal, blur_vertical, tonemap, base, base]
    }

    fn write_params(&self, queue: &wgpu::Queue, settings: PostSettings, bloom_size: (u32, u32)) {
        let texel_x = 1.0 / bloom_size.0.max(1) as f32;
        let texel_y = 1.0 / bloom_size.1.max(1) as f32;
        let slots = Self::post_param_slots(settings, texel_x, texel_y);
        for (index, params) in slots.iter().enumerate() {
            queue.write_buffer(
                &self.params,
                index as u64 * PARAM_SLOT_SIZE,
                &params.bytes(),
            );
        }
    }
}

fn tex_id(view: &wgpu::TextureView) -> String {
    format!("{:?}", view.texture())
}

fn post_texture(
    device: &wgpu::Device,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    label: &'static str,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn encode_post_pass(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    view: &wgpu::TextureView,
    bind: &wgpu::BindGroup,
    scissor: Option<[u32; 4]>,
) {
    let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("post"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                // A scissored pass writes one region of a shared target, so it
                // must not clear the regions the other cameras already wrote.
                load: if scissor.is_some() {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                },
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(rect) = scissor {
        render_pass.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
    }
    render_pass.set_pipeline(pipeline);
    render_pass.set_bind_group(0, bind, &[]);
    render_pass.draw(0..3, 0..1);
}

impl Renderer {
    pub fn set_post_settings(&self, settings: PostSettings) {
        lock(&self.post).settings = settings;
    }

    pub fn post_settings(&self) -> PostSettings {
        lock(&self.post).settings
    }

    /// The settings of one camera. A camera that does not enable post of its
    /// own falls back to the renderer global seed.
    pub(super) fn effective_post_settings(&self, camera: PostSettings) -> PostSettings {
        if camera.enabled {
            camera
        } else {
            self.post_settings()
        }
    }

    pub(super) fn post_scene_pipelines(&self) -> Pipelines {
        let mut state = lock(&self.post);
        let pipelines = state.scene_pipelines.get_or_insert_with(|| {
            super::gpu_pipelines::create_pipelines(
                &self.device,
                &self.pipeline_layout,
                &self.shader,
                POST_SCENE_FORMAT,
            )
        });
        pipelines.clone()
    }

    pub(super) fn post_scene_view(
        &self,
        size: (u32, u32),
    ) -> Result<wgpu::TextureView, RenderError> {
        let mut state = lock(&self.post);
        Ok(state.ensure_targets(&self.device, size)?.scene_view)
    }

    pub(super) fn post_scene_target(
        &self,
        size: (u32, u32),
        fallback: &wgpu::TextureView,
        post_enabled: bool,
    ) -> Result<(wgpu::TextureView, Pipelines), RenderError> {
        if !post_enabled {
            return Ok((fallback.clone(), self.offscreen_pipelines.clone()));
        }
        Ok((self.post_scene_view(size)?, self.post_scene_pipelines()))
    }

    /// Copies the frame of one camera into the region of the shared target.
    pub(super) fn encode_camera_composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        output: &wgpu::TextureView,
        output_format: wgpu::TextureFormat,
        scissor: [u32; 4],
    ) -> Result<(), RenderError> {
        let mut state = lock(&self.post);
        let pipelines = state.pipelines_for(&self.device, output_format);
        let bind = state.bind_group(&self.device, source, source, SLOT_TONEMAP);
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post-composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        render_pass.set_scissor_rect(scissor[0], scissor[1], scissor[2], scissor[3]);
        render_pass.set_pipeline(&pipelines.copy);
        render_pass.set_bind_group(0, &bind, &[]);
        render_pass.draw(0..3, 0..1);
        Ok(())
    }

    /// The post chain of one camera. The settings carry the parameters of the
    /// passes and the passes themselves say which effects run.
    pub(super) fn encode_post_chain(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        passes: &[PostPassKind],
        target: PostChainTarget<'_>,
        settings: PostSettings,
    ) -> Result<(), RenderError> {
        let PostChainTarget {
            source,
            output,
            output_format,
            size,
            scissor,
        } = target;
        if passes.is_empty() {
            return Ok(());
        }
        let mut state = lock(&self.post);
        let targets = state.ensure_targets(&self.device, size)?;
        state.write_params(&self.queue, settings, targets.bloom_size);
        let scene_pipelines = state.pipelines_for(&self.device, POST_SCENE_FORMAT);
        let output_pipelines = state.pipelines_for(&self.device, output_format);
        let vignette_follows = passes.contains(&PostPassKind::Vignette);
        if std::env::var("UNITAS_POST_DEBUG").is_ok() {
            eprintln!(
                "POST passes={passes:?} vignette_follows={vignette_follows} intensity={} source={:?}",
                settings.vignette_intensity, source
            );
        }
        let mut current = source.clone();
        for pass in passes {
            match pass {
                PostPassKind::ColourAdjust => {
                    let graded = state.effect_view(&self.device, size, EffectTexture::Graded);
                    let bind = state.bind_group(&self.device, &current, &current, SLOT_COLOUR);
                    encode_post_pass(encoder, &scene_pipelines.colour, &graded, &bind, None);
                    current = graded;
                }
                PostPassKind::Bright => {
                    let bind = state.bind_group(&self.device, &current, &current, SLOT_BRIGHT);
                    encode_post_pass(
                        encoder,
                        &scene_pipelines.bright,
                        &targets.bloom_views[0],
                        &bind,
                        None,
                    );
                }
                PostPassKind::BlurHorizontal => {
                    let bind = state.bind_group(
                        &self.device,
                        &targets.bloom_views[0],
                        &targets.bloom_views[0],
                        SLOT_BLUR_HORIZONTAL,
                    );
                    encode_post_pass(
                        encoder,
                        &scene_pipelines.blur,
                        &targets.bloom_views[1],
                        &bind,
                        None,
                    );
                }
                PostPassKind::BlurVertical => {
                    let bind = state.bind_group(
                        &self.device,
                        &targets.bloom_views[1],
                        &targets.bloom_views[1],
                        SLOT_BLUR_VERTICAL,
                    );
                    encode_post_pass(
                        encoder,
                        &scene_pipelines.blur,
                        &targets.bloom_views[0],
                        &bind,
                        None,
                    );
                }
                PostPassKind::Composite => {
                    let bind = state.bind_group(
                        &self.device,
                        &current,
                        &targets.bloom_views[0],
                        SLOT_TONEMAP,
                    );
                    if vignette_follows {
                        let tonemapped =
                            state.effect_view(&self.device, size, EffectTexture::Tonemapped);
                        encode_post_pass(
                            encoder,
                            &scene_pipelines.composite,
                            &tonemapped,
                            &bind,
                            None,
                        );
                    } else {
                        encode_post_pass(
                            encoder,
                            &output_pipelines.composite,
                            output,
                            &bind,
                            scissor,
                        );
                    }
                }
                PostPassKind::Tonemap => {
                    let bind = state.bind_group(
                        &self.device,
                        &current,
                        &targets.bloom_views[0],
                        SLOT_TONEMAP,
                    );
                    if vignette_follows {
                        let tonemapped =
                            state.effect_view(&self.device, size, EffectTexture::Tonemapped);
                        encode_post_pass(
                            encoder,
                            &scene_pipelines.tonemap,
                            &tonemapped,
                            &bind,
                            None,
                        );
                    } else {
                        encode_post_pass(
                            encoder,
                            &output_pipelines.tonemap,
                            output,
                            &bind,
                            scissor,
                        );
                    }
                }
                PostPassKind::Vignette => {
                    let tonemapped =
                        state.effect_view(&self.device, size, EffectTexture::Tonemapped);
                    if std::env::var("UNITAS_POST_DEBUG").is_ok() {
                        eprintln!(
                            "VIGNETTE src_tex={} out_tex={}",
                            tex_id(&tonemapped),
                            tex_id(output)
                        );
                    }
                    let bind =
                        state.bind_group(&self.device, &tonemapped, &tonemapped, SLOT_VIGNETTE);
                    encode_post_pass(encoder, &output_pipelines.vignette, output, &bind, scissor);
                }
            }
        }
        Ok(())
    }

    fn surface_format(&self) -> wgpu::TextureFormat {
        let state = lock(&self.surface);
        state
            .as_ref()
            .map_or(wgpu::TextureFormat::Bgra8Unorm, |surface| surface.format)
    }

    fn render_post_scene(
        &self,
        frame: &SurfaceFrame<'_>,
    ) -> Result<wgpu::TextureView, RenderError> {
        let scene_view = self.post_scene_view(frame.size)?;
        let scene_frame = SurfaceFrame {
            instances: frame.instances,
            scene: frame.scene,
            size: frame.size,
            overlay: &[],
            canvas: &[],
            post: frame.post,
        };
        self.render_frame_to_view(&scene_view, POST_SCENE_FORMAT, &scene_frame)?;
        Ok(scene_view)
    }

    fn draw_surface_overlays(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output_view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        frame: &SurfaceFrame<'_>,
    ) {
        self.draw_canvas_items(encoder, output_view, format, size, frame.canvas);
        self.draw_text_overlay(
            encoder,
            output_view,
            format,
            size,
            self.overlay_scale(size),
            frame.overlay,
        );
    }

    pub fn render_surface_frame_post(
        &self,
        surface: &wgpu::Surface<'_>,
        frame: &SurfaceFrame<'_>,
    ) -> Result<(), RenderError> {
        let settings = self.effective_post_settings(frame.post);
        if !settings.enabled {
            return self.render_surface_frame(surface, frame);
        }
        let surface_texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            other => return Err(RenderError::SurfaceUnavailable(format!("{other:?}"))),
        };
        let size = (
            surface_texture.texture.width(),
            surface_texture.texture.height(),
        );
        let format = self.surface_format();
        let scene_view = self.render_post_scene(frame)?;
        let output_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("surface-post"),
            });
        let post = crate::render_graph::PostChain::for_settings(&settings);
        self.encode_post_chain(
            &mut encoder,
            post.passes(),
            PostChainTarget {
                source: &scene_view,
                output: &output_view,
                output_format: format,
                size: frame.size,
                scissor: None,
            },
            settings,
        )?;
        self.draw_surface_overlays(&mut encoder, &output_view, format, size, frame);
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(surface_texture);
        Ok(())
    }

    fn overlay_scale(&self, size: (u32, u32)) -> f32 {
        let state = lock(&self.surface);
        let Some(surface) = state.as_ref() else {
            return 1.0;
        };
        if surface.config_size.0 == 0 {
            return 1.0;
        }
        size.0 as f32 / surface.config_size.0 as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_pass_keeps_pixels_above_the_threshold_and_drops_the_rest() {
        assert_eq!(bright_pass([0.2, 0.3, 0.4], 0.5), [0.0, 0.0, 0.0]);
        assert_eq!(bright_pass([0.9, 0.9, 0.9], 0.5), [0.9, 0.9, 0.9]);
        assert_eq!(bright_pass([1.0, 0.0, 0.0], 0.5), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn aces_fit_maps_zero_to_zero_and_one_to_one() {
        assert_eq!(aces_fit(0.0), 0.0);
        assert!((aces_fit(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn aces_fit_keeps_the_midtone_close_to_unity() {
        assert!((aces_fit(0.18) - 0.1706).abs() < 0.002);
    }

    #[test]
    fn aces_fit_stays_monotonic() {
        let mut previous = aces_fit(0.0);
        let mut value = 0.05;
        while value <= 4.0 {
            let current = aces_fit(value);
            assert!(
                current >= previous,
                "the tonemap curve fell from {previous} to {current} at {value}"
            );
            previous = current;
            value += 0.05;
        }
    }

    #[test]
    fn tonemap_applies_the_exposure_before_the_curve() {
        assert_eq!(tonemap([0.5, 0.5, 0.5], 1.0), [aces_fit(0.5); 3]);
        assert_eq!(tonemap([0.5, 0.5, 0.5], 2.0), [aces_fit(1.0); 3]);
    }

    #[test]
    fn the_blur_weights_sum_to_one() {
        let tail: f32 = BLUR_WEIGHTS[1..].iter().sum();
        assert!((BLUR_WEIGHTS[0] + 2.0 * tail - 1.0).abs() < 1e-5);
    }

    #[test]
    fn the_post_params_fill_the_uniform_buffer_exactly() {
        assert_eq!(
            std::mem::size_of::<PostParams>(),
            POST_PARAMS_SIZE as usize,
            "the uniform struct and the shader struct must agree on their size"
        );
    }
}
