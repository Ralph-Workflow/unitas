use super::VERTEX_STRIDE;

pub(super) const SHADOW_SHADER_SOURCE: &str = r"
struct ShadowCascade {
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> cascade: ShadowCascade;

@vertex
fn vs_shadow_instanced(
    @location(0) position: vec3<f32>,
    @location(5) model0: vec4<f32>,
    @location(6) model1: vec4<f32>,
    @location(7) model2: vec4<f32>,
    @location(8) model3: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(model0, model1, model2, model3);
    let world = model * vec4<f32>(position, 1.0);
    return cascade.light_view_proj * world;
}
";

pub(super) const SHADER_SOURCE: &str = r"
struct GpuLightUniform {
    pos_range: vec4<f32>,
    dir_kind: vec4<f32>,
    color_intensity: vec4<f32>,
    spot_params: vec4<f32>,
};

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    camera_pos: vec4<f32>,
    shadow_params: vec4<f32>,
    ambient: vec4<f32>,
    lights: array<GpuLightUniform, 8>,
    ambient_sky: vec4<f32>,
    ambient_equator: vec4<f32>,
    ambient_ground: vec4<f32>,
    fog_params: vec4<f32>,
    fog_color: vec4<f32>,
    fog_range: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_sun: vec4<f32>,
    sky_sun_color: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    shadow_cascade_vps: array<mat4x4<f32>, 4>,
    shadow_cascade_uv_rects: array<vec4<f32>, 4>,
    shadow_cascade_splits: vec4<f32>,
    shadow_camera_forward: vec4<f32>,
};

struct InstanceData {
    model: mat4x4<f32>,
    color: vec4<f32>,
    flags: vec4<f32>,
    uv_rect: vec4<f32>,
};

struct MaterialParams {
    params: vec4<f32>,
};

struct Light2DUniform {
    color_intensity: vec4<f32>,
    position_radius: vec4<f32>,
    direction_angles: vec4<f32>,
    kind: vec4<f32>,
};

struct Lights2D {
    count: vec4<f32>,
    lights: array<Light2DUniform, 16>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var<uniform> lights_2d: Lights2D;
@group(1) @binding(0) var<uniform> inst: InstanceData;
@group(2) @binding(0) var albedo_tex: texture_2d<f32>;
@group(2) @binding(1) var normal_tex: texture_2d<f32>;
@group(2) @binding(2) var emissive_tex: texture_2d<f32>;
@group(2) @binding(3) var material_sampler: sampler;
@group(2) @binding(4) var<uniform> material: MaterialParams;
@group(3) @binding(0) var shadow_tex: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;

struct InstancedInputs {
    @location(10) @interpolate(flat) object_id: u32,
    @location(11) uv_rect: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) world_pos: vec3<f32>,
    @location(5) alpha: f32,
    @location(6) @interpolate(flat) instance_object_id: u32,
};

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) vcolor: vec4<f32>,
) -> VertexOut {
    var out: VertexOut;
    let world = inst.model * vec4<f32>(position, 1.0);
    out.clip_position = globals.view_proj * world;
    let transformed = (inst.model * vec4<f32>(normal, 0.0)).xyz;
    let len = length(transformed);
    out.normal = select(vec3<f32>(0.0, 0.0, 0.0), transformed / len, len > 1e-8);
    out.tangent = (inst.model * vec4<f32>(tangent, 0.0)).xyz;
    out.color = inst.color.rgb * vcolor.rgb;
    out.uv = inst.uv_rect.xy + uv * inst.uv_rect.zw;
    out.world_pos = world.xyz;
    out.alpha = inst.color.a * vcolor.a;
    return out;
}

@vertex
fn vs_main_instanced(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec3<f32>,
    @location(5) model0: vec4<f32>,
    @location(6) model1: vec4<f32>,
    @location(7) model2: vec4<f32>,
    @location(8) model3: vec4<f32>,
    @location(9) instance_color: vec4<f32>,
    inst_inputs: InstancedInputs,
) -> VertexOut {
    var out: VertexOut;
    let model = mat4x4<f32>(model0, model1, model2, model3);
    let world = model * vec4<f32>(position, 1.0);
    out.clip_position = globals.view_proj * world;
    let transformed = (model * vec4<f32>(normal, 0.0)).xyz;
    let len = length(transformed);
    out.normal = select(vec3<f32>(0.0, 0.0, 0.0), transformed / len, len > 1e-8);
    out.tangent = (model * vec4<f32>(tangent, 0.0)).xyz;
    out.color = instance_color.rgb;
    out.uv = inst_inputs.uv_rect.xy + uv * inst_inputs.uv_rect.zw;
    out.world_pos = world.xyz;
    out.alpha = instance_color.a;
    out.instance_object_id = inst_inputs.object_id;
    return out;
}

