use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_animation::humanoid::{HumanBone, HumanBoneMapping, HumanoidAvatar, MuscleChannel};
use unitas_animation::retarget;
use unitas_asset::cooked_scene::{CookedController, cook_scene_file};
use unitas_asset::meta::GuidIndex;
use unitas_core::EntityId;
use unitas_runtime::Runtime;

type TestResult = Result<(), Box<dyn Error>>;

const CLIP_GUID: &str = "aa000000000000000000000000000001";
const CONTROLLER_GUID: &str = "bb000000000000000000000000000002";

const MUSCLE_CLIP: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!74 &7400000
AnimationClip:
  m_Name: MusclePose
  serializedVersion: 7
  m_Legacy: 0
  m_Compressed: 0
  m_UseHighQualityCurve: 1
  m_RotationCurves: []
  m_CompressedRotationCurves: []
  m_EulerCurves: []
  m_PositionCurves: []
  m_ScaleCurves: []
  m_FloatCurves:
  - curve:
      serializedVersion: 2
      m_Curve:
      - time: 0
        value: 0
        inSlope: 0
        outSlope: 0
      - time: 1
        value: 1
        inSlope: 0
        outSlope: 0
      m_PreInfinity: 2
      m_PostInfinity: 2
      m_RotationOrder: 4
    attribute: Left Arm Down-Up
    path:
    classID: 95
    script: {fileID: 0}
  m_PPtrCurves: []
  m_SampleRate: 60
  m_WrapMode: 0
  m_AnimationClipSettings:
    serializedVersion: 2
    m_StartTime: 0
    m_StopTime: 1
    m_LoopTime: 1
  m_Events: []
";

const CONTROLLER: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_Name: Pose
  m_AnimatorParameters: []
  m_AnimatorLayers:
  - m_Name: Base Layer
    m_StateMachine: {fileID: 110700000}
--- !u!1107 &110700000
AnimatorStateMachine:
  m_Name: Base Layer
  m_ChildStates:
  - m_State: {fileID: 110200000}
  m_DefaultState: {fileID: 110200000}
  m_ChildStateMachines: []
--- !u!1102 &110200000
AnimatorState:
  m_Name: Pose
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: aa000000000000000000000000000001, type: 2}
";

const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Hero
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children:
  - {fileID: 2003}
  m_Father: {fileID: 0}
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: LeftUpperArm
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &2003
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 1.2, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 1001}
--- !u!95 &1002
Animator:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Avatar: {fileID: 0}
  m_Controller: {fileID: 9100000, guid: bb000000000000000000000000000002, type: 3}
  m_CullingMode: 0
  m_UpdateMode: 0
  m_ApplyRootMotion: 0
  m_LinearVelocityBlending: 0
  m_StabilizeFeet: 0
  m_AnimatePhysics: 0
  m_WarningMessage:
  m_HasTransformHierarchy: 1
";

fn unique_temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "unitas_humanoid_pose_{label}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn write_fixture(dir: &Path, name: &str, guid: &str, body: &str) -> Result<(), Box<dyn Error>> {
    fs::write(dir.join(name), body)?;
    fs::write(dir.join(format!("{name}.meta")), format!("guid: {guid}\n"))?;
    Ok(())
}

/// The authored project: a rig with an animator, a controller, and a
/// humanoid clip whose muscle curves drive the left upper arm.
fn authored_project(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = unique_temp_dir(label)?;
    write_fixture(&dir, "MusclePose.anim", CLIP_GUID, MUSCLE_CLIP)?;
    write_fixture(&dir, "Pose.controller", CONTROLLER_GUID, CONTROLLER)?;
    fs::write(dir.join("Hero.unity"), SCENE)?;
    Ok(dir)
}

fn bone_entity(
    runtime: &Runtime,
    animator: EntityId,
    name: &str,
) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("the runtime carries no scene graph")?;
    for child in graph.children(animator) {
        if graph.entity(*child).map(|node| node.name.as_str()) == Some(name) {
            return Ok(*child);
        }
    }
    Err(format!("the rig has no bone named {name}").into())
}

