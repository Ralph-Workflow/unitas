use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_asset::project::Project;
use unitas_asset::scene::{
    assemble_scene_file_bundle, AssembledScene, BounceCombine, BoxColliderComponent,
    ColliderComponent, FrictionCombine, MaterialValues,
};
use unitas_asset::trust::TrustStore;

const DEFAULT_MATERIAL_GUID: &str = "1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a";
const OWN_MATERIAL_GUID: &str = "2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b";
const MISSING_MATERIAL_GUID: &str = "3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c";

const DEFAULT_MATERIAL_VALUES: MaterialValues = MaterialValues {
    friction: 0.25,
    restitution: 0.75,
    friction_combine: FrictionCombine::Average,
    bounce_combine: BounceCombine::Average,
};

const OWN_MATERIAL_VALUES: MaterialValues = MaterialValues {
    friction: 0.9,
    restitution: 0.1,
    friction_combine: FrictionCombine::Minimum,
    bounce_combine: BounceCombine::Maximum,
};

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

fn temp_root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "unitas_default_material_{name}_{}",
        std::process::id()
    ))
}

fn meta_text(guid: &str) -> String {
    format!(
        "fileFormatVersion: 2\nguid: {guid}\nNativeFormatImporter:\n  externalObjects: {{}}\n  mainObjectFileID: 13400000\n  userData:\n  assetBundleName:\n  assetBundleVariant:\n"
    )
}

fn dynamics_manager(default_material: Option<&str>) -> String {
    let reference = match default_material {
        Some(guid) => format!("{{fileID: 2100000, guid: {guid}, type: 2}}"),
        None => String::from("{fileID: 0}"),
    };
    format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!55 &1\nPhysicsManager:\n  m_Gravity: {{x: 0, y: -9.81, z: 0}}\n  m_DefaultMaterial: {reference}\n"
    )
}

fn write_project(name: &str, default_material: Option<&str>) -> Result<PathBuf, Box<dyn Error>> {
    let root = temp_root(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("Assets/Scenes"))?;
    fs::create_dir_all(root.join("Assets/Materials"))?;
    fs::create_dir_all(root.join("ProjectSettings"))?;
    fs::write(
        root.join("Assets/Scenes/Main.unity"),
        SCENE.replace("{OWN_MATERIAL_GUID}", OWN_MATERIAL_GUID),
    )?;
    fs::write(
        root.join("Assets/Materials/Default.physicMaterial"),
        DEFAULT_MATERIAL,
    )?;
    fs::write(
        root.join("Assets/Materials/Default.physicMaterial.meta"),
        meta_text(DEFAULT_MATERIAL_GUID),
    )?;
    fs::write(
        root.join("Assets/Materials/Bouncy.physicMaterial"),
        OWN_MATERIAL,
    )?;
    fs::write(
        root.join("Assets/Materials/Bouncy.physicMaterial.meta"),
        meta_text(OWN_MATERIAL_GUID),
    )?;
    fs::write(
        root.join("ProjectSettings/DynamicsManager.asset"),
        dynamics_manager(default_material),
    )?;
    Ok(root)
}

fn open_project(root: &Path) -> Result<(Project, AssembledScene), Box<dyn Error>> {
    let store = TrustStore::new(root.join("trust.json"));
    let (project, _report) = Project::open(root, &store)?;
    // Assemble from the parsed stream so these tests exercise the Project
    // API itself; file-based assembly now applies the project default on
    // its own (covered by the assembly tests below).
    let stream = unitas_asset::unity_yaml::parse_file(&root.join("Assets/Scenes/Main.unity"))
        .map_err(|error| Box::new(error) as Box<dyn Error>)?;
    let index = unitas_asset::meta::GuidIndex::build(&root.join("Assets"))
        .map_err(|error| Box::new(error) as Box<dyn Error>)?;
    let scene = unitas_asset::assemble_scene_bundle_with_guids(&stream, &index)?;
    Ok((project, scene))
}

fn box_collider_of<'a>(
    scene: &'a AssembledScene,
    name: &str,
) -> Result<&'a BoxColliderComponent, Box<dyn Error>> {
    let entity = scene
        .graph
        .breadth_first_order()
        .into_iter()
        .find(|id| {
            scene
                .graph
                .entity(*id)
                .is_some_and(|entity| entity.name == name)
        })
        .ok_or_else(|| format!("no entity named {name}"))?;
    let binding = scene
        .physics
        .iter()
        .find(|binding| binding.entity == entity)
        .ok_or_else(|| format!("no physics binding for {name}"))?;
    for collider in &binding.colliders {
        if let ColliderComponent::Box(component) = collider {
            return Ok(component);
        }
    }
    Err(format!("no BoxCollider on {name}").into())
}

