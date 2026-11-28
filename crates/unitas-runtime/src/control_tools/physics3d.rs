use serde_json::Value;

use super::{ToolContext, ToolError, ToolSpec};

pub(crate) fn specs() -> Vec<ToolSpec> {
    Vec::new()
}

pub(crate) fn invoke(
    _name: &str,
    _context: &mut ToolContext<'_>,
    _arguments: &Value,
) -> Option<Result<Value, ToolError>> {
    None
}
