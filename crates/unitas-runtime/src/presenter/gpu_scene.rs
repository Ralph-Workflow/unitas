use std::collections::HashMap;
use std::sync::OnceLock;

use unitas_core::{EntityId, Transform, rotate_vector};
use unitas_physics::terrain::{InstancedDetailBatch, InstancedTreeBatch, TerrainInstancedDrawData};
use unitas_render::{
    BlendMode, DEFAULT_MATERIAL, FULL_UV_RECT, GpuMaterialInstance, Image, Mat4, Material, Mesh,
    MeshAttributes, PARTICLE_MATERIAL, ShadowCastingMode, Vec3, cull::Aabb, cull::Frustum,
    particle_quad,
};

use crate::Runtime;
use crate::particles::ParticleDrawItem;
use crate::runtime::RenderMaterial;

use super::{transform_to_mat4, view_matrix_from_transform};

const TREE_COLOR: [f32; 3] = [0.24, 0.42, 0.16];
const GRASS_COLOR: [f32; 3] = [0.3, 0.6, 0.2];

#[derive(Debug, Clone, PartialEq)]
pub struct GpuMeshBinding {
    pub entity: Option<EntityId>,
    pub mesh: Mesh,
    pub attributes: Option<MeshAttributes>,
    pub model: Mat4,
    pub color: [f32; 3],
    pub material: Option<Material>,
    /// The handle of the runtime material this binding draws, so a change
    /// of that material refreshes this slot alone.
    pub material_handle: Option<u64>,
    pub lit: bool,
    pub enabled: bool,
    pub shadow_casting_mode: ShadowCastingMode,
    /// The transforms of an instanced draw: the mesh of the binding draws
    /// once per transform, so one batch carries a whole terrain patch.
    pub instance_transforms: Vec<Mat4>,
}

impl GpuMeshBinding {
    pub fn for_entity(entity: EntityId, mesh: Mesh, color: [f32; 3], lit: bool) -> Self {
        Self {
            entity: Some(entity),
            mesh,
            attributes: None,
            model: Mat4::identity(),
            color,
            material: None,
            material_handle: None,
            lit,
            enabled: true,
            shadow_casting_mode: ShadowCastingMode::On,
            instance_transforms: Vec::new(),
        }
    }

    pub fn standalone(mesh: Mesh, model: Mat4, color: [f32; 3], lit: bool) -> Self {
        Self {
            entity: None,
            mesh,
            attributes: None,
            model,
            color,
            material: None,
            material_handle: None,
            lit,
            enabled: true,
            shadow_casting_mode: ShadowCastingMode::On,
            instance_transforms: Vec::new(),
        }
    }

    /// The binding of a scene renderer: the mesh it draws, the texture
    /// coordinates it draws it with and the material it draws it in.
    pub fn for_scene(
        entity: EntityId,
        mesh: Mesh,
        attributes: MeshAttributes,
        color: [f32; 3],
        material: Material,
        material_handle: Option<u64>,
        shadow_casting_mode: ShadowCastingMode,
    ) -> Self {
        Self {
            entity: Some(entity),
            mesh,
            attributes: Some(attributes),
            model: Mat4::identity(),
            color,
            material: Some(material),
            material_handle,
            lit: true,
            enabled: true,
            shadow_casting_mode,
            instance_transforms: Vec::new(),
        }
    }
}

/// The vegetation of the terrains: the batches that draw the trees and the
/// detail patches, with the wind the terrain reports for their instances.
pub(crate) struct TerrainVegetationDraw {
    pub draw_data: TerrainInstancedDrawData,
    pub tree_wind: HashMap<[u64; 3], [f64; 3]>,
    pub detail_wind: HashMap<[u64; 3], [f64; 3]>,
    pub detail_colors: Vec<[f64; 3]>,
}

/// The key a world position takes in the wind maps, so a position finds the
/// wind the terrain reported for it.
pub(crate) const fn position_key(position: [f64; 3]) -> [u64; 3] {
    [
        position[0].to_bits(),
        position[1].to_bits(),
        position[2].to_bits(),
    ]
}

pub fn collect_gpu_material_instances_from<'b>(
    meshes: &'b [GpuMeshBinding],
    models: &[Option<Mat4>],
    runtime: &'b Runtime,
) -> Vec<GpuMaterialInstance<'b>> {
    collect_gpu_material_instances_for_culling_mask(meshes, models, runtime, u32::MAX)
}

