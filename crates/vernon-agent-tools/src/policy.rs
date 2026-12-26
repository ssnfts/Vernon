//! Host-side authorization. An allowlist of tool names is never an effect sandbox.
use std::collections::BTreeSet;
use std::io::Read;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
static PLAN_IDS: AtomicU64 = AtomicU64::new(1);
use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vernon_graph::{Graph, ParamKind, ParamValue, Registry};

const READ_TOOLS: &[&str] = &["list_nodes", "describe_node", "get_graph"];
const EDIT_TOOLS: &[&str] = &[
    "add_node",
    "set_param",
    "connect",
    "disconnect",
    "delete_node",
    "move_node",
    "rename_node",
    "begin_group",
    "end_group",
    "undo",
    "redo",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentMode {
    #[default]
    Conversation,
    Copilot,
    BoundedAgent,
}

/// An immutable requested call, including its complete typed parameter values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedCall {
    pub tool: String,
    pub arguments: Value,
}
impl PlannedCall {
    pub fn new(tool: impl Into<String>, arguments: Value) -> Self {
        Self {
            tool: tool.into(),
            arguments,
        }
    }
}

/// Explicit bounds, copied into an authorization at approval time. Paths are
/// exact relative files, not wildcard roots. No external/network node scope is
/// available until the registry supplies enforceable effect declarations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub tools: BTreeSet<String>,
    pub assets: BTreeSet<String>,
    pub read_paths: BTreeSet<String>,
    pub write_paths: BTreeSet<String>,
    /// Trusted caller's audit of native, file-free node implementations.
    /// Empty in the desktop: unknown effects must remain unavailable.
    pub pure_cook_types: BTreeSet<String>,
    pub max_calls: usize,
    pub max_new_nodes: usize,
    pub max_nodes: usize,
    pub max_argument_bytes: usize,
    pub max_result_bytes: usize,
    pub max_graph_bytes: usize,
    pub max_elapsed_ms: u64,
}
impl Scope {
    pub fn graph_edits(assets: impl IntoIterator<Item = String>) -> Self {
        Self {
            tools: READ_TOOLS
                .iter()
                .chain(EDIT_TOOLS)
                .map(|s| s.to_string())
                .collect(),
            assets: assets.into_iter().collect(),
            read_paths: BTreeSet::new(),
            write_paths: BTreeSet::new(),
            pure_cook_types: BTreeSet::new(),
            max_calls: 80,
            max_new_nodes: 24,
            max_nodes: 256,
            max_argument_bytes: 16_384,
            max_result_bytes: 262_144,
            max_graph_bytes: 2_097_152,
            max_elapsed_ms: 60_000,
        }
    }
}

#[derive(Clone)]
struct SourceIdentity {
    path: PathBuf,
    bytes: Arc<[u8]>,
}
pub(crate) fn read_bounded(reader: &mut impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "authorization: source read failed")?;
    if bytes.len() > limit {
        return Err("authorization: source read budget reached".into());
    }
    Ok(bytes)
}
fn sources(graph: &Graph, reg: &Registry) -> Result<Vec<SourceIdentity>, String> {
    if graph.read_files_stamp_checked(reg).is_none() {
        return Err("authorization: source identity is unavailable".into());
    }
    let mut out = Vec::new();
    let mut total = 0u64;
    for node in graph.nodes.values() {
        let info = reg
            .info(&node.type_id)
            .ok_or("authorization: unknown node type")?;
        for spec in &info.params {
            if !matches!(spec.kind, ParamKind::Path { save: false, .. }) {
                continue;
            }
            let Some(ParamValue::Str(value)) = node.params.get(&spec.name) else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            let path = PathBuf::from(graph.resolve_path(value, false));
            for ancestor in path.ancestors() {
                let meta = std::fs::symlink_metadata(ancestor)
                    .map_err(|_| "authorization: source identity is unavailable")?;
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return Err("authorization: linked sources require review".into());
                    }
                }
                if meta.file_type().is_symlink() {
                    return Err("authorization: linked sources require review".into());
                }
            }
            let meta = std::fs::metadata(&path)
                .map_err(|_| "authorization: source identity is unavailable")?;
            total = total.saturating_add(meta.len());
            if !meta.is_file() || meta.len() > 16_777_216 || total > 67_108_864 {
                return Err("authorization: source identity exceeds the review budget (16 MiB/file, 64 MiB total; directories unavailable)".into());
            }
            let path = path
                .canonicalize()
                .map_err(|_| "authorization: source identity is unavailable")?;
            let mut file = std::fs::File::open(&path)
                .map_err(|_| "authorization: source identity is unavailable")?;
            let before = file
                .metadata()
                .map_err(|_| "authorization: source identity is unavailable")?;
            if before.len() != meta.len() || before.modified().ok() != meta.modified().ok() {
                return Err("authorization: source changed during review".into());
            }
            let remaining = 67_108_864usize.saturating_sub(total as usize - meta.len() as usize);
            let bytes = read_bounded(&mut file, 16_777_216usize.min(remaining))?;
            let after = file
                .metadata()
                .map_err(|_| "authorization: source identity is unavailable")?;
            if bytes.len() as u64 != meta.len()
                || after.len() != before.len()
                || after.modified().ok() != before.modified().ok()
            {
                return Err("authorization: source changed during review".into());
            }
            out.push(SourceIdentity {
                path,
                bytes: bytes.into(),
            });
        }
    }
    Ok(out)
}

