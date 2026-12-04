use std::collections::HashSet;

use unitas_core::EntityId;

use crate::unity_yaml::{Node, Stream};

use super::{GameObjectRecords, MONO_BEHAVIOUR_CLASS};

pub const LIGHT2D_SCRIPT_GUID: &str = "073797afb82c5a1438f328866b10b3f0"; // pragma: allowlist secret // pragma: allowlist secret

const DEFAULT_LIGHT_TYPE: i64 = 1;
const DEFAULT_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const DEFAULT_INTENSITY: f32 = 1.0;
const DEFAULT_INNER_RADIUS: f32 = 0.0;
const DEFAULT_OUTER_RADIUS: f32 = 1.0;
const DEFAULT_INNER_ANGLE_DEG: f32 = 360.0;
const DEFAULT_OUTER_ANGLE_DEG: f32 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light2DKind {
    Global = 0,
    Point = 1,
    Spot = 2,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Light2DComponent {
    pub entity: EntityId,
    pub kind: Light2DKind,
    pub color: [f32; 4],
    pub intensity: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub inner_angle_deg: f32,
    pub outer_angle_deg: f32,
    pub enabled: bool,
}

/// The 2D lights the scene authors, and a diagnostic for every light that
/// cannot be read: a malformed light names its object and adds no state.
pub(super) fn collect_lights_2d(
    stream: &Stream,
    game_objects: &GameObjectRecords,
    instance_roots: &HashSet<i64>,
) -> (Vec<Light2DComponent>, Vec<(EntityId, String)>) {
    let mut lights = Vec::new();
    let mut diagnostics = Vec::new();
    for document in &stream.documents {
        if document.stripped || document.class_id != MONO_BEHAVIOUR_CLASS {
            continue;
        }
        let Some(body) = document.root.get("MonoBehaviour") else {
            continue;
        };
        let Some(guid) = body
            .get("m_Script")
            .and_then(|node| node.get("guid"))
            .and_then(Node::as_str)
            .map(str::trim)
        else {
            continue;
        };
        if guid != LIGHT2D_SCRIPT_GUID {
            continue;
        }
        let Some(file_id) = body
            .get("m_GameObject")
            .and_then(|node| node.get("fileID"))
            .and_then(Node::as_i64)
        else {
            continue;
        };
        if instance_roots.contains(&file_id) {
            continue;
        }
        let Some(record) = game_objects.get(&file_id) else {
            continue;
        };
        match parse_light_2d(record.entity, body) {
            Ok(light) => lights.push(light),
            Err(reason) => diagnostics.push((
                record.entity,
                format!(
                    "the Light2D on {} {reason}; the light contributes no state",
                    record.name
                ),
            )),
        }
    }
    (lights, diagnostics)
}

fn parse_light_2d(entity: EntityId, body: &Node) -> Result<Light2DComponent, String> {
    let kind = match optional_i64(body.get("m_LightType")) {
        Ok(Some(code)) => match light_kind_from_code(code) {
            Some(kind) => kind,
            None => return Err(format!("names the unknown light type {code}")),
        },
        Ok(None) => light_kind_from_code(DEFAULT_LIGHT_TYPE).unwrap_or(Light2DKind::Point),
        Err(()) => return Err("has a malformed light type".to_string()),
    };
    let color = match optional_color(body.get("m_Color")) {
        Ok(Some(color)) => color,
        Ok(None) => DEFAULT_COLOR,
        Err(()) => return Err("has a malformed color".to_string()),
    };
    let intensity = match optional_f32(body.get("m_Intensity")) {
        Ok(Some(value)) => value,
        Ok(None) => DEFAULT_INTENSITY,
        Err(()) => return Err("has a malformed intensity".to_string()),
    };
    let inner_radius = match optional_f32(body.get("m_PointLightInnerRadius")) {
        Ok(Some(value)) => value,
        Ok(None) => DEFAULT_INNER_RADIUS,
        Err(()) => return Err("has a malformed inner radius".to_string()),
    };
    let outer_radius = match optional_f32(body.get("m_PointLightOuterRadius")) {
        Ok(Some(value)) => value,
        Ok(None) => DEFAULT_OUTER_RADIUS,
        Err(()) => return Err("has a malformed outer radius".to_string()),
    };
    let inner_angle_deg = match optional_f32(body.get("m_PointLightInnerAngle")) {
        Ok(Some(value)) => value,
        Ok(None) => DEFAULT_INNER_ANGLE_DEG,
        Err(()) => return Err("has a malformed inner angle".to_string()),
    };
    let outer_angle_deg = match optional_f32(body.get("m_PointLightOuterAngle")) {
        Ok(Some(value)) => value,
        Ok(None) => DEFAULT_OUTER_ANGLE_DEG,
        Err(()) => return Err("has a malformed outer angle".to_string()),
    };
    let enabled = match optional_i64(body.get("m_Enabled")) {
        Ok(Some(value)) => value != 0,
        Ok(None) => true,
        Err(()) => return Err("has a malformed enabled flag".to_string()),
    };
    Ok(Light2DComponent {
        entity,
        kind,
        color,
        intensity,
        inner_radius,
        outer_radius,
        inner_angle_deg,
        outer_angle_deg,
        enabled,
    })
}

fn light_kind_from_code(code: i64) -> Option<Light2DKind> {
    match code {
        0 => Some(Light2DKind::Global),
        1 => Some(Light2DKind::Point),
        2 => Some(Light2DKind::Spot),
        _ => None,
    }
}

fn optional_i64(node: Option<&Node>) -> Result<Option<i64>, ()> {
    let Some(node) = node else {
        return Ok(None);
    };
    node.as_i64().map(Some).ok_or(())
}

fn optional_f32(node: Option<&Node>) -> Result<Option<f32>, ()> {
    let Some(node) = node else {
        return Ok(None);
    };
    match node.as_f64() {
        Some(value) if value.is_finite() && value.abs() <= f64::from(f32::MAX) => {
            Ok(Some(value as f32))
        }
        _ => Err(()),
    }
}

fn optional_color(node: Option<&Node>) -> Result<Option<[f32; 4]>, ()> {
    let Some(node) = node else {
        return Ok(None);
    };
    let red = node.get("r").and_then(Node::as_f64);
    let green = node.get("g").and_then(Node::as_f64);
    let blue = node.get("b").and_then(Node::as_f64);
    let (Some(red), Some(green), Some(blue)) = (red, green, blue) else {
        return Err(());
    };
    let alpha = node.get("a").and_then(Node::as_f64).unwrap_or(1.0);
    let channels = [red, green, blue, alpha];
    if channels
        .iter()
        .any(|value| !value.is_finite() || value.abs() > f64::from(f32::MAX))
    {
        return Err(());
    }
    Ok(Some([red as f32, green as f32, blue as f32, alpha as f32]))
}