pub fn collect_gpu_material_instances_for_culling_mask<'b>(
    meshes: &'b [GpuMeshBinding],
    models: &[Option<Mat4>],
    runtime: &'b Runtime,
    culling_mask: u32,
) -> Vec<GpuMaterialInstance<'b>> {
    let mut instances = instances_for_bindings(meshes, models, runtime, culling_mask);
    instances.extend(particle_and_trail_instances(runtime));
    instances
}

/// The instances of the given bindings alone, so a caller that stages its
/// own bindings draws them without the particle and trail instances of the
/// scene.
pub(super) fn instances_for_bindings<'b>(
    meshes: &'b [GpuMeshBinding],
    models: &[Option<Mat4>],
    runtime: &'b Runtime,
    culling_mask: u32,
) -> Vec<GpuMaterialInstance<'b>> {
    let mut instances = Vec::with_capacity(meshes.len());
    for (index, entry) in meshes.iter().enumerate() {
        if !entry.enabled {
            continue;
        }
        if culling_mask != u32::MAX
            && let Some(entity) = entry.entity
        {
            let layer = runtime.entity_layer(entity);
            if layer < 32 && (culling_mask & (1u32 << layer)) == 0 {
                continue;
            }
        }
        if !entry.instance_transforms.is_empty() {
            for transform in &entry.instance_transforms {
                instances.push(GpuMaterialInstance {
                    mesh: &entry.mesh,
                    attributes: entry.attributes.as_ref(),
                    model: *transform,
                    color: [entry.color[0], entry.color[1], entry.color[2], 1.0],
                    material: entry.material.as_ref().unwrap_or(&DEFAULT_MATERIAL),
                    uv_rect: FULL_UV_RECT,
                    shadow_casting_mode: entry.shadow_casting_mode,
                });
            }
            continue;
        }
        let model = match entry.entity {
            Some(_) => match models.get(index).copied().flatten() {
                Some(model) => model,
                None => continue,
            },
            None => entry.model,
        };
        instances.push(GpuMaterialInstance {
            mesh: &entry.mesh,
            attributes: entry.attributes.as_ref(),
            model,
            color: [entry.color[0], entry.color[1], entry.color[2], 1.0],
            material: entry.material.as_ref().unwrap_or(&DEFAULT_MATERIAL),
            uv_rect: FULL_UV_RECT,
            shadow_casting_mode: entry.shadow_casting_mode,
        });
    }
    instances
}

/// The particle and trail instances of the scene, which draw with the
/// camera axes of the frame.
fn particle_and_trail_instances(runtime: &Runtime) -> Vec<GpuMaterialInstance<'_>> {
    let mut instances = Vec::new();
    let effect_mesh = runtime.effect_mesh();
    let (quad, quad_attributes) = particle_quad();
    let basis = particle_camera_basis(runtime);
    for item in runtime.particle_draw_list() {
        instances.push(GpuMaterialInstance {
            mesh: quad,
            attributes: Some(quad_attributes),
            model: billboard_mat4(item.position, item.size, basis),
            color: item.color,
            material: particle_material_for(runtime, item),
            uv_rect: item.uv_rect,
            shadow_casting_mode: ShadowCastingMode::Off,
        });
    }
    for item in runtime.trail_draw_list() {
        instances.push(GpuMaterialInstance {
            mesh: effect_mesh,
            attributes: None,
            model: effect_model_mat4(item.position, item.width),
            color: [item.color[0], item.color[1], item.color[2], 1.0],
            material: &DEFAULT_MATERIAL,
            uv_rect: FULL_UV_RECT,
            shadow_casting_mode: ShadowCastingMode::Off,
        });
    }
    instances
}

/// The material the particles of a system draw in.
///
/// The material of the system decides the texture and the blend of its
/// particles. A system without a material draws them in the plain particle
/// material, which blends them.
fn particle_material_for<'a>(runtime: &'a Runtime, item: &ParticleDrawItem) -> &'a Material {
    runtime
        .particles
        .system_material(item.entity)
        .unwrap_or(&PARTICLE_MATERIAL)
}

/// The axes of the camera the frame draws with: the right and up axes of its
/// view, and the axis that points away from it.
pub(crate) type CameraBasis = ([f32; 3], [f32; 3], [f32; 3]);

