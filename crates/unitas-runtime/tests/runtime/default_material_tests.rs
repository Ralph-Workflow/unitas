use std::error::Error;
use std::fs;
use std::path::PathBuf;

use unitas_asset::cooked_scene::{CookedScene, cook_scene_file};
use unitas_core::EntityId;
use unitas_physics::{BounceCombine, FrictionCombine};
use unitas_runtime::Runtime;

const DEFAULT_MATERIAL_GUID: &str = "1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a";
const OWN_MATERIAL_GUID: &str = "2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b";
const MISSING_MATERIAL_GUID: &str = "3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c";

const SCENE: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_Name: Ground
--- !u!4 &1001
Transform:
  m_GameObject: {fileID: 1000}
  m_Father: {fileID: 0}
--- !u!65 &1002
BoxCollider:
  m_GameObject: {fileID: 1000}
  m_Size: {x: 10, y: 1, z: 10}
--- !u!1 &2000
GameObject:
  m_Name: Bouncy
--- !u!4 &2001
Transform:
  m_GameObject: {fileID: 2000}
  m_Father: {fileID: 0}
--- !u!65 &2002
BoxCollider:
  m_GameObject: {fileID: 2000}
  m_Material: {fileID: 13400000, guid: {OWN_MATERIAL_GUID}, type: 2}
";

const DEFAULT_MATERIAL: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!134 &13400000
PhysicMaterial:
  m_Name: Default
  m_DynamicFriction: 0.25
  m_Bounciness: 0.75
  m_FrictionCombine: 0
  m_BounceCombine: 0
";

const OWN_MATERIAL: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!134 &13400000
PhysicMaterial:
  m_Name: Bouncy
  m_DynamicFriction: 0.9
  m_Bounciness: 0.1
  m_FrictionCombine: 1
  m_BounceCombine: 2
";

const TWO_D_SCENE: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Wall
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_Father: {fileID: 0}
--- !u!61 &102
BoxCollider2D:
  m_GameObject: {fileID: 100}
  m_Size: {x: 4, y: 1}
";

const DEFAULT_2D_MATERIAL: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!134 &13400000
PhysicsMaterial2D:
  m_Name: Default2D
  m_Friction: 0.3
  m_Bounciness: 0.6
";

const PHYSICS_2D_SETTINGS_2D_DEFAULT: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!251 &1
Physics2DSettings:
  m_DefaultMaterial: {fileID: 2100000, guid: {DEFAULT_MATERIAL_GUID}, type: 2}
";

const PHYSICS_2D_SETTINGS_NO_DEFAULT: &str = r"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!251 &1
Physics2DSettings:
  m_DefaultMaterial: {fileID: 0}
";

fn dynamics_manager(default_material: &str) -> String {
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!55 &1\nPhysicsManager:\n  m_Gravity: {{x: 0, y: -9.81, z: 0}}\n  m_DefaultMaterial: {default_material}\n"
    )
}

fn meta_text(guid: &str) -> String {
    format!(
        "fileFormatVersion: 2\nguid: {guid}\nNativeFormatImporter:\n  externalObjects: {{}}\n  mainObjectFileID: 13400000\n  userData:\n  assetBundleName:\n  assetBundleVariant:\n"
    )
}

struct TempProject {
    root: PathBuf,
}

