use serde_json::json;
use vernon_agent_tools::{
    Authorization, GraphToolHost, PlannedCall, ReviewedPlan, Scope, ToolHost,
};
use vernon_graph::{Graph, Registry};

fn host(scope: Scope) -> GraphToolHost {
    let mut h = GraphToolHost::new(
        Registry::new(),
        std::env::temp_dir().join("authorization-fixture"),
    );
    h.authorize(Authorization::bounded(scope)).unwrap();
    h
}

#[test]
fn bounded_host_checks_every_call_and_argument_budget() {
    let mut scope = Scope::graph_edits(Vec::<String>::new());
    scope.max_calls = 1;
    let mut h = host(scope);
    h.call("get_graph", json!({})).unwrap();
    assert!(h
        .call("get_graph", json!({}))
        .unwrap_err()
        .contains("budget"));
    let mut scope = Scope::graph_edits(Vec::<String>::new());
    scope.max_argument_bytes = 8;
    assert!(host(scope)
        .call("describe_node", json!({"type_id":"unbounded payload"}))
        .unwrap_err()
        .contains("budget"));
}

#[test]
fn bounded_scope_cannot_be_expanded_by_tool_arguments() {
    let mut h = host(Scope::graph_edits(["selected".into()]));
    for (tool, args) in [
        (
            "set_param",
            json!({"node":"other","param":"size","value":1}),
        ),
        ("connect", json!({"from":"selected","to":"other"})),
        ("load_graph", json!({"path":"../other.vrn"})),
        ("save_graph", json!({"path":"scene.vrn"})),
        ("read_report", json!({"node":"selected"})),
        ("get_metric", json!({"node":"selected","metric":"x"})),
        ("list_gates", json!({})),
        ("measure_geometry", json!({"node":"selected"})),
    ] {
        assert!(h.call(tool, args).is_err(), "{tool}");
    }
}

#[test]
fn copilot_rejects_changed_base_and_changed_order_or_parameters() {
    let reg = Registry::new();
    let graph = Graph::new();
    let plan = ReviewedPlan::capture(
        &graph,
        &reg,
        9,
        Scope::graph_edits(Vec::<String>::new()),
        vec![PlannedCall::new("get_graph", json!({}))],
    )
    .unwrap();
    assert_eq!(plan.base_revision(), 9);
    assert!(plan.matches_base(&graph, &reg, 10).is_err());
    let mut h = GraphToolHost::with_graph(reg, graph, std::env::temp_dir().join("copilot-fixture"));
    h.authorize(Authorization::copilot(plan)).unwrap();
    assert!(h
        .call("list_nodes", json!({}))
        .unwrap_err()
        .contains("plan"));
    h.call("get_graph", json!({})).unwrap();
    assert!(h.call("get_graph", json!({})).unwrap_err().contains("plan"));
}

#[test]
fn deadlines_fail_closed_before_dispatch() {
    let mut scope = Scope::graph_edits(Vec::<String>::new());
    scope.max_elapsed_ms = 0;
    let mut h = host(scope);
    assert!(h
        .call("get_graph", json!({}))
        .unwrap_err()
        .contains("budget"));
}

#[test]
fn metadata_snapshot_cannot_be_reused_as_edit_approval() {
    let graph = Graph::new();
    let reg = Registry::new();
    let plan = ReviewedPlan::metadata_snapshot(&graph, 7, Scope::graph_edits(Vec::<String>::new()))
        .unwrap();
    assert!(plan
        .with_calls(vec![PlannedCall::new("get_graph", json!({}))])
        .is_err());
    let mut host =
        GraphToolHost::with_graph(reg, graph, std::env::temp_dir().join("metadata-only-plan"));
    assert!(host.authorize(Authorization::copilot(plan)).is_err());
}
