//! Tools an AI agent uses to build and cook Vernon node graphs.
//!
//! The boundary is [`ToolHost`]: a list of [`ToolSpec`]s (name, description,
//! JSON Schema) and a `call` that takes JSON arguments and returns JSON or a
//! corrective error string. [`GraphToolHost`] implements it over a
//! [`vernon_graph::Graph`], a [`Registry`] and a work folder. It needs no
//! model: the same host serves the in-app agent and the MCP server.
//!
//! New hosts default to metadata-only conversation. Mutations need an explicit
//! [`Authorization`]; scoped native cooking additionally needs an audited type
//! allowlist, including every upstream node. Action activation and external
//! effects are unavailable. The desktop permits graph edits only. Read-like
//! tools that can cook use the same effect check. File tools require exact
//! reviewed relative paths; source aliases are refused. [`Scope`] can be read
//! from a caller-reviewed JSON file without changing the safe default.

mod host;
mod measure;
mod policy;
mod schema;

pub use host::{compatible_suggestions, GraphToolHost};
pub use measure::{measure, Measurement};
pub use policy::{safe_for_apply, AgentMode, Authorization, PlannedCall, ReviewedPlan, Scope};

use serde_json::Value;

/// One tool as shown to a model.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema (`type: object`) of the arguments.
    pub parameters: Value,
}

/// What an agent loop or an MCP server needs from the tool layer.
pub trait ToolHost {
    fn tool_specs(&self) -> Vec<ToolSpec>;
    /// Run tool `name`. `Err` is a precise message telling the caller how to
    /// correct the call; it is meant to be handed back to the model.
    fn call(&mut self, name: &str, args: Value) -> Result<Value, String>;
}