fn shadow_visibility(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    if (globals.shadow_params.x < 0.5) {
        return 1.0;
    }
    let cascade_count = u32(round(globals.shadow_camera_forward.w));
    if (cascade_count < 1u) {
        return 1.0;
    }
    let splits = globals.shadow_cascade_splits;
    let view_depth = dot(world_pos - globals.camera_pos.xyz, globals.shadow_camera_forward.xyz);
    if (view_depth < 0.0) {
        return 1.0;
    }
    var max_split = splits.x;
    if (cascade_count > 1u) {
        max_split = splits.y;
    }
    if (cascade_count > 2u) {
        max_split = splits.z;
    }
    if (cascade_count > 3u) {
        max_split = splits.w;
    }
    if (view_depth > max_split) {
        return 1.0;
    }
    var cascade_index = cascade_count - 1u;
    if (view_depth <= splits.x) {
        cascade_index = 0u;
    } else if (view_depth <= splits.y && cascade_count > 1u) {
        cascade_index = 1u;
    } else if (view_depth <= splits.z && cascade_count > 2u) {
        cascade_index = 2u;
    }
    let vp0 = globals.shadow_cascade_vps[0];
    let vp1 = globals.shadow_cascade_vps[1];
    let vp2 = globals.shadow_cascade_vps[2];
    let vp3 = globals.shadow_cascade_vps[3];
    var light_vp = vp0;
    if (cascade_index == 1u) {
        light_vp = vp1;
    } else if (cascade_index == 2u) {
        light_vp = vp2;
    } else if (cascade_index == 3u) {
        light_vp = vp3;
    }
    let light_clip = light_vp * vec4<f32>(world_pos, 1.0);
    if (light_clip.w <= 0.0) {
        return 1.0;
    }
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let rect0 = globals.shadow_cascade_uv_rects[0];
    let rect1 = globals.shadow_cascade_uv_rects[1];
    let rect2 = globals.shadow_cascade_uv_rects[2];
    let rect3 = globals.shadow_cascade_uv_rects[3];
    var rect = rect0;
    if (cascade_index == 1u) {
        rect = rect1;
    } else if (cascade_index == 2u) {
        rect = rect2;
    } else if (cascade_index == 3u) {
        rect = rect3;
    }
    let atlas_uv = rect.xy + uv * rect.zw;
    let cos_theta = clamp(dot(normal, globals.light_dir.xyz), 0.0, 1.0);
    let bias = max(0.005 * (1.0 - cos_theta), globals.shadow_params.w);
    let depth = ndc.z - bias;
    let texel = globals.shadow_params.z;
    let min_uv = rect.xy + vec2<f32>(0.5 * texel);
    let max_uv = rect.xy + rect.zw - vec2<f32>(0.5 * texel);
    var sum = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let offset = vec2<f32>(f32(dx), f32(dy)) * texel;
            let tap = clamp(atlas_uv + offset, min_uv, max_uv);
            sum = sum + textureSampleCompareLevel(shadow_tex, shadow_sampler, tap, depth);
        }
    }
    let center = textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(atlas_uv, min_uv, max_uv), depth);
    return select(center, sum / 9.0, globals.shadow_params.y >= 0.5);
}

fn ambient_color(n: vec3<f32>) -> vec3<f32> {
    if (globals.ambient_sky.w < 0.5) {
        return globals.ambient.rgb;
    }
    let t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let lower = mix(globals.ambient_ground.rgb, globals.ambient_equator.rgb, clamp(t * 2.0, 0.0, 1.0));
    let upper = mix(globals.ambient_equator.rgb, globals.ambient_sky.rgb, clamp(t * 2.0 - 1.0, 0.0, 1.0));
    return mix(lower, upper, step(0.5, t));
}