#[test]
fn collider_without_material_uses_the_project_default_physics_material(
) -> Result<(), Box<dyn Error>> {
    let root = write_project("default", Some(DEFAULT_MATERIAL_GUID))?;
    let (project, mut scene) = open_project(&root)?;

    let diagnostics = project.apply_default_physics_material(&mut scene);

    assert!(diagnostics.is_empty());
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, Some(DEFAULT_MATERIAL_VALUES));
    assert_eq!(ground.material_diagnostic, None);
    let bouncy = box_collider_of(&scene, "Bouncy")?;
    assert_eq!(bouncy.material, Some(OWN_MATERIAL_VALUES));
    Ok(())
}

#[test]
fn unresolved_default_physics_material_is_reported_by_name_and_never_substituted(
) -> Result<(), Box<dyn Error>> {
    let root = write_project("missing", Some(MISSING_MATERIAL_GUID))?;
    let (project, mut scene) = open_project(&root)?;

    let diagnostics = project.apply_default_physics_material(&mut scene);

    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0].1;
    assert!(diagnostic.contains(MISSING_MATERIAL_GUID), "{diagnostic}");
    assert!(diagnostic.contains("m_DefaultMaterial"), "{diagnostic}");
    assert!(diagnostic.contains("DynamicsManager.asset"), "{diagnostic}");
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, None);
    assert_eq!(
        ground.material_diagnostic.as_deref(),
        Some(diagnostic.as_str())
    );
    let bouncy = box_collider_of(&scene, "Bouncy")?;
    assert_eq!(bouncy.material, Some(OWN_MATERIAL_VALUES));
    Ok(())
}

#[test]
fn project_without_a_default_material_keeps_the_previous_behaviour() -> Result<(), Box<dyn Error>> {
    let root = write_project("none", None)?;
    let (project, mut scene) = open_project(&root)?;

    let diagnostics = project.apply_default_physics_material(&mut scene);

    assert!(diagnostics.is_empty());
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, None);
    assert_eq!(ground.material_diagnostic, None);
    let bouncy = box_collider_of(&scene, "Bouncy")?;
    assert_eq!(bouncy.material, Some(OWN_MATERIAL_VALUES));
    Ok(())
}

#[test]
fn scene_file_assembly_applies_the_owning_project_default_material() -> Result<(), Box<dyn Error>> {
    let root = write_project("assembly", Some(DEFAULT_MATERIAL_GUID))?;
    let scene_path = root.join("Assets/Scenes/Main.unity");
    let scene = assemble_scene_file_bundle(&scene_path)?;
    assert!(
        scene.diagnostics.is_empty(),
        "a resolvable default produces no diagnostics: {:?}",
        scene.diagnostics
    );
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, Some(DEFAULT_MATERIAL_VALUES));
    assert_eq!(ground.material_diagnostic, None);
    let bouncy = box_collider_of(&scene, "Bouncy")?;
    assert_eq!(bouncy.material, Some(OWN_MATERIAL_VALUES));
    Ok(())
}

#[test]
fn scene_file_assembly_reports_an_unresolvable_default_material() -> Result<(), Box<dyn Error>> {
    let root = write_project("assembly_missing", Some(MISSING_MATERIAL_GUID))?;
    let scene_path = root.join("Assets/Scenes/Main.unity");
    let scene = assemble_scene_file_bundle(&scene_path)?;
    assert_eq!(scene.diagnostics.len(), 1);
    let diagnostic = &scene.diagnostics[0].1;
    assert!(diagnostic.contains(MISSING_MATERIAL_GUID), "{diagnostic}");
    assert!(diagnostic.contains("m_DefaultMaterial"), "{diagnostic}");
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, None);
    assert_eq!(
        ground.material_diagnostic.as_deref(),
        Some(diagnostic.as_str())
    );
    let bouncy = box_collider_of(&scene, "Bouncy")?;
    assert_eq!(bouncy.material, Some(OWN_MATERIAL_VALUES));
    Ok(())
}

#[test]
fn assembly_without_a_default_material_keeps_material_less_colliders_unset(
) -> Result<(), Box<dyn Error>> {
    let root = write_project("assembly_none", None)?;
    let scene_path = root.join("Assets/Scenes/Main.unity");
    let scene = assemble_scene_file_bundle(&scene_path)?;
    assert!(scene.diagnostics.is_empty());
    let ground = box_collider_of(&scene, "Ground")?;
    assert_eq!(ground.material, None);
    assert_eq!(ground.material_diagnostic, None);
    Ok(())
}
