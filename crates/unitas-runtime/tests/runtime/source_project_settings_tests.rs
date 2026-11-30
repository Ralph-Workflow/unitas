//! The source-scene load path applies the owning Unity project's settings,
//! exactly as the pre-312dae3 source-assembly path did.

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use unitas_runtime::Runtime;

const SCENE: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_Name: Scripted
--- !u!4 &1001
Transform:
  m_GameObject: {fileID: 1000}
  m_Father: {fileID: 0}
--- !u!114 &1002
MonoBehaviour:
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 11112222333344445555666677778888, type: 3}
";

const TIME_MANAGER: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!5 &1\nTimeManager:\n  m_FixedTimestep: 0.05\n";

const DYNAMICS_MANAGER: &str =
    "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!55 &1\nPhysicsManager:\n  m_Gravity: {x: 0, y: -20, z: 0}\n";

const INPUT_MANAGER: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!13 &1\nInputManager:\n  m_Axes:\n  - m_Name: Throttle\n    negativeButton: down\n    positiveButton: up\n    gravity: 1000\n    dead: 0.001\n    sensitivity: 1000\n    snap: 0\n    invert: 0\n    type: 0\n    axis: 0\n";

const PLAYER_SETTINGS: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!129 &1\nPlayerSettings:\n  companyName: Acme Studios\n  productName: Super Game\n  bundleVersion: 2.4.1\n";

struct TempProject {
    root: PathBuf,
}

impl TempProject {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!(
            "unitas_source_settings_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Assets/Scenes"))?;
        Ok(Self { root })
    }

    fn scene_path(&self) -> PathBuf {
        self.root.join("Assets/Scenes/Main.unity")
    }

    fn write(&self, relative: &str, contents: &str) -> Result<(), Box<dyn Error>> {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, contents)?;
        Ok(())
    }

    fn clean(self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_source_scene_outside_a_project_keeps_the_runtime_fixed_timestep_and_axes()
-> Result<(), Box<dyn Error>> {
    let project = TempProject::new("no_project")?;
    fs::write(project.scene_path(), SCENE)?;
    let mut runtime = Runtime::new()?;
    let load = runtime.load_scene(&project.scene_path());
    project.clean();
    load?;

    // A scene with no owning project keeps the runtime's own defaults.
    assert_eq!(runtime.fixed_timestep(), 0.02);
    assert!(runtime.input().axis("Mouse X").is_some());
    assert!(runtime.input().axis("Fire1").is_some());
    Ok(())
}

#[test]
fn a_source_scene_applies_the_owning_project_settings() -> Result<(), Box<dyn Error>> {
    let project = TempProject::new("with_project")?;
    fs::write(project.scene_path(), SCENE)?;
    project.write("ProjectSettings/TimeManager.asset", TIME_MANAGER)?;
    project.write("ProjectSettings/DynamicsManager.asset", DYNAMICS_MANAGER)?;
    project.write("ProjectSettings/InputManager.asset", INPUT_MANAGER)?;
    project.write("ProjectSettings/ProjectSettings.asset", PLAYER_SETTINGS)?;

    let mut runtime = Runtime::new()?;
    let load = runtime.load_scene(&project.scene_path());
    project.clean();
    load?;

    assert_eq!(runtime.fixed_timestep(), 0.05);
    assert_eq!(
        runtime.physics_mut().world_3d().gravity(),
        [0.0, -20.0, 0.0]
    );
    assert_eq!(runtime.company_name(), Some("Acme Studios"));
    assert_eq!(runtime.product_name(), Some("Super Game"));
    // The project's axes replace the runtime defaults.
    assert!(runtime.input().axis("Throttle").is_some());
    assert!(runtime.input().axis("Mouse X").is_none());
    // The scene's script resolves through the project's asset index.
    let scripts = runtime.scripts();
    assert_eq!(scripts.len(), 1);
    assert_eq!(scripts[0].guid, "11112222333344445555666677778888");
    Ok(())
}
