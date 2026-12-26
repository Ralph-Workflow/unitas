//! Adapter from a cooked scene artifact to the runtime's scene inputs.
//!
//! The cooked payload carries every resolved binding the runtime
//! materializes; this module turns those records into the graph and the
//! bindings the subsystem registrations consume, with no source file, GUID
//! lookup, or project discovery at run time.

use std::collections::BTreeMap;
use std::sync::Arc;

use unitas_asset::cooked_scene::{
    CookedAudio, CookedAudioClip, CookedCollider, CookedCollider2D, CookedColliderKind,
    CookedColliderShape2D, CookedEffector2D, CookedEffectorKind2D, CookedMeshRenderer,
    CookedMeshSource, CookedParticle, CookedRenderMesh, CookedRigidbody2D, CookedScene,
    CookedSceneEnvironment, CookedScript, CookedTextureBlob, CookedTrail, CookedUiElement,
    CookedWheelFriction,
};
use unitas_asset::particle::{ParticleBurstBinding, ParticleSystemBinding};
use unitas_asset::scene::scene_physics::{
    AreaEffector2DDesc, ArticulationBodyComponent, AssembledScenePhysics, BuoyancyEffector2DDesc,
    Collider2DDesc, ColliderShape2DDesc, PlatformEffector2DDesc, PointEffector2DDesc,
    Rigidbody2DDesc, SceneEffector2DBinding, SceneEffectorKind2D, SurfaceEffector2DDesc,
    WheelColliderComponent, WheelFrictionComponent,
};
use unitas_asset::scene::{
    AmbientMode, AnimatorBinding, AudioBinding, AudioFilterKind, AudioSourceComponent,
    BakedMaterialTextures, BounceCombine, BoxColliderComponent, CanvasComponent, CanvasMatchMode,
    CanvasRenderMode, CanvasScaleMode, CanvasScalerComponent, CapsuleColliderComponent,
    CharacterControllerComponent, CollectObjects, ColliderComponent, ContentSizeFitMode, FogKind,
    FrictionCombine, LayoutGroupAxis, LightComponent, MaterialValues, MeshColliderComponent,
    MeshRendererComponent, NavMeshAgentComponent, NavMeshObstacleComponent, NavMeshObstacleShape,
    NavMeshSurfaceComponent, NavigationBinding, OffMeshLinkComponent, ParticleBinding,
    PhysicsBinding, RectTransformComponent, RenderBinding, RigidbodyCollisionDetection,
    RigidbodyComponent, RigidbodyInterpolation, SceneEnvironment, SceneLightKind,
    SceneNavMeshTriangle, ScriptBinding, SphereColliderComponent, SpriteDrawMode,
    SpriteRendererComponent, TextBestFit, TrailBinding, UiBinding, UiButtonComponent,
    UiContentSizeFitterComponent, UiElementComponent, UiImageComponent, UiLayoutGroupComponent,
    UiPadding, UiTextComponent,
};
use unitas_asset::scene_terrain::TerrainBinding;
use unitas_asset::terrain_import::{
    ImportedDetailPatch, ImportedDetailPrototype, ImportedTerrainData, ImportedTerrainLayer,
    ImportedTreeInstance, ImportedTreePrototype,
};
use unitas_asset::trail::TrailRendererBinding;
use unitas_core::{EntityId, SceneGraph};
use unitas_render::Light2DKind;
use unitas_render::image::{Image, Rgba8};

use crate::error::RuntimeError;
use crate::runtime::Runtime;
use crate::runtime::runtime_render::shadow_casting_mode_from_code;

/// A sprite the payload baked: its pixels and its nine-slice border.
pub struct BakedSprite {
    pub texture: Arc<Image>,
    pub border: [f32; 4],
}

/// Render-mesh geometry the payload baked for one MeshRenderer entity.
pub struct BakedRenderMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Material texture images the payload baked for one MeshRenderer entity.
pub struct BakedRenderMaterial {
    pub albedo: Option<Image>,
    pub normal: Option<Image>,
    pub emission: Option<Image>,
}

/// Collider-mesh geometry the payload baked for one physics body entity.
pub struct BakedColliderMesh {
    pub vertices: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    pub convex: bool,
}

/// Entity-keyed baked render inputs a cooked scene contributes at materialize.
pub struct BakedRenderInputs {
    pub sprites: BTreeMap<u64, BakedSprite>,
    pub meshes: BTreeMap<u64, BakedRenderMesh>,
    pub materials: BTreeMap<u64, BakedRenderMaterial>,
}

/// Collect the baked sprite, mesh, and material side maps from a cooked scene.
pub fn baked_render_inputs_from_cooked(scene: &CookedScene) -> BakedRenderInputs {
    BakedRenderInputs {
        sprites: baked_sprites_from_cooked(scene),
        meshes: baked_render_meshes_from_cooked(scene),
        materials: baked_render_materials_from_cooked(scene),
    }
}

fn entity(id: u64) -> EntityId {
    EntityId::new(id)
}

/// The terrain bindings the payload baked, in the shape the runtime's
/// terrain registration consumes.
pub fn terrain_bindings_from_cooked(scene: &CookedScene) -> Vec<TerrainBinding> {
    scene
        .terrains
        .iter()
        .map(|terrain| TerrainBinding {
            entity: entity(terrain.entity),
            enabled: terrain.enabled,
            terrain_data_guid: None,
            terrain_data_path: None,
            terrain_data: ImportedTerrainData {
                heightmap_resolution: terrain.heightmap_resolution,
                size: terrain.size,
                heights: terrain.heights.clone(),
                terrain_layers: terrain
                    .terrain_layers
                    .iter()
                    .map(|layer| ImportedTerrainLayer {
                        name: layer.name.clone(),
                        layer_guid: layer.layer_guid.clone(),
                        diffuse_texture_guid: layer.diffuse_texture_guid.clone(),
                    })
                    .collect(),
                tree_prototypes: terrain
                    .tree_prototypes
                    .iter()
                    .map(|proto| ImportedTreePrototype {
                        prefab_guid: proto.prefab_guid.clone(),
                        bend_factor: proto.bend_factor,
                        has_collider: proto.has_collider,
                    })
                    .collect(),
                tree_instances: terrain
                    .tree_instances
                    .iter()
                    .map(|instance| ImportedTreeInstance {
                        prototype_index: instance.prototype_index,
                        position: instance.position,
                        width_scale: instance.width_scale,
                        height_scale: instance.height_scale,
                        rotation: instance.rotation,
                        color: instance.color,
                    })
                    .collect(),
                detail_prototypes: terrain
                    .detail_prototypes
                    .iter()
                    .map(|proto| ImportedDetailPrototype {
                        prototype_guid: proto.prototype_guid.clone(),
                        prototype_texture_guid: proto.prototype_texture_guid.clone(),
                        density: proto.density,
                        min_width: proto.min_width,
                        max_width: proto.max_width,
                        min_height: proto.min_height,
                        max_height: proto.max_height,
                        noise_spread: proto.noise_spread,
                        healthy_color: proto.healthy_color,
                        dry_color: proto.dry_color,
                        render_mode: proto.render_mode,
                        use_prototype_mesh: proto.use_prototype_mesh,
                    })
                    .collect(),
                detail_patches: terrain
                    .detail_patches
                    .iter()
                    .map(|patch| ImportedDetailPatch {
                        center: patch.center,
                        extent: patch.extent,
                        layer_indices: patch.layer_indices.clone(),
                        number_of_objects: patch.number_of_objects.clone(),
                    })
                    .collect(),
                ..Default::default()
            },
            diagnostics: terrain.diagnostics.clone(),
        })
        .collect()
}

/// The sprite pixels the payload baked, keyed by the entity that renders
/// them, so the runtime paints the baked texture instead of resolving a
/// source image path.
pub fn baked_sprites_from_cooked(scene: &CookedScene) -> BTreeMap<u64, BakedSprite> {
    let mut sprites = BTreeMap::new();
    for sprite in &scene.sprites {
        let Some(texture) = sprite.texture.as_ref().and_then(image_from_blob) else {
            continue;
        };
        sprites.insert(
            sprite.entity,
            BakedSprite {
                texture: Arc::new(texture),
                border: sprite.sprite_border,
            },
        );
    }
    sprites
}

/// The render-mesh geometry the payload baked, keyed by MeshRenderer entity,
/// so the runtime registers it instead of resolving a source mesh path.
pub fn baked_render_meshes_from_cooked(scene: &CookedScene) -> BTreeMap<u64, BakedRenderMesh> {
    let mut meshes = BTreeMap::new();
    for renderer in &scene.mesh_renderers {
        let mesh = match &renderer.mesh {
            CookedRenderMesh::Baked {
                positions,
                normals,
                uvs,
                indices,
            } => BakedRenderMesh {
                positions: positions.clone(),
                normals: normals.clone(),
                uvs: uvs.clone(),
                indices: indices.clone(),
            },
            CookedRenderMesh::Skinned { mesh } => BakedRenderMesh {
                positions: mesh.positions.clone(),
                normals: mesh.normals.clone(),
                uvs: mesh.uvs.clone(),
                indices: mesh.indices.clone(),
            },
            _ => continue,
        };
        meshes.insert(renderer.entity, mesh);
    }
    meshes
}

