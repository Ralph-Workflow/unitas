use std::fmt;

use serde::{Deserialize, Serialize};
use unitas_core::EntityId;

use crate::unity_yaml::{Document, Node};

pub const PARTICLE_SYSTEM_CLASS: u32 = 198;
pub const PARTICLE_SYSTEM_RENDERER_CLASS: u32 = 1997;
pub const DEFAULT_BURST_INTERVAL: f32 = 0.1;
pub const DEFAULT_MAX_PARTICLES: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleBurstBinding {
    pub time: f32,
    pub count: u32,
    pub cycles: u32,
    pub interval: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ParticleShapeBinding {
    Point,
    Sphere { radius: f32 },
    Cone { angle: f32, radius: f32 },
    Box { size: [f32; 3] },
    Mesh { bounds: [f32; 3] },
}

impl Default for ParticleShapeBinding {
    fn default() -> Self {
        Self::Point
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleCurve1Binding {
    pub start: [f32; 1],
    pub end: [f32; 1],
}

impl ParticleCurve1Binding {
    pub const fn new(start: [f32; 1], end: [f32; 1]) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleCurve3Binding {
    pub start: [f32; 3],
    pub end: [f32; 3],
}

impl ParticleCurve3Binding {
    pub const fn new(start: [f32; 3], end: [f32; 3]) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleCurve4Binding {
    pub start: [f32; 4],
    pub end: [f32; 4],
}

impl ParticleCurve4Binding {
    pub const fn new(start: [f32; 4], end: [f32; 4]) -> Self {
        Self { start, end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSubEmitterTriggerBinding {
    Birth,
    Collision,
    Death,
    Trigger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSubEmitterBinding {
    pub trigger: ParticleSubEmitterTriggerBinding,
    pub sub_emitter: EntityId,
    pub emit_probability: f32,
    pub emit_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticleTextureSheetTypeBinding {
    WholeSheet,
    SingleRow,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleTextureSheetBinding {
    pub tiles_x: u32,
    pub tiles_y: u32,
    pub animation_type: ParticleTextureSheetTypeBinding,
    pub row_index: u32,
    pub cycles: f32,
    pub start_frame: f32,
    pub frame_over_time: ParticleCurve1Binding,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSystemBinding {
    pub duration: f32,
    pub looping: bool,
    pub max_particles: usize,
    pub start_lifetime: f32,
    pub start_speed: f32,
    pub start_size: f32,
    pub start_color: [f32; 4],
    pub emission_rate: f32,
    pub bursts: Vec<ParticleBurstBinding>,
    pub shape: ParticleShapeBinding,
    pub gravity_modifier: f32,
    pub velocity_over_lifetime: Option<ParticleCurve3Binding>,
    pub force_over_lifetime: Option<ParticleCurve3Binding>,
    pub color_over_lifetime: Option<ParticleCurve4Binding>,
    pub size_over_lifetime: Option<ParticleCurve1Binding>,
    pub sub_emitters: Vec<ParticleSubEmitterBinding>,
    pub texture_sheet_animation: Option<ParticleTextureSheetBinding>,
}

impl Default for ParticleSystemBinding {
    fn default() -> Self {
        Self {
            duration: 5.0,
            looping: false,
            max_particles: DEFAULT_MAX_PARTICLES,
            start_lifetime: 1.0,
            start_speed: 0.0,
            start_size: 1.0,
            start_color: [1.0; 4],
            emission_rate: 0.0,
            bursts: Vec::new(),
            shape: ParticleShapeBinding::Point,
            gravity_modifier: 0.0,
            velocity_over_lifetime: None,
            force_over_lifetime: None,
            color_over_lifetime: None,
            size_over_lifetime: None,
            sub_emitters: Vec::new(),
            texture_sheet_animation: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParticleError {
    NotParticleSystem { class_id: u32 },
    MissingParticleSystemRoot,
}

impl fmt::Display for ParticleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParticleError::NotParticleSystem { class_id } => {
                write!(
                    formatter,
                    "document class {class_id} is not a particle system"
                )
            }
            ParticleError::MissingParticleSystemRoot => {
                write!(
                    formatter,
                    "particle system document has no ParticleSystem root"
                )
            }
        }
    }
}

impl std::error::Error for ParticleError {}

pub fn parse_particle_system(document: &Document) -> Result<ParticleSystemBinding, ParticleError> {
    if document.class_id != PARTICLE_SYSTEM_CLASS {
        return Err(ParticleError::NotParticleSystem {
            class_id: document.class_id,
        });
    }
    let body = document
        .root
        .get("ParticleSystem")
        .ok_or(ParticleError::MissingParticleSystemRoot)?;
    Ok(ParticleSystemBinding {
        duration: scalar(body.get("m_Duration"), 5.0),
        looping: flag(body.get("m_Loop"), false),
        max_particles: body
            .get("m_MaxParticles")
            .and_then(integer)
            .map_or(DEFAULT_MAX_PARTICLES, |value| value as usize),
        start_lifetime: scalar(body.get("m_StartLifetime"), 1.0),
        start_speed: scalar(body.get("m_StartSpeed"), 0.0),
        start_size: scalar(body.get("m_StartSize"), 1.0),
        start_color: color(body.get("m_StartColor"), [1.0; 4]),
        emission_rate: scalar(body.get("m_EmissionRate"), 0.0),
        bursts: bursts(body.get("m_Bursts")),
        shape: parse_shape_module(body.get("ShapeModule")),
        gravity_modifier: gravity_modifier(body),
        velocity_over_lifetime: parse_curve3_module(body.get("VelocityModule")),
        force_over_lifetime: parse_curve3_module(body.get("ForceModule")),
        color_over_lifetime: parse_color_module(body.get("ColorModule")),
        size_over_lifetime: parse_size_module(body.get("SizeModule")),
        sub_emitters: parse_sub_module(body.get("SubModule")),
        texture_sheet_animation: parse_uv_module(body.get("UVModule")),
    })
}

fn gravity_modifier(body: &Node) -> f32 {
    if let Some(value) = body.get("m_GravityModifier") {
        return scalar(Some(value), 0.0);
    }
    if let Some(value) = body.get("GravityModifier") {
        return scalar(Some(value), 0.0);
    }
    body.get("InitialModule")
        .and_then(|module| module.get("gravityModifier"))
        .map_or(0.0, |node| scalar(Some(node), 0.0))
}

fn parse_shape_module(node: Option<&Node>) -> ParticleShapeBinding {
    let Some(node) = node else {
        return ParticleShapeBinding::Point;
    };
    if !flag(node.get("enabled"), false) {
        return ParticleShapeBinding::Point;
    }
    let shape_type = node.get("type").and_then(integer).unwrap_or(0);
    let radius = scalar(node.get("radius"), 1.0).max(0.0);
    let angle = scalar(node.get("angle"), 25.0);
    let size = vec3(
        node.get("boxThickness").or_else(|| node.get("scale")),
        [1.0; 3],
    );
    match shape_type {
        0 => ParticleShapeBinding::Sphere { radius },
        2 | 8 => ParticleShapeBinding::Cone { angle, radius },
        5 => ParticleShapeBinding::Box { size },
        6 => ParticleShapeBinding::Mesh { bounds: size },
        _ => ParticleShapeBinding::Point,
    }
}

fn parse_curve3_module(node: Option<&Node>) -> Option<ParticleCurve3Binding> {
    let node = node?;
    if !flag(node.get("enabled"), false) {
        return None;
    }
    Some(ParticleCurve3Binding::new(
        vec3(node.get("start"), [0.0; 3]),
        vec3(node.get("end"), [0.0; 3]),
    ))
}

fn parse_color_module(node: Option<&Node>) -> Option<ParticleCurve4Binding> {
    let node = node?;
    if !flag(node.get("enabled"), false) {
        return None;
    }
    Some(ParticleCurve4Binding::new(
        color(node.get("start"), [1.0; 4]),
        color(node.get("end"), [1.0; 4]),
    ))
}

fn parse_size_module(node: Option<&Node>) -> Option<ParticleCurve1Binding> {
    let node = node?;
    if !flag(node.get("enabled"), false) {
        return None;
    }
    Some(ParticleCurve1Binding::new(
        [scalar(node.get("start"), 1.0)],
        [scalar(node.get("end"), 1.0)],
    ))
}

fn parse_sub_module(node: Option<&Node>) -> Vec<ParticleSubEmitterBinding> {
    let Some(node) = node else {
        return Vec::new();
    };
    if !flag(node.get("enabled"), false) {
        return Vec::new();
    }
    let Some(items) = node.get("subEmitters").and_then(Node::as_sequence) else {
        return Vec::new();
    };
    let mut configs = Vec::new();
    for item in items {
        let Some(file_id) = item
            .get("subEmitter")
            .and_then(|sub| sub.get("fileID"))
            .and_then(integer64)
        else {
            continue;
        };
        if file_id == 0 {
            continue;
        }
        let trigger = match item.get("type").and_then(integer).unwrap_or(0) {
            1 => ParticleSubEmitterTriggerBinding::Collision,
            2 => ParticleSubEmitterTriggerBinding::Death,
            3 => ParticleSubEmitterTriggerBinding::Trigger,
            _ => ParticleSubEmitterTriggerBinding::Birth,
        };
        let count = item.get("emitCount").and_then(integer).unwrap_or(1).max(1);
        let probability = scalar(item.get("emitProbability"), 1.0);
        configs.push(ParticleSubEmitterBinding {
            trigger,
            sub_emitter: EntityId::new(file_id),
            emit_probability: probability,
            emit_count: count,
        });
    }
    configs
}

fn parse_uv_module(node: Option<&Node>) -> Option<ParticleTextureSheetBinding> {
    let node = node?;
    if !flag(node.get("enabled"), false) {
        return None;
    }
    let tiles_x = node.get("tilesX").and_then(integer).unwrap_or(1).max(1);
    let tiles_y = node.get("tilesY").and_then(integer).unwrap_or(1).max(1);
    let animation_type = match node.get("animationType").and_then(integer).unwrap_or(0) {
        1 => ParticleTextureSheetTypeBinding::SingleRow,
        _ => ParticleTextureSheetTypeBinding::WholeSheet,
    };
    let row_index = node.get("rowIndex").and_then(integer).unwrap_or(0);
    let cycles = scalar(node.get("cycles"), 1.0);
    let start_frame = scalar(node.get("startFrame"), 0.0);
    let frame = node.get("frameOverTime");
    Some(ParticleTextureSheetBinding {
        tiles_x,
        tiles_y,
        animation_type,
        row_index,
        cycles,
        start_frame,
        frame_over_time: ParticleCurve1Binding::new(
            [scalar(frame.and_then(|node| node.get("start")), 0.0)],
            [scalar(frame.and_then(|node| node.get("end")), 1.0)],
        ),
    })
}

fn scalar(node: Option<&Node>, default: f32) -> f32 {
    match node.and_then(Node::as_f64) {
        Some(value) if value.is_finite() => value as f32,
        _ => constant(node, default),
    }
}

fn constant(node: Option<&Node>, default: f32) -> f32 {
    match node
        .and_then(|node| node.get("m_Constant").or_else(|| node.get("scalar")))
        .and_then(Node::as_f64)
    {
        Some(value) if value.is_finite() => value as f32,
        _ => default,
    }
}

fn integer(node: &Node) -> Option<u32> {
    let value = match node.as_i64() {
        Some(value) => value,
        None => node.as_f64()?.trunc() as i64,
    };
    u32::try_from(value).ok()
}

fn integer64(node: &Node) -> Option<u64> {
    let value = match node.as_i64() {
        Some(value) => value,
        None => node.as_f64()?.trunc() as i64,
    };
    u64::try_from(value).ok()
}

fn flag(node: Option<&Node>, default: bool) -> bool {
    match node.and_then(Node::as_f64) {
        Some(value) => value != 0.0,
        None => match node.and_then(Node::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        },
    }
}

fn color(node: Option<&Node>, default: [f32; 4]) -> [f32; 4] {
    let Some(node) = node else {
        return default;
    };
    if let Some(items) = node.as_sequence() {
        if items.len() == 4 {
            let mut color = default;
            for (slot, item) in color.iter_mut().zip(items.iter()) {
                if let Some(value) = item.as_f64() {
                    if value.is_finite() {
                        *slot = value as f32;
                    }
                }
            }
            return color;
        }
    }
    let mut color = default;
    for (index, key) in ["r", "g", "b", "a"].iter().enumerate() {
        if let Some(value) = node.get(key).and_then(Node::as_f64) {
            if value.is_finite() {
                color[index] = value as f32;
            }
        }
    }
    color
}

fn vec3(node: Option<&Node>, default: [f32; 3]) -> [f32; 3] {
    let Some(node) = node else {
        return default;
    };
    if let Some(items) = node.as_sequence() {
        if items.len() == 3 {
            let mut values = default;
            for (slot, item) in values.iter_mut().zip(items.iter()) {
                if let Some(value) = item.as_f64() {
                    if value.is_finite() {
                        *slot = value as f32;
                    }
                }
            }
            return values;
        }
    }
    let mut values = default;
    for (index, key) in ["x", "y", "z"].iter().enumerate() {
        if let Some(value) = node.get(key).and_then(Node::as_f64) {
            if value.is_finite() {
                values[index] = value as f32;
            }
        }
    }
    values
}

fn bursts(node: Option<&Node>) -> Vec<ParticleBurstBinding> {
    let Some(items) = node.and_then(Node::as_sequence) else {
        return Vec::new();
    };
    let mut bursts = Vec::new();
    for item in items {
        let count = item.get("m_Count").and_then(integer).unwrap_or(0);
        let cycles = item.get("m_Cycles").and_then(integer).unwrap_or(1).max(1);
        let interval = scalar(item.get("m_RepeatInterval"), DEFAULT_BURST_INTERVAL);
        bursts.push(ParticleBurstBinding {
            time: scalar(item.get("m_Time"), 0.0).max(0.0),
            count,
            cycles,
            interval: if interval.is_finite() && interval > 0.0 {
                interval
            } else {
                DEFAULT_BURST_INTERVAL
            },
        });
    }
    bursts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unity_yaml;

    fn document(text: &str) -> Option<Document> {
        let stream = unity_yaml::parse(text);
        assert!(stream.is_ok(), "the yaml must parse");
        let Ok(stream) = stream else {
            return None;
        };
        stream.documents.into_iter().next()
    }

    #[test]
    fn particle_modules_bind_shape_gravity_curves_and_sheet() {
        let Some(document) = document(
            "--- !u!198 &1000\nParticleSystem:\n  m_Duration: 4\n  m_Loop: 0\n  m_MaxParticles: 16\n  m_StartLifetime: 1\n  m_StartSpeed: 0\n  m_StartSize: 1\n  m_StartColor: {r: 1, g: 1, b: 1, a: 1}\n  m_EmissionRate: 0\n  m_GravityModifier: 2\n  ShapeModule:\n    enabled: 1\n    type: 2\n    angle: 30\n    radius: 0.5\n  VelocityModule:\n    enabled: 1\n    start: {x: 0, y: 1, z: 0}\n    end: {x: 0, y: 2, z: 0}\n  ForceModule:\n    enabled: 1\n    start: {x: 0, y: -1, z: 0}\n    end: {x: 0, y: -2, z: 0}\n  ColorModule:\n    enabled: 1\n    start: {r: 1, g: 0, b: 0, a: 1}\n    end: {r: 0, g: 0, b: 1, a: 0}\n  SizeModule:\n    enabled: 1\n    start: 1\n    end: 0.25\n  UVModule:\n    enabled: 1\n    tilesX: 4\n    tilesY: 2\n    animationType: 0\n    rowIndex: 0\n    cycles: 1\n    startFrame: 0\n    frameOverTime:\n      start: 0\n      end: 1\n",
        ) else {
            return;
        };
        let binding = parse_particle_system(&document);
        assert!(binding.is_ok(), "the particle system must bind");
        let Ok(binding) = binding else {
            return;
        };
        assert_eq!(
            binding.shape,
            ParticleShapeBinding::Cone {
                angle: 30.0,
                radius: 0.5
            }
        );
        assert_eq!(binding.gravity_modifier, 2.0);
        assert_eq!(
            binding.velocity_over_lifetime,
            Some(ParticleCurve3Binding::new([0.0, 1.0, 0.0], [0.0, 2.0, 0.0]))
        );
        assert_eq!(
            binding.force_over_lifetime,
            Some(ParticleCurve3Binding::new(
                [0.0, -1.0, 0.0],
                [0.0, -2.0, 0.0]
            ))
        );
        assert_eq!(
            binding.color_over_lifetime,
            Some(ParticleCurve4Binding::new(
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 0.0]
            ))
        );
        assert_eq!(
            binding.size_over_lifetime,
            Some(ParticleCurve1Binding::new([1.0], [0.25]))
        );
        assert!(
            binding.texture_sheet_animation.is_some(),
            "the particle system must bind a texture sheet animation"
        );
        let Some(sheet) = binding.texture_sheet_animation else {
            return;
        };
        assert_eq!(sheet.tiles_x, 4);
        assert_eq!(sheet.tiles_y, 2);
    }

    #[test]
    fn particle_sub_emitters_bind_from_sub_module() {
        let Some(document) = document(
            "--- !u!198 &1000\nParticleSystem:\n  m_Duration: 1\n  SubModule:\n    enabled: 1\n    subEmitters:\n    - subEmitter: {fileID: 2000}\n      type: 2\n      emitProbability: 1\n      emitCount: 4\n",
        ) else {
            return;
        };
        let binding = parse_particle_system(&document);
        assert!(binding.is_ok(), "the particle system must bind");
        let Ok(binding) = binding else {
            return;
        };
        assert_eq!(binding.sub_emitters.len(), 1);
        assert_eq!(
            binding.sub_emitters[0].trigger,
            ParticleSubEmitterTriggerBinding::Death
        );
        assert_eq!(binding.sub_emitters[0].sub_emitter, EntityId::new(2000));
        assert_eq!(binding.sub_emitters[0].emit_count, 4);
    }

    #[test]
    fn particle_cooked_payload_round_trips_cone_gravity_curves_and_material() {
        use crate::cooked_scene::{
            scene_digest, CookedMaterial, CookedNode, CookedParticle, CookedParticleBurst,
            CookedParticleSubEmitter, CookedScene, CookedTextureBlob, COOKED_SCENE_VERSION,
        };

        let particle = CookedParticle {
            entity: 42,
            duration: 3.0,
            looping: true,
            max_particles: 64,
            start_lifetime: 1.5,
            start_speed: 2.0,
            start_size: 0.5,
            start_color: [1.0, 0.5, 0.25, 1.0],
            emission_rate: 8.0,
            bursts: vec![CookedParticleBurst {
                time: 0.0,
                count: 3,
                cycles: 1,
                interval: 0.1,
            }],
            shape: ParticleShapeBinding::Cone {
                angle: 25.0,
                radius: 0.75,
            },
            gravity_modifier: 2.0,
            velocity_over_lifetime: Some(ParticleCurve3Binding::new(
                [0.0, 1.0, 0.0],
                [0.0, 2.0, 0.0],
            )),
            force_over_lifetime: Some(ParticleCurve3Binding::new(
                [0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
            )),
            color_over_lifetime: Some(ParticleCurve4Binding::new(
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 0.0],
            )),
            size_over_lifetime: Some(ParticleCurve1Binding::new([1.0], [0.2])),
            sub_emitters: vec![CookedParticleSubEmitter {
                trigger: 2,
                sub_emitter: 99,
                emit_probability: 1.0,
                emit_count: 2,
            }],
            texture_sheet_animation: Some(ParticleTextureSheetBinding {
                tiles_x: 2,
                tiles_y: 2,
                animation_type: ParticleTextureSheetTypeBinding::WholeSheet,
                row_index: 0,
                cycles: 1.0,
                start_frame: 0.0,
                frame_over_time: ParticleCurve1Binding::new([0.0], [1.0]),
            }),
            material: CookedMaterial {
                color: [1.0, 1.0, 1.0, 1.0],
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
        };
        let mut scene = CookedScene {
            scene_name: String::from("particle-roundtrip"),
            digest: 0,
            nodes: vec![CookedNode {
                id: 42,
                name: String::from("Emitter"),
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                parent: None,
            }],
            scripts: Vec::new(),
            bodies: Vec::new(),
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            audio: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers: Vec::new(),
            lights: Vec::new(),
            environment: None,
            sprites: Vec::new(),
            particles: vec![particle],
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
            project_settings: crate::cooked_project::default_project(),
        };
        scene.digest = scene_digest(&scene);
        let encoded = scene.encode();
        assert!(encoded.is_ok(), "the cooked scene must encode");
        let Ok(encoded) = encoded else {
            return;
        };
        let version: Result<[u8; 4], _> = encoded[4..8].try_into();
        assert!(version.is_ok(), "the encoded scene must carry a version");
        let Ok(version) = version else {
            return;
        };
        assert_eq!(u32::from_le_bytes(version), COOKED_SCENE_VERSION);
        assert_eq!(COOKED_SCENE_VERSION, 5);
        let decoded = CookedScene::decode(&encoded);
        assert!(decoded.is_ok(), "the cooked scene must decode");
        let Ok(decoded) = decoded else {
            return;
        };
        assert_eq!(decoded.particles, scene.particles);
        assert_eq!(
            decoded.particles[0].shape,
            ParticleShapeBinding::Cone {
                angle: 25.0,
                radius: 0.75
            }
        );
        assert_eq!(decoded.particles[0].gravity_modifier, 2.0);
        assert!(decoded.particles[0].material.albedo.is_some());
    }
}
