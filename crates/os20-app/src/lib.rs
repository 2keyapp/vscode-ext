//! OS20 application code that runs inside the Workbench helper.
//!
//! This crate knows nothing about VS Code, billing or 2key. The helper
//! (`os20-sidecar`) calls [`run`] only after its gates pass:
//!
//! 1. a verified licence on this device holds the command's `offering`, and
//! 2. when the command names an AuthZ `action`, the local check allows it.
//!
//! Add OS20 features as new [`CommandSpec`]s plus a match arm in [`run`]; see
//! `docs/adr/0001-embedding-os20.md`.

use serde::Serialize;
use serde_json::{json, Value};

/// What a command needs before the helper lets it run.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSpec {
    /// Stable id, also the VS Code command id.
    pub id: &'static str,
    pub title: &'static str,
    /// Billing offering a live licence must hold.
    pub offering: &'static str,
    /// OS20 AuthZ action checked locally (advisory), if any.
    pub action: Option<&'static str>,
}

/// Who is calling, as far as OS20 code needs to know.
#[derive(Debug, Clone, Default)]
pub struct Caller {
    pub email: Option<String>,
    pub organization: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "os20.hello",
        title: "OS20: Hello Workbench",
        offering: "workbench",
        action: None,
    }]
}

pub fn spec(id: &str) -> Option<CommandSpec> {
    commands().into_iter().find(|c| c.id == id)
}

pub fn run(id: &str, caller: &Caller, _params: &Value) -> Result<Value, AppError> {
    match id {
        "os20.hello" => Ok(json!({
            "message": format!(
                "Hello {} — the OS20 Workbench is licensed on this device.",
                caller.email.as_deref().unwrap_or("there")
            ),
        })),
        other => Err(AppError {
            code: "UNKNOWN_COMMAND",
            message: format!("no OS20 command {other}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_runs() {
        for c in commands() {
            assert!(
                run(c.id, &Caller::default(), &Value::Null).is_ok(),
                "{}",
                c.id
            );
        }
    }
}