impl Runtime {
    /// Materializes the skinned meshes the payload baked: every skinned
    /// renderer becomes a skinned mesh instance whose bones the runtime
    /// resolves by their scene path, so the mesh deforms when a bone moves.
    ///
    /// The call belongs after the scene load finished, because a bone is
    /// resolved in the loaded scene graph.
    pub fn materialize_cooked_skinned_meshes(&mut self, scene: &CookedScene) {
        let Some(entity_base) = self.scenes.last().map(|loaded| loaded.entity_base) else {
            return;
        };
        for renderer in &scene.mesh_renderers {
            let CookedRenderMesh::Skinned { mesh } = &renderer.mesh else {
                continue;
            };
            let Some(mode) = shadow_casting_mode_from_code(u32::from(renderer.cast_shadows)) else {
                continue;
            };
            let mesh = self
                .create_skinned_mesh(EntityId::new(entity_base + renderer.entity), mesh.clone());
            let Some(renderer_handle) = self
                .render
                .skinned_meshes
                .get(&mesh)
                .map(|instance| instance.renderer)
            else {
                continue;
            };
            self.set_render_renderer_shadow_casting_mode(renderer_handle, mode);
        }
    }
}

/// The material texture images the payload baked, keyed by MeshRenderer
/// entity, so the runtime binds them instead of resolving texture paths.
pub fn baked_render_materials_from_cooked(
    scene: &CookedScene,
) -> BTreeMap<u64, BakedRenderMaterial> {
    let mut materials = BTreeMap::new();
    for renderer in &scene.mesh_renderers {
        insert_baked_material(&mut materials, renderer.entity, &renderer.material);
    }
    for particle in &scene.particles {
        insert_baked_material(&mut materials, particle.entity, &particle.material);
    }
    materials
}

fn insert_baked_material(
    materials: &mut BTreeMap<u64, BakedRenderMaterial>,
    entity: u64,
    material: &unitas_asset::cooked_scene::CookedMaterial,
) {
    let albedo = material.albedo.as_ref().and_then(image_from_blob);
    let normal = material.normal.as_ref().and_then(image_from_blob);
    let emission = material.emission.as_ref().and_then(image_from_blob);
    if albedo.is_none() && normal.is_none() && emission.is_none() {
        return;
    }
    materials.insert(
        entity,
        BakedRenderMaterial {
            albedo,
            normal,
            emission,
        },
    );
}

/// The collider-mesh geometry the payload baked, keyed by physics-body
/// entity. Multiple MeshColliders on one body keep insertion order.
pub fn baked_collider_meshes_from_cooked(
    scene: &CookedScene,
) -> BTreeMap<u64, Vec<BakedColliderMesh>> {
    let mut meshes: BTreeMap<u64, Vec<BakedColliderMesh>> = BTreeMap::new();
    for body in &scene.bodies {
        for collider in &body.colliders {
            let CookedColliderKind::Mesh {
                convex,
                source: CookedMeshSource::Baked { vertices, indices },
                ..
            } = &collider.kind
            else {
                continue;
            };
            meshes
                .entry(body.entity)
                .or_default()
                .push(BakedColliderMesh {
                    vertices: vertices.clone(),
                    indices: indices.clone(),
                    convex: *convex,
                });
        }
    }
    meshes
}

/// The pixels of a baked texture, when the blob carries a complete image.
pub fn image_from_blob(blob: &CookedTextureBlob) -> Option<Image> {
    let expected = (blob.width as usize) * (blob.height as usize) * 4;
    if blob.rgba.len() != expected {
        return None;
    }
    let mut image = Image::from_rgba8(Rgba8 {
        width: blob.width,
        height: blob.height,
        pixels: blob.rgba.clone(),
    });
    if blob.srgb {
        for pixel in &mut image.pixels {
            for channel in pixel.iter_mut() {
                let linear = unitas_asset::texture::import::srgb_to_linear(*channel);
                *channel = (linear * 255.0).round() as u8;
            }
        }
    }
    Some(image)
}

pub(crate) fn graph_from_cooked(scene: &CookedScene) -> Result<SceneGraph, RuntimeError> {
    let mut graph = SceneGraph::new();
    for node in &scene.nodes {
        if graph
            .add_entity_with_id(entity(node.id), node.name.clone())
            .is_none()
        {
            return Err(RuntimeError::DuplicateEntityId(entity(node.id)));
        }
    }
    for node in &scene.nodes {
        let id = entity(node.id);
        let Some(transform) = graph.transform_mut(id) else {
            continue;
        };
        transform.translation = node.translation;
        transform.rotation = node.rotation;
        transform.scale = node.scale;
        transform.parent = node.parent.map(entity);
    }
    // The payload stores the parent of every node and lists the nodes in
    // breadth-first order, so appending each child to its parent in that
    // order restores the source sibling order.
    for node in &scene.nodes {
        let Some(parent) = node.parent else {
            continue;
        };
        let Some(transform) = graph.transform_mut(entity(parent)) else {
            continue;
        };
        transform.children.push(entity(node.id));
    }
    Ok(graph)
}

pub(crate) fn scripts_from_cooked(scripts: &[CookedScript]) -> Vec<ScriptBinding> {
    scripts
        .iter()
        .map(|script| ScriptBinding {
            entity: entity(script.entity),
            guid: script.guid.clone(),
            fields: script.fields.clone(),
        })
        .collect()
}

fn material_values(collider: &CookedCollider) -> Option<MaterialValues> {
    let material = collider.material.as_ref()?;
    Some(MaterialValues {
        friction: material.friction,
        restitution: material.restitution,
        friction_combine: friction_combine_from_code(material.friction_combine),
        bounce_combine: bounce_combine_from_code(material.bounce_combine),
    })
}

fn friction_combine_from_code(code: u8) -> FrictionCombine {
    match code {
        1 => FrictionCombine::Minimum,
        2 => FrictionCombine::Multiply,
        3 => FrictionCombine::Maximum,
        _ => FrictionCombine::Average,
    }
}

fn bounce_combine_from_code(code: u8) -> BounceCombine {
    match code {
        1 => BounceCombine::Minimum,
        2 => BounceCombine::Maximum,
        3 => BounceCombine::Multiply,
        _ => BounceCombine::Average,
    }
}

/// The authored layer of every entity the cooked scene recorded, keyed by
/// the runtime entity the cooked graph owns.
pub(crate) fn entity_layers_from_cooked(
    layers: &BTreeMap<u64, u32>,
    entity_base: u64,
) -> Result<Vec<(EntityId, u32)>, RuntimeError> {
    layers
        .iter()
        .map(|(entity, layer)| {
            let shifted = entity_base.checked_add(*entity).ok_or_else(|| {
                RuntimeError::CookedScene(format!(
                    "entity {entity} does not fit the runtime entity id space"
                ))
            })?;
            Ok((EntityId::new(shifted), *layer))
        })
        .collect()
}

pub(crate) fn physics_from_cooked(
    bodies: &[unitas_asset::cooked_scene::CookedPhysicsBody],
) -> Vec<PhysicsBinding> {
    bodies
        .iter()
        .map(|body| PhysicsBinding {
            entity: entity(body.entity),
            rigidbody: body.rigidbody.as_ref().map(|rigid| RigidbodyComponent {
                mass: rigid.mass,
                drag: rigid.drag,
                angular_drag: rigid.angular_drag,
                use_gravity: rigid.use_gravity,
                is_trigger: rigid.is_trigger,
                is_kinematic: rigid.is_kinematic,
                interpolation: interpolation_from_code(rigid.interpolation),
                collision_detection: collision_from_code(rigid.collision_detection),
                sleep_threshold: rigid.sleep_threshold,
                sleep_angular_threshold: rigid.sleep_angular_threshold,
                solver_iterations: rigid.solver_iterations,
                solver_velocity_iterations: rigid.solver_velocity_iterations,
                max_angular_velocity: rigid.max_angular_velocity,
                max_depenetration_velocity: rigid.max_depenetration_velocity,
                include_layers: rigid.include_layers,
                exclude_layers: rigid.exclude_layers,
                layer_override_priority: rigid.layer_override_priority,
            }),
            colliders: body.colliders.iter().map(collider_component).collect(),
            character_controller: body.character_controller.as_ref().map(|controller| {
                CharacterControllerComponent {
                    enabled: controller.enabled,
                    radius: controller.radius,
                    height: controller.height,
                    center: controller.center,
                    slope_limit: controller.slope_limit,
                    step_offset: controller.step_offset,
                    skin_width: controller.skin_width,
                    min_move_distance: controller.min_move_distance,
                }
            }),
            wheels: body
                .wheels
                .iter()
                .map(|wheel| WheelColliderComponent {
                    center: wheel.center,
                    radius: wheel.radius,
                    mass: wheel.mass,
                    damping: wheel.damping,
                    suspension_distance: wheel.suspension_distance,
                    spring: wheel.spring,
                    damper: wheel.damper,
                    target_position: wheel.target_position,
                    motor_torque: wheel.motor_torque,
                    brake_torque: wheel.brake_torque,
                    steer_angle: wheel.steer_angle,
                    forward_friction: wheel_friction(&wheel.forward_friction),
                    sideways_friction: wheel_friction(&wheel.sideways_friction),
                })
                .collect(),
            articulation: body
                .articulation
                .as_ref()
                .map(|joint| ArticulationBodyComponent {
                    joint_type: joint.joint_type,
                    anchor: joint.anchor,
                    axis: joint.axis,
                    lower_limit: joint.lower_limit,
                    upper_limit: joint.upper_limit,
                    drive_target: joint.drive_target,
                    drive_stiffness: joint.drive_stiffness,
                    drive_damping: joint.drive_damping,
                    mass: joint.mass,
                    use_gravity: joint.use_gravity,
                    immovable: joint.immovable,
                }),
            cloth: None,
            layer: body.layer,
        })
        .collect()
}

