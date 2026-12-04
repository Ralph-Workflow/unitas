//! The humanoid record a cooked animator carries.
//!
//! The avatar maps a rig's bones to the muscle space, and the muscle clip is
//! the pose the runtime samples through the muscle path.

use serde::{Deserialize, Serialize};
use unitas_animation::humanoid::MuscleChannel;
use unitas_animation::{AnimationClip, AnimatorController, PropertyCurve, StateMotion, WrapMode};
use unitas_core::{EntityId, SceneGraph, IDENTITY_ROTATION};

/// A rig bone the avatar maps to a transform path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedHumanoidBone {
    pub bone: String,
    pub transform_path: String,
    pub bind_translation: [f32; 3],
    pub bind_rotation: [f32; 4],
}

/// The avatar that maps a rig's bones to the muscle space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedHumanoidAvatar {
    pub name: String,
    pub bones: Vec<CookedHumanoidBone>,
}

/// One muscle channel's curve over a humanoid clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedHumanoidMuscleCurve {
    pub channel: String,
    /// `[time, value]` keyframes.
    pub keyframes: Vec<[f32; 2]>,
}

/// The muscle-space clip the runtime samples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedHumanoidClip {
    pub name: String,
    pub duration: f32,
    pub sample_rate: f32,
    pub wrap_mode: u8,
    pub curves: Vec<CookedHumanoidMuscleCurve>,
}

/// The humanoid record a cooked animator carries: the avatar that maps the
/// rig's bones to the muscle space and the muscle clip the runtime samples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedHumanoid {
    pub avatar: CookedHumanoidAvatar,
    pub clip: CookedHumanoidClip,
}

/// The property prefix a muscle curve carries in the muscle space.
const MUSCLE_PROPERTY_PREFIX: &str = "muscle.";

/// The avatar that maps the rig under `entity` to the muscle space.
///
/// The rig's bones are the ones an imported model names, so the avatar is
/// built from the same bone naming the model import uses.
pub fn humanoid_avatar_for_entity(
    graph: &SceneGraph,
    entity: EntityId,
    name: &str,
) -> CookedHumanoidAvatar {
    use crate::model::fbx::{human_bone_name, humanoid_bone_for_name};
    let mut bones: Vec<CookedHumanoidBone> = Vec::new();
    let mut pending: Vec<(EntityId, String)> = graph
        .children(entity)
        .iter()
        .map(|child| (*child, String::new()))
        .collect();
    while let Some((current, prefix)) = pending.pop() {
        let Some(node) = graph.entity(current) else {
            continue;
        };
        let node_name = node.name.clone();
        let path = if prefix.is_empty() {
            node_name.clone()
        } else {
            format!("{prefix}/{node_name}")
        };
        if let Some(bone) = humanoid_bone_for_name(&node_name) {
            let bone_name = human_bone_name(bone);
            if !bones.iter().any(|existing| existing.bone == bone_name) {
                let transform = graph.transform(current);
                bones.push(CookedHumanoidBone {
                    bone: bone_name.to_string(),
                    transform_path: path.clone(),
                    bind_translation: transform.map(|value| value.translation).unwrap_or([0.0; 3]),
                    bind_rotation: transform
                        .map(|value| value.rotation)
                        .unwrap_or(IDENTITY_ROTATION),
                });
            }
        }
        for child in graph.children(current) {
            pending.push((*child, path.clone()));
        }
    }
    bones.sort_by(|left, right| left.bone.cmp(&right.bone));
    CookedHumanoidAvatar {
        name: name.to_string(),
        bones,
    }
}

/// The muscle clip a controller's clips carry.
///
/// The muscle curves leave the controller's clips, so the generic path never
/// sees a binding it cannot apply, and the runtime owns the muscle pose.
pub fn extract_humanoid_clip(controller: &mut AnimatorController) -> Option<CookedHumanoidClip> {
    let mut found = None;
    for state in &mut controller.states {
        if let Some(clip) = take_muscle_clip(&mut state.motion) {
            found = Some(clip);
        }
    }
    for layer in &mut controller.layers {
        for state in &mut layer.states {
            if let Some(clip) = take_muscle_clip(&mut state.motion) {
                found = Some(clip);
            }
        }
    }
    found
}

fn take_muscle_clip(motion: &mut StateMotion) -> Option<CookedHumanoidClip> {
    match motion {
        StateMotion::None => None,
        StateMotion::Clip(clip) => take_muscle_curves(clip),
        StateMotion::BlendTree1D { thresholds, .. } => thresholds
            .iter_mut()
            .find_map(|(_, clip)| take_muscle_curves(clip)),
        StateMotion::BlendTree2D { children, .. } => children
            .iter_mut()
            .find_map(|(_, clip)| take_muscle_curves(clip)),
        StateMotion::BlendTreeDirect { children } => children
            .iter_mut()
            .find_map(|(_, clip)| take_muscle_curves(clip)),
    }
}

fn take_muscle_curves(clip: &mut AnimationClip) -> Option<CookedHumanoidClip> {
    let mut curves: Vec<CookedHumanoidMuscleCurve> = Vec::new();
    clip.bindings.retain(|binding| {
        if !binding.target.property.starts_with(MUSCLE_PROPERTY_PREFIX) {
            return true;
        }
        let Some(channel) = MuscleChannel::from_property_name(&binding.target.property) else {
            return true;
        };
        let PropertyCurve::Float(curve) = &binding.curve else {
            return true;
        };
        curves.push(CookedHumanoidMuscleCurve {
            channel: channel.name().to_string(),
            keyframes: curve.keys.iter().map(|key| [key.time, key.value]).collect(),
        });
        false
    });
    if curves.is_empty() {
        return None;
    }
    Some(CookedHumanoidClip {
        name: clip.name.clone(),
        duration: clip.duration,
        sample_rate: clip.sample_rate,
        wrap_mode: wrap_mode_code(clip.wrap_mode),
        curves,
    })
}

fn wrap_mode_code(wrap_mode: WrapMode) -> u8 {
    match wrap_mode {
        WrapMode::Once => 0,
        WrapMode::Loop => 1,
        WrapMode::PingPong => 2,
        WrapMode::ClampForever => 3,
    }
}