fn apply_fog(color: vec3<f32>, world_pos: vec3<f32>) -> vec3<f32> {
    if (globals.fog_params.x < 0.5) {
        return color;
    }
    let dist = length(world_pos - globals.camera_pos.xyz);
    let kind = globals.fog_params.y;
    var factor = 1.0;
    if (kind < 0.5) {
        let start = globals.fog_range.x;
        let end = globals.fog_range.y;
        factor = clamp((end - dist) / max(end - start, 1e-5), 0.0, 1.0);
    } else if (kind < 1.5) {
        factor = exp(-globals.fog_params.z * dist);
    } else {
        let scaled = globals.fog_params.z * dist;
        factor = exp(-scaled * scaled);
    }
    return mix(globals.fog_color.rgb, color, factor);
}

const PI: f32 = 3.141592653589793;

fn distribution_ggx(n_dot_h: f32, alpha: f32) -> f32 {
    let a_squared = alpha * alpha;
    let denom = n_dot_h * n_dot_h * (a_squared - 1.0) + 1.0;
    return a_squared / max(PI * denom * denom, 1e-8);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    let g_v = n_dot_v / max(n_dot_v * (1.0 - k) + k, 1e-8);
    let g_l = n_dot_l / max(n_dot_l * (1.0 - k) + k, 1e-8);
    return g_v * g_l;
}

fn fresnel_schlick(h_dot_v: f32, f0: vec3<f32>) -> vec3<f32> {
    let factor = pow(clamp(1.0 - h_dot_v, 0.0, 1.0), 5.0);
    return f0 + (vec3<f32>(1.0) - f0) * factor;
}

fn direct_radiance(
    n: vec3<f32>,
    view_dir: vec3<f32>,
    light_dir: vec3<f32>,
    light_color: vec3<f32>,
    intensity: f32,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
) -> vec3<f32> {
    let half_sum = light_dir + view_dir;
    let half_len = length(half_sum);
    let half_dir = select(view_dir, half_sum / half_len, half_len > 1e-8);
    let n_dot_l = max(dot(n, light_dir), 0.0);
    let n_dot_v = max(dot(n, view_dir), 0.0);
    let n_dot_h = max(dot(n, half_dir), 0.0);
    let h_dot_v = max(dot(half_dir, view_dir), 0.0);
    let alpha = roughness * roughness;
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let distribution = distribution_ggx(n_dot_h, alpha);
    let geometry = geometry_smith(n_dot_v, n_dot_l, roughness);
    let fresnel = fresnel_schlick(h_dot_v, f0);
    let specular = (distribution * geometry * fresnel) / max(4.0 * n_dot_v * n_dot_l, 1e-5);
    let k_d = (vec3<f32>(1.0) - fresnel) * (1.0 - metallic);
    return (k_d * albedo + PI * specular) * light_color * intensity * n_dot_l;
}

fn surface_color(vs_out: VertexOut) -> vec3<f32> {
    let n_len = length(vs_out.normal);
    var n = select(vec3<f32>(0.0, 0.0, 0.0), vs_out.normal / n_len, n_len > 1e-8);
    let t_len = length(vs_out.tangent);
    if (t_len > 1e-4 && n_len > 1e-8) {
        var t = vs_out.tangent / t_len;
        t = normalize(t - n * dot(n, t));
        let b = cross(n, t);
        let nm = textureSample(normal_tex, material_sampler, vs_out.uv).xyz * 2.0 - 1.0;
        n = normalize(t * nm.x + b * nm.y + n * nm.z);
    }
    let albedo = textureSample(albedo_tex, material_sampler, vs_out.uv).rgb * vs_out.color;
    let emissive = textureSample(emissive_tex, material_sampler, vs_out.uv).rgb;
    let metallic = material.params.x;
    let smoothness = material.params.y;
    let roughness = clamp(1.0 - smoothness, 0.045, 1.0);
    let view_dir = normalize(globals.camera_pos.xyz - vs_out.world_pos);
    let shadow = shadow_visibility(vs_out.world_pos, n);
    var shade = (globals.light_color.w + ambient_color(n)) * albedo
        + direct_radiance(
            n,
            view_dir,
            globals.light_dir.xyz,
            globals.light_color.rgb,
            globals.light_dir.w,
            albedo,
            metallic,
            roughness,
        ) * shadow;
    let light_count = u32(round(globals.ambient.w));
    for (var i: u32 = 0u; i < 8u; i = i + 1u) {
        if (i >= light_count) {
            break;
        }
        let gl = globals.lights[i];
        let kind = gl.dir_kind.w;
        var l_dir = gl.dir_kind.xyz;
        var atten = 1.0;
        if (kind >= 0.5) {
            let to_light = gl.pos_range.xyz - vs_out.world_pos;
            let dist = length(to_light);
            let range = gl.pos_range.w;
            if (range <= 0.0 || dist >= range) {
                atten = 0.0;
            } else {
                l_dir = select(vec3<f32>(0.0, 1.0, 0.0), to_light / dist, dist > 1e-8);
                let norm_dist = clamp(dist / range, 0.0, 1.0);
                let falloff = 1.0 - norm_dist * norm_dist;
                atten = falloff * falloff;
                if (kind >= 1.5) {
                    let cos_theta = dot(l_dir, gl.dir_kind.xyz);
                    let cos_outer = gl.spot_params.x;
                    let cos_inner = max(gl.spot_params.y, cos_outer + 1e-5);
                    let spot_t = clamp((cos_theta - cos_outer) / (cos_inner - cos_outer), 0.0, 1.0);
                    atten = atten * spot_t * spot_t;
                }
            }
        }
        if (atten > 0.0 && gl.color_intensity.w > 0.0) {
            shade = shade + direct_radiance(
                n,
                view_dir,
                l_dir,
                gl.color_intensity.rgb,
                gl.color_intensity.w,
                albedo,
                metallic,
                roughness,
            ) * atten;
        }
    }
    return apply_fog(shade + emissive, vs_out.world_pos);
}

