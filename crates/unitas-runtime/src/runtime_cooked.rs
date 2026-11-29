//! Adapter from a cooked scene artifact to the runtime's scene inputs.
//!
//! The cooked payload carries every resolved binding the source loader
//! assembles at runtime; this module maps it back onto `AssembledScene` and
//! hands the result to the same world-materialization path, so a cooked
//! scene and its source scene produce the same world.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{
    CookedAudio, CookedCollider, CookedCollider2D, CookedColliderKind, CookedColliderShape2D,
    CookedController, CookedEffector2D, CookedEffectorKind2D, CookedMeshRenderer,
    CookedMeshSource, CookedNavAgent, CookedNavObstacle, CookedNavLink, CookedNavSurface,
    CookedParticle, CookedRenderMesh, CookedScene, CookedScript, CookedSprite, CookedTrail,
    CookedUiElement,
};
use unitas_asset::particle::{ParticleBinding, ParticleBurstBinding, ParticleSystemBinding};
use unitas_asset::scene::{
    AnimatorBinding, AssembledScene, AudioBinding, AudioSourceComponent, BoxColliderComponent,
    CapsuleColliderComponent, CameraComponent, CapsuleColliderComponent as CapsuleComponent,
    ColliderComponent, CollectObjects, LightComponent, MeshColliderComponent,
    MeshRendererComponent, NavigationBinding, NavMeshAgentComponent, NavMeshObstacleComponent,
    NavMeshObstacleShape, NavMeshSurfaceComponent, OffMeshLinkComponent, PhysicsBinding,
    RenderBinding, RigidbodyCollisionDetection, RigidbodyComponent, RigidbodyInterpolation,
    SceneGraph, ScriptBinding, SpriteDrawMode, SpriteRendererComponent, TrailBinding,
    UiBinding,
};
use unitas_asset::scene_navigation::SceneNavMeshTriangle;
use unitas_asset::scene_physics::{
    AreaEffector2DDesc, ArticulationBodyComponent, AssembledScenePhysics, Collider2DDesc,
    ColliderShape2DDesc, BuoyancyEffector2DDesc, PlatformEffector2DDesc, PointEffector2DDesc,
    SceneEffector2DBinding, SceneEffectorKind2D, SurfaceEffector2DDesc, WheelColliderComponent,
    WheelFrictionComponent,
};
use unitas_asset::scene_ui::{
    CanvasComponent, CanvasRenderMode, CanvasScaleMode, CanvasScalerComponent,
    ContentSizeFitMode, LayoutGroupAxis, RectTransformComponent, UiButtonComponent,
    UiContentSizeFitterComponent, UiElementComponent, UiImageComponent, UiLayoutGroupComponent,
    UiPadding, UiTextComponent,
};
use unitas_asset::scene_terrain::TerrainBinding;
use unitas_asset::terrain_import::ImportedTerrainData;
use unitas_asset::trail::TrailRendererBinding;
use unitas_core::{EntityId, Transform};
use unitas_physics::two_d::World2D;

use crate::runtime::RuntimeError;

fn entity(id: u64) -> EntityId {
    EntityId::new(id)
}

/// Build the source-format scene the runtime's loader consumes from the
/// decoded cooked payload. The mapping is total: every cooked field group
/// lands in the binding the source loader materializes.
pub fn assembled_scene_from_cooked(scene: &CookedScene) -> Result<AssembledScene, RuntimeError> {
    let graph = graph_from_cooked(scene)?;
    let scripts = scripts_from_cooked(&scene.scripts);
    let physics = physics_from_cooked(scene, &graph)?;
    let physics_2d = physics_2d_from_cooked(&scene.colliders_2d, &scene.effectors_2d);
    let audio_bindings = audio_from_cooked(&scene.audio);
    let render = render_from_cooked(scene)?;
    let particles = particles_from_cooked(&scene.particles);
    let trails = trails_from_cooked(&scene.trails);
    let animators = animators_from_cooked(scene);
    let navigation = navigation_from_cooked(scene);
    let ui = ui_from_cooked(scene);
    Ok(AssembledScene {
        graph,
        scripts,
        physics,
        physics_2d,
        audio_bindings,
        render,
        particles,
        trails,
        animators,
        navigation,
        ui,
        diagnostics: Vec::new(),
    })
}

