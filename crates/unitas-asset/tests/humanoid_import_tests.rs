use std::error::Error;

use unitas_animation::humanoid::{HumanBone, MuscleChannel};
use unitas_asset::anim_import::{import_animation_clip, muscle_channel_for_curve};
use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{
    CookedAnimator, CookedController, CookedHumanoid, CookedHumanoidAvatar, CookedHumanoidBone,
    CookedHumanoidClip, CookedHumanoidMuscleCurve, CookedNode, CookedScene,
};
use unitas_asset::model::fbx::{
    human_bone_name, humanoid_avatar_from_fbx, FbxAvatarBone, FbxImportedAvatar,
};

type TestResult = Result<(), Box<dyn Error>>;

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

const GENERIC_CLIP: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!74 &7400000
AnimationClip:
  m_Name: GenericPose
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
      m_PreInfinity: 2
      m_PostInfinity: 2
      m_RotationOrder: 4
    attribute: localPosition.x
    path: Root
    classID: 4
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

fn scene_with(controller: CookedController) -> CookedScene {
    CookedScene {
        scene_name: "Humanoid".to_string(),
        digest: 0,
        nodes: vec![CookedNode {
            id: 1,
            name: "Hero".to_string(),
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
        reverb_zones: Vec::new(),
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        lights_2d: Vec::new(),
        environment: None,
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: vec![CookedAnimator {
            entity: 1,
            controller,
            enabled: true,
            apply_root_motion: false,
            culling_mode: 0,
            update_mode: 0,
        }],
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
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        tilemaps: Vec::new(),
        volumes: Vec::new(),
        volume_profiles: Vec::new(),
        cloths: Vec::new(),
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

fn humanoid_record() -> CookedHumanoid {
    CookedHumanoid {
        avatar: CookedHumanoidAvatar {
            name: "HeroAvatar".to_string(),
            bones: vec![CookedHumanoidBone {
                bone: "LeftUpperArm".to_string(),
                transform_path: "LeftUpperArm".to_string(),
                bind_translation: [0.0, 0.0, 0.0],
                bind_rotation: [0.0, 0.0, 0.0, 1.0],
            }],
        },
        clip: CookedHumanoidClip {
            name: "MusclePose".to_string(),
            duration: 1.0,
            sample_rate: 60.0,
            wrap_mode: 1,
            curves: vec![CookedHumanoidMuscleCurve {
                channel: "LeftArmDownUp".to_string(),
                keyframes: vec![[0.0, 0.0], [1.0, 1.0]],
            }],
        },
    }
}

#[test]
fn muscle_curve_imports_as_a_muscle_binding() -> TestResult {
    let clip = import_animation_clip(MUSCLE_CLIP.as_bytes(), "MusclePose.anim")?;
    assert_eq!(clip.float_curves.len(), 1);
    let curve = &clip.float_curves[0];
    assert_eq!(
        curve.attribute, "muscle.LeftArmDownUp",
        "the muscle curve keeps the muscle the muscle path reads"
    );
    assert!(
        curve.path.is_empty(),
        "a muscle curve drives no transform path: {}",
        curve.path
    );
    assert_eq!(
        curve.class_id, 4,
        "the muscle curve rides a class the controller import accepts"
    );
    assert_eq!(curve.keyframes.len(), 2);
    assert_eq!(curve.keyframes[1].value, 1.0);
    Ok(())
}

#[test]
fn generic_float_curve_keeps_its_binding() -> TestResult {
    let clip = import_animation_clip(GENERIC_CLIP.as_bytes(), "GenericPose.anim")?;
    assert_eq!(clip.float_curves.len(), 1);
    let curve = &clip.float_curves[0];
    assert_eq!(curve.attribute, "localPosition.x");
    assert_eq!(curve.path, "Root");
    assert_eq!(curve.class_id, 4);
    Ok(())
}

#[test]
fn muscle_names_resolve_to_their_channel() {
    assert_eq!(
        muscle_channel_for_curve("Left Arm Down-Up", ""),
        Some(MuscleChannel::LeftArmDownUp)
    );
    assert_eq!(
        muscle_channel_for_curve("muscle.SpineFrontBack", ""),
        Some(MuscleChannel::SpineFrontBack)
    );
    assert_eq!(
        muscle_channel_for_curve("m_Muscle", "Right Knee Stretch"),
        Some(MuscleChannel::RightKneeStretch)
    );
    assert_eq!(muscle_channel_for_curve("localPosition.x", "Root"), None);
}

#[test]
fn fbx_avatar_metadata_builds_the_humanoid_avatar() -> TestResult {
    let imported = FbxImportedAvatar {
        name: "KnightAvatar".to_string(),
        sub_asset_id: "KnightAvatar".to_string(),
        is_humanoid: true,
        root_bone: "Mixamo_Hips".to_string(),
        human_bones: vec![
            FbxAvatarBone {
                human_name: "Hips".to_string(),
                bone_name: "Mixamo_Hips".to_string(),
            },
            FbxAvatarBone {
                human_name: "LeftUpperArm".to_string(),
                bone_name: "Mixamo_LeftArm".to_string(),
            },
        ],
    };
    let avatar = humanoid_avatar_from_fbx(&imported);
    assert_eq!(avatar.name, "KnightAvatar");
    assert_eq!(avatar.bones.len(), 2);
    let hips = avatar
        .bones
        .iter()
        .find(|bone| bone.bone == human_bone_name(HumanBone::Hips))
        .ok_or("the avatar names no hips")?;
    assert_eq!(hips.transform_path, "Mixamo_Hips");
    let arm = avatar
        .bones
        .iter()
        .find(|bone| bone.bone == human_bone_name(HumanBone::LeftUpperArm))
        .ok_or("the avatar names no left upper arm")?;
    assert_eq!(arm.transform_path, "Mixamo_LeftArm");
    Ok(())
}

#[test]
fn cooked_humanoid_record_survives_the_cook() -> TestResult {
    let scene = scene_with(CookedController::Humanoid {
        uanc: vec![1, 2, 3],
        sprite_assets: Vec::new(),
        humanoid: humanoid_record(),
    });
    let encoded = scene.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    let CookedController::Humanoid { humanoid, .. } = &decoded.animators[0].controller else {
        return Err("the humanoid record did not survive the cook".into());
    };
    assert_eq!(humanoid, &humanoid_record());
    Ok(())
}

#[test]
fn a_cooked_scene_without_a_humanoid_still_decodes() -> TestResult {
    let scene = scene_with(CookedController::Baked {
        uanc: vec![1, 2, 3],
        sprite_assets: Vec::new(),
    });
    let encoded = scene.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert!(matches!(
        decoded.animators[0].controller,
        CookedController::Baked { .. }
    ));
    Ok(())
}
