use std::error::Error;
use std::fs;
use std::path::PathBuf;

use unitas_asset::anim_import::import_animator_controller;
use unitas_asset::meta::GuidIndex;

fn unique_temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "unitas_controller_ik_pass_{label}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn controller_yaml(base_ik_pass: u8, upper_ik_pass: u8) -> String {
    format!(
        "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_Name: IkPass
  m_AnimatorParameters: []
  m_AnimatorLayers:
  - m_Name: Base Layer
    m_DefaultWeight: 1
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_IKPass: {base_ik_pass}
    m_Mask: {{fileID: 0}}
    m_StateMachine: {{fileID: 110700000}}
  - m_Name: Upper Body
    m_DefaultWeight: 0.5
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_IKPass: {upper_ik_pass}
    m_Mask: {{fileID: 0}}
    m_StateMachine: {{fileID: 110700001}}
--- !u!1107 &110700000
AnimatorStateMachine:
  m_Name: Base Layer
  m_ChildStates:
  - {{fileID: 110200000}}
  m_ChildStateMachines: []
  m_DefaultState: {{fileID: 110200000}}
--- !u!1102 &110200000
AnimatorState:
  m_Name: BaseState
  m_Speed: 1
  m_Motion: {{fileID: 0}}
--- !u!1107 &110700001
AnimatorStateMachine:
  m_Name: Upper Body
  m_ChildStates:
  - {{fileID: 110200001}}
  m_ChildStateMachines: []
  m_DefaultState: {{fileID: 110200001}}
--- !u!1102 &110200001
AnimatorState:
  m_Name: UpperState
  m_Speed: 1
  m_Motion: {{fileID: 0}}
"
    )
}

fn import_controller(
    label: &str,
    base_ik_pass: u8,
    upper_ik_pass: u8,
) -> Result<unitas_animation::AnimatorController, Box<dyn Error>> {
    let dir = unique_temp_dir(label)?;
    let controller_path = dir.join("IkPass.controller");
    fs::write(
        &controller_path,
        controller_yaml(base_ik_pass, upper_ik_pass),
    )?;
    let guids = GuidIndex::default();
    let controller = import_animator_controller(&controller_path, &guids)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(controller)
}

#[test]
fn imports_controller_with_ik_pass_on_the_base_layer() -> Result<(), Box<dyn Error>> {
    let controller = import_controller("base", 1, 0)?;

    assert_eq!(controller.name, "IkPass");
    assert!(controller.ik_pass);
    assert_eq!(controller.layers.len(), 1);
    assert_eq!(controller.layers[0].name, "Upper Body");
    assert!(!controller.layers[0].ik_pass);
    Ok(())
}

#[test]
fn imports_controller_with_ik_pass_on_the_second_layer_only() -> Result<(), Box<dyn Error>> {
    let controller = import_controller("second", 0, 1)?;

    assert!(!controller.ik_pass);
    assert_eq!(controller.layers.len(), 1);
    assert!(controller.layers[0].ik_pass);
    Ok(())
}

#[test]
fn imports_controller_without_any_ik_pass_flags() -> Result<(), Box<dyn Error>> {
    let controller = import_controller("none", 0, 0)?;

    assert!(!controller.ik_pass);
    assert_eq!(controller.layers.len(), 1);
    assert!(!controller.layers[0].ik_pass);
    Ok(())
}
