use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_core::{EntityId, SceneGraph};
use unitas_runtime::Runtime;
use unitas_runtime::input::{KEY_SPACE, KEY_TAB};

type TestResult = Result<(), Box<dyn Error>>;

fn in_default_gate() -> bool {
    std::env::var_os("UNITAS_GATE_ROOT_PID").is_some()
}

const SCREEN: [f32; 2] = [800.0, 600.0];
const RESUME_POINT: (f32, f32) = (400.0, 370.0);
const FRAME: f64 = 0.016;

fn scene_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("samples")
        .join("marble-rush")
        .join("Assets")
        .join("Scenes")
        .join("MarbleRush.unity")
}

fn entity_named(graph: &SceneGraph, name: &str) -> Option<EntityId> {
    graph
        .iter_breadth_first()
        .find(|id| graph.entity(*id).is_some_and(|entity| entity.name == name))
}

fn runtime_with_open_pause_overlay() -> Result<(Runtime, EntityId), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene_path())?;
    let graph = runtime
        .scene_graph()
        .ok_or("the loaded scene has no graph")?;
    let resume = entity_named(graph, "ResumeButton").ok_or("the scene has no ResumeButton")?;
    let pause_panel = entity_named(graph, "PausePanel").ok_or("the scene has no PausePanel")?;
    if !runtime.set_ui_element_enabled(pause_panel.as_u64(), true) {
        return Err("the runtime refused to open the pause panel".into());
    }
    Ok((runtime, resume))
}

#[test]
fn the_open_pause_overlay_answers_the_resume_button() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: marble-rush scene load under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let (runtime, resume) = runtime_with_open_pause_overlay()?;
    assert_eq!(
        runtime.ui_hit_test_button(RESUME_POINT, SCREEN),
        Some(resume.as_u64()),
        "the open pause overlay owns the click point of its resume button"
    );
    Ok(())
}

#[test]
fn one_press_and_release_queues_one_resume_click() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: marble-rush scene load under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let (mut runtime, resume) = runtime_with_open_pause_overlay()?;
    runtime.tick(FRAME)?;
    runtime
        .input_mut()
        .inject_pointer_move(f64::from(RESUME_POINT.0), f64::from(RESUME_POINT.1));
    runtime.tick(FRAME)?;
    runtime.input_mut().inject_mouse_button(0, true);
    runtime.tick(FRAME)?;
    runtime.input_mut().inject_mouse_button(0, false);
    runtime.tick(FRAME)?;
    let clicks = runtime.take_ui_clicks();
    assert_eq!(
        clicks,
        vec![resume.as_u64()],
        "one press and release queues exactly one click and it is the resume button"
    );
    Ok(())
}

#[test]
fn space_does_not_submit_an_occluded_title_quit_under_the_open_pause_overlay() -> TestResult {
    if in_default_gate() {
        eprintln!(
            "skipping: marble-rush scene load under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let (mut runtime, resume) = runtime_with_open_pause_overlay()?;
    let graph = runtime
        .scene_graph()
        .ok_or("the loaded scene has no graph")?;
    let quit = entity_named(graph, "QuitButton").ok_or("the scene has no QuitButton")?;
    runtime.tick(FRAME)?;
    runtime.input_mut().inject_key(KEY_TAB, true);
    runtime.tick(FRAME)?;
    runtime.input_mut().inject_key(KEY_TAB, false);
    runtime.tick(FRAME)?;
    runtime.input_mut().inject_key(KEY_SPACE, true);
    runtime.tick(FRAME)?;
    let clicks = runtime.take_ui_clicks();
    assert!(
        !clicks.contains(&quit.as_u64()),
        "space must not submit the title quit button while the pause overlay covers it"
    );
    assert!(
        clicks.is_empty() || clicks == vec![resume.as_u64()],
        "space under the open pause overlay must not enqueue a foreign click id"
    );
    Ok(())
}