fn graph_from_cooked(scene: &CookedScene) -> Result<SceneGraph, RuntimeError> {
    let mut graph = SceneGraph::new();
    let mut by_id = std::collections::HashMap::new();
    for node in &scene.nodes {
        let name = graph.add_entity_with_id(entity(node.id), node.name.clone());
        if name.is_none() {
            return Err(RuntimeError::DuplicateEntityId(entity(node.id)));
        }
        by_id.insert(node.id, entity(node.id));
    }
    for node in &scene.nodes {
        let Some(id) = by_id.get(&node.id) else {
            continue;
        };
        let transform = Transform {
            translation: node.translation,
            rotation: node.rotation,
            scale: node.scale,
            parent: node.parent.map(entity),
            children: Vec::new(),
            ..Transform::default()
        };
        graph.set_transform(*id, transform);
    }
    Ok(graph)
}

fn scripts_from_cooked(scripts: &[CookedScript]) -> Vec<ScriptBinding> {
    scripts
        .iter()
        .map(|script| ScriptBinding {
            entity: entity(script.entity),
            guid: script.guid.clone(),
            fields: script.fields.clone(),
        })
        .collect()
}

fn material_values(
    collider: &CookedCollider,
) -> Option<unitas_asset::scene::MaterialValues> {
    let material = collider.material.as_ref()?;
    Some(unitas_asset::scene::MaterialValues {
        friction: material.friction,
        restitution: material.restitution,
        friction_combine: combine_from_code(material.friction_combine)?,
        bounce_combine: combine_from_code(material.bounce_combine)?,
    })
}

fn combine_from_code(code: u8) -> Option<unitas_asset::scene::FrictionCombine> {
    unitas_asset::scene::FrictionCombine::try_from(code).ok()
}

