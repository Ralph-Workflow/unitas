use serde_json::{Value, json};

use crate::runtime::Runtime;

pub mod animation;
pub mod navigation;
pub mod particles;
pub mod physics2d;
pub mod physics3d;
pub mod terrain;

pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

pub enum ToolError {
    InvalidArgument(String),
    UnknownTool(String),
    Unsupported(String),
    Runtime(String),
}

impl ToolError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidArgument(_) => "invalid_argument",
            Self::UnknownTool(_) => "unknown_tool",
            Self::Unsupported(_) => "unsupported",
            Self::Runtime(_) => "runtime",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::InvalidArgument(detail) => format!("invalid argument: {detail}"),
            Self::UnknownTool(name) => format!("unknown tool: {name}"),
            Self::Unsupported(detail) => format!("unsupported: {detail}"),
            Self::Runtime(detail) => format!("runtime error: {detail}"),
        }
    }
}

pub struct SessionInfo {
    pub frames: u64,
    pub state: String,
    pub delta_seconds: f64,
}

pub struct ToolContext<'a> {
    pub runtime: &'a mut Runtime,
    pub session: Option<&'a SessionInfo>,
}

pub type ToolHandler = fn(&mut ToolContext<'_>, &Value) -> Result<Value, ToolError>;

pub const SESSION_INFO_TOOL: &str = "session.info";

pub fn describe_tools() -> Vec<ToolSpec> {
    let mut specs = Vec::new();
    specs.extend(physics3d::specs());
    specs.extend(physics2d::specs());
    specs.extend(animation::specs());
    specs.extend(navigation::specs());
    specs.extend(terrain::specs());
    specs.extend(particles::specs());
    specs.push(ToolSpec {
        name: SESSION_INFO_TOOL,
        description: "Report the running session frame count, run state, and frame delta",
        input_schema: json!({
            "type": "object",
            "properties": {},
        }),
    });
    specs
}

pub fn invoke_tool(
    name: &str,
    context: &mut ToolContext<'_>,
    arguments: &Value,
) -> Result<Value, ToolError> {
    if name == SESSION_INFO_TOOL {
        return invoke_session_info(context);
    }
    if let Some(result) = physics3d::invoke(name, context, arguments) {
        return result;
    }
    if let Some(result) = physics2d::invoke(name, context, arguments) {
        return result;
    }
    if let Some(result) = animation::invoke(name, context, arguments) {
        return result;
    }
    if let Some(result) = navigation::invoke(name, context, arguments) {
        return result;
    }
    if let Some(result) = terrain::invoke(name, context, arguments) {
        return result;
    }
    if let Some(result) = particles::invoke(name, context, arguments) {
        return result;
    }
    Err(ToolError::UnknownTool(name.to_string()))
}

fn invoke_session_info(context: &mut ToolContext<'_>) -> Result<Value, ToolError> {
    let frames = context.session.map_or(0, |session| session.frames);
    let state = context
        .session
        .map_or_else(|| "unknown".to_string(), |session| session.state.clone());
    let delta_seconds = context.session.map_or(0.0, |session| session.delta_seconds);
    Ok(json!({
        "frames": frames,
        "state": state,
        "delta_seconds": delta_seconds,
    }))
}