fn wheel_friction(friction: &CookedWheelFriction) -> WheelFrictionComponent {
    WheelFrictionComponent {
        extremum_slip: friction.extremum_slip,
        extremum_value: friction.extremum_value,
        asymptote_slip: friction.asymptote_slip,
        asymptote_value: friction.asymptote_value,
        stiffness: friction.stiffness,
    }
}

pub(crate) fn physics_2d_from_cooked(
    colliders: &[CookedCollider2D],
    effectors: &[CookedEffector2D],
    rigidbodies: &[CookedRigidbody2D],
) -> AssembledScenePhysics {
    AssembledScenePhysics {
        colliders: colliders
            .iter()
            .map(|collider| Collider2DDesc {
                entity: entity(collider.entity),
                layer: collider.layer,
                enabled: collider.enabled,
                is_trigger: collider.is_trigger,
                used_by_effector: collider.used_by_effector,
                used_by_composite: collider.used_by_composite,
                offset: collider.offset,
                shape: collider_shape_2d(&collider.shape),
            })
            .collect(),
        effectors: effectors
            .iter()
            .map(|effector| SceneEffector2DBinding {
                entity: entity(effector.entity),
                enabled: effector.enabled,
                use_collider_mask: effector.use_collider_mask,
                collider_mask: effector.collider_mask,
                kind: effector_kind_2d(&effector.kind),
            })
            .collect(),
        rigidbodies: rigidbodies
            .iter()
            .map(|rigidbody| Rigidbody2DDesc {
                entity: entity(rigidbody.entity),
                // The cooked record carries no layer of its own; the
                // collider of the same entity carries the authored layer.
                layer: 0,
                body_type: rigidbody.body_type,
                simulated: rigidbody.simulated,
                mass: rigidbody.mass,
                gravity_scale: rigidbody.gravity_scale,
                linear_drag: rigidbody.linear_drag,
                angular_drag: rigidbody.angular_drag,
                interpolation: rigidbody.interpolation,
                collision_detection: rigidbody.collision_detection,
                sleep_mode: rigidbody.sleep_mode,
                constraints: rigidbody.constraints,
            })
            .collect(),
    }
}

fn collider_shape_2d(shape: &CookedColliderShape2D) -> ColliderShape2DDesc {
    match shape {
        CookedColliderShape2D::Box { size } => ColliderShape2DDesc::Box { size: *size },
        CookedColliderShape2D::Circle { radius } => ColliderShape2DDesc::Circle { radius: *radius },
        CookedColliderShape2D::Capsule { size, direction } => ColliderShape2DDesc::Capsule {
            size: *size,
            direction: *direction,
        },
        CookedColliderShape2D::Polygon { vertices } => ColliderShape2DDesc::Polygon {
            vertices: vertices.clone(),
        },
        CookedColliderShape2D::Edge { points } => ColliderShape2DDesc::Edge {
            points: points.clone(),
        },
        CookedColliderShape2D::Composite {
            geometry_type,
            generation_type,
        } => ColliderShape2DDesc::Composite {
            geometry_type: *geometry_type,
            generation_type: *generation_type,
        },
    }
}

fn effector_kind_2d(kind: &CookedEffectorKind2D) -> SceneEffectorKind2D {
    match kind {
        CookedEffectorKind2D::Platform {
            use_one_way,
            use_one_way_grouping,
            surface_arc,
            use_side_friction,
            use_side_bounce,
            side_arc,
            rotational_offset,
        } => SceneEffectorKind2D::Platform(PlatformEffector2DDesc {
            use_one_way: *use_one_way,
            use_one_way_grouping: *use_one_way_grouping,
            surface_arc: *surface_arc,
            use_side_friction: *use_side_friction,
            use_side_bounce: *use_side_bounce,
            side_arc: *side_arc,
            rotational_offset: *rotational_offset,
        }),
        CookedEffectorKind2D::Surface {
            speed,
            speed_variation,
            force_scale,
            use_contact_force,
            use_friction,
            use_bounce,
        } => SceneEffectorKind2D::Surface(SurfaceEffector2DDesc {
            speed: *speed,
            speed_variation: *speed_variation,
            force_scale: *force_scale,
            use_contact_force: *use_contact_force,
            use_friction: *use_friction,
            use_bounce: *use_bounce,
        }),
        CookedEffectorKind2D::Area {
            use_global_angle,
            force_angle,
            force_magnitude,
            force_variation,
            force_target,
            drag,
            angular_drag,
        } => SceneEffectorKind2D::Area(AreaEffector2DDesc {
            use_global_angle: *use_global_angle,
            force_angle: *force_angle,
            force_magnitude: *force_magnitude,
            force_variation: *force_variation,
            force_target: *force_target,
            drag: *drag,
            angular_drag: *angular_drag,
        }),
        CookedEffectorKind2D::Point {
            force_magnitude,
            force_variation,
            distance_scale,
            force_source,
            force_target,
            force_mode,
            drag,
            angular_drag,
        } => SceneEffectorKind2D::Point(PointEffector2DDesc {
            force_magnitude: *force_magnitude,
            force_variation: *force_variation,
            distance_scale: *distance_scale,
            force_source: *force_source,
            force_target: *force_target,
            force_mode: *force_mode,
            drag: *drag,
            angular_drag: *angular_drag,
        }),
        CookedEffectorKind2D::Buoyancy {
            surface_level,
            density,
            linear_drag,
            angular_drag,
            flow_angle,
            flow_magnitude,
            flow_variation,
        } => SceneEffectorKind2D::Buoyancy(BuoyancyEffector2DDesc {
            surface_level: *surface_level,
            density: *density,
            linear_drag: *linear_drag,
            angular_drag: *angular_drag,
            flow_angle: *flow_angle,
            flow_magnitude: *flow_magnitude,
            flow_variation: *flow_variation,
        }),
    }
}

pub(crate) fn audio_from_cooked(audio: &[CookedAudio]) -> Vec<AudioBinding> {
    audio
        .iter()
        .map(|source| {
            let (clip_path, clip_diagnostic) = match &source.clip {
                CookedAudioClip::Baked { .. } => (None, None),
                CookedAudioClip::Streamed { .. } => (None, None),
                CookedAudioClip::Failed { diagnostic } => (None, Some(diagnostic.clone())),
            };
            (
                entity(source.entity),
                AudioSourceComponent {
                    enabled: source.enabled,
                    clip_guid: source.clip_guid.clone(),
                    clip_path,
                    clip_diagnostic,
                    volume: source.volume,
                    pitch: source.pitch,
                    looping: source.looping,
                    play_on_awake: source.play_on_awake,
                    priority: source.priority,
                    spatial_blend: source.spatial_blend,
                    min_distance: source.min_distance,
                    max_distance: source.max_distance,
                    mute: source.mute,
                    filters: source
                        .filters
                        .iter()
                        .map(|filter| unitas_asset::scene::AudioFilterComponent {
                            enabled: filter.enabled,
                            kind: audio_filter_kind_from_code(filter.kind),
                            cutoff_hz: filter.cutoff_hz,
                            resonance_q: filter.resonance_q,
                            delay_seconds: filter.delay_seconds,
                            dry_db: filter.dry_db,
                            feedback_db: filter.feedback_db,
                            wet_db: filter.wet_db,
                            distortion_level: 0.5,
                            reverb_room_size: 0.5,
                            reverb_damping: 0.5,
                            reverb_wet_level: 0.5,
                            reverb_dry_level: 1.0,
                        })
                        .collect(),
                },
            )
        })
        .collect()
}

/// The artifact a cooked audio record streams from, when it streams. The
/// path is bundle relative, so the runtime resolves it against the
/// directories the loaded scene came from.
pub(crate) fn streamed_audio_artifact(source: &CookedAudio) -> Option<&str> {
    match &source.clip {
        CookedAudioClip::Streamed { artifact_path } => Some(artifact_path.as_str()),
        _ => None,
    }
}

fn audio_filter_kind_from_code(code: u8) -> AudioFilterKind {
    match code {
        1 => AudioFilterKind::HighPass,
        2 => AudioFilterKind::Echo,
        3 => AudioFilterKind::Distortion,
        4 => AudioFilterKind::Reverb,
        _ => AudioFilterKind::LowPass,
    }
}

/// Registers the scene's reverb zones with the audio world: each authored
/// zone becomes a world-space box whose wet send follows the listener.
/// The zone's box center is authored in the game object's local space, so
/// it moves with the game object's world transform.
pub(crate) fn register_reverb_zones(
    audio: &mut unitas_audio::AudioWorld,
    scene: &CookedScene,
    entity_base: u64,
    graph: &SceneGraph,
) {
    for zone in &scene.reverb_zones {
        let entity = EntityId::new(entity_base + zone.entity);
        let origin = graph
            .world_transform(entity)
            .map(|transform| transform.translation)
            .unwrap_or([0.0, 0.0, 0.0]);
        let center = [
            origin[0] + zone.center[0],
            origin[1] + zone.center[1],
            origin[2] + zone.center[2],
        ];
        // The zone's authored decay time sets the room's size, its density
        // the damping, and its mix the wet level of the zone's reverb.
        let room_size = (zone.decay_time / 3.0).clamp(0.0, 1.0);
        let damping = (1.0 - zone.density).clamp(0.0, 1.0);
        let wet_level = zone.mix.clamp(0.0, 1.0);
        audio.set_reverb_zone(
            entity,
            unitas_audio::ReverbZone {
                position: center,
                size: zone.size,
                min_distance: zone.min_distance,
                max_distance: zone.max_distance,
                enabled: zone.enabled,
                room_size,
                damping,
                wet_level,
            },
        );
    }
}

