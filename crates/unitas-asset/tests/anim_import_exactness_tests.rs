use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_animation::{AnimatedValue, Animator, BlendTree2DMode, PropertyCurve, StateMotion};
use unitas_asset::anim_import::{
    anim_import_outcome, euler_zxy_to_quaternion, import_animation_clip,
    import_animator_controller, AnimImportError,
};
use unitas_asset::dependencies::AssetImportState;
use unitas_asset::meta::GuidIndex;

const EULER_CLIP_GUID: &str = "aa000000000000000000000000000001";
const BLEND_CLIP_A_GUID: &str = "bb000000000000000000000000000002";
const BLEND_CLIP_B_GUID: &str = "cc000000000000000000000000000003";
const CONFLICT_CLIP_GUID: &str = "dd000000000000000000000000000004";
const HALF_SQRT_2: f64 = std::f64::consts::FRAC_1_SQRT_2;

fn euler_clip_yaml() -> String {
    let mut yaml = String::from(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!74 &7400000\nAnimationClip:\n  m_Name: EulerPose\n  serializedVersion: 7\n  m_Legacy: 0\n  m_Compressed: 0\n  m_UseHighQualityCurve: 1\n  m_RotationCurves: []\n  m_CompressedRotationCurves: []\n  m_EulerCurves:\n  - curve:\n      serializedVersion: 2\n      m_Curve:\n      - serializedVersion: 3\n        time: 0\n        value: {x: 0, y: 0, z: 0}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: 0, y: 0, z: 0}\n        weightedMode: 0\n        inWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n        outWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n      - serializedVersion: 3\n        time: 0.5\n        value: {x: 0, y: 90, z: 0}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: 0, y: 0, z: 0}\n        weightedMode: 0\n        inWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n        outWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n      m_PreInfinity: 2\n      m_PostInfinity: 2\n      m_RotationOrder: 4\n    path: Rig/Arm\n",
    );
    yaml.push_str(CLIP_TAIL);
    yaml
}

fn conflict_clip_yaml() -> String {
    let mut yaml = String::from(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!74 &7400000\nAnimationClip:\n  m_Name: ConflictPose\n  serializedVersion: 7\n  m_Legacy: 0\n  m_Compressed: 0\n  m_UseHighQualityCurve: 1\n  m_RotationCurves:\n  - curve:\n      serializedVersion: 2\n      m_Curve:\n      - serializedVersion: 3\n        time: 0\n        value: {x: 0, y: 0, z: 0, w: 1}\n        inSlope: {x: 0, y: 0, z: 0, w: 0}\n        outSlope: {x: 0, y: 0, z: 0, w: 0}\n        weightedMode: 0\n        inWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334, w: 0.33333334}\n        outWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334, w: 0.33333334}\n      m_PreInfinity: 2\n      m_PostInfinity: 2\n      m_RotationOrder: 4\n    path: Rig/Arm\n  m_CompressedRotationCurves: []\n  m_EulerCurves:\n  - curve:\n      serializedVersion: 2\n      m_Curve:\n      - serializedVersion: 3\n        time: 0\n        value: {x: 0, y: 90, z: 0}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: 0, y: 0, z: 0}\n        weightedMode: 0\n        inWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n        outWeight: {x: 0.33333334, y: 0.33333334, z: 0.33333334}\n      m_PreInfinity: 2\n      m_PostInfinity: 2\n      m_RotationOrder: 4\n    path: Rig/Arm\n",
    );
    yaml.push_str(CLIP_TAIL);
    yaml
}

fn float_clip_yaml(name: &str, value: f32) -> String {
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!74 &7400000\nAnimationClip:\n  m_Name: {name}\n  serializedVersion: 7\n  m_Legacy: 0\n  m_Compressed: 0\n  m_UseHighQualityCurve: 1\n  m_RotationCurves: []\n  m_CompressedRotationCurves: []\n  m_EulerCurves: []\n  m_PositionCurves: []\n  m_ScaleCurves: []\n  m_FloatCurves:\n  - curve:\n      serializedVersion: 2\n      m_Curve:\n      - time: 0\n        value: {value}\n        inSlope: 0\n        outSlope: 0\n      - time: 1\n        value: {value}\n        inSlope: 0\n        outSlope: 0\n      m_PreInfinity: 2\n      m_PostInfinity: 2\n      m_RotationOrder: 4\n    attribute: localPosition.x\n    path: Root\n    classID: 4\n    script: {{fileID: 0}}\n  m_PPtrCurves: []\n  m_SampleRate: 60\n  m_WrapMode: 0\n  m_AnimationClipSettings:\n    serializedVersion: 2\n    m_StartTime: 0\n    m_StopTime: 1\n    m_LoopTime: 1\n  m_Events: []\n"
    )
}

