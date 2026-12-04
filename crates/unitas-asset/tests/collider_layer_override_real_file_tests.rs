//! The collider layer-override fields must parse out of a real Unity-authored
//! scene, not only out of scenes a test wrote.
//!
//! The fixture is `samples/marble-rush/Assets/Scenes/PhysicsLab.unity`. Its
//! Unity-authored `BoxCollider` on `CorridorFloor` carries
//! `m_IncludeLayers: {m_Bits: 0}`, `m_ExcludeLayers: {m_Bits: 0}` and
//! `m_LayerOverridePriority: 0`, so the file exercises the no-override path:
//! the masks are present and empty (zero bits set) and the priority is zero.

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use unitas_asset::scene::{
    assemble_scene_bundle, assemble_scene_file_with_physics, assemble_scene_with_physics,
    ColliderComponent, PhysicsBinding,
};
use unitas_asset::unity_yaml::{self, Node, Stream};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const SAMPLE_SCENE_RELATIVE: &str = "../../samples/marble-rush/Assets/Scenes/PhysicsLab.unity";
const CORRIDOR_FLOOR: &str = "CorridorFloor";
const BOX_COLLIDER_CLASS: u32 = 65;

const MALFORMED_LAYER_OVERRIDE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: MalformedLayers
  m_Layer: 0
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!65 &102
BoxCollider:
  m_GameObject: {fileID: 100}
  m_IncludeLayers:
    m_Bits: not-a-number
  m_ExcludeLayers:
    m_NotBits: 3
  m_LayerOverridePriority: high
  m_IsTrigger: 0
  m_Size: {x: 1, y: 1, z: 1}
  m_Center: {x: 0, y: 0, z: 0}
";

fn sample_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SAMPLE_SCENE_RELATIVE)
}

/// The name every `GameObject` document of the scene carries, by file id.
fn game_object_names(stream: &Stream) -> Vec<(i64, String)> {
    stream
        .documents
        .iter()
        .filter(|document| document.class_id == 1 && !document.stripped)
        .filter_map(|document| {
            let name = document
                .root
                .get("GameObject")
                .and_then(|body| body.get("m_Name"))
                .and_then(Node::as_str)?;
            Some((document.file_id, name.to_string()))
        })
        .collect()
}

/// The `BoxCollider` body of the named game object, read out of the file.
fn box_collider_body(stream: &Stream, game_object_name: &str) -> TestResult<Node> {
    let names = game_object_names(stream);
    for document in stream
        .documents
        .iter()
        .filter(|document| document.class_id == BOX_COLLIDER_CLASS && !document.stripped)
    {
        let body = match document.root.get("BoxCollider") {
            Some(body) => body,
            None => continue,
        };
        let file_id = body
            .get("m_GameObject")
            .and_then(|node| node.get("fileID"))
            .and_then(Node::as_i64);
        let name = file_id.and_then(|file_id| {
            names
                .iter()
                .find(|(id, _)| *id == file_id)
                .map(|(_, name)| name.as_str())
        });
        if name == Some(game_object_name) {
            return Ok(body.clone());
        }
    }
    Err(format!("no BoxCollider on {game_object_name}").into())
}

/// The physics binding of the named entity of the graph.
fn binding_of<'a>(
    graph: &unitas_core::SceneGraph,
    bindings: &'a [PhysicsBinding],
    name: &str,
) -> TestResult<&'a PhysicsBinding> {
    for id in graph.breadth_first_order() {
        let Some(entity) = graph.entity(id) else {
            continue;
        };
        if entity.name != name {
            continue;
        }
        if let Some(binding) = bindings.iter().find(|binding| binding.entity == id) {
            return Ok(binding);
        }
    }
    Err(format!("no physics binding for {name}").into())
}

/// The layer override a collider declares.
fn layer_override(collider: &ColliderComponent) -> (Option<u32>, Option<u32>, u32) {
    match collider {
        ColliderComponent::Box(value) => (
            value.include_layers,
            value.exclude_layers,
            value.layer_override_priority,
        ),
        ColliderComponent::Sphere(value) => (
            value.include_layers,
            value.exclude_layers,
            value.layer_override_priority,
        ),
        ColliderComponent::Capsule(value) => (
            value.include_layers,
            value.exclude_layers,
            value.layer_override_priority,
        ),
        ColliderComponent::Mesh(value) => (
            value.include_layers,
            value.exclude_layers,
            value.layer_override_priority,
        ),
    }
}

#[test]
fn the_real_sample_scene_carries_the_collider_layer_override_keys() -> TestResult {
    let path = sample_scene_path();
    assert!(path.exists(), "missing {}", path.display());
    let stream = unity_yaml::parse_file(&path)?;
    let body = box_collider_body(&stream, CORRIDOR_FLOOR)?;

    assert_eq!(
        body.get("m_IncludeLayers")
            .and_then(|node| node.get("m_Bits"))
            .and_then(Node::as_i64),
        Some(0),
        "the file must declare m_IncludeLayers.m_Bits: 0"
    );
    assert_eq!(
        body.get("m_ExcludeLayers")
            .and_then(|node| node.get("m_Bits"))
            .and_then(Node::as_i64),
        Some(0),
        "the file must declare m_ExcludeLayers.m_Bits: 0"
    );
    assert_eq!(
        body.get("m_LayerOverridePriority").and_then(Node::as_i64),
        Some(0),
        "the file must declare m_LayerOverridePriority: 0"
    );
    Ok(())
}