@fragment
fn fs_lit(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(surface_color(vs_out), vs_out.alpha);
}

@fragment
fn fs_unlit(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(apply_fog(vs_out.color, vs_out.world_pos), vs_out.alpha);
}

@fragment
fn fs_lit_instanced(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(surface_color(vs_out), vs_out.alpha);
}

@fragment
fn fs_unlit_instanced(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(apply_fog(vs_out.color, vs_out.world_pos), vs_out.alpha);
}

@fragment
fn fs_lit_instanced_additive(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(surface_color(vs_out) * vs_out.alpha, vs_out.alpha);
}

@fragment
fn fs_unlit_instanced_additive(vs_out: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(apply_fog(vs_out.color, vs_out.world_pos) * vs_out.alpha, vs_out.alpha);
}

fn sprite_light(world_xy: vec2<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    let count = u32(round(lights_2d.count.x));
    for (var index: u32 = 0u; index < 16u; index = index + 1u) {
        if (index >= count) {
            break;
        }
        let source = lights_2d.lights[index];
        let intensity = source.color_intensity.w;
        if (intensity <= 0.0) {
            continue;
        }
        if (source.kind.x < 0.5) {
            light = light + source.color_intensity.rgb * intensity;
            continue;
        }
        let to_light = source.position_radius.xy - world_xy;
        let distance = length(to_light);
        let inner = source.position_radius.z;
        let outer = source.position_radius.w;
        var falloff = 0.0;
        if (distance <= inner) {
            falloff = 1.0;
        } else if (outer > inner && distance < outer) {
            falloff = 1.0 - (distance - inner) / (outer - inner);
        }
        if (source.kind.x >= 1.5) {
            let to_fragment = -to_light;
            let span = length(to_fragment);
            let facing = select(0.0, dot(to_fragment / span, source.direction_angles.xy), span > 1e-8);
            let cos_outer = cos(radians(source.direction_angles.w));
            let cos_inner = cos(radians(source.direction_angles.z));
            var cone = 0.0;
            if (facing >= cos_outer) {
                cone = clamp((facing - cos_outer) / max(cos_inner - cos_outer, 1e-5), 0.0, 1.0);
            }
            falloff = falloff * cone;
        }
        light = light + source.color_intensity.rgb * (intensity * falloff);
    }
    return light;
}

@fragment
fn fs_sprite(vs_out: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(albedo_tex, material_sampler, vs_out.uv);
    let light = sprite_light(vs_out.world_pos.xy);
    return vec4<f32>(texel.rgb * vs_out.color * (vec3<f32>(1.0) + light), texel.a * vs_out.alpha);
}

struct CaptureOut {
    @location(0) color: vec4<f32>,
    @location(1) id: u32,
};

@fragment
fn fs_capture_lit(vs_out: VertexOut) -> CaptureOut {
    var out: CaptureOut;
    out.color = vec4<f32>(surface_color(vs_out), 1.0);
    out.id = u32(round(inst.flags.x));
    return out;
}