impl TempProject {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!(
            "unitas_default_material_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Assets/Scenes"))?;
        fs::create_dir_all(root.join("Assets/Materials"))?;
        fs::create_dir_all(root.join("ProjectSettings"))?;
        Ok(Self { root })
    }

    fn write_default_assets(&self) -> Result<(), Box<dyn Error>> {
        fs::write(
            self.root.join("Assets/Materials/Default.physicMaterial"),
            DEFAULT_MATERIAL,
        )?;
        fs::write(
            self.root
                .join("Assets/Materials/Default.physicMaterial.meta"),
            meta_text(DEFAULT_MATERIAL_GUID),
        )?;
        fs::write(
            self.root.join("Assets/Materials/Bouncy.physicMaterial"),
            OWN_MATERIAL,
        )?;
        fs::write(
            self.root
                .join("Assets/Materials/Bouncy.physicMaterial.meta"),
            meta_text(OWN_MATERIAL_GUID),
        )?;
        Ok(())
    }

    fn scene_path(&self) -> PathBuf {
        self.root.join("Assets/Scenes/Main.unity")
    }

    fn clean(self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn entity_named(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("runtime exposes no scene graph after load_scene")?;
    graph
        .iter_breadth_first()
        .find(|id| graph.entity(*id).is_some_and(|entity| entity.name == name))
        .ok_or_else(|| format!("scene has no entity named {name}").into())
}

#[test]
fn a_material_less_collider_body_carries_the_project_default_material() -> Result<(), Box<dyn Error>>
{
    let project = TempProject::new("runtime_source")?;
    project.write_default_assets()?;
    fs::write(
        project.scene_path(),
        SCENE.replace("{OWN_MATERIAL_GUID}", OWN_MATERIAL_GUID),
    )?;
    fs::write(
        project.root.join("ProjectSettings/DynamicsManager.asset"),
        dynamics_manager(&format!(
            "{{fileID: 2100000, guid: {DEFAULT_MATERIAL_GUID}, type: 2}}"
        )),
    )?;
    let mut runtime = Runtime::new()?;
    let load = runtime.load_cooked_scene_file(&project.scene_path());
    let path = project.root.clone();
    project.clean();
    load?;

    let ground = entity_named(&runtime, "Ground")?;
    let material = runtime
        .physics_mut()
        .world_3d()
        .body_material(ground)
        .ok_or("the material-less body carries no physics material")?;
    assert!((material.friction - 0.25).abs() < 1e-9, "{material:?}");
    assert!((material.restitution - 0.75).abs() < 1e-9, "{material:?}");
    assert_eq!(material.friction_combine, FrictionCombine::Average);
    assert_eq!(material.restitution_combine, BounceCombine::Average);

    let bouncy = entity_named(&runtime, "Bouncy")?;
    let own = runtime
        .physics_mut()
        .world_3d()
        .body_material(bouncy)
        .ok_or("the explicit-material body carries no physics material")?;
    assert!((own.friction - 0.9).abs() < 1e-9, "{own:?}");
    assert!((own.restitution - 0.1).abs() < 1e-9, "{own:?}");
    let _ = path;
    Ok(())
}

#[test]
fn a_cooked_payload_applies_the_baked_2d_default_material() -> Result<(), Box<dyn Error>> {
    let project = TempProject::new("runtime_cooked2d")?;
    fs::write(
        project
            .root
            .join("Assets/Materials/Default.physicMaterial.meta"),
        meta_text(DEFAULT_MATERIAL_GUID),
    )?;
    // A 2D default reference resolving to the same guid; the cooked payload
    // carries the resolved values, so the player needs no source files.
    fs::write(
        project.root.join("Assets/Materials/Default.physicMaterial"),
        DEFAULT_2D_MATERIAL,
    )?;
    fs::write(
        project.root.join("ProjectSettings/Physics2DSettings.asset"),
        PHYSICS_2D_SETTINGS_2D_DEFAULT.replace("{DEFAULT_MATERIAL_GUID}", DEFAULT_MATERIAL_GUID),
    )?;
    fs::write(project.root.join("Assets/Scenes/TwoD.unity"), TWO_D_SCENE)?;
    let scene_path = project.root.join("Assets/Scenes/TwoD.unity");
    let cooked: CookedScene = cook_scene_file(&scene_path, None)?;
    let bytes = cooked.encode()?;
    project.clean();

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;
    let material = runtime.physics_mut().world_2d().default_material();
    assert!((material.friction - 0.3).abs() < 1e-6, "{material:?}");
    assert!((material.bounciness - 0.6).abs() < 1e-6, "{material:?}");
    Ok(())
}

#[test]
fn a_cooked_payload_without_a_default_material_leaves_the_world_default()
-> Result<(), Box<dyn Error>> {
    let project = TempProject::new("runtime_cooked2d_null")?;
    fs::write(
        project.root.join("ProjectSettings/Physics2DSettings.asset"),
        PHYSICS_2D_SETTINGS_NO_DEFAULT,
    )?;
    fs::write(project.root.join("Assets/Scenes/TwoD.unity"), TWO_D_SCENE)?;
    let scene_path = project.root.join("Assets/Scenes/TwoD.unity");
    let cooked = cook_scene_file(&scene_path, None)?;
    let bytes = cooked.encode()?;
    project.clean();

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;
    let material = runtime.physics_mut().world_2d().default_material();
    // Unity's built-in 2D default: no substitution happened.
    assert!((material.friction - 0.4).abs() < 1e-6, "{material:?}");
    assert!((material.bounciness - 0.0).abs() < 1e-6, "{material:?}");
    Ok(())
}

#[test]
fn a_bad_default_material_guid_is_reported_and_never_substituted() -> Result<(), Box<dyn Error>> {
    let project = TempProject::new("runtime_badguid")?;
    project.write_default_assets()?;
    fs::write(
        project.scene_path(),
        SCENE.replace("{OWN_MATERIAL_GUID}", OWN_MATERIAL_GUID),
    )?;
    fs::write(
        project.root.join("ProjectSettings/DynamicsManager.asset"),
        dynamics_manager(&format!(
            "{{fileID: 2100000, guid: {MISSING_MATERIAL_GUID}, type: 2}}"
        )),
    )?;
    let mut runtime = Runtime::new()?;
    let load = runtime.load_cooked_scene_file(&project.scene_path());
    project.clean();
    load?;

    let diagnostics: Vec<&str> = runtime
        .diagnostics()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    let named = diagnostics
        .iter()
        .find(|text| {
            text.contains(MISSING_MATERIAL_GUID)
                && text.contains("m_DefaultMaterial")
                && text.contains("DynamicsManager.asset")
        })
        .ok_or("no diagnostic names the unresolvable default material")?;
    assert!(named.contains("guid"), "{named}");

    let ground = entity_named(&runtime, "Ground")?;
    let material = runtime
        .physics_mut()
        .world_3d()
        .body_material(ground)
        .ok_or("the material-less body carries no physics material")?;
    // The world's built-in default, never another material substituted for
    // the unresolvable reference.
    assert!((material.friction - 0.6).abs() < 1e-9, "{material:?}");
    assert!((material.restitution - 0.0).abs() < 1e-9, "{material:?}");
    Ok(())
}