const CLIP_TAIL: &str = "  m_PositionCurves: []\n  m_ScaleCurves: []\n  m_FloatCurves: []\n  m_PPtrCurves: []\n  m_SampleRate: 60\n  m_WrapMode: 0\n  m_AnimationClipSettings:\n    serializedVersion: 2\n    m_StartTime: 0\n    m_StopTime: 1\n    m_LoopTime: 1\n  m_Events: []\n";

fn blend_tree_controller_yaml(blend_type: i32) -> String {
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!91 &9100000\nAnimatorController:\n  m_Name: Move2D\n  m_AnimatorParameters:\n  - m_Name: MoveX\n    m_Type: 1\n    m_DefaultFloat: 0\n  - m_Name: MoveY\n    m_Type: 1\n    m_DefaultFloat: 0\n  m_AnimatorLayers:\n  - m_Name: Base Layer\n    m_StateMachine: {{fileID: 110700000}}\n--- !u!1107 &110700000\nAnimatorStateMachine:\n  m_Name: Base Layer\n  m_ChildStates:\n  - m_State: {{fileID: 110200000}}\n  m_DefaultState: {{fileID: 110200000}}\n  m_ChildStateMachines: []\n--- !u!1102 &110200000\nAnimatorState:\n  m_Name: Move\n  m_Speed: 1\n  m_Motion: {{fileID: 206000000}}\n--- !u!206 &206000000\nBlendTree:\n  m_Name: Move2D\n  m_BlendType: {blend_type}\n  m_BlendParameter: MoveX\n  m_BlendParameterY: MoveY\n  m_Childs:\n  - m_Motion: {{fileID: 7400000, guid: {BLEND_CLIP_A_GUID}, type: 2}}\n    m_Threshold: 0\n    m_Position: {{x: 0, y: 0}}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n  - m_Motion: {{fileID: 7400000, guid: {BLEND_CLIP_B_GUID}, type: 2}}\n    m_Threshold: 0\n    m_Position: {{x: 1, y: 0}}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n"
    )
}

fn clip_controller_yaml(clip_guid: &str) -> String {
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!91 &9100000\nAnimatorController:\n  m_Name: Pose\n  m_AnimatorParameters: []\n  m_AnimatorLayers:\n  - m_Name: Base Layer\n    m_StateMachine: {{fileID: 110700000}}\n--- !u!1107 &110700000\nAnimatorStateMachine:\n  m_Name: Base Layer\n  m_ChildStates:\n  - m_State: {{fileID: 110200000}}\n  m_DefaultState: {{fileID: 110200000}}\n  m_ChildStateMachines: []\n--- !u!1102 &110200000\nAnimatorState:\n  m_Name: Pose\n  m_Speed: 1\n  m_Motion: {{fileID: 7400000, guid: {clip_guid}, type: 2}}\n"
    )
}

fn unique_temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "unitas_anim_exactness_{label}_{}_{nanos}",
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

fn assert_quaternion_close(actual: [f32; 4], expected: [f64; 4], label: &str) {
    for (index, want) in expected.iter().enumerate() {
        let got = f64::from(actual[index]);
        assert!(
            (got - want).abs() < 1e-5,
            "{label} component {index} was {got}, expected {want}"
        );
    }
}

#[test]
fn euler_angles_convert_with_the_documented_zxy_order() {
    let identity = euler_zxy_to_quaternion([0.0, 0.0, 0.0]);
    assert_quaternion_close(
        [
            identity[0] as f32,
            identity[1] as f32,
            identity[2] as f32,
            identity[3] as f32,
        ],
        [0.0, 0.0, 0.0, 1.0],
        "identity",
    );

    let yaw = euler_zxy_to_quaternion([0.0, 90.0, 0.0]);
    assert_quaternion_close(
        [yaw[0] as f32, yaw[1] as f32, yaw[2] as f32, yaw[3] as f32],
        [0.0, HALF_SQRT_2, 0.0, HALF_SQRT_2],
        "yaw 90",
    );

    let roll = euler_zxy_to_quaternion([90.0, 0.0, 0.0]);
    assert_quaternion_close(
        [
            roll[0] as f32,
            roll[1] as f32,
            roll[2] as f32,
            roll[3] as f32,
        ],
        [HALF_SQRT_2, 0.0, 0.0, HALF_SQRT_2],
        "roll 90",
    );

    let pitch = euler_zxy_to_quaternion([0.0, 0.0, 90.0]);
    assert_quaternion_close(
        [
            pitch[0] as f32,
            pitch[1] as f32,
            pitch[2] as f32,
            pitch[3] as f32,
        ],
        [0.0, 0.0, HALF_SQRT_2, HALF_SQRT_2],
        "pitch 90",
    );

    let combined = euler_zxy_to_quaternion([90.0, 90.0, 0.0]);
    assert_quaternion_close(
        [
            combined[0] as f32,
            combined[1] as f32,
            combined[2] as f32,
            combined[3] as f32,
        ],
        [0.5, 0.5, -0.5, 0.5],
        "roll 90 yaw 90",
    );
}

