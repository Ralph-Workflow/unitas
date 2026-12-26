use std::error::Error;

use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{
    CookedCollider, CookedColliderKind, CookedMaterial, CookedMeshRenderer, CookedMeshSource,
    CookedNode, CookedPhysicsBody, CookedRenderMesh, CookedRigidbody, CookedScene,
    CookedTextureBlob, scene_digest,
};
use unitas_core::EntityId;
use unitas_physics::ColliderShape;
use unitas_runtime::Runtime;

const DRAWS_NOTHING_STUB: &str = "draws nothing";
const NO_RUNTIME_MESH_INPUT_STUB: &str = "no runtime mesh input";

fn empty_scene(name: &str) -> CookedScene {
    CookedScene {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        scene_name: name.to_string(),
        digest: 0,
        nodes: Vec::new(),
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        reverb_zones: Vec::new(),
        volume_profiles: Vec::new(),
        volumes: Vec::new(),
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
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

fn root_node(id: u64, name: &str, translation: [f32; 3]) -> CookedNode {
    CookedNode {
        id,
        name: name.to_string(),
        translation,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    }
}

fn dynamic_sphere_body(entity: u64) -> CookedPhysicsBody {
    CookedPhysicsBody {
        entity,
        layer: 0,
        rigidbody: Some(CookedRigidbody {
            mass: 1.0,
            drag: 0.0,
            angular_drag: 0.05,
            use_gravity: true,
            is_trigger: false,
            is_kinematic: false,
            interpolation: 0,
            collision_detection: 0,
            sleep_threshold: 0.005,
            sleep_angular_threshold: 0.005,
            solver_iterations: None,
            solver_velocity_iterations: None,
            max_angular_velocity: 7.0,
            max_depenetration_velocity: 10.0,
            include_layers: None,
            exclude_layers: None,
            layer_override_priority: 0,
        }),
        colliders: vec![CookedCollider {
            kind: CookedColliderKind::Sphere {
                radius: 0.25,
                center: [0.0; 3],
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
    }
}

fn triangle_render_mesh() -> CookedRenderMesh {
    CookedRenderMesh::Baked {
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        normals: vec![[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        indices: vec![0, 1, 2],
    }
}

fn plate_collider_source() -> CookedMeshSource {
    CookedMeshSource::Baked {
        vertices: vec![
            [-1.0, 0.0, -1.0],
            [1.0, 0.0, -1.0],
            [1.0, 0.0, 1.0],
            [-1.0, 0.0, 1.0],
        ],
        indices: vec![0, 2, 1, 0, 3, 2],
    }
}

fn solid_pixel(rgba: [u8; 4]) -> CookedTextureBlob {
    CookedTextureBlob {
        width: 1,
        height: 1,
        srgb: true,
        normal_map: false,
        rgba: rgba.to_vec(),
    }
}

fn textured_material() -> CookedMaterial {
    CookedMaterial {
        color: [0.2, 0.4, 0.6, 0.9],
        metallic: Some(0.25),
        smoothness: Some(0.75),
        emission_color: Some([1.0, 0.5, 0.0, 1.0]),
        albedo: Some(solid_pixel([255, 0, 0, 255])),
        normal: Some(CookedTextureBlob {
            width: 1,
            height: 1,
            srgb: false,
            normal_map: true,
            rgba: vec![128, 128, 255, 255],
        }),
        emission: Some(solid_pixel([0, 255, 0, 255])),
        diagnostic: None,
    }
}

fn encode_scene(mut scene: CookedScene) -> Result<Vec<u8>, Box<dyn Error>> {
    scene.digest = scene_digest(&scene);
    Ok(scene.encode()?)
}

fn entity_named(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("runtime exposes no scene graph after load_cooked_scene_bytes")?;
    graph
        .iter_breadth_first()
        .find(|id| graph.entity(*id).is_some_and(|entity| entity.name == name))
        .ok_or_else(|| format!("scene has no entity named {name}").into())
}

fn diagnostics_contain(runtime: &Runtime, needle: &str) -> bool {
    runtime
        .diagnostics()
        .iter()
        .any(|(_, message)| message.contains(needle))
}

#[test]
fn cooked_baked_render_mesh_draws_after_load_cooked_scene_bytes() -> Result<(), Box<dyn Error>> {
    let mut scene = empty_scene("BakedRender");
    scene.nodes.push(root_node(1, "BakedMesh", [0.0; 3]));
    scene.mesh_renderers.push(CookedMeshRenderer {
        entity: 1,
        mesh: triangle_render_mesh(),
        material: CookedMaterial {
            color: [1.0, 1.0, 1.0, 1.0],
            metallic: None,
            smoothness: None,
            emission_color: None,
            albedo: None,
            normal: None,
            emission: None,
            diagnostic: None,
        },
        enabled: true,
        cast_shadows: 1,
    });
    let bytes = encode_scene(scene)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    assert!(
        !diagnostics_contain(&runtime, DRAWS_NOTHING_STUB)
            && !diagnostics_contain(&runtime, NO_RUNTIME_MESH_INPUT_STUB),
        "successful baked render materialization must not emit stub diagnostics"
    );
    let baked = entity_named(&runtime, "BakedMesh")?;
    let renderables = runtime.scene_renderables();
    let renderable = renderables
        .iter()
        .find(|entry| entry.entity == baked)
        .ok_or("the baked render mesh must register a drawable renderable for BakedMesh")?;
    let mesh = renderable.mesh;
    assert_eq!(mesh.positions.len(), 3);
    assert_eq!(mesh.normals.len(), 3);
    assert_eq!(mesh.indices, vec![0, 1, 2]);
    assert_eq!(
        (
            mesh.positions[0].x,
            mesh.positions[0].y,
            mesh.positions[0].z
        ),
        (0.0_f32, 0.0_f32, 0.0_f32)
    );
    assert_eq!(
        (
            mesh.positions[1].x,
            mesh.positions[1].y,
            mesh.positions[1].z
        ),
        (1.0_f32, 0.0_f32, 0.0_f32)
    );
    assert_eq!(
        (
            mesh.positions[2].x,
            mesh.positions[2].y,
            mesh.positions[2].z
        ),
        (0.0_f32, 1.0_f32, 0.0_f32)
    );
    assert_eq!(
        (mesh.normals[0].x, mesh.normals[0].y, mesh.normals[0].z),
        (0.0_f32, 0.0_f32, 1.0_f32)
    );
    assert_eq!(
        renderable.attributes.uvs,
        vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
    );
    Ok(())
}

#[test]
fn cooked_baked_mesh_collider_collides_after_load_cooked_scene_bytes() -> Result<(), Box<dyn Error>>
{
    let mut scene = empty_scene("BakedCollider");
    scene.nodes.push(root_node(1, "BakedCollider", [0.0; 3]));
    scene.nodes.push(root_node(2, "ProbeBall", [0.0, 2.0, 0.0]));
    scene.bodies.push(CookedPhysicsBody {
        entity: 1,
        layer: 0,
        rigidbody: None,
        colliders: vec![CookedCollider {
            kind: CookedColliderKind::Mesh {
                convex: false,
                center: [0.0; 3],
                source: plate_collider_source(),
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
    });
    scene.bodies.push(dynamic_sphere_body(2));
    let bytes = encode_scene(scene)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    assert!(
        !diagnostics_contain(&runtime, NO_RUNTIME_MESH_INPUT_STUB),
        "successful baked collider materialization must not emit the stub diagnostic"
    );
    let floor = entity_named(&runtime, "BakedCollider")?;
    let ball = entity_named(&runtime, "ProbeBall")?;
    let scene = runtime.scene(0).ok_or("no loaded scene")?;
    let colliders = scene.body_colliders(floor);
    let mesh = colliders.iter().find_map(|collider| match &collider.shape {
        ColliderShape::Mesh {
            vertices,
            indices,
            convex,
        } => Some((vertices.as_slice(), indices.as_slice(), *convex)),
        _ => None,
    });
    let (vertices, indices, convex) =
        mesh.ok_or("the baked mesh collider must materialize as ColliderShape::Mesh")?;
    assert!(!convex);
    assert_eq!(
        vertices,
        &[
            [-1.0_f64, 0.0_f64, -1.0_f64],
            [1.0_f64, 0.0_f64, -1.0_f64],
            [1.0_f64, 0.0_f64, 1.0_f64],
            [-1.0_f64, 0.0_f64, 1.0_f64],
        ]
    );
    assert_eq!(indices, &[0, 2, 1, 0, 3, 2]);
    assert!(
        runtime.physics_mut().world_3d().is_body_simulated(floor),
        "the baked mesh collider must enter the physics world"
    );

    let step = runtime.fixed_timestep();
    for _ in 0..120 {
        runtime.tick(step)?;
    }
    let ball_y = runtime
        .body_position(ball)
        .ok_or("the probe ball must remain a physics body")?[1];
    assert!(
        ball_y > 0.2,
        "a ball falling onto the baked mesh collider must collide and rest above the plate, got y={ball_y}"
    );
    Ok(())
}

#[test]
fn cooked_material_texture_blobs_bind_after_load_cooked_scene_bytes() -> Result<(), Box<dyn Error>>
{
    let mut scene = empty_scene("BakedMaterial");
    scene.nodes.push(root_node(1, "TexturedMesh", [0.0; 3]));
    scene.mesh_renderers.push(CookedMeshRenderer {
        entity: 1,
        mesh: triangle_render_mesh(),
        material: textured_material(),
        enabled: true,
        cast_shadows: 1,
    });
    let bytes = encode_scene(scene)?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    assert!(
        !diagnostics_contain(&runtime, DRAWS_NOTHING_STUB)
            && !diagnostics_contain(&runtime, NO_RUNTIME_MESH_INPUT_STUB),
        "successful baked material binding must not emit stub diagnostics"
    );
    let textured = entity_named(&runtime, "TexturedMesh")?;
    let renderables = runtime.scene_renderables();
    let renderable = renderables
        .iter()
        .find(|entry| entry.entity == textured)
        .ok_or("the textured baked mesh must register a renderable for TexturedMesh")?;
    let material = renderable.material;
    assert!(
        (material.color[0] - 0.2).abs() < 1e-6
            && (material.color[1] - 0.4).abs() < 1e-6
            && (material.color[2] - 0.6).abs() < 1e-6
            && (material.color[3] - 0.9).abs() < 1e-6,
        "material RGBA must come from the cooked scalars: {:?}",
        material.color
    );
    assert!((material.metallic - 0.25).abs() < 1e-6);
    assert!((material.smoothness - 0.75).abs() < 1e-6);
    assert_eq!(material.emission_color, Some([1.0, 0.5, 0.0, 1.0]));

    let albedo = material
        .albedo
        .as_ref()
        .ok_or("CookedMaterial albedo blob must bind onto the renderable")?;
    assert_eq!((albedo.width, albedo.height), (1, 1));
    assert_eq!(albedo.pixels[0], [255, 0, 0]);

    let normal = material
        .normal
        .as_ref()
        .ok_or("CookedMaterial normal blob must bind onto the renderable")?;
    assert_eq!((normal.width, normal.height), (1, 1));
    assert_eq!(normal.pixels[0], [128, 128, 255]);

    let emissive = material
        .emissive
        .as_ref()
        .ok_or("CookedMaterial emission blob must bind onto the renderable")?;
    assert_eq!((emissive.width, emissive.height), (1, 1));
    assert_eq!(emissive.pixels[0], [0, 255, 0]);
    Ok(())
}