/// A plan is never deserialized from a model or disk. The host binds its calls,
/// scope, base revision/graph and source bytes when the user reviews it.
#[derive(Clone)]
pub struct ReviewedPlan {
    id: u64,
    base_json: String,
    base_revision: u64,
    scene_dir: Option<PathBuf>,
    base_graph: Arc<Graph>,
    source_stamp: Option<u64>,
    sources: Vec<SourceIdentity>,
    scope: Scope,
    calls: Vec<PlannedCall>,
}
impl ReviewedPlan {
    pub fn metadata_snapshot(graph: &Graph, revision: u64, scope: Scope) -> Result<Self, String> {
        let base_json = graph.to_json();
        if base_json.len() > scope.max_graph_bytes || graph.nodes.len() > scope.max_nodes {
            return Err("authorization: metadata snapshot exceeds budget".into());
        }
        Ok(Self {
            id: PLAN_IDS.fetch_add(1, Ordering::Relaxed),
            base_json,
            base_revision: revision,
            scene_dir: graph.scene_dir.clone(),
            base_graph: Arc::new(graph.clone()),
            source_stamp: None,
            sources: Vec::new(),
            scope,
            calls: Vec::new(),
        })
    }

    pub fn capture(
        graph: &Graph,
        reg: &Registry,
        base_revision: u64,
        scope: Scope,
        calls: Vec<PlannedCall>,
    ) -> Result<Self, String> {
        let base_json = graph.to_json();
        if base_json.len() > scope.max_graph_bytes
            || graph.nodes.len() > scope.max_nodes
            || calls.len() > scope.max_calls
        {
            return Err("authorization: plan exceeds budget".into());
        }
        if calls.iter().any(|c| {
            !c.arguments.is_object()
                || c.arguments.to_string().len() > scope.max_argument_bytes
                || !scope.tools.contains(&c.tool)
        }) {
            return Err("authorization: plan call exceeds tool/argument scope".into());
        }
        let source_stamp = graph
            .read_files_stamp_checked(reg)
            .ok_or("authorization: source identity is unavailable")?;
        Ok(Self {
            id: PLAN_IDS.fetch_add(1, Ordering::Relaxed),
            base_json,
            base_revision,
            scene_dir: graph.scene_dir.clone(),
            base_graph: Arc::new(graph.clone()),
            source_stamp: Some(source_stamp),
            sources: sources(graph, reg)?,
            scope,
            calls,
        })
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn base_revision(&self) -> u64 {
        self.base_revision
    }
    pub fn base_json(&self) -> &str {
        &self.base_json
    }
    pub fn calls(&self) -> &[PlannedCall] {
        &self.calls
    }
    pub fn scope(&self) -> &Scope {
        &self.scope
    }
    pub fn with_calls(&self, calls: Vec<PlannedCall>) -> Result<Self, String> {
        if self.source_stamp.is_none()
            || calls.is_empty()
            || calls.len() > self.scope.max_calls
            || calls.iter().any(|c| {
                !c.arguments.is_object()
                    || !self.scope.tools.contains(&c.tool)
                    || c.arguments.to_string().len() > self.scope.max_argument_bytes
            })
        {
            return Err("authorization: proposed calls exceed reviewed scope".into());
        }
        let mut plan = self.clone();
        plan.id = PLAN_IDS.fetch_add(1, Ordering::Relaxed);
        plan.calls = calls;
        Ok(plan)
    }
    /// Cheap UI check; content/source I/O belongs on the execution worker.
    pub fn matches_document(&self, graph: &Graph, revision: u64) -> Result<(), String> {
        if revision != self.base_revision
            || graph.to_json() != self.base_json
            || graph.scene_dir != self.scene_dir
        {
            return Err("authorization: stale plan; scene changed since review".into());
        }
        Ok(())
    }
    pub fn matches_base(&self, graph: &Graph, reg: &Registry, revision: u64) -> Result<(), String> {
        self.matches_document(graph, revision)?;
        self.check_sources(reg)
    }
    fn check_sources(&self, reg: &Registry) -> Result<(), String> {
        if self.source_stamp.is_none() {
            return Ok(());
        }
        if self.base_graph.read_files_stamp_checked(reg) != self.source_stamp {
            return Err("authorization: stale plan; source metadata changed".into());
        }
        let now = sources(&self.base_graph, reg)?;
        if now.len() != self.sources.len()
            || now
                .iter()
                .zip(&self.sources)
                .any(|(a, b)| a.path != b.path || a.bytes != b.bytes)
        {
            return Err("authorization: stale plan; source content changed".into());
        }
        Ok(())
    }
}

pub struct Authorization {
    pub(crate) mode: AgentMode,
    pub(crate) scope: Scope,
    plan: Option<ReviewedPlan>,
    bound_base: Option<ReviewedPlan>,
    /// Set only by [`Authorization::trusted`].
    pub(crate) trusted: bool,
}
impl Authorization {
    /// Full tool access for a process the user launched themselves (the
    /// command-line MCP server). Files stay confined to the host's work
    /// folder; no reviewed plan, scope or effect audit applies. Never use
    /// this for the in-app assistant.
    pub fn trusted() -> Self {
        let mut scope = Scope::graph_edits([]);
        scope.tools = crate::schema::all().into_iter().map(|s| s.name).collect();
        scope.max_calls = usize::MAX;
        scope.max_new_nodes = usize::MAX;
        scope.max_nodes = usize::MAX;
        scope.max_argument_bytes = usize::MAX;
        scope.max_result_bytes = usize::MAX;
        scope.max_graph_bytes = 256 << 20;
        scope.max_elapsed_ms = u64::MAX;
        Self {
            mode: AgentMode::BoundedAgent,
            scope,
            plan: None,
            bound_base: None,
            trusted: true,
        }
    }
    pub fn is_trusted(&self) -> bool {
        self.trusted
    }
    pub fn conversation() -> Self {
        let mut scope = Scope::graph_edits([]);
        scope.tools = READ_TOOLS.iter().map(|s| s.to_string()).collect();
        Self {
            mode: AgentMode::Conversation,
            scope,
            plan: None,
            bound_base: None,
            trusted: false,
        }
    }
    pub fn bounded(scope: Scope) -> Self {
        Self {
            mode: AgentMode::BoundedAgent,
            scope,
            plan: None,
            bound_base: None,
            trusted: false,
        }
    }
    pub fn bounded_review(plan: ReviewedPlan) -> Self {
        Self {
            mode: AgentMode::BoundedAgent,
            scope: plan.scope.clone(),
            plan: None,
            bound_base: Some(plan),
            trusted: false,
        }
    }
    pub fn copilot(plan: ReviewedPlan) -> Self {
        Self {
            mode: AgentMode::Copilot,
            scope: plan.scope.clone(),
            plan: Some(plan),
            bound_base: None,
            trusted: false,
        }
    }
}
impl Default for Authorization {
    fn default() -> Self {
        Self::conversation()
    }
}

pub(crate) struct PolicyState {
    pub(crate) authorization: Authorization,
    started: Instant,
    calls: usize,
    cursor: usize,
    expected_graph: String,
    created: BTreeSet<String>,
    failed: bool,
}
impl PolicyState {
    pub(crate) fn new(
        authorization: Authorization,
        graph: &Graph,
        reg: &Registry,
    ) -> Result<Self, String> {
        for plan in authorization
            .plan
            .iter()
            .chain(authorization.bound_base.iter())
        {
            if plan.source_stamp.is_none() {
                return Err("authorization: edit modes require a source-bound review".into());
            }
            plan.matches_base(graph, reg, plan.base_revision)?;
        }
        Ok(Self {
            authorization,
            started: Instant::now(),
            calls: 0,
            cursor: 0,
            expected_graph: graph.to_json(),
            created: BTreeSet::new(),
            failed: false,
        })
    }
    pub(crate) fn permits_tool(&self, name: &str) -> bool {
        self.authorization.scope.tools.contains(name)
    }
    pub(crate) fn asset_allowed(&self, name: &str) -> bool {
        self.authorization.scope.assets.contains(name) || self.created.contains(name)
    }
    pub(crate) fn before(
        &mut self,
        name: &str,
        args: &Value,
        graph: &Graph,
        reg: &Registry,
    ) -> Result<(), String> {
        if self.authorization.trusted {
            return Ok(());
        }
        let scope = &self.authorization.scope;
        self.calls = self.calls.saturating_add(1);
        if self.calls > scope.max_calls
            || self.started.elapsed().as_millis() >= scope.max_elapsed_ms as u128
            || args.to_string().len() > scope.max_argument_bytes
            || graph.to_json().len() > scope.max_graph_bytes
            || graph.nodes.len() > scope.max_nodes
        {
            return Err("authorization: call/resource/time budget reached".into());
        }
        if !scope.tools.contains(name) {
            return Err("authorization: tool outside approved scope; cooking, files, processes and node network effects require separate effect declarations".into());
        }
        if let Some(plan) = &self.authorization.bound_base {
            if graph.to_json() != self.expected_graph {
                return Err("authorization: bounded lineage changed".into());
            }
            plan.check_sources(reg)?;
        }
        if let Some(plan) = &self.authorization.plan {
            if self.failed || graph.to_json() != self.expected_graph {
                return Err("authorization: plan lineage changed".into());
            }
            plan.check_sources(reg)?;
            let call = plan
                .calls
                .get(self.cursor)
                .ok_or("authorization: reviewed plan is complete")?;
            if call.tool != name || call.arguments != *args {
                return Err("authorization: call differs from immutable reviewed plan".into());
            }
        }
        for key in ["node", "from", "to"] {
            if let Some(asset) = args.get(key).and_then(Value::as_str) {
                if self.authorization.mode != AgentMode::Conversation && !self.asset_allowed(asset)
                {
                    return Err("authorization: asset outside reviewed scope".into());
                }
            }
        }
        if name == "add_node"
            && (self.created.len() >= scope.max_new_nodes || graph.nodes.len() >= scope.max_nodes)
        {
            return Err("authorization: node budget reached".into());
        }
        for (tool, paths) in [
            ("load_graph", &scope.read_paths),
            ("save_graph", &scope.write_paths),
        ] {
            if name == tool
                && !args
                    .get("path")
                    .and_then(Value::as_str)
                    .is_some_and(|p| paths.contains(p))
            {
                return Err("authorization: path outside reviewed scope".into());
            }
        }
        if self.started.elapsed().as_millis() >= scope.max_elapsed_ms as u128 {
            return Err("authorization: time budget reached during source review".into());
        }
        Ok(())
    }
    pub(crate) fn after(&mut self, name: &str, result: &Result<Value, String>, graph: &Graph) {
        if result.is_ok() {
            if name == "add_node" {
                if let Some(name) = result.as_ref().ok().and_then(|v| v["node"].as_str()) {
                    self.created.insert(name.to_string());
                }
            }
            if name == "rename_node" {
                if let Some(name) = result.as_ref().ok().and_then(|v| v["to"].as_str()) {
                    self.created.insert(name.to_string());
                }
            }
            self.expected_graph = graph.to_json();
            self.cursor += 1;
        } else if self.authorization.plan.is_some() {
            self.failed = true;
        }
    }
}

/// Native operations audited in the desktop for automatic cook after Apply.
/// All other types need effect declarations before AI promotion is enabled.
pub fn safe_for_apply(graph: &Graph, reg: &Registry) -> Result<(), String> {
    const TYPES: &[&str] = &[
        "geo.box",
        "geo.grid",
        "geo.sphere",
        "geo.tube",
        "geo.car_panel",
        "geo.transform",
        "geo.merge",
        "geo.mirror",
        "geo.normals",
        "geo.reverse",
        "geo.triangulate",
        "geo.measure",
    ];
    if graph.nodes.len() > 64 {
        return Err(
            "Apply unavailable: scene exceeds the 64-node automatic-cook review budget".into(),
        );
    }
    for node in graph.nodes.values() {
        let info = reg
            .info(&node.type_id)
            .ok_or("Apply unavailable: unknown node type")?;
        if !TYPES.contains(&node.type_id.as_str())
            || vernon_graph::writes_files(info)
            || info.external_tool.is_some()
            || info
                .params
                .iter()
                .any(|s| s.action || matches!(s.kind, ParamKind::Path { .. }))
        {
            return Err("Apply unavailable: scene contains node effects without a complete declaration. Use the manual document tools for this scene".into());
        }
        for value in node.params.0.values() {
            if matches!(value,ParamValue::Int(n) if n.unsigned_abs()>128) {
                return Err("Apply unavailable: integer parameter exceeds the automatic-cook review budget (128)".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod source_budget_tests {
    use super::*;
    #[test]
    fn growing_source_reader_stops_at_one_byte_over_limit() {
        let mut input = std::io::Cursor::new(vec![42u8; 1024]);
        assert!(read_bounded(&mut input, 16).is_err());
        assert_eq!(input.position(), 17);
        assert_eq!(
            read_bounded(&mut std::io::Cursor::new(vec![42u8; 16]), 16)
                .unwrap()
                .len(),
            16
        );
    }
}