@fragment
fn fs_capture_unlit(vs_out: VertexOut) -> CaptureOut {
    var out: CaptureOut;
    out.color = vec4<f32>(apply_fog(vs_out.color, vs_out.world_pos), 1.0);
    out.id = u32(round(inst.flags.x));
    return out;
}

@fragment
fn fs_capture_lit_instanced(vs_out: VertexOut) -> CaptureOut {
    var out: CaptureOut;
    out.color = vec4<f32>(surface_color(vs_out), 1.0);
    out.id = vs_out.instance_object_id;
    return out;
}

@fragment
fn fs_capture_unlit_instanced(vs_out: VertexOut) -> CaptureOut {
    var out: CaptureOut;
    out.color = vec4<f32>(apply_fog(vs_out.color, vs_out.world_pos), 1.0);
    out.id = vs_out.instance_object_id;
    return out;
}

@fragment
fn fs_capture_sprite(vs_out: VertexOut) -> CaptureOut {
    var out: CaptureOut;
    let texel = textureSample(albedo_tex, material_sampler, vs_out.uv);
    let light = sprite_light(vs_out.world_pos.xy);
    out.color = vec4<f32>(texel.rgb * vs_out.color * (vec3<f32>(1.0) + light), texel.a * vs_out.alpha);
    out.id = 0u;
    return out;
}

struct SkyboxOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) ray: vec3<f32>,
};

@vertex
fn vs_skybox(@builtin(vertex_index) index: u32) -> SkyboxOut {
    var out: SkyboxOut;
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    out.clip_position = vec4<f32>(x, y, 1.0, 1.0);
    let far = globals.inv_view_proj * vec4<f32>(x, y, 1.0, 1.0);
    out.ray = far.xyz / far.w - globals.camera_pos.xyz;
    return out;
}

@group(1) @binding(0) var skybox_cube: texture_cube<f32>;
@group(1) @binding(1) var skybox_sampler: sampler;
@group(1) @binding(2) var<uniform> skybox_params: vec4<f32>;

@fragment
fn fs_skybox(sky: SkyboxOut) -> @location(0) vec4<f32> {
    let dir = normalize(sky.ray);
    if skybox_params.x > 0.5 {
        return textureSample(skybox_cube, skybox_sampler, dir);
    }
    let height = clamp(dir.y, -1.0, 1.0);
    var color = mix(globals.sky_horizon.rgb, globals.sky_zenith.rgb, clamp(height, 0.0, 1.0));
    color = mix(color, globals.sky_horizon.rgb * 0.5, clamp(-height, 0.0, 1.0));
    let disc = pow(max(dot(dir, globals.sky_sun.xyz), 0.0), 900.0);
    color = color + globals.sky_sun_color.rgb * (disc * globals.sky_sun.w);
    return vec4<f32>(color, 1.0);
}
";

