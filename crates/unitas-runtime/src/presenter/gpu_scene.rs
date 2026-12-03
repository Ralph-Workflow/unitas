use unitas_core::{EntityId, Transform};
use unitas_render::{
    BlendMode, DEFAULT_MATERIAL, FULL_UV_RECT, GpuMaterialInstance, Image, Mat4, Material, Mesh,
    MeshAttributes, PARTICLE_MATERIAL, particle_quad,
};

use crate::Runtime;
use crate::particles::ParticleDrawItem;
use crate::runtime::RenderMaterial;

use super::{transform_to_mat4, view_matrix_from_transform};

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
        }
    }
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
        });
    }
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
    frustum: Option<&unitas_render::cull::Frustum>,
) -> Vec<GpuMeshBinding> {
    runtime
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
            )
        })
        .collect()
}

/// Builds GPU mesh bindings for `CameraFarPlane` video overlays targeting `camera_entity`.
#[cfg(test)]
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
        let center = [
            cam_pos[0] - backward[0] * overlay.distance,
            cam_pos[1] - backward[1] * overlay.distance,
            cam_pos[2] - backward[2] * overlay.distance,
        ];
        let model = Mat4::from_cols_array([
            right[0] * overlay.size[0],
            right[1] * overlay.size[0],
            right[2] * overlay.size[0],
            0.0,
            up[0] * overlay.size[1],
            up[1] * overlay.size[1],
            up[2] * overlay.size[1],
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
        let material = Material {
            albedo: Some((*overlay.texture).clone()),
            normal: None,
            emissive: None,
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
            color: [1.0, 1.0, 1.0],
            material: Some(material),
            material_handle: None,
            lit: false,
            enabled: true,
        });
    }
    bindings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{DecodedVideoClip, get_player_arc};
    use std::sync::Arc;

    #[test]
    fn camera_far_plane_video_is_consumed_per_selected_camera()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let cam_a = EntityId::new(3);
        let cam_b = EntityId::new(4);
        runtime.register_render_camera(Some(cam_a));
        runtime.register_render_camera(Some(cam_b));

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
        Ok(())
    }
}
