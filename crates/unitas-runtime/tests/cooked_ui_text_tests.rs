use std::error::Error;

use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{
    CookedCanvas, CookedNode, CookedRectTransform, CookedScene, CookedTextBestFit, CookedUiElement,
    scene_digest,
};
use unitas_runtime::Runtime;

const CANVAS_ID: u64 = 100;
const BEST_FIT_TEXT_ID: u64 = 320;
const PLAIN_TEXT_ID: u64 = 330;

/// A cooked scene with one canvas and two texts: the first best fits into the
/// size range the author gave it and honours the rich-text tags, the second
/// names neither.
fn cooked_ui_scene() -> CookedScene {
    CookedScene {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        scene_name: String::from("CookedUiText"),
        digest: 0,
        nodes: vec![
            node(CANVAS_ID, "Canvas", None),
            node(BEST_FIT_TEXT_ID, "BestFitText", Some(CANVAS_ID)),
            node(PLAIN_TEXT_ID, "PlainText", Some(CANVAS_ID)),
        ],
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        reverb_zones: Vec::new(),
        volume_profiles: Vec::new(),
        volumes: Vec::new(),
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        lights_2d: Vec::new(),
        environment: None,
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: Vec::new(),
        nav_agents: Vec::new(),
        nav_obstacles: Vec::new(),
        nav_links: Vec::new(),
        nav_surfaces: Vec::new(),
        terrains: Vec::new(),
        canvases: vec![CookedCanvas {
            entity: CANVAS_ID,
            render_mode: 0,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![
            rect(CANVAS_ID, None, [0.0, 0.0], [800.0, 600.0]),
            rect(BEST_FIT_TEXT_ID, Some(CANVAS_ID), [100.0, 30.0], [0.0, 0.0]),
            rect(PLAIN_TEXT_ID, Some(CANVAS_ID), [100.0, 30.0], [0.0, 0.0]),
        ],
        ui_elements: vec![
            CookedUiElement::Text {
                entity: BEST_FIT_TEXT_ID,
                text: String::new(),
                color: [1.0, 1.0, 1.0, 1.0],
                font_size: 24.0,
                enabled: true,
                best_fit: Some(CookedTextBestFit {
                    enabled: true,
                    min_size: 10.0,
                    max_size: 40.0,
                }),
                rich_text: true,
            },
            CookedUiElement::Text {
                entity: PLAIN_TEXT_ID,
                text: String::from("plain"),
                color: [1.0, 1.0, 1.0, 1.0],
                font_size: 24.0,
                enabled: true,
                best_fit: None,
                rich_text: false,
            },
        ],
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        tilemaps: Vec::new(),
        cloths: Vec::new(),
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

fn node(id: u64, name: &str, parent: Option<u64>) -> CookedNode {
    CookedNode {
        id,
        name: name.to_string(),
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent,
    }
}

fn rect(
    entity: u64,
    parent: Option<u64>,
    size: [f32; 2],
    anchored_position: [f32; 2],
) -> CookedRectTransform {
    CookedRectTransform {
        entity,
        parent,
        anchor_min: [0.5, 0.5],
        anchor_max: [0.5, 0.5],
        anchored_position,
        size_delta: size,
        pivot: [0.5, 0.5],
    }
}

#[test]
fn a_cooked_text_applies_its_best_fit_and_rich_text_to_the_canvas() -> Result<(), Box<dyn Error>> {
    let mut scene = cooked_ui_scene();
    scene.digest = scene_digest(&scene);
    let bytes = scene.encode()?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    let items = runtime.ui_draw_items();
    let best_fit = items
        .iter()
        .find(|item| item.text.as_ref().is_some_and(|text| text.text.is_empty()))
        .ok_or("the best-fit text draws no item")?;
    assert!(
        best_fit.rich_text,
        "the cooked rich-text flag reached the canvas"
    );
    assert_eq!(
        best_fit.text.as_ref().map(|text| text.size_px),
        Some(10.0),
        "the best-fit range reached the canvas, so the text takes its minimum size"
    );

    let plain = items
        .iter()
        .find(|item| item.text.as_ref().is_some_and(|text| text.text == "plain"))
        .ok_or("the plain text draws no item")?;
    assert!(
        !plain.rich_text,
        "the cooked rich-text flag reached the canvas"
    );
    assert_eq!(
        plain.text.as_ref().map(|text| text.size_px),
        Some(24.0),
        "a text without a best fit keeps the size the author gave it"
    );
    Ok(())
}
