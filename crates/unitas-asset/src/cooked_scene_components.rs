use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use unitas_core::{EntityId, SceneGraph};

use crate::unity_yaml::{Node, Stream};

#[derive(Debug, Clone, PartialEq)]
pub struct AudioReverbZoneComponent {
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub min_distance: f32,
    pub max_distance: f32,
    pub mix: f32,
    pub decay_time: f32,
    pub density: f32,
    pub room: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedDropdown {
    pub entity: u64,
    pub options: Vec<String>,
    pub selected_index: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedGridLayoutGroup {
    pub entity: u64,
    pub cell_size: [f32; 2],
    pub spacing: [f32; 2],
    pub constraint: u8,
    pub constraint_count: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedAspectRatioFitter {
    pub entity: u64,
    pub aspect_ratio: f32,
    pub mode: u8,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedAudioReverbZone {
    pub entity: u64,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub min_distance: f32,
    pub max_distance: f32,
    pub mix: f32,
    pub decay_time: f32,
    pub density: f32,
    pub room: f32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedLight2D {
    pub entity: u64,
    pub kind: u8,
    pub color: [f32; 3],
    pub intensity: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    /// Unity's full inner cone angle: the runtime light carries its half.
    pub inner_angle_deg: f32,
    /// Unity's full outer cone angle: the runtime light carries its half.
    pub outer_angle_deg: f32,
    pub enabled: bool,
}

/// A cloth the scene simulates: the grid it runs on and the capsule
/// colliders it collides with. `entity` is the index of the cloth's node in
/// the cooked node list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedCloth {
    pub entity: usize,
    pub width: f64,
    pub height: f64,
    pub resolution_x: u32,
    pub resolution_y: u32,
    pub mass: f64,
    pub damping: f64,
    pub particle_radius: f64,
    pub colliders: Vec<CookedClothCollider>,
}

/// A capsule collider a cloth collides with. `entity` is the index of the
/// collider's node in the cooked node list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedClothCollider {
    pub entity: usize,
    pub radius: f64,
    pub height: f64,
    pub direction: u8,
}

pub fn cook_lights_2d(lights: &[crate::scene::Light2DComponent]) -> Vec<CookedLight2D> {
    lights
        .iter()
        .map(|light| CookedLight2D {
            entity: light.entity.as_u64(),
            kind: light.kind as u8,
            color: [light.color[0], light.color[1], light.color[2]],
            intensity: light.intensity,
            inner_radius: light.inner_radius,
            outer_radius: light.outer_radius,
            inner_angle_deg: light.inner_angle_deg,
            outer_angle_deg: light.outer_angle_deg,
            enabled: light.enabled,
        })
        .collect()
}

pub fn cook_dropdowns(ui: &crate::scene::UiBinding) -> Vec<CookedDropdown> {
    ui.dropdowns
        .iter()
        .map(|dropdown| CookedDropdown {
            entity: dropdown.entity.as_u64(),
            options: dropdown.options.clone(),
            selected_index: dropdown.selected_index,
        })
        .collect()
}

pub fn cook_grid_layout_groups(ui: &crate::scene::UiBinding) -> Vec<CookedGridLayoutGroup> {
    ui.grid_layout_groups
        .iter()
        .map(|group| CookedGridLayoutGroup {
            entity: group.entity.as_u64(),
            cell_size: group.cell_size,
            spacing: group.spacing,
            constraint: group.constraint.as_u8(),
            constraint_count: group.constraint_count,
            enabled: group.enabled,
        })
        .collect()
}

pub fn cook_aspect_ratio_fitters(ui: &crate::scene::UiBinding) -> Vec<CookedAspectRatioFitter> {
    ui.aspect_ratio_fitters
        .iter()
        .map(|fitter| CookedAspectRatioFitter {
            entity: fitter.entity.as_u64(),
            aspect_ratio: fitter.aspect_ratio,
            mode: fitter.mode.as_u8(),
            enabled: fitter.enabled,
        })
        .collect()
}

pub fn cook_reverb_zones(
    zones: &[(EntityId, AudioReverbZoneComponent)],
) -> Vec<CookedAudioReverbZone> {
    zones
        .iter()
        .map(|(entity, zone)| CookedAudioReverbZone {
            entity: entity.as_u64(),
            center: zone.center,
            size: zone.size,
            min_distance: zone.min_distance,
            max_distance: zone.max_distance,
            mix: zone.mix,
            decay_time: zone.decay_time,
            density: zone.density,
            room: zone.room,
            enabled: zone.enabled,
        })
        .collect()
}

/// The index of every entity in the cooked node list, so a reference the
/// scene made by Unity file id resolves to the node that carries it.
fn node_indices(graph: &SceneGraph) -> HashMap<EntityId, usize> {
    let mut indices = HashMap::new();
    let mut index = 0usize;
    for id in graph.breadth_first_order() {
        if graph.entity(id).is_none() {
            continue;
        }
        indices.insert(id, index);
        index += 1;
    }
    indices
}

/// The cloths the scene simulates: the grid each cloth runs on and the
/// capsule colliders it collides with, every entity resolved to the node
/// that carries it.
pub fn cook_cloths(
    bindings: &[crate::scene::PhysicsBinding],
    graph: &SceneGraph,
) -> Vec<CookedCloth> {
    let indices = node_indices(graph);
    let mut cloths = Vec::new();
    for binding in bindings {
        let Some(cloth) = &binding.cloth else {
            continue;
        };
        let Some(entity) = indices.get(&binding.entity).copied() else {
            continue;
        };
        let colliders = cloth
            .capsule_colliders
            .iter()
            .filter_map(|collider| {
                let entity = indices.get(&collider.entity).copied()?;
                Some(CookedClothCollider {
                    entity,
                    radius: collider.radius,
                    height: collider.height,
                    direction: collider.direction,
                })
            })
            .collect();
        cloths.push(CookedCloth {
            entity,
            width: cloth.width,
            height: cloth.height,
            resolution_x: cloth.resolution_x,
            resolution_y: cloth.resolution_y,
            mass: cloth.mass,
            damping: cloth.damping,
            particle_radius: cloth.particle_radius,
            colliders,
        });
    }
    cloths
}

const REVERB_ZONE_BODY: &str = "AudioReverbZone";
const DEFAULT_REVERB_CENTER: [f32; 3] = [0.0, 0.0, 0.0];
const DEFAULT_REVERB_SIZE: [f32; 3] = [10.0, 10.0, 10.0];
const DEFAULT_REVERB_MIN_DISTANCE: f32 = 1.0;
const DEFAULT_REVERB_MAX_DISTANCE: f32 = 20.0;
const DEFAULT_REVERB_MIX: f32 = 1.0;
const DEFAULT_REVERB_DECAY_TIME: f32 = 1.0;
const DEFAULT_REVERB_DENSITY: f32 = 1.0;
const DEFAULT_REVERB_ROOM: f32 = 0.0;

pub fn collect_audio_reverb_zones(stream: &Stream) -> Vec<(i64, AudioReverbZoneComponent)> {
    let mut zones = Vec::new();
    for document in &stream.documents {
        if document.stripped {
            continue;
        }
        let Some(body) = document.root.get(REVERB_ZONE_BODY) else {
            continue;
        };
        let Some(file_id) = body
            .get("m_GameObject")
            .and_then(|node| node.get("fileID"))
            .and_then(Node::as_i64)
        else {
            continue;
        };
        zones.push((file_id, audio_reverb_zone_component(body)));
    }
    zones
}

fn audio_reverb_zone_component(body: &Node) -> AudioReverbZoneComponent {
    AudioReverbZoneComponent {
        center: vector3_or(body.get("m_Center"), DEFAULT_REVERB_CENTER),
        size: vector3_or(body.get("m_Size"), DEFAULT_REVERB_SIZE),
        min_distance: f32_or(body.get("m_MinDistance"), DEFAULT_REVERB_MIN_DISTANCE),
        max_distance: f32_or(body.get("m_MaxDistance"), DEFAULT_REVERB_MAX_DISTANCE),
        mix: f32_or(body.get("m_Mix"), DEFAULT_REVERB_MIX),
        decay_time: f32_or(body.get("m_DecayTime"), DEFAULT_REVERB_DECAY_TIME),
        density: f32_or(body.get("m_Density"), DEFAULT_REVERB_DENSITY),
        room: f32_or(body.get("m_Room"), DEFAULT_REVERB_ROOM),
        enabled: bool_or(body.get("m_Enabled"), true),
    }
}

fn vector3_or(node: Option<&Node>, default: [f32; 3]) -> [f32; 3] {
    let Some(node) = node else {
        return default;
    };
    [
        f32_or(node.get("x"), default[0]),
        f32_or(node.get("y"), default[1]),
        f32_or(node.get("z"), default[2]),
    ]
}

fn f32_or(node: Option<&Node>, default: f32) -> f32 {
    match node.and_then(Node::as_f64) {
        Some(value) if value.is_finite() && value.abs() <= f64::from(f32::MAX) => value as f32,
        _ => default,
    }
}

fn bool_or(node: Option<&Node>, default: bool) -> bool {
    match node.and_then(Node::as_i64) {
        Some(value) => value != 0,
        None => default,
    }
}

use crate::cooked_scene::{CookedMaterialValues, CookedWheelFriction};

pub(crate) fn cook_wheel_friction(
    friction: &crate::scene::scene_physics::WheelFrictionComponent,
) -> CookedWheelFriction {
    CookedWheelFriction {
        extremum_slip: friction.extremum_slip,
        extremum_value: friction.extremum_value,
        asymptote_slip: friction.asymptote_slip,
        asymptote_value: friction.asymptote_value,
        stiffness: friction.stiffness,
    }
}

pub(crate) fn collider_material(
    collider: &crate::scene::ColliderComponent,
) -> Option<CookedMaterialValues> {
    let material = match collider {
        crate::scene::ColliderComponent::Box(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Sphere(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Capsule(component) => component.material.as_ref(),
        crate::scene::ColliderComponent::Mesh(component) => component.material.as_ref(),
    }?;
    Some(CookedMaterialValues {
        friction: material.friction,
        restitution: material.restitution,
        friction_combine: material.friction_combine as u8,
        bounce_combine: material.bounce_combine as u8,
    })
}

pub(crate) fn collider_material_diagnostic(
    collider: &crate::scene::ColliderComponent,
) -> Option<String> {
    match collider {
        crate::scene::ColliderComponent::Box(component) => component.material_diagnostic.clone(),
        crate::scene::ColliderComponent::Sphere(component) => component.material_diagnostic.clone(),
        crate::scene::ColliderComponent::Capsule(component) => {
            component.material_diagnostic.clone()
        }
        crate::scene::ColliderComponent::Mesh(component) => component.material_diagnostic.clone(),
    }
}

pub(crate) fn collider_geometry_diagnostic(
    collider: &crate::scene::ColliderComponent,
) -> Option<String> {
    match collider {
        crate::scene::ColliderComponent::Capsule(component) => {
            component.geometry_diagnostic.clone()
        }
        crate::scene::ColliderComponent::Mesh(component) => component.mesh_diagnostic.clone(),
        _ => None,
    }
}

pub(crate) fn collider_is_trigger(collider: &crate::scene::ColliderComponent) -> bool {
    match collider {
        crate::scene::ColliderComponent::Box(component) => component.is_trigger,
        crate::scene::ColliderComponent::Sphere(component) => component.is_trigger,
        crate::scene::ColliderComponent::Capsule(component) => component.is_trigger,
        crate::scene::ColliderComponent::Mesh(component) => component.is_trigger,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::assemble_scene_bundle;
    use crate::unity_yaml;
    use std::error::Error;

    const COMPONENT_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Menu, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_SizeDelta: {x: 300, y: 200}}
--- !u!114 &3
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Options:
  - m_Text: One
    m_Images: []
  - m_Text: Two
    m_Images: []
  m_SelectedIndex: 1
--- !u!114 &4
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 3}
  m_CellSize: {x: 100, y: 50}
  m_Spacing: {x: 8, y: 4}
  m_Constraint: 1
  m_ConstraintCount: 3
--- !u!114 &5
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: cccccccccccccccccccccccccccccccc, type: 3}
  m_AspectMode: 1
  m_AspectControl: 1
  m_AspectRatio: 1.5
";

    const LEGACY_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Legacy, m_Layer: 5}
--- !u!4 &2
Transform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}}
";