pub(super) const POST_SHADER_SOURCE: &str = r"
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
    color_filter: vec4<f32>,
    lift: vec4<f32>,
    gamma: vec4<f32>,
    gain: vec4<f32>,
};
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<uniform> params: PostParams;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
struct PostVertex {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_post(@builtin(vertex_index) index: u32) -> PostVertex {
    var out: PostVertex;
    let corner = f32(index);
    // The full screen triangle covers the whole clip square: (-1,-1), (3,-1)
    // and (-1,3). A triangle built from (3,3) instead leaves the upper left
    // half of every post processed frame unwritten.
    let x = select(-1.0, 3.0, corner == 1.0);
    let y = select(-1.0, 3.0, corner == 2.0);
    out.clip_position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}
fn aces_fit_raw(value: f32) -> f32 {
    let numerator = value * (value + 0.0245786) - 0.000090537;
    let denominator = value * (0.983729 * value + 0.432951) + 0.238081;
    return numerator / denominator;
}
fn aces_fit(value: f32) -> f32 {
    return max(0.0, aces_fit_raw(value) / aces_fit_raw(1.0));
}
fn neutral_tonemap(value: f32) -> f32 {
    return value / (1.0 + value);
}
fn tone_curve(color: vec3<f32>) -> vec3<f32> {
    if (params.tonemap_mode < 1.5) {
        return vec3<f32>(
            neutral_tonemap(color.r),
            neutral_tonemap(color.g),
            neutral_tonemap(color.b)
        );
    }
    return vec3<f32>(aces_fit(color.r), aces_fit(color.g), aces_fit(color.b));
}
fn white_balance_scale(temperature: f32, tint: f32) -> vec3<f32> {
    let warm = temperature * 0.1;
    let green = tint * 0.1;
    return vec3<f32>(
        (1.0 + warm) * (1.0 - 0.5 * green),
        1.0 + green,
        (1.0 - warm) * (1.0 - 0.5 * green)
    );
}
fn lift_gamma_gain(color: vec3<f32>) -> vec3<f32> {
    let value = max(params.lift.rgb * color * params.gain.rgb, vec3<f32>(0.0, 0.0, 0.0));
    return pow(value, vec3<f32>(1.0, 1.0, 1.0) / max(params.gamma.rgb, vec3<f32>(0.0001, 0.0001, 0.0001)));
}
fn colour_adjust(color: vec3<f32>) -> vec3<f32> {
    var value = color * white_balance_scale(params.white_balance_temperature, params.white_balance_tint);
    value = value * params.color_filter.rgb;
    value = value * params.post_exposure;
    value = (value - vec3<f32>(0.5, 0.5, 0.5)) * params.contrast + vec3<f32>(0.5, 0.5, 0.5);
    return lift_gamma_gain(value);
}
fn vignette_factor(uv: vec2<f32>) -> f32 {
    let delta = uv * 2.0 - vec2<f32>(1.0, 1.0);
    let distance = length(delta);
    let edge = 1.0 - clamp(params.vignette_smoothness, 0.0, 1.0);
    let t = clamp((distance - edge) / max(1.0 - edge, 0.0001), 0.0, 1.0);
    return 1.0 - params.vignette_intensity * (t * t * (3.0 - 2.0 * t));
}
@fragment
fn fs_bright(vertex: PostVertex) -> @location(0) vec4<f32> {
    let color = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (luma <= params.threshold) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(color, 1.0);
}
fn blur_sample(uv: vec2<f32>) -> vec3<f32> {
    let step = vec2<f32>(params.direction_x * params.texel_x, params.direction_y * params.texel_y);
    var sum = textureSampleLevel(source_tex, source_sampler, uv, 0.0).rgb * 0.22702703;
    sum = sum + (textureSampleLevel(source_tex, source_sampler, uv + step, 0.0).rgb
        + textureSampleLevel(source_tex, source_sampler, uv - step, 0.0).rgb) * 0.1945946;
    sum = sum + (textureSampleLevel(source_tex, source_sampler, uv + step * 2.0, 0.0).rgb
        + textureSampleLevel(source_tex, source_sampler, uv - step * 2.0, 0.0).rgb) * 0.12162162;
    sum = sum + (textureSampleLevel(source_tex, source_sampler, uv + step * 3.0, 0.0).rgb
        + textureSampleLevel(source_tex, source_sampler, uv - step * 3.0, 0.0).rgb) * 0.05405405;
    sum = sum + (textureSampleLevel(source_tex, source_sampler, uv + step * 4.0, 0.0).rgb
        + textureSampleLevel(source_tex, source_sampler, uv - step * 4.0, 0.0).rgb) * 0.01621622;
    return sum;
}
@fragment
fn fs_blur(vertex: PostVertex) -> @location(0) vec4<f32> {
    return vec4<f32>(blur_sample(vertex.uv), 1.0);
}
@fragment
fn fs_colour(vertex: PostVertex) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    return vec4<f32>(colour_adjust(scene), 1.0);
}
@fragment
fn fs_composite(vertex: PostVertex) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    let bloom = textureSampleLevel(bloom_tex, source_sampler, vertex.uv, 0.0).rgb;
    let color = (scene + bloom * params.intensity) * params.exposure;
    return vec4<f32>(color, 1.0);
}
@fragment
fn fs_tonemap(vertex: PostVertex) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    let bloom = textureSampleLevel(bloom_tex, source_sampler, vertex.uv, 0.0).rgb;
    let color = (scene + bloom * params.intensity) * params.exposure;
    return vec4<f32>(tone_curve(color), 1.0);
}
@fragment
fn fs_vignette(vertex: PostVertex) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    return vec4<f32>(scene * vignette_factor(vertex.uv), 1.0);
}
@fragment
fn fs_copy(vertex: PostVertex) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0).rgb;
    return vec4<f32>(scene, 1.0);
}
";
pub(super) const ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 12,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 24,
        shader_location: 2,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 32,
        shader_location: 3,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 44,
        shader_location: 4,
    },
];

