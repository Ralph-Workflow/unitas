//! The authored-environment project fixture: a whole Unity 2022.3 project that
//! carries a RenderSettings document, a directional light and a point light.
//!
//! The packaged player stages this project, so the import path has to read the
//! environment and the real light parameters out of a project layout, not only
//! out of a loose scene file.

use std::error::Error;
use std::path::PathBuf;

use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::{
    assemble_scene_file_bundle_with_guids, AmbientMode, FogKind, SceneLightKind,
};

type TestResult = Result<(), Box<dyn Error>>;

const FIXTURE_ROOT: &str = "tests/fixtures/render_environment_project";
const FIXTURE_SCENE: &str = "tests/fixtures/render_environment_project/Assets/Scenes/Main.unity";

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT)
}

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_SCENE)
}

#[test]
fn the_authored_environment_project_carries_its_render_settings() -> TestResult {
    let root = fixture_root();
    assert!(
        root.is_dir(),
        "the authored environment project is missing at {}",
        root.display()
    );
    let index = GuidIndex::build(&root)?;
    let assembled = assemble_scene_file_bundle_with_guids(&fixture_scene_path(), &index)?;

    let environment = assembled
        .render
        .environment
        .ok_or("the authored project scene carries no environment")?;
    assert_eq!(environment.ambient_mode, AmbientMode::Trilight);
    assert_eq!(environment.ambient_sky_color, [0.25, 0.35, 0.45]);
    assert_eq!(environment.ambient_equator_color, [0.2, 0.2, 0.2]);
    assert_eq!(environment.ambient_ground_color, [0.1, 0.09, 0.08]);
    assert!(environment.fog_enabled);
    assert_eq!(environment.fog_kind, FogKind::Linear);
    assert_eq!(environment.fog_color, [0.45, 0.5, 0.55]);
    assert_eq!(environment.fog_density, 0.01);
    assert_eq!(environment.fog_start, 5.0);
    assert_eq!(environment.fog_end, 60.0);
    assert!(
        environment.skybox_material_guid.is_none(),
        "the project names no skybox material, so the procedural sky renders"
    );

    let lights = &assembled.render.lights;
    assert!(
        lights
            .iter()
            .any(|light| light.kind == SceneLightKind::Directional),
        "the project carries a directional light"
    );
    let point = lights
        .iter()
        .find(|light| light.kind == SceneLightKind::Point)
        .ok_or("the project carries no point light")?;
    assert_eq!(point.range, 20.0);
    assert_eq!(point.intensity, 4.0);
    assert!(
        lights
            .iter()
            .all(|light| light.unsupported_diagnostic.is_none()),
        "the project carries no unsupported light kind"
    );
    Ok(())
}