    #[test]
    fn cook_bakes_the_new_ui_components() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(COMPONENT_SCENE)?)?;
        let dropdowns = cook_dropdowns(&assembled.ui);
        assert_eq!(dropdowns.len(), 1);
        assert_eq!(dropdowns[0].entity, 0);
        assert_eq!(dropdowns[0].options, vec!["One", "Two"]);
        assert_eq!(dropdowns[0].selected_index, 1);
        let grids = cook_grid_layout_groups(&assembled.ui);
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].cell_size, [100.0, 50.0]);
        assert_eq!(grids[0].spacing, [8.0, 4.0]);
        assert_eq!(grids[0].constraint, 1);
        assert_eq!(grids[0].constraint_count, 3);
        assert!(grids[0].enabled);
        let fitters = cook_aspect_ratio_fitters(&assembled.ui);
        assert_eq!(fitters.len(), 1);
        assert_eq!(fitters[0].aspect_ratio, 1.5);
        assert_eq!(fitters[0].mode, 1);
        Ok(())
    }

    #[test]
    fn reverb_zones_are_parsed_against_their_game_object() -> Result<(), Box<dyn Error>> {
        let yaml = "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: Hall\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!89 &12\nAudioReverbZone:\n  m_GameObject: {fileID: 10}\n  m_Enabled: 1\n  m_MinDistance: 2\n  m_MaxDistance: 40\n  m_Center: {x: 0, y: 1, z: 2}\n  m_Size: {x: 10, y: 12, z: 14}\n  m_Mix: 0.75\n  m_DecayTime: 2.5\n  m_Density: 0.5\n  m_Room: 0.25\n";
        let stream = unity_yaml::parse(yaml)?;
        let zones = collect_audio_reverb_zones(&stream);
        assert_eq!(zones.len(), 1);
        let (file_id, zone) = &zones[0];
        assert_eq!(*file_id, 10);
        assert_eq!(zone.center, [0.0, 1.0, 2.0]);
        assert_eq!(zone.size, [10.0, 12.0, 14.0]);
        assert_eq!(zone.min_distance, 2.0);
        assert_eq!(zone.max_distance, 40.0);
        assert_eq!(zone.mix, 0.75);
        assert_eq!(zone.decay_time, 2.5);
        assert_eq!(zone.density, 0.5);
        assert_eq!(zone.room, 0.25);
        assert!(zone.enabled);
        Ok(())
    }

    #[test]
    fn a_legacy_scene_cooks_to_empty_new_component_sections() -> Result<(), Box<dyn Error>> {
        let assembled = assemble_scene_bundle(&unity_yaml::parse(LEGACY_SCENE)?)?;
        assert!(cook_dropdowns(&assembled.ui).is_empty());
        assert!(cook_grid_layout_groups(&assembled.ui).is_empty());
        assert!(cook_aspect_ratio_fitters(&assembled.ui).is_empty());
        assert!(cook_reverb_zones(&[]).is_empty());
        Ok(())
    }

    #[test]
    fn an_authored_reverb_zone_reaches_the_assembled_scene_and_the_cooked_record(
    ) -> Result<(), Box<dyn Error>> {
        let yaml = "%YAML 1.1\n--- !u!1 &10\nGameObject:\n  m_Name: Hall\n--- !u!4 &11\nTransform:\n  m_GameObject: {fileID: 10}\n  m_Father: {fileID: 0}\n--- !u!89 &12\nAudioReverbZone:\n  m_GameObject: {fileID: 10}\n  m_Enabled: 1\n  m_MinDistance: 2\n  m_MaxDistance: 40\n  m_Center: {x: 0, y: 1, z: 2}\n  m_Size: {x: 10, y: 12, z: 14}\n  m_Mix: 0.75\n  m_DecayTime: 2.5\n  m_Density: 0.5\n  m_Room: 0.25\n";
        let assembled = assemble_scene_bundle(&unity_yaml::parse(yaml)?)?;
        assert_eq!(assembled.reverb_zones.len(), 1);
        let (entity, zone) = &assembled.reverb_zones[0];
        assert_eq!(zone.center, [0.0, 1.0, 2.0]);
        assert_eq!(zone.size, [10.0, 12.0, 14.0]);
        assert_eq!(zone.min_distance, 2.0);
        assert_eq!(zone.max_distance, 40.0);
        assert_eq!(zone.mix, 0.75);
        let cooked = cook_reverb_zones(&assembled.reverb_zones);
        assert_eq!(cooked.len(), 1);
        assert_eq!(cooked[0].entity, entity.as_u64());
        assert_eq!(cooked[0].size, [10.0, 12.0, 14.0]);
        assert_eq!(cooked[0].mix, 0.75);
        assert!(cooked[0].enabled);
        Ok(())
    }
}