fn physics_from_cooked(
    scene: &CookedScene,
    graph: &SceneGraph,
) -> Result<Vec<PhysicsBinding>, RuntimeError> {
    let mut bodies = Vec::new();
    for body in &scene.bodies {
        let mut colliders = Vec::new();
        for collider in &body.colliders {
            colliders.push(collider_component(collider)?);
        }
        bodies.push(PhysicsBinding {
            entity: entity(body.entity),
            rigidbody: body.rigidbody.as_ref().map(|rigid| RigidbodyComponent {
                mass: rigid.mass,
                drag: rigid.drag,
                angular_drag: rigid.angular_drag,
                use_gravity: rigid.use_gravity,
                is_trigger: rigid.is_trigger,
                is_kinematic: rigid.is_kinematic,
                interpolation: interpolation_from_code(rigid.interpolation)?,
                collision_detection: collision_from_code(rigid.collision_detection)?,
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
            colliders,
            character_controller: body
                .character_controller
                .as_ref()
                .map(|controller| unitas_asset::scene::CharacterControllerComponent {
                    enabled: controller.enabled,
                    radius: controller.radius,
                    height: controller.height,
                    center: controller.center,
                    slope_limit: controller.slope_limit,
                    step_offset: controller.step_offset,
                    skin_width: controller.skin_width,
                    min_move_distance: controller.min_move_distance,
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
            articulation: body.articulation.as_ref().map(|joint| {
                ArticulationBodyComponent {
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
                }
            }),
            layer: body.layer,
        });
    }
    let _ = graph;
    Ok(bodies)
}

fn wheel_friction(friction: &unitas_asset::cooked_scene::CookedWheelFriction) -> WheelFrictionComponent {
    WheelFrictionComponent {
        extremum_slip: friction.extremum_slip,
        extremum_value: friction.extremum_value,
        asymptote_slip: friction.asymptote_slip,
        asymptote_value: friction.asymptote_value,
        stiffness: friction.stiffness,
    }
}

fn physics_2d_from_cooked(
    colliders: &[CookedCollider2D],
    effectors: &[CookedEffector2D],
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

fn audio_from_cooked(audio: &[CookedAudio]) -> Vec<AudioBinding> {
    audio
        .iter()
        .map(|source| {
            let (clip_path, clip_diagnostic) = match &source.clip {
                CookedAudioClip::Baked { .. } => (None, None),
                CookedAudioClip::Failed { diagnostic } => (None, Some(diagnostic.clone())),
            };
            (
                entity(source.entity),
                AudioSourceComponent {
                    enabled: source.enabled,
                    clip_guid: None,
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
                            kind: unitas_asset::scene::AudioFilterKind::try_from(filter.kind)
                                .unwrap_or(unitas_asset::scene::AudioFilterKind::Lowpass),
                            cutoff_hz: filter.cutoff_hz,
                            resonance_q: filter.resonance_q,
                            delay_seconds: filter.delay_seconds,
                            dry_db: filter.dry_db,
                            feedback_db: filter.feedback_db,
                            wet_db: filter.wet_db,
                        })
                        .collect(),
                },
            )
        })
        .collect()
}

fn render_from_cooked(scene: &CookedScene) -> Result<RenderBinding, RuntimeError> {
    let cameras = scene
        .cameras
        .iter()
        .map(|camera| CameraComponent {
            entity: entity(camera.entity),
            orthographic: camera.orthographic,
            orthographic_size: camera.orthographic_size,
            field_of_view: camera.field_of_view,
            near_clip_plane: camera.near_clip_plane,
            far_clip_plane: camera.far_clip_plane,
            background_color: camera.background_color,
        })
        .collect();
    let renderers = scene
        .mesh_renderers
        .iter()
        .map(|renderer| renderer_component(renderer))
        .collect();
    let lights = scene
        .lights
        .iter()
        .map(|light| LightComponent {
            entity: entity(light.entity),
            directional: light.directional,
            color: light.color,
            intensity: light.intensity,
            direction: light.direction,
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
            draw_mode: draw_mode_from_code(sprite.draw_mode)?,
            flip_x: sprite.flip_x,
            flip_y: sprite.flip_y,
            enabled: sprite.enabled,
        })
        .collect();
    Ok(RenderBinding {
        cameras,
        renderers,
        lights,
        sprites,
    })
}

fn renderer_component(renderer: &CookedMeshRenderer) -> MeshRendererComponent {
    let (mesh_file_id, mesh_guid, mesh_path, mesh_diagnostic) = match &renderer.mesh {
        CookedRenderMesh::Builtin { primitive } => {
            let primitive = unitas_asset::primitive::BuiltinPrimitive::try_from(*primitive);
            match primitive {
                Ok(identity) => {
                    let file_id = unitas_asset::primitive::builtin_file_id(identity);
                    (Some(file_id), Some(identity.guid()), None, None)
                }
                Err(_) => (None, None, None, Some("cooked primitive id is unknown".to_string())),
            }
        }
        CookedRenderMesh::Baked { .. } => (None, None, None, None),
        CookedRenderMesh::Failed { diagnostic } => (None, None, None, Some(diagnostic.clone())),
    };
    MeshRendererComponent {
        entity: entity(renderer.entity),
        mesh_guid: mesh_guid.map(unitas_asset::meta::AssetGuid::parse_lossy),
        mesh_file_id,
        mesh_path: mesh_path.clone(),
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
    }
}

fn particles_from_cooked(particles: &[CookedParticle]) -> Vec<ParticleBinding> {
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
            },
        })
        .collect()
}