#[test]
fn the_real_sample_scene_parses_the_collider_layer_overrides() -> TestResult {
    let path = sample_scene_path();
    let (graph, _scripts, bindings) = assemble_scene_file_with_physics(&path)?;
    let binding = binding_of(&graph, &bindings, CORRIDOR_FLOOR)?;
    let collider = binding
        .colliders
        .iter()
        .find_map(|collider| match collider {
            ColliderComponent::Box(value) => Some(value),
            _ => None,
        })
        .ok_or("CorridorFloor has no BoxCollider")?;

    assert_eq!(
        collider.include_layers,
        Some(0),
        "the empty include mask of the file must parse as an empty mask"
    );
    assert_eq!(
        collider.exclude_layers,
        Some(0),
        "the empty exclude mask of the file must parse as an empty mask"
    );
    assert_eq!(
        collider.layer_override_priority, 0,
        "the file declares no override priority"
    );
    Ok(())
}

#[test]
fn every_collider_of_the_real_sample_scene_carries_no_layer_override() -> TestResult {
    let path = sample_scene_path();
    let (_graph, _scripts, bindings) = assemble_scene_file_with_physics(&path)?;
    let mut colliders = 0usize;
    for binding in &bindings {
        for collider in &binding.colliders {
            colliders += 1;
            let (include_layers, exclude_layers, layer_override_priority) =
                layer_override(collider);
            assert_eq!(
                include_layers,
                Some(0),
                "every collider of the file declares an empty include mask"
            );
            assert_eq!(
                exclude_layers,
                Some(0),
                "every collider of the file declares an empty exclude mask"
            );
            assert_eq!(
                layer_override_priority, 0,
                "every collider of the file declares no override priority"
            );
        }
    }
    assert!(
        colliders > 0,
        "the sample scene must hold colliders to prove"
    );
    Ok(())
}

#[test]
fn the_rigidbodies_of_the_real_sample_scene_declare_no_layer_override() -> TestResult {
    let path = sample_scene_path();
    let (_graph, _scripts, bindings) = assemble_scene_file_with_physics(&path)?;
    let mut rigidbodies = 0usize;
    for binding in &bindings {
        let Some(rigidbody) = binding.rigidbody.as_ref() else {
            continue;
        };
        rigidbodies += 1;
        assert_eq!(
            rigidbody.include_layers, None,
            "the file declares no include mask on a rigidbody"
        );
        assert_eq!(
            rigidbody.exclude_layers, None,
            "the file declares no exclude mask on a rigidbody"
        );
        assert_eq!(
            rigidbody.layer_override_priority, 0,
            "the file declares no override priority on a rigidbody"
        );
    }
    assert!(
        rigidbodies > 0,
        "the sample scene must hold rigidbodies to prove"
    );
    Ok(())
}

#[test]
fn a_malformed_collider_layer_override_never_crashes_the_load() -> TestResult {
    let stream = unity_yaml::parse(MALFORMED_LAYER_OVERRIDE)?;
    let (_graph, _scripts, bindings) = assemble_scene_with_physics(&stream)?;
    let collider = bindings
        .first()
        .and_then(|binding| binding.colliders.first())
        .ok_or("the malformed scene must still produce a collider")?;
    let (include_layers, exclude_layers, layer_override_priority) = layer_override(collider);
    assert_eq!(
        include_layers, None,
        "a mask that is not an integer must not become an override"
    );
    assert_eq!(
        exclude_layers, None,
        "a mask without m_Bits must not become an override"
    );
    assert_eq!(
        layer_override_priority, 0,
        "a priority that is not an integer must not become an override"
    );
    Ok(())
}

/// The parse arm of the collider layer override accepts malformed content
/// silently: it reports no diagnostic naming the member at fault. The product
/// rule asks for a diagnostic naming the asset, object, or member at fault, so
/// this expectation pins the gap. It fails as soon as the parse arm reports the
/// member, which is when this expectation must be inverted to require the
/// diagnostic to name `m_IncludeLayers`, `m_ExcludeLayers` or
/// `m_LayerOverridePriority`.
#[test]
fn a_malformed_collider_layer_override_is_silently_accepted_today() -> TestResult {
    let stream = unity_yaml::parse(MALFORMED_LAYER_OVERRIDE)?;
    let scene = assemble_scene_bundle(&stream)?;
    let reported = scene
        .diagnostics
        .iter()
        .filter(|(_, message)| {
            message.contains("m_IncludeLayers")
                || message.contains("m_ExcludeLayers")
                || message.contains("m_LayerOverridePriority")
                || message.contains("m_Bits")
        })
        .map(|(_, message)| message.clone())
        .collect::<Vec<String>>();
    assert!(
        reported.is_empty(),
        "the collider layer override now reports a diagnostic: {reported:?}; invert this expectation to require that the diagnostic names the member at fault"
    );
    Ok(())
}

#[test]
fn the_sample_scene_file_is_a_unity_scene_document() -> TestResult {
    let path = sample_scene_path();
    let raw = fs::read_to_string(&path)?;
    assert!(
        raw.starts_with("%YAML 1.1"),
        "the file must be a Unity YAML file"
    );
    assert!(
        raw.contains("--- !u!65 &2000000033"),
        "the file must hold the Unity-authored BoxCollider document"
    );
    Ok(())
}