pub(crate) fn register_scene_lights_2d(
    runtime: &mut Runtime,
    scene: &CookedScene,
    entity_base: u64,
) {
    for light in &scene.lights_2d {
        let entity = EntityId::new(entity_base + light.entity);
        let handle = runtime.create_render_light_2d(Some(entity));
        let kind = match light.kind {
            0 => Light2DKind::Global,
            1 => Light2DKind::Point,
            _ => Light2DKind::Spot,
        };
        runtime.set_render_light_2d_kind(handle, kind);
        runtime.set_render_light_2d_color(handle, light.color);
        runtime.set_render_light_2d_intensity(handle, light.intensity);
        runtime.set_render_light_2d_radii(handle, light.inner_radius, light.outer_radius);
        runtime.set_render_light_2d_angles(
            handle,
            light.inner_angle_deg * 0.5,
            light.outer_angle_deg * 0.5,
        );
        runtime.set_render_light_2d_enabled(handle, light.enabled);
    }
}

pub(crate) fn render_from_cooked(scene: &CookedScene) -> RenderBinding {
    let cameras = scene
        .cameras
        .iter()
        .map(|camera| unitas_asset::scene::CameraComponent {
            entity: entity(camera.entity),
            orthographic: camera.orthographic,
            orthographic_size: camera.orthographic_size,
            field_of_view: camera.field_of_view,
            near_clip_plane: camera.near_clip_plane,
            far_clip_plane: camera.far_clip_plane,
            background_color: camera.background_color,
            depth: camera.depth,
            viewport_rect: camera.viewport_rect,
            clear_flags: unitas_asset::scene::CameraClearFlags::from_code(camera.clear_flags),
            culling_mask: camera.culling_mask,
        })
        .collect();
    let renderers = scene
        .mesh_renderers
        .iter()
        // A skinned renderer draws through the skinning path, which builds
        // its own renderer from the skinned record.
        .filter(|renderer| !matches!(renderer.mesh, CookedRenderMesh::Skinned { .. }))
        .map(renderer_component)
        .collect();
    let lights = scene
        .lights
        .iter()
        .map(|light| LightComponent {
            entity: entity(light.entity),
            kind: scene_light_kind(light.kind),
            color: light.color,
            intensity: light.intensity,
            direction: light.direction,
            range: light.range,
            spot_angle_deg: light.spot_angle_deg,
            inner_spot_angle_deg: light.inner_spot_angle_deg,
            unsupported_diagnostic: light.unsupported_diagnostic.clone(),
        })
        .collect();
    let sprites = scene
        .sprites
        .iter()
        .map(|sprite| SpriteRendererComponent {
            entity: entity(sprite.entity),
            sprite_guid: None,
            sprite_file_id: None,
            sprite_path: None,
            color: sprite.color,
            sorting_layer: sprite.sorting_layer,
            sorting_order: sprite.sorting_order,
            draw_mode: draw_mode_from_code(sprite.draw_mode),
            flip_x: sprite.flip_x,
            flip_y: sprite.flip_y,
            enabled: sprite.enabled,
        })
        .collect();
    RenderBinding {
        cameras,
        renderers,
        lights,
        sprites,
        environment: environment_from_cooked(scene.environment.as_ref()),
    }
}

/// The cooked light kind is the scene-side `SceneLightKind` discriminant.
fn scene_light_kind(code: u8) -> SceneLightKind {
    match code {
        0 => SceneLightKind::Directional,
        1 => SceneLightKind::Point,
        2 => SceneLightKind::Spot,
        _ => SceneLightKind::Unsupported,
    }
}

/// Rebuilds the scene-side environment from its cooked record.
fn environment_from_cooked(
    environment: Option<&CookedSceneEnvironment>,
) -> Option<SceneEnvironment> {
    environment.map(|environment| SceneEnvironment {
        ambient_mode: ambient_mode(environment.ambient_mode),
        ambient_sky_color: environment.ambient_sky_color,
        ambient_equator_color: environment.ambient_equator_color,
        ambient_ground_color: environment.ambient_ground_color,
        fog_enabled: environment.fog_enabled,
        fog_kind: fog_kind(environment.fog_kind),
        fog_color: environment.fog_color,
        fog_density: environment.fog_density,
        fog_start: environment.fog_start,
        fog_end: environment.fog_end,
        skybox_material_guid: environment.skybox_material_guid.clone(),
    })
}

/// The cooked ambient mode is the scene-side `AmbientMode` discriminant.
fn ambient_mode(code: u8) -> AmbientMode {
    match code {
        1 => AmbientMode::Flat,
        2 => AmbientMode::Trilight,
        3 => AmbientMode::Custom,
        _ => AmbientMode::Skybox,
    }
}

/// The cooked fog kind is the scene-side `FogKind` discriminant.
fn fog_kind(code: u8) -> FogKind {
    match code {
        1 => FogKind::Exp,
        2 => FogKind::Exp2,
        _ => FogKind::Linear,
    }
}

fn renderer_component(renderer: &CookedMeshRenderer) -> MeshRendererComponent {
    let (mesh_file_id, mesh_guid, mesh_diagnostic) = match &renderer.mesh {
        CookedRenderMesh::Builtin { primitive } => match builtin_primitive_from_code(*primitive) {
            Some(identity) => (
                Some(unitas_asset::primitive::builtin_file_id(identity)),
                Some(unitas_asset::primitive::builtin_guid(identity).to_string()),
                None,
            ),
            None => (
                None,
                None,
                Some(String::from("cooked primitive id is unknown")),
            ),
        },
        CookedRenderMesh::Baked { .. } => (None, None, None),
        CookedRenderMesh::Skinned { .. } => (None, None, None),
        CookedRenderMesh::Failed { diagnostic } => (None, None, Some(diagnostic.clone())),
    };
    MeshRendererComponent {
        entity: entity(renderer.entity),
        mesh_guid,
        mesh_file_id,
        mesh_path: None,
        mesh_diagnostic,
        material_guid: None,
        material_path: None,
        material_diagnostic: renderer.material.diagnostic.clone(),
        material_color: renderer.material.color,
        albedo_tex_path: None,
        normal_tex_path: None,
        emission_tex_path: None,
        metallic: renderer.material.metallic,
        smoothness: renderer.material.smoothness,
        emission_color: renderer.material.emission_color,
        enabled: renderer.enabled,
        cast_shadows: renderer.cast_shadows,
        baked_mesh: None,
        baked_material: Some(BakedMaterialTextures {
            albedo: renderer.material.albedo.clone(),
            normal: renderer.material.normal.clone(),
            emission: renderer.material.emission.clone(),
        }),
    }
}

pub(crate) fn particles_from_cooked(particles: &[CookedParticle]) -> Vec<ParticleBinding> {
    particles
        .iter()
        .map(|particle| ParticleBinding {
            entity: entity(particle.entity),
            binding: ParticleSystemBinding {
                duration: particle.duration,
                looping: particle.looping,
                max_particles: particle.max_particles,
                start_lifetime: particle.start_lifetime,
                start_speed: particle.start_speed,
                start_size: particle.start_size,
                start_color: particle.start_color,
                emission_rate: particle.emission_rate,
                bursts: particle
                    .bursts
                    .iter()
                    .map(|burst| ParticleBurstBinding {
                        time: burst.time,
                        count: burst.count,
                        cycles: burst.cycles,
                        interval: burst.interval,
                    })
                    .collect(),
                shape: particle.shape,
                gravity_modifier: particle.gravity_modifier,
                velocity_over_lifetime: particle.velocity_over_lifetime,
                force_over_lifetime: particle.force_over_lifetime,
                color_over_lifetime: particle.color_over_lifetime,
                size_over_lifetime: particle.size_over_lifetime,
                sub_emitters: particle
                    .sub_emitters
                    .iter()
                    .map(|sub| unitas_asset::particle::ParticleSubEmitterBinding {
                        trigger: match sub.trigger {
                            1 => {
                                unitas_asset::particle::ParticleSubEmitterTriggerBinding::Collision
                            }
                            2 => unitas_asset::particle::ParticleSubEmitterTriggerBinding::Death,
                            3 => unitas_asset::particle::ParticleSubEmitterTriggerBinding::Trigger,
                            _ => unitas_asset::particle::ParticleSubEmitterTriggerBinding::Birth,
                        },
                        sub_emitter: entity(sub.sub_emitter),
                        emit_probability: sub.emit_probability,
                        emit_count: sub.emit_count,
                    })
                    .collect(),
                texture_sheet_animation: particle.texture_sheet_animation,
            },
            material_guid: None,
            material_path: None,
            material_diagnostic: particle.material.diagnostic.clone(),
            material_color: particle.material.color,
            albedo_tex_path: None,
            normal_tex_path: None,
            emission_tex_path: None,
            metallic: particle.material.metallic,
            smoothness: particle.material.smoothness,
            emission_color: particle.material.emission_color,
        })
        .collect()
}

pub(crate) fn trails_from_cooked(trails: &[CookedTrail]) -> Vec<TrailBinding> {
    trails
        .iter()
        .map(|trail| TrailBinding {
            entity: entity(trail.entity),
            binding: TrailRendererBinding {
                entity: entity(trail.entity),
                time: trail.time,
                width_start: trail.width_start,
                width_end: trail.width_end,
                min_vertex_distance: trail.min_vertex_distance,
                start_color: trail.start_color,
                end_color: trail.end_color,
            },
        })
        .collect()
}