/// The camera axes a particle billboard faces.
pub(crate) fn particle_camera_basis(runtime: &Runtime) -> CameraBasis {
    let transform = runtime
        .scene_camera()
        .and_then(|camera| camera.entity)
        .and_then(|entity| runtime.entity_transform(entity));
    let Some(transform) = transform else {
        return ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    };
    let view = view_matrix_from_transform(&transform);
    (
        [view.get(0, 0), view.get(1, 0), view.get(2, 0)],
        [view.get(0, 1), view.get(1, 1), view.get(2, 1)],
        [view.get(0, 2), view.get(1, 2), view.get(2, 2)],
    )
}

/// The model matrix of a camera-facing quad of the given size.
pub(crate) fn billboard_mat4(position: [f32; 3], size: f32, basis: CameraBasis) -> Mat4 {
    let (right, up, backward) = basis;
    Mat4::from_cols_array([
        right[0] * size,
        right[1] * size,
        right[2] * size,
        0.0,
        up[0] * size,
        up[1] * size,
        up[2] * size,
        0.0,
        backward[0],
        backward[1],
        backward[2],
        0.0,
        position[0],
        position[1],
        position[2],
        1.0,
    ])
}

/// The material the draw call binds: the maps the scene material decoded and
/// the surface floats the shader reads.
pub fn gpu_material_for(material: &RenderMaterial) -> Material {
    Material {
        albedo: material.albedo.clone(),
        normal: material.normal.clone(),
        emissive: emissive_for(material),
        metallic: material.metallic,
        smoothness: material.smoothness,
        alpha: material.color[3],
        blend: if material.color[3] < 1.0 {
            BlendMode::Blend
        } else {
            BlendMode::Opaque
        },
    }
}

