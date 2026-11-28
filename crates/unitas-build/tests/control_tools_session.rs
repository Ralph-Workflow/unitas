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

#[test]
fn tools_describe_lists_the_session_info_tool() -> TestResult {
    let mut session = session()?;
    let payload = dispatch(&mut session, r#"{"cmd":"tools_describe"}"#)?;
    assert_eq!(payload["ok"], Value::Bool(true));
    let tools = payload["tools"]
        .as_array()
        .ok_or("tools_describe returned no tool list")?;
    assert!(
        tools
            .iter()
            .any(|tool| tool["name"] == Value::String(String::from("session.info"))),
        "tools_describe did not list session.info: {payload}"
    );
    let described = tools
        .iter()
        .find(|tool| tool["name"] == Value::String(String::from("session.info")))
        .ok_or("tools_describe dropped session.info")?;
    assert!(
        described["description"].is_string(),
        "the described tool carries no description: {described}"
    );
    Ok(())
}

#[test]
fn tool_invoke_reports_the_running_session() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"play"}"#)?;
    dispatch(&mut session, r#"{"cmd":"step","frames":3}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"session.info","arguments":{}}"#,
    )?;
    assert_eq!(payload["ok"], Value::Bool(true));
    assert_eq!(payload["result"]["frames"], Value::from(3u64));
    assert_eq!(
        payload["result"]["state"],
        Value::String(String::from("playing"))
    );
    assert_eq!(payload["result"]["delta_seconds"], Value::from(1.0 / 60.0));
    Ok(())
}

#[test]
fn tool_invoke_of_an_unknown_tool_reports_an_error() -> TestResult {
    let mut session = session()?;
    let payload = dispatch(&mut session, r#"{"cmd":"tool_invoke","name":"nope"}"#)?;
    assert_eq!(payload["ok"], Value::Bool(false));
    assert_eq!(
        payload["error"],
        Value::String(String::from("unknown tool: nope"))
    );
    Ok(())
}

#[test]
fn tool_invoke_on_a_stopped_session_fails_cleanly() -> TestResult {
    let mut session = session()?;
    dispatch(&mut session, r#"{"cmd":"stop"}"#)?;
    let payload = dispatch(
        &mut session,
        r#"{"cmd":"tool_invoke","name":"session.info","arguments":{}}"#,
    )?;
    assert_eq!(payload["ok"], Value::Bool(false));
    assert!(
        payload["error"].is_string(),
        "a stopped session reported no error: {payload}"
    );
    Ok(())
}