#[test]
fn euler_authored_clip_binds_the_documented_local_rotation() -> Result<(), Box<dyn Error>> {
    let dir = unique_temp_dir("euler")?;
    write_fixture(&dir, "EulerPose.anim", EULER_CLIP_GUID, &euler_clip_yaml())?;
    let guids = GuidIndex::build(&dir)?;
    let controller_path = dir.join("Pose.controller");
    fs::write(&controller_path, clip_controller_yaml(EULER_CLIP_GUID))?;

    let controller = import_animator_controller(&controller_path, &guids)?;
    let Some(StateMotion::Clip(clip)) = controller.states.first().map(|s| &s.motion) else {
        return Err("the pose state holds a clip".into());
    };
    let rotation = clip
        .bindings
        .iter()
        .find(|binding| {
            binding.target.object_path == "Rig/Arm" && binding.target.property == "localRotation"
        })
        .ok_or("the euler curve produced a localRotation binding")?;
    let PropertyCurve::Quaternion(_) = &rotation.curve else {
        return Err("the euler curve produced a quaternion binding".into());
    };

    let start = rotation.curve.evaluate(0.0);
    let AnimatedValue::Quaternion(start) = start else {
        return Err("the rotation binding is a quaternion".into());
    };
    assert_quaternion_close(start, [0.0, 0.0, 0.0, 1.0], "rotation at t=0");

    let mid = rotation.curve.evaluate(0.5);
    let AnimatedValue::Quaternion(mid) = mid else {
        return Err("the rotation binding is a quaternion".into());
    };
    assert_quaternion_close(
        mid,
        [0.0, HALF_SQRT_2, 0.0, HALF_SQRT_2],
        "rotation at t=0.5",
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn euler_and_quaternion_curves_on_one_path_report_a_diagnostic() -> Result<(), Box<dyn Error>> {
    let dir = unique_temp_dir("conflict")?;
    write_fixture(
        &dir,
        "ConflictPose.anim",
        CONFLICT_CLIP_GUID,
        &conflict_clip_yaml(),
    )?;
    let guids = GuidIndex::build(&dir)?;

    let clip = import_animation_clip(
        &fs::read(dir.join("ConflictPose.anim"))?,
        "ConflictPose.anim",
    )?;
    let outcome = anim_import_outcome("ConflictPose.anim", Ok(&clip));
    assert_eq!(outcome.state, AssetImportState::ReadyWithLimitations);
    assert_eq!(outcome.diagnostics.len(), 1);
    assert!(outcome.diagnostics[0].issue.contains("Rig/Arm"));

    let controller_path = dir.join("Pose.controller");
    fs::write(&controller_path, clip_controller_yaml(CONFLICT_CLIP_GUID))?;
    let controller = import_animator_controller(&controller_path, &guids)?;
    let Some(StateMotion::Clip(clip)) = controller.states.first().map(|s| &s.motion) else {
        return Err("the pose state holds a clip".into());
    };
    let rotations: Vec<_> = clip
        .bindings
        .iter()
        .filter(|binding| binding.target.property == "localRotation")
        .collect();
    assert_eq!(rotations.len(), 1);
    let start = rotations[0].curve.evaluate(0.0);
    let AnimatedValue::Quaternion(start) = start else {
        return Err("the rotation binding is a quaternion".into());
    };
    assert_quaternion_close(start, [0.0, 0.0, 0.0, 1.0], "rotation at t=0");

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn two_dimensional_blend_tree_imports_and_weights_the_midpoint() -> Result<(), Box<dyn Error>> {
    let dir = unique_temp_dir("blend2d")?;
    write_fixture(
        &dir,
        "PoseA.anim",
        BLEND_CLIP_A_GUID,
        &float_clip_yaml("PoseA", 0.0),
    )?;
    write_fixture(
        &dir,
        "PoseB.anim",
        BLEND_CLIP_B_GUID,
        &float_clip_yaml("PoseB", 10.0),
    )?;
    let guids = GuidIndex::build(&dir)?;
    let controller_path = dir.join("Move2D.controller");
    fs::write(&controller_path, blend_tree_controller_yaml(1))?;

    let controller = import_animator_controller(&controller_path, &guids)?;
    let Some(StateMotion::BlendTree2D {
        mode,
        parameter_x,
        parameter_y,
        children,
    }) = controller.states.first().map(|s| &s.motion)
    else {
        return Err("the move state holds a 2D blend tree".into());
    };
    assert_eq!(*mode, BlendTree2DMode::SimpleDirectional);
    assert_eq!(parameter_x, "MoveX");
    assert_eq!(parameter_y, "MoveY");
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].0, [0.0, 0.0]);
    assert_eq!(children[1].0, [1.0, 0.0]);
    assert!(controller.validate().is_empty());

    let mut animator = Animator::new(controller);
    animator
        .set_float("MoveX", 0.5)
        .map_err(|d| format!("{d:?}"))?;
    animator
        .set_float("MoveY", 0.0)
        .map_err(|d| format!("{d:?}"))?;
    let step = animator.step(0.1);
    let value = step
        .bindings
        .iter()
        .find(|binding| binding.target.object_path == "Root")
        .and_then(|binding| match &binding.value {
            AnimatedValue::Float(value) => Some(*value),
            _ => None,
        })
        .ok_or("the blended root binding is present")?;
    assert!(
        (value - 5.0).abs() < 1e-4,
        "the midpoint parameter must weight both children equally, got {value}"
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn freeform_directional_and_cartesian_blend_trees_import() -> Result<(), Box<dyn Error>> {
    let dir = unique_temp_dir("blend2dmodes")?;
    write_fixture(
        &dir,
        "PoseA.anim",
        BLEND_CLIP_A_GUID,
        &float_clip_yaml("PoseA", 0.0),
    )?;
    write_fixture(
        &dir,
        "PoseB.anim",
        BLEND_CLIP_B_GUID,
        &float_clip_yaml("PoseB", 10.0),
    )?;
    let guids = GuidIndex::build(&dir)?;

    for (blend_type, expected) in [
        (2, BlendTree2DMode::FreeformDirectional),
        (3, BlendTree2DMode::FreeformCartesian),
    ] {
        let controller_path = dir.join(format!("Move2D{blend_type}.controller"));
        fs::write(&controller_path, blend_tree_controller_yaml(blend_type))?;
        let controller = import_animator_controller(&controller_path, &guids)?;
        let Some(StateMotion::BlendTree2D { mode, children, .. }) =
            controller.states.first().map(|s| &s.motion)
        else {
            return Err("the move state holds a 2D blend tree".into());
        };
        assert_eq!(*mode, expected);
        assert_eq!(children.len(), 2);
        assert_eq!(children[1].0, [1.0, 0.0]);
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn two_dimensional_blend_tree_reports_missing_positions_and_children() -> Result<(), Box<dyn Error>>
{
    let dir = unique_temp_dir("blend2dinvalid")?;
    write_fixture(
        &dir,
        "PoseA.anim",
        BLEND_CLIP_A_GUID,
        &float_clip_yaml("PoseA", 0.0),
    )?;
    write_fixture(
        &dir,
        "PoseB.anim",
        BLEND_CLIP_B_GUID,
        &float_clip_yaml("PoseB", 10.0),
    )?;
    let guids = GuidIndex::build(&dir)?;

    let without_position =
        blend_tree_controller_yaml(1).replace("    m_Position: {x: 1, y: 0}\n", "");
    let controller_path = dir.join("NoPosition.controller");
    fs::write(&controller_path, without_position)?;
    match import_animator_controller(&controller_path, &guids) {
        Err(AnimImportError::MalformedController { member, reason, .. }) => {
            assert!(member.contains("m_Childs[1].m_Position"), "{member}");
            assert!(reason.contains("m_Position"), "{reason}");
        }
        other => return Err(format!("expected a malformed child position, got {other:?}").into()),
    }

    let without_children = blend_tree_controller_yaml(1).replace(
        "  m_Childs:\n  - m_Motion: {fileID: 7400000, guid: bb000000000000000000000000000002, type: 2}\n    m_Threshold: 0\n    m_Position: {x: 0, y: 0}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n  - m_Motion: {fileID: 7400000, guid: cc000000000000000000000000000003, type: 2}\n    m_Threshold: 0\n    m_Position: {x: 1, y: 0}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n",
        "  m_Childs: []\n",
    );
    let controller_path = dir.join("NoChildren.controller");
    fs::write(&controller_path, without_children)?;
    match import_animator_controller(&controller_path, &guids) {
        Err(AnimImportError::MalformedController { member, reason, .. }) => {
            assert!(member.contains("m_Childs"), "{member}");
            assert!(reason.contains("empty"), "{reason}");
        }
        other => return Err(format!("expected a malformed child list, got {other:?}").into()),
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