pub(super) const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: VERTEX_STRIDE,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &ATTRIBUTES,
};

pub(super) const MESH_INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 7] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 0,
        shader_location: 5,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 16,
        shader_location: 6,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 32,
        shader_location: 7,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 48,
        shader_location: 8,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 64,
        shader_location: 9,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 80,
        shader_location: 10,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: 96,
        shader_location: 11,
    },
];

pub(super) const MESH_INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> =
    wgpu::VertexBufferLayout {
        array_stride: 112,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &MESH_INSTANCE_ATTRIBUTES,
    };

#[cfg(test)]
mod tests {
    use super::{
        ATTRIBUTES, MESH_INSTANCE_ATTRIBUTES, MESH_INSTANCE_LAYOUT, SHADER_SOURCE,
        SHADOW_SHADER_SOURCE,
    };

    fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let from = source.find(start).map_or(0, |index| index);
        let rest = &source[from..];
        let to = rest.find(end).map_or(rest.len(), |index| index);
        &rest[..to]
    }

    #[test]
    fn instance_attributes_keep_their_record_layout() {
        let locations: Vec<u32> = MESH_INSTANCE_ATTRIBUTES
            .iter()
            .map(|attribute| attribute.shader_location)
            .collect();
        let offsets: Vec<u64> = MESH_INSTANCE_ATTRIBUTES
            .iter()
            .map(|attribute| attribute.offset)
            .collect();
        assert_eq!(locations, vec![5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(offsets, vec![0, 16, 32, 48, 64, 80, 96]);
        assert_eq!(MESH_INSTANCE_LAYOUT.array_stride, 112);
        assert_eq!(
            MESH_INSTANCE_LAYOUT.step_mode,
            wgpu::VertexStepMode::Instance
        );
    }

    #[test]
    fn every_vertex_attribute_stays_within_the_device_limit() {
        let limit = 16u32;
        let locations: Vec<u32> = ATTRIBUTES
            .iter()
            .chain(MESH_INSTANCE_ATTRIBUTES.iter())
            .map(|attribute| attribute.shader_location)
            .collect();
        assert!(
            locations.iter().all(|location| *location < limit),
            "a vertex attribute must sit below the limit of {limit} locations, {locations:?}"
        );
        assert!(
            locations.len() <= limit as usize,
            "the pipeline must not bind more attributes than the limit of {limit}, {locations:?}"
        );
    }

    #[test]
    fn instance_locations_do_not_overlap_vertex_locations() {
        let vertex: Vec<u32> = ATTRIBUTES
            .iter()
            .map(|attribute| attribute.shader_location)
            .collect();
        let instance: Vec<u32> = MESH_INSTANCE_ATTRIBUTES
            .iter()
            .map(|attribute| attribute.shader_location)
            .collect();
        assert!(
            !instance.iter().any(|location| vertex.contains(location)),
            "instance locations {instance:?} overlap vertex locations {vertex:?}"
        );
    }

    #[test]
    fn wgsl_reads_the_instance_locations() {
        let shadow = SHADOW_SHADER_SOURCE;
        assert!(shadow.contains("@location(5) model0: vec4<f32>"));
        assert!(shadow.contains("@location(6) model1: vec4<f32>"));
        assert!(shadow.contains("@location(7) model2: vec4<f32>"));
        assert!(shadow.contains("@location(8) model3: vec4<f32>"));
        assert!(!shadow.contains("@location(10)"));
        assert!(!shadow.contains("InstancedInputs"));

        let main = section(
            SHADER_SOURCE,
            "fn vs_main_instanced(",
            "fn shadow_visibility(",
        );
        assert!(main.contains("@location(5) model0: vec4<f32>"));
        assert!(main.contains("@location(6) model1: vec4<f32>"));
        assert!(main.contains("@location(7) model2: vec4<f32>"));
        assert!(main.contains("@location(8) model3: vec4<f32>"));
        assert!(main.contains("@location(9) instance_color: vec4<f32>"));
        assert!(main.contains("inst_inputs: InstancedInputs,"));

        let inputs = section(
            SHADER_SOURCE,
            "struct InstancedInputs {",
            "struct VertexOut {",
        );
        assert!(inputs.contains("@location(10) @interpolate(flat) object_id: u32"));
        assert!(inputs.contains("@location(11) uv_rect: vec4<f32>"));
    }
}