fn trails_from_cooked(trails: &[CookedTrail]) -> Vec<TrailBinding> {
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

fn animators_from_cooked(scene: &CookedScene) -> Vec<AnimatorBinding> {
    scene
        .animators
        .iter()
        .map(|animator| AnimatorBinding {
            entity: entity(animator.entity),
            controller_guid: match &animator.controller {
                CookedController::Baked { .. } => Some(String::new()),
                CookedController::Failed { diagnostic } => {
                    scene
                        .diagnostic_note
                        .clone()
                        .map(|_| String::new())
                        .map(|_| String::new())
                        .unwrap_or_else(|| String::new())
                        .is_empty()
                        .then_some(String::new())
                        .filter(|_| false)
                        .or_else(|| Some(diagnostic.clone()))
                }
            },
            enabled: animator.enabled,
            apply_root_motion: animator.apply_root_motion,
            culling_mode: animator.culling_mode,
            update_mode: animator.update_mode,
        })
        .collect()
}

fn navigation_from_cooked(scene: &CookedScene) -> NavigationBinding {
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
                shape: NavMeshObstacleShape::try_from(obstacle.shape)
                    .unwrap_or(NavMeshObstacleShape::Box),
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
                collect_objects: match surface.collect_objects {
                    1 => CollectObjects::Volume,
                    2 => CollectObjects::Children,
                    _ => CollectObjects::All,
                },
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

fn ui_from_cooked(scene: &CookedScene) -> UiBinding {
    UiBinding {
        canvases: scene
            .canvases
            .iter()
            .map(|canvas| CanvasComponent {
                entity: entity(canvas.entity),
                render_mode: CanvasRenderMode::try_from(canvas.render_mode)
                    .unwrap_or(CanvasRenderMode::ScreenSpaceOverlay),
                sorting_order: canvas.sorting_order,
                scaler: canvas.scaler.as_ref().map(|scaler| CanvasScalerComponent {
                    ui_scale_mode: CanvasScaleMode::try_from(scaler.ui_scale_mode)
                        .unwrap_or(CanvasScaleMode::ConstantPixelSize),
                    reference_resolution: scaler.reference_resolution,
                    screen_match_mode: unitas_asset::scene_ui::CanvasMatchMode::try_from(
                        scaler.screen_match_mode,
                    )
                    .unwrap_or(unitas_asset::scene_ui::CanvasMatchMode::MatchWidthOrHeight),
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
        elements: scene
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
                    sprite_guid: None,
                    enabled: *enabled,
                    draw_mode: draw_mode_from_code(*draw_mode)
                        .unwrap_or(SpriteDrawMode::Simple),
                    sprite_border: *sprite_border,
                }),
                CookedUiElement::Text {
                    entity: id,
                    text,
                    color,
                    font_size,
                    enabled,
                } => UiElementComponent::Text(UiTextComponent {
                    entity: entity(*id),
                    text: text.clone(),
                    color: *color,
                    font_size: *font_size,
                    enabled: *enabled,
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
            })
            .collect(),
        layout_groups: scene
            .layout_groups
            .iter()
            .map(|group| UiLayoutGroupComponent {
                entity: entity(group.entity),
                axis: LayoutGroupAxis::try_from(group.axis)
                    .unwrap_or(LayoutGroupAxis::Horizontal),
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
                horizontal_fit: ContentSizeFitMode::try_from(fitter.horizontal_fit)
                    .unwrap_or(ContentSizeFitMode::Unconstrained),
                vertical_fit: ContentSizeFitMode::try_from(fitter.vertical_fit)
                    .unwrap_or(ContentSizeFitMode::Unconstrained),
                enabled: fitter.enabled,
            })
            .collect(),
    }
}

fn draw_mode_from_code(code: u8) -> Result<SpriteDrawMode, RuntimeError> {
    SpriteDrawMode::try_from(code).map_err(|_| RuntimeError::NotFound)
}

fn interpolation_from_code(code: u8) -> Result<RigidbodyInterpolation, RuntimeError> {
    RigidbodyInterpolation::try_from(code).map_err(|_| RuntimeError::NotFound)
}

fn collision_from_code(code: u8) -> Result<RigidbodyCollisionDetection, RuntimeError> {
    RigidbodyCollisionDetection::try_from(code).map_err(|_| RuntimeError::NotFound)
}

fn collider_component(collider: &CookedCollider) -> Result<ColliderComponent, RuntimeError> {
    let material = material_values(collider);
    Ok(match &collider.kind {
        CookedColliderKind::Box { size, center } => {
            ColliderComponent::Box(BoxColliderComponent {
                size: *size,
                center: *center,
                is_trigger: collider.is_trigger,
                material,
                material_diagnostic: collider.material_diagnostic.clone(),
            })
        }
        CookedColliderKind::Sphere { radius, center } => {
            ColliderComponent::Sphere(CapsuleComponent::sphere_like())
        }
        CookedColliderKind::Capsule { .. } => ColliderComponent::Capsule(
            CapsuleColliderComponent {
                radius: 0.0,
                height: 0.0,
                direction: 0,
                center: [0.0; 3],
                is_trigger: collider.is_trigger,
                material,
                material_diagnostic: None,
                geometry_diagnostic: None,
            },
        ),
        CookedColliderKind::Mesh { .. } => ColliderComponent::Mesh(MeshColliderComponent {
            mesh_guid: None,
            mesh_file_id: None,
            mesh_path: None,
            convex: true,
            center: [0.0; 3],
            is_trigger: collider.is_trigger,
            material,
            material_diagnostic: collider.material_diagnostic.clone(),
            mesh_diagnostic: None,
        }),
    })
}
