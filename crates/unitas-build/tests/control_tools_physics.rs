use std::error::Error;
use std::path::PathBuf;

use serde_json::Value;
use unitas_build::control::{handle_line, ControlSession};

type TestResult = Result<(), Box<dyn Error>>;

fn fixture_scene() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("scene_alpha.unity")
}

fn session() -> Result<ControlSession, Box<dyn Error>> {
    let scene = fixture_scene();
    ControlSession::start(&scene, &scene, 1.0 / 60.0, 7)
        .map_err(|error| -> Box<dyn Error> { error.outcome().into() })
}

fn dispatch(session: &mut ControlSession, line: &str) -> Result<Value, Box<dyn Error>> {
    let response = handle_line(session, line);
    Ok(serde_json::from_str(&response)?)
}

fn describe_lists(session: &mut ControlSession, expected: &[&str]) -> Result<(), Box<dyn Error>> {
    let payload = dispatch(session, r#"{"cmd":"tools_describe"}"#)?;
    let tools = payload["tools"]
        .as_array()
        .ok_or("tools_describe returned no tool list")?;
    for name in expected {
        assert!(
            tools
                .iter()
                .any(|tool| tool["name"] == Value::String(String::from(*name))),
            "tools_describe did not list {name}: {payload}"
        );
    }
    Ok(())
}

#[test]
fn physics3d_tools_are_described_by_the_session() -> TestResult {
    let mut session = session()?;
    describe_lists(
        &mut session,
        &["physics.raycast", "physics.world_state", "physics.simulate"],
    )
}

#[test]
fn physics2d_tools_are_described_by_the_session() -> TestResult {
    let mut session = session()?;
    describe_lists(
        &mut session,
        &[
            "physics2d.raycast",
            "physics2d.world_state",
            "physics2d.simulate",
        ],
    )
}

#[test]
fn physics2d_raycast_answers_the_running_world() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics2d.raycast","arguments":{"origin":[0.0,3.0],"direction":[0.0,-1.0],"max_distance":20.0}}"#,
    )?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "raycast failed: {payload}"
    );
    let hits = payload["result"]["hits"]
        .as_array()
        .ok_or("physics2d.raycast returned no hits array")?;
    assert!(
        hits.iter().all(|hit| hit["distance"].is_number()
            && hit["point"].is_array()
            && hit["normal"].is_array()
            && hit["game_object"].is_u64()),
        "a 2D raycast hit is missing its fields: {hits:?}"
    );
    Ok(())
}

#[test]
fn physics2d_raycast_accepts_the_editor_sentinel_layer_mask() -> TestResult {
    // The editor's physics2d.raycast forwards Unity's DefaultRaycastLayers
    // sentinel (-1, all layers) when the caller omits layer_mask; the tool
    // must treat it as "no filter", not reject it.
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics2d.raycast","arguments":{"origin":[0.0,3.0],"direction":[0.0,-1.0],"max_distance":20.0,"layer_mask":-1}}"#,
    )?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "sentinel layer_mask rejected: {payload}"
    );
    assert!(
        payload["result"]["hits"].is_array(),
        "sentinel layer_mask returned no hits array: {payload}"
    );
    Ok(())
}

#[test]
fn physics_raycast_accepts_the_editor_sentinel_layer_mask() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics.raycast","arguments":{"origin":[0.0,10.0,0.0],"direction":[0.0,-1.0,0.0],"max_distance":100.0,"layer_mask":-1}}"#,
    )?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "sentinel layer_mask rejected: {payload}"
    );
    assert!(
        payload["result"]["hits"].is_array(),
        "sentinel layer_mask returned no hits array: {payload}"
    );
    Ok(())
}

#[test]
fn physics2d_world_state_reports_the_2d_world() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics2d.world_state","arguments":{}}"#,
    )?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "world_state failed: {payload}"
    );
    let state = &payload["result"];
    assert!(
        state["gravity"]
            .as_array()
            .is_some_and(|gravity| gravity.len() == 2),
        "physics2d.world_state reported no 2D gravity: {state}"
    );
    assert!(
        state["bodies"].is_array(),
        "physics2d.world_state reported no bodies: {state}"
    );
    Ok(())
}

#[test]
fn physics2d_simulate_advances_the_world() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics2d.simulate","arguments":{"steps":3,"delta_seconds":0.02}}"#,
    )?;
    assert_eq!(
        payload["ok"],
        Value::Bool(true),
        "simulate failed: {payload}"
    );
    assert_eq!(payload["result"]["steps"], Value::from(3u64));
    Ok(())
}

#[test]
fn physics3d_raycast_world_state_and_simulate_answer_the_running_world() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":2}"#)?;

    let raycast = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics.raycast","arguments":{"origin":[0.0,10.0,0.0],"direction":[0.0,-1.0,0.0],"max_distance":100.0}}"#,
    )?;
    assert_eq!(
        raycast["ok"],
        Value::Bool(true),
        "3D raycast failed: {raycast}"
    );
    assert!(
        raycast["result"]["hits"].is_array(),
        "physics.raycast returned no hits array: {raycast}"
    );

    let world = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics.world_state","arguments":{}}"#,
    )?;
    assert_eq!(
        world["ok"],
        Value::Bool(true),
        "3D world_state failed: {world}"
    );
    let state = &world["result"];
    assert!(
        state["gravity"].as_array().map(|g| g.len()) == Some(3) && state["body_count"].is_u64(),
        "physics.world_state reported no 3D world summary: {state}"
    );

    let simulate = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"physics.simulate","arguments":{"steps":2}}"#,
    )?;
    assert_eq!(
        simulate["ok"],
        Value::Bool(true),
        "3D simulate failed: {simulate}"
    );
    assert_eq!(simulate["result"]["steps"], Value::from(2u64));
    Ok(())
}