/// The emission the shader adds: the emission map tinted with the emission
/// colour of the material, or that colour alone when it has no map.
fn emissive_for(material: &RenderMaterial) -> Option<Image> {
    let color = material.emission_color?;
    match &material.emissive {
        Some(image) => {
            let mut tinted = image.clone();
            for pixel in &mut tinted.pixels {
                for channel in 0..3 {
                    let value = f32::from(pixel[channel]) / 255.0 * color[channel];
                    pixel[channel] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            Some(tinted)
        }
        None => {
            if color[0] <= 0.0 && color[1] <= 0.0 && color[2] <= 0.0 {
                return None;
            }
            let mut image = Image::new(1, 1);
            image.pixels[0] = [
                (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
            Some(image)
        }
    }
}

pub fn effect_model_mat4(position: [f32; 3], size: f32) -> Mat4 {
    let transform = Transform {
        translation: position,
        rotation: unitas_core::IDENTITY_ROTATION,
        scale: [size, size, size],
        parent: None,
        children: Vec::new(),
    };
    transform_to_mat4(&transform)
}

pub fn scene_gpu_meshes(runtime: &Runtime) -> Vec<GpuMeshBinding> {
    let frustum = runtime.staging_frustum();
    scene_gpu_meshes_for_frustum(runtime, frustum.as_ref())
}

pub(crate) fn scene_gpu_meshes_for_frustum(
    runtime: &Runtime,
    frustum: Option<&Frustum>,
) -> Vec<GpuMeshBinding> {
    let mut bindings: Vec<GpuMeshBinding> = runtime
        .scene_renderables()
        .iter()
        .filter(|renderable| runtime.renderable_visible(renderable, frustum))
        .map(|renderable| {
            GpuMeshBinding::for_scene(
                renderable.entity,
                renderable.mesh.clone(),
                renderable.attributes.clone(),
                renderable.color,
                gpu_material_for(renderable.material),
                renderable.material_handle,
                renderable.shadow_casting_mode,
            )
        })
        .collect();
    bindings.extend(terrain_vegetation_bindings(runtime, frustum));
    bindings
}

/// The vegetation the camera sees: the tree batches as billboard cards and
/// the detail batches as grass cards, one instanced draw per batch.
pub(crate) fn terrain_vegetation_bindings(
    runtime: &Runtime,
    frustum: Option<&Frustum>,
) -> Vec<GpuMeshBinding> {
    let draws = runtime.terrain_vegetation_draws();
    if draws.is_empty() {
        return Vec::new();
    }
    let camera = runtime
        .scene_camera()
        .and_then(|camera| camera.entity)
        .and_then(|entity| runtime.entity_transform(entity));
    let camera_position = camera.as_ref().map_or([0.0; 3], |transform| {
        [
            transform.translation[0],
            transform.translation[1],
            transform.translation[2],
        ]
    });
    let camera_yaw = camera.as_ref().map_or(0.0, camera_yaw_of);
    let mut bindings = Vec::new();
    for draw in draws {
        for batch in &draw.draw_data.tree_batches {
            if !batch.billboard_active {
                continue;
            }
            let transforms = tree_card_transforms(
                batch,
                &draw.tree_wind,
                camera_position,
                camera_yaw,
                draw.draw_data.tree_distance,
                frustum,
            );
            if transforms.is_empty() {
                continue;
            }
            bindings.push(vegetation_binding(transforms, TREE_COLOR));
        }
        for batch in &draw.draw_data.detail_batches {
            let transforms = detail_card_transforms(
                batch,
                &draw.detail_wind,
                camera_position,
                camera_yaw,
                draw.draw_data.detail_distance,
                frustum,
            );
            if transforms.is_empty() {
                continue;
            }
            let color = detail_color(&draw.detail_colors, batch.prototype_index);
            bindings.push(vegetation_binding(transforms, color));
        }
    }
    bindings
}

/// The card a tree or a detail patch draws with: a unit quad that stands on
/// the ground it grows from.
fn vegetation_card() -> &'static (Mesh, MeshAttributes) {
    static CARD: OnceLock<(Mesh, MeshAttributes)> = OnceLock::new();
    CARD.get_or_init(|| {
        let positions = [
            [-0.5, 0.0, 0.0],
            [-0.5, 1.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 0.0, 0.0],
        ];
        let normals = [[0.0, 0.0, -1.0]; 4];
        let indices = [0u32, 1, 2, 0, 2, 3];
        let mesh = Mesh::from_buffers(&positions, &normals, &indices);
        let uvs = vec![[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let attributes = mesh.attributes_with_uvs(uvs);
        (mesh, attributes)
    })
}

/// The binding of an instanced vegetation draw: the card, the colour of the
/// vegetation and the transform of every instance of the batch.
fn vegetation_binding(transforms: Vec<Mat4>, color: [f32; 3]) -> GpuMeshBinding {
    let (mesh, attributes) = vegetation_card();
    GpuMeshBinding {
        entity: None,
        mesh: mesh.clone(),
        attributes: Some(attributes.clone()),
        model: Mat4::identity(),
        color,
        material: None,
        material_handle: None,
        lit: true,
        enabled: true,
        shadow_casting_mode: ShadowCastingMode::On,
        instance_transforms: transforms,
    }
}

/// The transforms of the tree instances the camera sees: the card of every
/// tree that stands inside the tree distance and inside the frustum.
fn tree_card_transforms(
    batch: &InstancedTreeBatch,
    wind: &HashMap<[u64; 3], [f64; 3]>,
    camera_position: [f32; 3],
    camera_yaw: f32,
    tree_distance: f64,
    frustum: Option<&Frustum>,
) -> Vec<Mat4> {
    let mut transforms = Vec::new();
    for (index, position) in batch.world_positions.iter().enumerate() {
        let position = wind
            .get(&position_key(*position))
            .copied()
            .unwrap_or(*position);
        let scale = batch.scales.get(index).copied().unwrap_or(1.0);
        let rotation = batch.rotations_y.get(index).copied().unwrap_or(0.0);
        if !within_distance(position, camera_position, tree_distance) {
            continue;
        }
        if !card_visible(position, scale, frustum) {
            continue;
        }
        transforms.push(card_transform(
            position,
            scale,
            camera_yaw + rotation as f32,
        ));
    }
    transforms
}

/// The transforms of the detail instances the camera sees: the grass card of
/// every patch that stands inside the detail distance and inside the frustum.
fn detail_card_transforms(
    batch: &InstancedDetailBatch,
    wind: &HashMap<[u64; 3], [f64; 3]>,
    camera_position: [f32; 3],
    camera_yaw: f32,
    detail_distance: f64,
    frustum: Option<&Frustum>,
) -> Vec<Mat4> {
    let mut transforms = Vec::new();
    for (index, position) in batch.world_positions.iter().enumerate() {
        let position = wind
            .get(&position_key(*position))
            .copied()
            .unwrap_or(*position);
        let scale = batch.scales.get(index).copied().unwrap_or(1.0);
        if !within_distance(position, camera_position, detail_distance) {
            continue;
        }
        if !card_visible(position, scale, frustum) {
            continue;
        }
        transforms.push(card_transform(position, scale, camera_yaw));
    }
    transforms
}

/// The colour a detail prototype draws its grass with.
fn detail_color(colors: &[[f64; 3]], prototype: usize) -> [f32; 3] {
    colors.get(prototype).map_or(GRASS_COLOR, |color| {
        [color[0] as f32, color[1] as f32, color[2] as f32]
    })
}

/// Whether an instance stands close enough to the camera to draw.
fn within_distance(position: [f64; 3], camera: [f32; 3], limit: f64) -> bool {
    let dx = position[0] - f64::from(camera[0]);
    let dy = position[1] - f64::from(camera[1]);
    let dz = position[2] - f64::from(camera[2]);
    (dx * dx + dy * dy + dz * dz).sqrt() <= limit
}

/// Whether the card of an instance falls inside the frustum of the camera.
fn card_visible(position: [f64; 3], scale: f64, frustum: Option<&Frustum>) -> bool {
    let Some(frustum) = frustum else {
        return true;
    };
    let height = (scale as f32).max(0.0);
    let half = height * 0.5;
    let bounds = Aabb {
        min: Vec3::new(
            position[0] as f32 - half,
            position[1] as f32,
            position[2] as f32 - half,
        ),
        max: Vec3::new(
            position[0] as f32 + half,
            position[1] as f32 + height,
            position[2] as f32 + half,
        ),
    };
    frustum.intersects(&bounds)
}

/// The transform of a card: it stands on its position, grows with its scale
/// and turns with its yaw.
fn card_transform(position: [f64; 3], scale: f64, yaw: f32) -> Mat4 {
    let size = (scale as f32).max(0.0);
    let (sin, cos) = yaw.sin_cos();
    Mat4::from_cols_array([
        cos * size,
        0.0,
        -sin * size,
        0.0,
        0.0,
        size,
        0.0,
        0.0,
        sin * size,
        0.0,
        cos * size,
        0.0,
        position[0] as f32,
        position[1] as f32,
        position[2] as f32,
        1.0,
    ])
}

/// The yaw of a camera: the turn its forward direction makes around the up
/// axis, which is the turn a billboard card follows.
fn camera_yaw_of(transform: &Transform) -> f32 {
    let forward = rotate_vector(transform.rotation, [0.0, 0.0, 1.0]);
    forward[0].atan2(forward[2])
}

/// The fraction of the far plane the camera-plane overlay is pulled in by.
///
/// A quad exactly on the far plane shares the depth of the cleared depth
/// buffer, so the depth test drops it and the video never draws.
const FAR_PLANE_INSET: f32 = 0.001;

/// The average colour of a video frame. The capture path draws geometry
/// without materials, so the overlay carries the frame's flat colour for
/// that path; the material path ignores it, because the overlay's albedo is
/// black.
fn average_color(image: &Image) -> [f32; 3] {
    if image.pixels.is_empty() {
        return [0.0; 3];
    }
    let mut sum = [0f64; 3];
    for pixel in &image.pixels {
        for channel in 0..3 {
            sum[channel] += f64::from(pixel[channel]);
        }
    }
    let count = image.pixels.len() as f64;
    [
        (sum[0] / count / 255.0) as f32,
        (sum[1] / count / 255.0) as f32,
        (sum[2] / count / 255.0) as f32,
    ]
}

/// Builds GPU mesh bindings for `CameraFarPlane` video overlays targeting `camera_entity`.
pub fn video_camera_plane_bindings_for_camera(
    runtime: &Runtime,
    camera_entity: Option<EntityId>,
) -> Vec<GpuMeshBinding> {
    let overlays = runtime.video_camera_plane_overlays();
    if overlays.is_empty() {
        return Vec::new();
    }
    let (quad, quad_attributes) = particle_quad();
    let basis = camera_entity
        .and_then(|entity| runtime.entity_transform(entity))
        .map(|transform| {
            let view = view_matrix_from_transform(&transform);
            (
                transform.translation,
                [view.get(0, 0), view.get(1, 0), view.get(2, 0)],
                [view.get(0, 1), view.get(1, 1), view.get(2, 1)],
                [view.get(0, 2), view.get(1, 2), view.get(2, 2)],
            )
        });
    let (cam_pos, right, up, backward) = basis.unwrap_or((
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ));

    let mut bindings = Vec::new();
    for overlay in overlays {
        if let (Some(target_cam), Some(selected_cam)) = (overlay.camera, camera_entity)
            && target_cam != selected_cam
        {
            continue;
        }
        // The quad is pulled in from the far plane and scaled with it, so it
        // still covers the camera frame at the depth it draws at.
        let inset = 1.0 - FAR_PLANE_INSET;
        let distance = overlay.distance * inset;
        let size = [overlay.size[0] * inset, overlay.size[1] * inset];
        let center = [
            cam_pos[0] - backward[0] * distance,
            cam_pos[1] - backward[1] * distance,
            cam_pos[2] - backward[2] * distance,
        ];
        let model = Mat4::from_cols_array([
            right[0] * size[0],
            right[1] * size[0],
            right[2] * size[0],
            0.0,
            up[0] * size[1],
            up[1] * size[1],
            up[2] * size[1],
            0.0,
            backward[0],
            backward[1],
            backward[2],
            0.0,
            center[0],
            center[1],
            center[2],
            1.0,
        ]);
        // The camera-plane overlay is unlit: the video texture is the
        // emissive map of a black surface, so the frame is added at full
        // intensity and the scene lights do not shade it. A material
        // without an albedo binds the renderer's white default, which would
        // add the ambient term to every channel of the frame.
        let material = Material {
            albedo: Some(Image::new(1, 1)),
            emissive: Some((*overlay.texture).clone()),
            normal: None,
            metallic: 0.0,
            smoothness: 0.0,
            alpha: 1.0,
            blend: BlendMode::Opaque,
        };
        bindings.push(GpuMeshBinding {
            entity: None,
            mesh: quad.clone(),
            attributes: Some(quad_attributes.clone()),
            model,
            color: average_color(&overlay.texture),
            material: Some(material),
            material_handle: None,
            lit: false,
            enabled: true,
            shadow_casting_mode: ShadowCastingMode::Off,
            instance_transforms: Vec::new(),
        });
    }
    bindings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::RenderCameraParams;
    use crate::video::{DecodedVideoClip, get_player_arc};
    use std::sync::Arc;

    /// A runtime with a camera and a video player whose frame is decoded, so
    /// the camera-plane overlay of the player exists.
    fn runtime_with_camera_plane_video(
        camera_params: RenderCameraParams,
        camera_position: [f32; 3],
    ) -> Result<(Runtime, EntityId, u64), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        // The camera needs a runtime object, so its world transform can be set.
        let camera_entity = runtime.create_runtime_object("Camera")?;
        let camera = runtime.register_render_camera(Some(camera_entity));
        assert!(runtime.set_render_camera_params(camera, camera_params));
        runtime.set_runtime_object_transform(
            camera_entity,
            camera_position.map(f64::from),
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        )?;
        let video_entity = EntityId::new(7);
        let player_id = runtime.create_video_player(video_entity);
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));
        Ok((runtime, camera_entity, player_id))
    }

    /// The length of a column of the model matrix.
    fn column_length(model: &Mat4, column: usize) -> f32 {
        let axis = [
            model.get(0, column),
            model.get(1, column),
            model.get(2, column),
        ];
        (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt()
    }

    #[test]
    fn the_camera_plane_video_draws_for_its_authored_target_camera()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let camera_a = EntityId::new(3);
        let camera_b = EntityId::new(4);
        runtime.register_render_camera(Some(camera_a));
        runtime.register_render_camera(Some(camera_b));
        let video_entity = EntityId::new(7);
        let player_id = runtime.create_video_player(video_entity);
        // The player targets the camera it draws for.
        assert!(runtime.set_video_player_target_entity(player_id, camera_b));
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));

        let overlay = runtime
            .video_camera_plane_overlay(player_id)
            .ok_or("the camera plane overlay is missing")?;
        assert_eq!(
            overlay.camera,
            Some(camera_b),
            "the overlay belongs to the camera the player targets"
        );
        let bindings_b = video_camera_plane_bindings_for_camera(&runtime, Some(camera_b));
        assert_eq!(
            bindings_b.len(),
            1,
            "the targeted camera draws the video overlay"
        );
        assert!(
            video_camera_plane_bindings_for_camera(&runtime, Some(camera_a)).is_empty(),
            "the other camera must not draw the video of another camera"
        );
        // The player map is process wide, so the player is destroyed here:
        // a live player would place its overlay in the next test's camera.
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }

    #[test]
    fn the_camera_plane_overlay_is_sized_and_placed_by_its_camera()
    -> Result<(), Box<dyn std::error::Error>> {
        let camera_position = [23.0, 0.0, 0.0];
        let (mut runtime, camera_entity, player_id) = runtime_with_camera_plane_video(
            RenderCameraParams {
                field_of_view: 45.0,
                far_clip_plane: 100.0,
                ..RenderCameraParams::default()
            },
            camera_position,
        )?;
        let overlay = runtime
            .video_camera_plane_overlay(player_id)
            .ok_or("the camera plane overlay is missing")?;
        // The overlay covers the frame of the camera: its height is the frame
        // height at the far plane of the camera.
        let expected_height = 2.0 * 100.0 * (45.0f32.to_radians() * 0.5).tan();
        assert!(
            (overlay.size[1] - expected_height).abs() < 1e-2,
            "the overlay is as tall as the camera frame, got {}",
            overlay.size[1]
        );
        let [screen_width, screen_height] = runtime.ui_screen_size();
        let aspect = screen_width / screen_height;
        assert!(
            (overlay.size[0] - expected_height * aspect).abs() < 1e-2,
            "the overlay is as wide as the camera frame, got {}",
            overlay.size[0]
        );

        let bindings = video_camera_plane_bindings_for_camera(&runtime, Some(camera_entity));
        // The video players of the other tests share the process-wide player
        // map, so the binding of this camera is the one at this camera's place.
        let binding = bindings
            .iter()
            .find(|binding| (binding.model.get(3, 0) - camera_position[0]).abs() < 1e-2)
            .ok_or("the overlay has no binding")?;
        let inset = 1.0 - FAR_PLANE_INSET;
        assert!(
            (column_length(&binding.model, 0) - overlay.size[0] * inset).abs() < 1e-3,
            "the quad is as wide as the camera frame"
        );
        assert!(
            (column_length(&binding.model, 1) - overlay.size[1] * inset).abs() < 1e-3,
            "the quad is as tall as the camera frame"
        );
        let center = [
            binding.model.get(3, 0),
            binding.model.get(3, 1),
            binding.model.get(3, 2),
        ];
        let distance = [
            center[0] - camera_position[0],
            center[1] - camera_position[1],
            center[2] - camera_position[2],
        ];
        let length =
            (distance[0] * distance[0] + distance[1] * distance[1] + distance[2] * distance[2])
                .sqrt();
        assert!(
            (length - overlay.distance * inset).abs() < 1e-3,
            "the quad sits at the far plane of the camera, got {length}"
        );
        // The player map is process wide, so the player is destroyed here:
        // a live player would place its overlay in the next test's camera.
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }

    #[test]
    fn the_camera_plane_overlay_follows_the_camera_transform()
    -> Result<(), Box<dyn std::error::Error>> {
        let camera_position = [10.0, 0.0, 0.0];
        let (mut runtime, camera_entity, player_id) =
            runtime_with_camera_plane_video(RenderCameraParams::default(), camera_position)?;
        let bindings = video_camera_plane_bindings_for_camera(&runtime, Some(camera_entity));
        let binding = bindings
            .iter()
            .find(|binding| (binding.model.get(3, 0) - camera_position[0]).abs() < 1e-2)
            .ok_or("the overlay has no binding")?;
        let center = [
            binding.model.get(3, 0),
            binding.model.get(3, 1),
            binding.model.get(3, 2),
        ];
        assert!(
            (center[0] - 10.0).abs() < 1e-3,
            "the overlay sits in front of its camera, got {}",
            center[0]
        );
        // The player map is process wide, so the player is destroyed here:
        // a live player would place its overlay in the next test's camera.
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }

    #[test]
    fn the_window_frame_draws_the_camera_plane_video() -> Result<(), Box<dyn std::error::Error>> {
        let renderer = match unitas_render::Renderer::new() {
            Ok(renderer) => Arc::new(renderer),
            Err(error) => {
                eprintln!("skipping GPU window video test, no GPU device available: {error}");
                return Ok(());
            }
        };
        let camera_position = [37.0, 0.0, 0.0];
        let (mut runtime, _camera_entity, player_id) =
            runtime_with_camera_plane_video(RenderCameraParams::default(), camera_position)?;
        // The camera-plane overlay of this player sits in front of this
        // camera; the other video draws of the scene ride other instances.
        let mut presenter = crate::presenter::GpuFramePresenter::new(renderer);
        presenter.bind_scene(&runtime);
        let video_instances = Arc::new(std::sync::Mutex::new(0usize));
        {
            let video_instances = Arc::clone(&video_instances);
            presenter.set_surface_render_hook(Box::new(move |_renderer, frame| {
                let mut guard = video_instances
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *guard = frame
                    .instances
                    .iter()
                    .filter(|instance| (instance.model.get(3, 0) - camera_position[0]).abs() < 1e-2)
                    .count();
                Ok(())
            }));
        }
        let info = crate::presenter::FrameInfo {
            frame_index: 1,
            width: 64,
            height: 64,
            delta_seconds: 1.0 / 60.0,
        };
        presenter.present_window_frame(&runtime, &info);
        assert!(
            presenter.take_last_error().is_none(),
            "the windowed present failed"
        );
        assert!(
            *video_instances
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                >= 1,
            "the window frame must draw the camera plane video overlay"
        );
        // The player map is process wide, so the player is destroyed here:
        // a live player would place its overlay in the next test's camera.
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }

    #[test]
    fn camera_far_plane_video_is_consumed_per_selected_camera()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let cam_a = EntityId::new(3);
        let cam_b = EntityId::new(4);
        let handle_a = runtime.register_render_camera(Some(cam_a));
        runtime.register_render_camera(Some(cam_b));
        // The scene draws with the lowest-depth camera, so name camera A as
        // the selected one instead of leaning on registration order.
        let selected = crate::runtime::RenderCameraParams {
            depth: -1.0,
            ..Default::default()
        };
        assert!(runtime.set_render_camera_params(handle_a, selected));

        let video_entity = EntityId::new(7);
        let player_id = runtime.create_video_player(video_entity);
        let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![rgba],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));

        let bindings_a = video_camera_plane_bindings_for_camera(&runtime, Some(cam_a));
        assert_eq!(
            bindings_a.len(),
            1,
            "selected camera A receives the overlay"
        );
        let instances_a = collect_gpu_material_instances_from(&bindings_a, &[], &runtime);
        assert_eq!(instances_a.len(), 1);
        assert!(instances_a[0].material.albedo.is_some());

        let bindings_b = video_camera_plane_bindings_for_camera(&runtime, Some(cam_b));
        assert!(
            bindings_b.is_empty(),
            "non-selected camera B must not receive camera A's overlay"
        );
        // The player map is process wide, so the player is destroyed here:
        // a live player would place its overlay in the next test's camera.
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }

    #[test]
    fn the_staged_frame_draws_the_camera_plane_video_in_front_of_its_camera()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let camera_entity = runtime.create_runtime_object("OverlayCamera")?;
        runtime.set_runtime_object_transform(
            camera_entity,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        )?;
        let camera = runtime.register_render_camera(Some(camera_entity));

        let video_entity = runtime.create_runtime_object("OverlayVideo")?;
        let player_id = runtime.create_video_player(video_entity);
        {
            let player_arc = get_player_arc(player_id).ok_or("player missing")?;
            let mut player = player_arc
                .lock()
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
            player.decoded = Some(Arc::new(DecodedVideoClip {
                width: 2,
                height: 1,
                fps_num: 30,
                fps_den: 1,
                duration_micros: 66_666,
                frames_rgba: vec![vec![255, 0, 0, 255, 255, 0, 0, 255]],
                audio: None,
            }));
        }
        assert!(runtime.play_video_player(player_id));

        let mut presenter = match crate::presenter::GpuFramePresenter::from_new_renderer() {
            Ok(presenter) => presenter,
            Err(error) => {
                eprintln!("skipping GPU overlay test, no GPU device available: {error}");
                return Ok(());
            }
        };
        presenter.stage_meshes_for_camera(&runtime, Some(camera), 64, 64);
        let frame = presenter.render_offscreen(&runtime, 64, 64)?;
        let center = frame.get_pixel(32, 32);
        assert!(
            center[0] > 200 && center[1] < 40 && center[2] < 40,
            "expected the staged frame to draw the red video frame, got {center:?}"
        );
        assert!(runtime.destroy_video_player(player_id));
        Ok(())
    }
}