fn bone_rotation(runtime: &Runtime, bone: EntityId) -> Result<[f32; 4], Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("the runtime carries no scene graph")?;
    let transform = graph
        .transform(bone)
        .ok_or("the bone carries no transform")?;
    Ok(transform.rotation)
}

#[test]
fn humanoid_clip_imports_cooks_and_drives_bone_transform() -> TestResult {
    let dir = authored_project("drive")?;
    let guids = GuidIndex::build(&dir)?;
    let cooked = cook_scene_file(&dir.join("Hero.unity"), Some(&guids))?;
    let CookedController::Humanoid { humanoid, .. } = &cooked.animators[0].controller else {
        return Err("the cook produced no humanoid record".into());
    };
    assert_eq!(
        humanoid.avatar.bones.len(),
        1,
        "the avatar names the rig's humanoid bone"
    );
    assert_eq!(humanoid.avatar.bones[0].bone, "LeftUpperArm");
    assert_eq!(humanoid.clip.curves.len(), 1);
    assert_eq!(humanoid.clip.curves[0].channel, "LeftArmDownUp");

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&cooked.encode()?)?;
    let animator = runtime
        .scene(0)
        .ok_or("the cooked scene registered no scene")?
        .animators()
        .first()
        .copied()
        .ok_or("the cooked scene registered no animator")?;
    let bone = bone_entity(&runtime, animator, "LeftUpperArm")?;
    let before = bone_rotation(&runtime, bone)?;

    runtime.tick(0.5)?;
    runtime.tick(0.5)?;

    let after = bone_rotation(&runtime, bone)?;
    assert_ne!(
        before, after,
        "the muscle path did not move the bone it drives"
    );
    let limit = MuscleChannel::LeftArmDownUp.default_limit();
    let degrees = limit.evaluate_degrees(0.5);
    let half = degrees.to_radians() * 0.5;
    let expected = [0.0, 0.0, half.sin(), half.cos()];
    for index in 0..4 {
        assert!(
            (after[index] - expected[index]).abs() < 1e-3,
            "the bone rotation component {index} was {}, expected {}",
            after[index],
            expected[index]
        );
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn humanoid_avatar_of_different_proportions_receives_equal_muscle_values() -> TestResult {
    let dir = authored_project("retarget")?;
    let guids = GuidIndex::build(&dir)?;
    let cooked = cook_scene_file(&dir.join("Hero.unity"), Some(&guids))?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&cooked.encode()?)?;
    let animator = runtime
        .scene(0)
        .ok_or("the cooked scene registered no scene")?
        .animators()
        .first()
        .copied()
        .ok_or("the cooked scene registered no animator")?;
    runtime.tick(0.5)?;
    runtime.tick(0.5)?;

    let source = runtime
        .humanoid_avatar(animator)
        .ok_or("the runtime registered no humanoid avatar")?;
    let pose = runtime
        .humanoid_pose(animator)
        .ok_or("the runtime sampled no humanoid pose")?;
    assert!(
        pose.muscle(MuscleChannel::LeftArmDownUp).abs() > 1e-3,
        "the muscle clip drove no muscle"
    );

    let tall = HumanoidAvatar::new("TallHero")
        .with_bone(
            HumanBoneMapping::new(HumanBone::Hips, "Rig/Hips")
                .with_bind_translation([0.0, 2.0, 0.0]),
        )
        .with_bone(
            HumanBoneMapping::new(HumanBone::LeftUpperArm, "Rig/LeftUpperArm")
                .with_bind_translation([0.0, 3.0, 0.0]),
        );
    let retargeted = retarget(&pose, source, &tall);
    for channel in MuscleChannel::ALL {
        assert!(
            (retargeted.muscle(channel) - pose.muscle(channel)).abs() < 1e-6,
            "the muscle {} changed across avatars: {} and {}",
            channel.name(),
            retargeted.muscle(channel),
            pose.muscle(channel)
        );
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