pub(crate) fn animators_from_cooked(
    animators: &[unitas_asset::cooked_scene::CookedAnimator],
) -> Vec<AnimatorBinding> {
    animators
        .iter()
        .map(|animator| AnimatorBinding {
            entity: entity(animator.entity),
            controller_guid: None,
            enabled: animator.enabled,
            apply_root_motion: animator.apply_root_motion,
            culling_mode: animator.culling_mode,
            update_mode: animator.update_mode,
        })
        .collect()
}

pub(crate) fn navigation_from_cooked(scene: &CookedScene) -> NavigationBinding {
    NavigationBinding {
        agents: scene
            .nav_agents
            .iter()
            .map(|agent| NavMeshAgentComponent {
                entity: entity(agent.entity),
                enabled: agent.enabled,
                agent_type_id: agent.agent_type_id,
                radius: agent.radius,
                speed: agent.speed,
                acceleration: agent.acceleration,
                avoidance_priority: agent.avoidance_priority,
                angular_speed: agent.angular_speed,
                stopping_distance: agent.stopping_distance,
                auto_traverse_off_mesh_link: agent.auto_traverse_off_mesh_link,
                auto_braking: agent.auto_braking,
                auto_repath: agent.auto_repath,
                height: agent.height,
                base_offset: agent.base_offset,
                walkable_mask: agent.walkable_mask,
                obstacle_avoidance_type: agent.obstacle_avoidance_type,
            })
            .collect(),
        obstacles: scene
            .nav_obstacles
            .iter()
            .map(|obstacle| NavMeshObstacleComponent {
                entity: entity(obstacle.entity),
                enabled: obstacle.enabled,
                shape: NavMeshObstacleShape::from_i32(i32::from(obstacle.shape)),
                center: obstacle.center,
                size: obstacle.size,
                radius: obstacle.radius,
                height: obstacle.height,
                carving: obstacle.carving,
                carve_only_stationary: obstacle.carve_only_stationary,
                move_threshold: obstacle.move_threshold,
                time_to_stationary: obstacle.time_to_stationary,
            })
            .collect(),
        links: scene
            .nav_links
            .iter()
            .map(|link| OffMeshLinkComponent {
                entity: entity(link.entity),
                enabled: link.enabled,
                start: link.start.map(entity),
                end: link.end.map(entity),
                cost_override: link.cost_override,
                bi_directional: link.bi_directional,
                activated: link.activated,
                auto_update_positions: link.auto_update_positions,
                area_index: link.area_index,
            })
            .collect(),
        surfaces: scene
            .nav_surfaces
            .iter()
            .map(|surface| NavMeshSurfaceComponent {
                entity: entity(surface.entity),
                enabled: surface.enabled,
                agent_type_id: surface.agent_type_id,
                collect_objects: CollectObjects::from_i32(i32::from(surface.collect_objects)),
                size: surface.size,
                center: surface.center,
                layer_mask: surface.layer_mask,
                use_geometry: surface.use_geometry,
                default_area: surface.default_area,
                triangles: surface
                    .triangles
                    .iter()
                    .zip(surface.areas.iter())
                    .map(|(vertices, area)| SceneNavMeshTriangle {
                        vertices: *vertices,
                        area: *area,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Registers a baked UI sprite under a stable per-entity guid so the canvas
/// GPU path can resolve the texture the payload carried without a source GUID.
fn register_cooked_ui_sprite(entity_id: u64, sprite: Option<&CookedTextureBlob>) -> Option<String> {
    let blob = sprite?;
    let expected = (blob.width as usize).saturating_mul(blob.height as usize) * 4;
    if blob.rgba.len() != expected {
        return None;
    }
    let guid = format!("cooked-ui-sprite-{entity_id:016x}");
    unitas_render::ui_pass::register_ui_sprite_image(
        &guid,
        Rgba8 {
            width: blob.width,
            height: blob.height,
            pixels: blob.rgba.clone(),
        },
    );
    Some(guid)
}

/// The cooked ui elements become the runtime ui element components.
fn ui_elements_from_cooked(scene: &CookedScene) -> Vec<UiElementComponent> {
    scene
        .ui_elements
        .iter()
        .map(|element| match element {
            CookedUiElement::Image {
                entity: id,
                color,
                sprite,
                enabled,
                draw_mode,
                sprite_border,
            } => UiElementComponent::Image(UiImageComponent {
                entity: entity(*id),
                color: *color,
                sprite_guid: register_cooked_ui_sprite(*id, sprite.as_ref()),
                enabled: *enabled,
                draw_mode: draw_mode_from_code(*draw_mode),
                sprite_border: *sprite_border,
            }),
            CookedUiElement::Text {
                entity: id,
                text,
                color,
                font_size,
                enabled,
                best_fit,
                rich_text,
            } => UiElementComponent::Text(UiTextComponent {
                entity: entity(*id),
                text: text.clone(),
                color: *color,
                font_size: *font_size,
                enabled: *enabled,
                best_fit: best_fit.map(|best_fit| TextBestFit {
                    enabled: best_fit.enabled,
                    min_size: best_fit.min_size,
                    max_size: best_fit.max_size,
                }),
                rich_text: *rich_text,
            }),
            CookedUiElement::Button {
                entity: id,
                target_graphic,
                interactable,
            } => UiElementComponent::Button(UiButtonComponent {
                entity: entity(*id),
                target_graphic: target_graphic.map(entity),
                interactable: *interactable,
            }),
            CookedUiElement::Toggle {
                entity: id,
                is_on,
                interactable,
                enabled,
                graphic,
                group,
            } => UiElementComponent::Toggle {
                entity: entity(*id),
                is_on: *is_on,
                interactable: *interactable,
                enabled: *enabled,
                graphic: graphic.map(entity),
                group: group.map(entity),
            },
            CookedUiElement::Slider {
                entity: id,
                value,
                min_value,
                max_value,
                whole_numbers,
                interactable,
                enabled,
                direction,
                fill_rect,
                handle_rect,
            } => UiElementComponent::Slider {
                entity: entity(*id),
                value: *value,
                min_value: *min_value,
                max_value: *max_value,
                whole_numbers: *whole_numbers,
                interactable: *interactable,
                enabled: *enabled,
                direction: *direction,
                fill_rect: fill_rect.map(entity),
                handle_rect: handle_rect.map(entity),
            },
            CookedUiElement::ScrollRect {
                entity: id,
                content,
                viewport,
                horizontal,
                vertical,
                scroll_sensitivity,
                normalized_position,
                enabled,
            } => UiElementComponent::ScrollRect {
                entity: entity(*id),
                content: content.map(entity),
                viewport: viewport.map(entity),
                horizontal: *horizontal,
                vertical: *vertical,
                scroll_sensitivity: *scroll_sensitivity,
                normalized_position: *normalized_position,
                enabled: *enabled,
            },
            CookedUiElement::InputField {
                entity: id,
                text,
                placeholder,
                caret_position,
                interactable,
                character_limit,
                color,
                placeholder_color,
                background_color,
                font_size,
                enabled,
            } => UiElementComponent::InputField {
                entity: entity(*id),
                text: text.clone(),
                placeholder: placeholder.clone(),
                caret_position: *caret_position,
                interactable: *interactable,
                character_limit: *character_limit,
                color: *color,
                placeholder_color: *placeholder_color,
                background_color: *background_color,
                font_size: *font_size,
                enabled: *enabled,
            },
            CookedUiElement::CanvasGroup {
                entity: id,
                alpha,
                interactable,
                blocks_raycasts,
                ignore_parent_groups,
                enabled,
            } => UiElementComponent::CanvasGroup {
                entity: entity(*id),
                alpha: *alpha,
                interactable: *interactable,
                blocks_raycasts: *blocks_raycasts,
                ignore_parent_groups: *ignore_parent_groups,
                enabled: *enabled,
            },
        })
        .collect()
}

pub(crate) fn ui_from_cooked(scene: &CookedScene) -> UiBinding {
    UiBinding {
        canvases: scene
            .canvases
            .iter()
            .map(|canvas| CanvasComponent {
                entity: entity(canvas.entity),
                render_mode: canvas_render_mode_from_code(canvas.render_mode),
                sorting_order: canvas.sorting_order,
                scaler: canvas.scaler.as_ref().map(|scaler| CanvasScalerComponent {
                    ui_scale_mode: canvas_scale_mode_from_code(scaler.ui_scale_mode),
                    reference_resolution: scaler.reference_resolution,
                    screen_match_mode: canvas_match_mode_from_code(scaler.screen_match_mode),
                    match_width_or_height: scaler.match_width_or_height,
                }),
            })
            .collect(),
        rect_transforms: scene
            .rect_transforms
            .iter()
            .map(|rect| RectTransformComponent {
                entity: entity(rect.entity),
                parent: rect.parent.map(entity),
                anchor_min: rect.anchor_min,
                anchor_max: rect.anchor_max,
                anchored_position: rect.anchored_position,
                size_delta: rect.size_delta,
                pivot: rect.pivot,
            })
            .collect(),
        elements: ui_elements_from_cooked(scene),
        layout_groups: scene
            .layout_groups
            .iter()
            .map(|group| UiLayoutGroupComponent {
                entity: entity(group.entity),
                axis: layout_group_axis_from_code(group.axis),
                padding: UiPadding {
                    left: group.padding.left,
                    right: group.padding.right,
                    top: group.padding.top,
                    bottom: group.padding.bottom,
                },
                spacing: group.spacing,
                child_alignment: group.child_alignment,
                child_control_width: group.child_control_width,
                child_control_height: group.child_control_height,
                child_force_expand_width: group.child_force_expand_width,
                child_force_expand_height: group.child_force_expand_height,
                enabled: group.enabled,
            })
            .collect(),
        content_size_fitters: scene
            .content_size_fitters
            .iter()
            .map(|fitter| UiContentSizeFitterComponent {
                entity: entity(fitter.entity),
                horizontal_fit: content_size_fit_from_code(fitter.horizontal_fit),
                vertical_fit: content_size_fit_from_code(fitter.vertical_fit),
                enabled: fitter.enabled,
            })
            .collect(),
        dropdowns: scene
            .dropdowns
            .iter()
            .map(|dropdown| unitas_asset::scene_ui::UiDropdownComponent {
                entity: entity(dropdown.entity),
                options: dropdown.options.clone(),
                selected_index: dropdown.selected_index,
            })
            .collect(),
        grid_layout_groups: scene
            .grid_layout_groups
            .iter()
            .map(|group| unitas_asset::scene_ui::UiGridLayoutGroupComponent {
                entity: entity(group.entity),
                cell_size: group.cell_size,
                spacing: group.spacing,
                constraint: unitas_asset::scene_ui::GridLayoutConstraint::from_u32(
                    group.constraint as u32,
                ),
                constraint_count: group.constraint_count,
                enabled: group.enabled,
            })
            .collect(),
        aspect_ratio_fitters: scene
            .aspect_ratio_fitters
            .iter()
            .map(
                |fitter| unitas_asset::scene_ui::UiAspectRatioFitterComponent {
                    entity: entity(fitter.entity),
                    aspect_ratio: fitter.aspect_ratio,
                    mode: unitas_asset::scene_ui::AspectRatioMode::from_u32(fitter.mode as u32),
                    enabled: fitter.enabled,
                },
            )
            .collect(),
    }
}

/// The builtin primitive the payload names, in the order the cooker writes
/// the enum's discriminants.
fn builtin_primitive_from_code(code: u8) -> Option<unitas_asset::primitive::BuiltinPrimitive> {
    use unitas_asset::primitive::BuiltinPrimitive;
    match code {
        0 => Some(BuiltinPrimitive::Cube),
        1 => Some(BuiltinPrimitive::Sphere),
        2 => Some(BuiltinPrimitive::Capsule),
        3 => Some(BuiltinPrimitive::Cylinder),
        4 => Some(BuiltinPrimitive::Plane),
        5 => Some(BuiltinPrimitive::Quad),
        _ => None,
    }
}

fn draw_mode_from_code(code: u8) -> SpriteDrawMode {
    match code {
        1 => SpriteDrawMode::Sliced,
        2 => SpriteDrawMode::Tiled,
        _ => SpriteDrawMode::Simple,
    }
}

fn canvas_render_mode_from_code(code: u8) -> CanvasRenderMode {
    match code {
        1 => CanvasRenderMode::ScreenSpaceCamera,
        2 => CanvasRenderMode::WorldSpace,
        _ => CanvasRenderMode::ScreenSpaceOverlay,
    }
}

fn canvas_scale_mode_from_code(code: u8) -> CanvasScaleMode {
    match code {
        1 => CanvasScaleMode::ScaleWithScreenSize,
        2 => CanvasScaleMode::ConstantPhysicalSize,
        _ => CanvasScaleMode::ConstantPixelSize,
    }
}

fn canvas_match_mode_from_code(code: u8) -> CanvasMatchMode {
    match code {
        1 => CanvasMatchMode::Shrink,
        2 => CanvasMatchMode::Expand,
        _ => CanvasMatchMode::MatchWidthOrHeight,
    }
}

fn layout_group_axis_from_code(code: u8) -> LayoutGroupAxis {
    match code {
        1 => LayoutGroupAxis::Vertical,
        _ => LayoutGroupAxis::Horizontal,
    }
}

fn content_size_fit_from_code(code: u8) -> ContentSizeFitMode {
    ContentSizeFitMode::from_u32(u32::from(code)).unwrap_or(ContentSizeFitMode::Unconstrained)
}

fn interpolation_from_code(code: u8) -> RigidbodyInterpolation {
    match code {
        1 => RigidbodyInterpolation::Interpolate,
        2 => RigidbodyInterpolation::Extrapolate,
        _ => RigidbodyInterpolation::None,
    }
}

fn collision_from_code(code: u8) -> RigidbodyCollisionDetection {
    match code {
        1 => RigidbodyCollisionDetection::Continuous,
        2 => RigidbodyCollisionDetection::ContinuousDynamic,
        3 => RigidbodyCollisionDetection::ContinuousSpeculative,
        _ => RigidbodyCollisionDetection::Discrete,
    }
}

fn collider_component(collider: &CookedCollider) -> ColliderComponent {
    let material = material_values(collider);
    match &collider.kind {
        CookedColliderKind::Box { size, center } => ColliderComponent::Box(BoxColliderComponent {
            size: *size,
            center: *center,
            is_trigger: collider.is_trigger,
            material,
            material_diagnostic: collider.material_diagnostic.clone(),
            include_layers: collider.include_layers,
            exclude_layers: collider.exclude_layers,
            layer_override_priority: collider.layer_override_priority.unwrap_or(0),
        }),
        CookedColliderKind::Sphere { radius, center } => {
            ColliderComponent::Sphere(SphereColliderComponent {
                radius: *radius,
                center: *center,
                is_trigger: collider.is_trigger,
                material,
                material_diagnostic: collider.material_diagnostic.clone(),
                include_layers: collider.include_layers,
                exclude_layers: collider.exclude_layers,
                layer_override_priority: collider.layer_override_priority.unwrap_or(0),
            })
        }
        CookedColliderKind::Capsule {
            radius,
            height,
            direction,
            center,
        } => ColliderComponent::Capsule(CapsuleColliderComponent {
            radius: *radius,
            height: *height,
            direction: *direction,
            center: *center,
            is_trigger: collider.is_trigger,
            material,
            material_diagnostic: collider.material_diagnostic.clone(),
            geometry_diagnostic: collider.geometry_diagnostic.clone(),
            include_layers: collider.include_layers,
            exclude_layers: collider.exclude_layers,
            layer_override_priority: collider.layer_override_priority.unwrap_or(0),
        }),
        CookedColliderKind::Mesh {
            convex,
            center,
            source,
        } => {
            let (mesh_file_id, mesh_guid, mesh_diagnostic) = match source {
                CookedMeshSource::Builtin { file_id, guid } => {
                    (Some(*file_id), Some(guid.clone()), None)
                }
                CookedMeshSource::Baked { .. } => (None, None, None),
                CookedMeshSource::Failed { diagnostic } => (None, None, Some(diagnostic.clone())),
            };
            ColliderComponent::Mesh(MeshColliderComponent {
                mesh_guid,
                mesh_file_id,
                mesh_path: None,
                convex: *convex,
                center: *center,
                is_trigger: collider.is_trigger,
                material,
                material_diagnostic: collider.material_diagnostic.clone(),
                mesh_diagnostic,
                include_layers: collider.include_layers,
                exclude_layers: collider.exclude_layers,
                layer_override_priority: collider.layer_override_priority.unwrap_or(0),
            })
        }
    }
}

#[cfg(test)]
mod baked_side_map_tests {
    use super::*;
    use unitas_asset::cooked_project::default_project;
    use unitas_asset::cooked_scene::{
        CookedCollider, CookedColliderKind, CookedMaterial, CookedMeshRenderer, CookedMeshSource,
        CookedNode, CookedPhysicsBody, CookedRenderMesh, CookedTextureBlob,
    };

    fn scene_with(
        mesh_renderers: Vec<CookedMeshRenderer>,
        bodies: Vec<CookedPhysicsBody>,
    ) -> CookedScene {
        CookedScene {
            dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
            reverb_zones: Vec::new(),
            volumes: Vec::new(),
            volume_profiles: Vec::new(),
            scene_name: String::from("probe"),
            digest: 0,
            nodes: vec![CookedNode {
                id: 1,
                name: String::from("Root"),
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                parent: None,
            }],
            scripts: Vec::new(),
            bodies,
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            rigidbodies_2d: Vec::new(),
            audio: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers,
            lights: Vec::new(),
            lights_2d: Vec::new(),
            environment: None,
            sprites: Vec::new(),
            particles: Vec::new(),
            trails: Vec::new(),
            animators: Vec::new(),
            nav_agents: Vec::new(),
            nav_obstacles: Vec::new(),
            nav_links: Vec::new(),
            nav_surfaces: Vec::new(),
            terrains: Vec::new(),
            canvases: Vec::new(),
            rect_transforms: Vec::new(),
            ui_elements: Vec::new(),
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
            tilemaps: Vec::new(),
            cloths: Vec::new(),
            entity_layers: std::collections::BTreeMap::new(),
            project_settings: default_project(),
        }
    }

    #[test]
    fn baked_render_and_material_extractors_key_by_entity() {
        let scene = scene_with(
            vec![CookedMeshRenderer {
                entity: 7,
                mesh: CookedRenderMesh::Baked {
                    positions: vec![[0.0, 0.0, 0.0]],
                    normals: vec![[0.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]],
                    indices: vec![0],
                },
                material: CookedMaterial {
                    color: [1.0, 0.0, 0.0, 1.0],
                    metallic: None,
                    smoothness: None,
                    emission_color: None,
                    albedo: Some(CookedTextureBlob {
                        width: 1,
                        height: 1,
                        srgb: true,
                        normal_map: false,
                        rgba: vec![10, 20, 30, 255],
                    }),
                    normal: None,
                    emission: None,
                    diagnostic: None,
                },
                enabled: true,
                cast_shadows: 1,
            }],
            Vec::new(),
        );
        let meshes = baked_render_meshes_from_cooked(&scene);
        let materials = baked_render_materials_from_cooked(&scene);
        assert!(meshes.contains_key(&7));
        assert_eq!(meshes[&7].positions.len(), 1);
        assert!(materials[&7].albedo.is_some());
    }

    #[test]
    fn baked_collider_extractor_keeps_convex_and_geometry() {
        let scene = scene_with(
            Vec::new(),
            vec![CookedPhysicsBody {
                entity: 3,
                layer: 0,
                rigidbody: None,
                colliders: vec![CookedCollider {
                    kind: CookedColliderKind::Mesh {
                        convex: true,
                        center: [0.0; 3],
                        source: CookedMeshSource::Baked {
                            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                            indices: vec![0, 1, 2],
                        },
                    },
                    is_trigger: false,
                    material: None,
                    material_diagnostic: None,
                    geometry_diagnostic: None,
                    include_layers: None,
                    exclude_layers: None,
                    layer_override_priority: None,
                }],
                character_controller: None,
                wheels: Vec::new(),
                articulation: None,
            }],
        );
        let meshes = baked_collider_meshes_from_cooked(&scene);
        assert_eq!(meshes[&3].len(), 1);
        assert!(meshes[&3][0].convex);
        assert_eq!(meshes[&3][0].indices, vec![0, 1, 2]);
    }
}

#[cfg(test)]
mod cooked_canvas_tests {
    use super::*;
    use crate::canvas::{CanvasState, SliderDirection};
    use unitas_asset::cooked_scene::{CookedScene, CookedUiElement, cook_scene_file};

    const SCREEN: [f32; 2] = [800.0, 600.0];

    fn control_entity(
        scene: &CookedScene,
        pick: impl Fn(&CookedUiElement) -> bool,
        name: &str,
    ) -> Result<EntityId, Box<dyn std::error::Error>> {
        let element = scene
            .ui_elements
            .iter()
            .find(|element| pick(element))
            .ok_or_else(|| format!("the cooked scene has no {name}"))?;
        Ok(match element {
            CookedUiElement::Image { entity, .. }
            | CookedUiElement::Text { entity, .. }
            | CookedUiElement::Button { entity, .. }
            | CookedUiElement::Toggle { entity, .. }
            | CookedUiElement::Slider { entity, .. }
            | CookedUiElement::ScrollRect { entity, .. }
            | CookedUiElement::InputField { entity, .. }
            | CookedUiElement::CanvasGroup { entity, .. } => EntityId::new(*entity),
        })
    }

    #[test]
    fn a_cooked_control_scene_reaches_the_canvas_state() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!(
            "unitas_runtime_cooked_controls_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Assets"))?;
        let scene_path = root.join("Assets/Controls.unity");
        std::fs::write(&scene_path, CONTROL_SCENE)?;
        let cooked = cook_scene_file(&scene_path, None)?;
        let bytes = cooked.encode()?;
        let decoded = CookedScene::decode(&bytes)?;
        let state = CanvasState::new(ui_from_cooked(&decoded));

        let toggle_entity = control_entity(
            &decoded,
            |element| matches!(element, CookedUiElement::Toggle { .. }),
            "toggle",
        )?;
        let toggle = state
            .toggle(toggle_entity)
            .ok_or("the canvas state has no toggle")?;
        assert!(toggle.is_on);
        assert!(toggle.interactable);
        assert!(toggle.enabled);
        assert!(toggle.graphic.is_some());
        assert_eq!(toggle.group, None);

        let slider_entity = control_entity(
            &decoded,
            |element| matches!(element, CookedUiElement::Slider { .. }),
            "slider",
        )?;
        let slider = state
            .slider(slider_entity)
            .ok_or("the canvas state has no slider")?;
        assert_eq!(slider.value, 0.25);
        assert_eq!(slider.min_value, 0.0);
        assert_eq!(slider.max_value, 1.0);
        assert!(!slider.whole_numbers);
        assert!(slider.interactable);
        assert!(slider.enabled);
        assert_eq!(slider.direction, SliderDirection::LeftToRight);
        assert!(slider.fill_rect.is_some());
        assert!(slider.handle_rect.is_some());

        let scroll_entity = control_entity(
            &decoded,
            |element| matches!(element, CookedUiElement::ScrollRect { .. }),
            "scroll rect",
        )?;
        let scroll = state
            .scroll_rect(scroll_entity)
            .ok_or("the canvas state has no scroll rect")?;
        assert!(scroll.content.is_some());
        assert!(scroll.viewport.is_some());
        assert!(scroll.horizontal);
        assert!(!scroll.vertical);
        assert_eq!(scroll.scroll_sensitivity, 20.0);
        assert!(scroll.enabled);

        let field_entity = control_entity(
            &decoded,
            |element| matches!(element, CookedUiElement::InputField { .. }),
            "input field",
        )?;
        let field = state
            .input_field(field_entity)
            .ok_or("the canvas state has no input field")?;
        assert_eq!(field.text, "Ada");
        assert_eq!(field.placeholder, "Name");
        assert_eq!(field.character_limit, 12);
        assert!(field.interactable);
        assert!(field.enabled);

        let group_entity = control_entity(
            &decoded,
            |element| matches!(element, CookedUiElement::CanvasGroup { .. }),
            "canvas group",
        )?;
        let group = state
            .canvas_group(group_entity)
            .ok_or("the canvas state has no canvas group")?;
        assert_eq!(group.alpha, 0.5);
        assert!(group.interactable);
        assert!(group.blocks_raycasts);
        assert!(!group.ignore_parent_groups);
        assert!(group.enabled);

        let items = state.draw_items(SCREEN);
        let drawn = |color: [f32; 4]| {
            items
                .iter()
                .find(|item| item.color == color)
                .ok_or("the canvas did not draw the expected run")
        };
        let check_mark = drawn([0.0, 1.0, 0.0, 1.0])?;
        assert_eq!(check_mark.rect_px[2], 20.0);
        let fill = drawn([0.0, 0.0, 1.0, 1.0])?;
        assert_eq!(fill.rect_px[2], 50.0);
        let dimmed = drawn([1.0, 0.0, 1.0, 0.5])?;
        assert_eq!(dimmed.rect_px[2], 100.0);
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    const CONTROL_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Hud, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas: {m_GameObject: {fileID: 1}, m_RenderMode: 0, m_SortingOrder: 0}
--- !u!1 &4
GameObject: {m_Name: SoundToggle, m_Layer: 5}
--- !u!224 &5
RectTransform: {m_GameObject: {fileID: 4}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -20}, m_SizeDelta: {x: 40, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &6
GameObject: {m_Name: CheckMark, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 5}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 1, b: 0, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 4}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 9085046f02f69544eb97fd06b6048fe2, type: 3}, m_IsOn: 1, m_Interactable: 1, m_Graphic: {fileID: 8}}
--- !u!1 &10
GameObject: {m_Name: VolumeSlider, m_Layer: 5}
--- !u!224 &11
RectTransform: {m_GameObject: {fileID: 10}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -80}, m_SizeDelta: {x: 200, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &12
GameObject: {m_Name: Fill, m_Layer: 5}
--- !u!224 &13
RectTransform: {m_GameObject: {fileID: 12}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 200, y: 0}, m_Pivot: {x: 0, y: 0.5}}
--- !u!114 &14
MonoBehaviour: {m_GameObject: {fileID: 12}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 0, b: 1, a: 1}}
--- !u!1 &15
GameObject: {m_Name: Handle, m_Layer: 5}
--- !u!224 &16
RectTransform: {m_GameObject: {fileID: 15}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &17
MonoBehaviour: {m_GameObject: {fileID: 15}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 0, a: 1}}
--- !u!114 &18
MonoBehaviour: {m_GameObject: {fileID: 10}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 67db9e8f0e2ae9c40bc1e2b64352a6b4, type: 3}, m_Value: 0.25, m_MinValue: 0, m_MaxValue: 1, m_WholeNumbers: 0, m_Interactable: 1, m_Direction: 0, m_FillRect: {fileID: 13}, m_HandleRect: {fileID: 16}}
--- !u!1 &19
GameObject: {m_Name: LogView, m_Layer: 5}
--- !u!224 &20
RectTransform: {m_GameObject: {fileID: 19}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -120}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &21
GameObject: {m_Name: Viewport, m_Layer: 5}
--- !u!224 &22
RectTransform: {m_GameObject: {fileID: 21}, m_Father: {fileID: 20}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &23
GameObject: {m_Name: Content, m_Layer: 5}
--- !u!224 &24
RectTransform: {m_GameObject: {fileID: 23}, m_Father: {fileID: 22}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 400}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &25
MonoBehaviour: {m_GameObject: {fileID: 19}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 1aa08ab6e0800fa44ae55d278d1423e3, type: 3}, m_Content: {fileID: 24}, m_Viewport: {fileID: 22}, m_Horizontal: 1, m_Vertical: 0, m_ScrollSensitivity: 20}
--- !u!1 &26
GameObject: {m_Name: NameField, m_Layer: 5}
--- !u!224 &27
RectTransform: {m_GameObject: {fileID: 26}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -260}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &28
GameObject: {m_Name: FieldText, m_Layer: 5}
--- !u!224 &29
RectTransform: {m_GameObject: {fileID: 28}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &30
MonoBehaviour: {m_GameObject: {fileID: 28}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Ada\", m_FontSize: 16, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &31
GameObject: {m_Name: Placeholder, m_Layer: 5}
--- !u!224 &32
RectTransform: {m_GameObject: {fileID: 31}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &33
MonoBehaviour: {m_GameObject: {fileID: 31}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Name\", m_FontSize: 16, m_Color: {r: 0.6, g: 0.6, b: 0.6, a: 0.85}}
--- !u!114 &34
MonoBehaviour: {m_GameObject: {fileID: 26}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 2da0c512f12947e489f739169773d7ca, type: 3}, m_Text: {fileID: 30}, m_Placeholder: {fileID: 33}, m_CharacterLimit: 12, m_Interactable: 1}
--- !u!1 &35
GameObject: {m_Name: Dimmed, m_Layer: 5}
--- !u!224 &36
RectTransform: {m_GameObject: {fileID: 35}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 100, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &37
GameObject: {m_Name: DimmedImage, m_Layer: 5}
--- !u!224 &38
RectTransform: {m_GameObject: {fileID: 37}, m_Father: {fileID: 36}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &39
MonoBehaviour: {m_GameObject: {fileID: 37}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 0, b: 1, a: 1}}
--- !u!114 &40
MonoBehaviour: {m_GameObject: {fileID: 35}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 0dc44c1031e13a943bb63640046fad76, type: 3}, m_Alpha: 0.5, m_Interactable: 1, m_BlocksRaycasts: 1, m_IgnoreParentGroups: 0}
";
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use unitas_asset::cooked_project::default_project;
    use unitas_asset::cooked_scene::{CookedNode, CookedScene, CookedScript};
    use unitas_core::EntityId;

    use crate::{LoadSceneMode, Runtime};

    /// The cooked entity whose authored layer the payload carries.
    const COOKED_ENTITY: u64 = 1;

    /// A payload with one node, optionally carrying an authored layer.
    fn layered_scene(name: &str, layer: Option<u32>) -> CookedScene {
        let mut cooked = CookedScene::new(name);
        cooked.nodes.push(CookedNode {
            id: 0,
            name: String::from("Root"),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        });
        if let Some(layer) = layer {
            cooked.entity_layers.insert(0, layer);
        }
        cooked
    }

    /// A payload whose cooked entity carries an authored layer.
    fn scene_with_authored_layer() -> CookedScene {
        CookedScene {
            dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
            reverb_zones: Vec::new(),
            volumes: Vec::new(),
            volume_profiles: Vec::new(),
            scene_name: String::from("layers"),
            digest: 0,
            nodes: vec![CookedNode {
                id: COOKED_ENTITY,
                name: String::from("Root"),
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                parent: None,
            }],
            scripts: Vec::new(),
            bodies: Vec::new(),
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            rigidbodies_2d: Vec::new(),
            audio: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers: Vec::new(),
            lights: Vec::new(),
            lights_2d: Vec::new(),
            environment: None,
            sprites: Vec::new(),
            particles: Vec::new(),
            trails: Vec::new(),
            animators: Vec::new(),
            nav_agents: Vec::new(),
            nav_obstacles: Vec::new(),
            nav_links: Vec::new(),
            nav_surfaces: Vec::new(),
            terrains: Vec::new(),
            canvases: Vec::new(),
            rect_transforms: Vec::new(),
            ui_elements: Vec::new(),
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
            tilemaps: Vec::new(),
            cloths: Vec::new(),
            entity_layers: BTreeMap::from([(COOKED_ENTITY, 8)]),
            project_settings: default_project(),
        }
    }

    #[test]
    fn cooked_scene_bytes_preserve_entity_layers_without_source_file()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = scene_with_authored_layer().encode()?;

        let mut runtime = Runtime::new()?;
        // The first load takes entity base 1, so the cooked entity 1 becomes
        // runtime entity 2.
        let single_base = runtime.next_entity_base();
        assert_eq!(single_base, 1);
        runtime.load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Single, |_, f| f())?;
        let single_entity = EntityId::new(single_base + COOKED_ENTITY);
        assert_eq!(single_entity.as_u64(), 2);
        assert_eq!(
            runtime.navigation.entity_layers().get(&single_entity),
            Some(&8)
        );
        assert_eq!(runtime.navigation.entity_layers().len(), 1);

        // The additive load takes the next free base, so the same cooked
        // entity lands on a different runtime entity.
        let additive_base = runtime.next_entity_base();
        assert_eq!(additive_base, 2);
        runtime.load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Additive, |_, f| f())?;
        let additive_entity = EntityId::new(additive_base + COOKED_ENTITY);
        assert_eq!(additive_entity.as_u64(), 3);
        assert_ne!(additive_entity, single_entity);
        assert_eq!(
            runtime.navigation.entity_layers().get(&additive_entity),
            Some(&8)
        );
        assert_eq!(
            runtime.navigation.entity_layers().get(&single_entity),
            Some(&8)
        );
        assert_eq!(runtime.navigation.entity_layers().len(), 2);
        Ok(())
    }

    #[test]
    fn a_single_reload_does_not_inherit_the_layers_of_the_scene_it_replaces()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = layered_scene("layers", Some(8)).encode()?;
        let bare = layered_scene("bare", None).encode()?;

        let mut runtime = Runtime::new()?;
        runtime.load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Single, |_, f| f())?;
        assert_eq!(
            runtime.navigation.entity_layers().get(&EntityId::new(1)),
            Some(&8),
            "the loaded scene records its authored layer"
        );

        runtime.load_cooked_scene_bytes_with_hook(&bare, LoadSceneMode::Single, |_, f| f())?;
        assert!(
            runtime.navigation.entity_layers().is_empty(),
            "a single reload does not inherit the layers of the scene it replaces: {:?}",
            runtime.navigation.entity_layers()
        );
        Ok(())
    }

    #[test]
    fn a_single_reload_keeps_the_layers_of_the_persistent_entities()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut cooked = layered_scene("layers", Some(8));
        cooked.scripts.push(CookedScript {
            entity: 0,
            guid: String::from("0123456789abcdef0123456789abcdef"),
            fields: BTreeMap::new(),
        });
        let bytes = cooked.encode()?;
        let bare = layered_scene("bare", None).encode()?;

        let mut runtime = Runtime::new()?;
        runtime.load_cooked_scene_bytes_with_hook(&bytes, LoadSceneMode::Single, |_, f| f())?;
        runtime.dont_destroy_on_load(EntityId::new(1))?;

        runtime.load_cooked_scene_bytes_with_hook(&bare, LoadSceneMode::Single, |_, f| f())?;
        assert_eq!(
            runtime.navigation.entity_layers().get(&EntityId::new(1)),
            Some(&8),
            "the layer of a persistent entity survives the reload"
        );
        Ok(())
    }

    #[test]
    fn an_additive_scene_unload_removes_the_layers_of_the_unloaded_scene()
    -> Result<(), Box<dyn std::error::Error>> {
        let first = layered_scene("first", Some(8)).encode()?;
        let second = layered_scene("second", Some(3)).encode()?;

        let mut runtime = Runtime::new()?;
        runtime.load_cooked_scene_bytes_with_hook(&first, LoadSceneMode::Single, |_, f| f())?;
        let first_entity = EntityId::new(1);
        let additive_base = runtime.next_entity_base();
        runtime.load_cooked_scene_bytes_with_hook(&second, LoadSceneMode::Additive, |_, f| f())?;
        let second_entity = EntityId::new(additive_base);
        assert_eq!(
            runtime.navigation.entity_layers().get(&second_entity),
            Some(&3),
            "the additive scene records its authored layer"
        );

        runtime.unload_scene("second")?;
        assert_eq!(
            runtime.navigation.entity_layers().get(&second_entity),
            None,
            "the layers of the unloaded scene are gone: {:?}",
            runtime.navigation.entity_layers()
        );
        assert_eq!(
            runtime.navigation.entity_layers().get(&first_entity),
            Some(&8),
            "the layers of the still loaded scene remain"
        );
        Ok(())
    }

    #[test]
    fn an_additive_scene_unload_keeps_the_layers_of_the_persistent_entities()
    -> Result<(), Box<dyn std::error::Error>> {
        let first = layered_scene("first", Some(8)).encode()?;
        let mut cooked = layered_scene("second", Some(3));
        cooked.scripts.push(CookedScript {
            entity: 0,
            guid: String::from("0123456789abcdef0123456789abcdef"),
            fields: BTreeMap::new(),
        });
        let second = cooked.encode()?;

        let mut runtime = Runtime::new()?;
        runtime.load_cooked_scene_bytes_with_hook(&first, LoadSceneMode::Single, |_, f| f())?;
        let additive_base = runtime.next_entity_base();
        runtime.load_cooked_scene_bytes_with_hook(&second, LoadSceneMode::Additive, |_, f| f())?;
        let second_entity = EntityId::new(additive_base);
        runtime.dont_destroy_on_load(second_entity)?;

        runtime.unload_scene("second")?;
        assert_eq!(
            runtime.navigation.entity_layers().get(&second_entity),
            Some(&3),
            "the layer of a persistent entity survives the unload"
        );
        Ok(())
    }
}
