use std::sync::atomic::AtomicBool;
use vernon_agent::{ChatModel, Message, ModelReply, ModelScope, ScopedModel, ScriptedModel};

#[test]
fn model_scope_binds_destination_and_limits_each_request() {
    let scope = ModelScope {
        endpoint: "http://localhost:11434/v1".into(),
        model: "fixture".into(),
        max_calls: 1,
        max_request_chars: 1000,
        max_elapsed_ms: 60_000,
    };
    let mut model = ScopedModel::new(
        ScriptedModel::new([ModelReply {
            content: "done".into(),
            tool_calls: vec![],
        }]),
        scope,
    )
    .unwrap();
    model
        .chat(
            &[Message::User("small".into())],
            &[],
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(model
        .chat(&[], &[], &AtomicBool::new(false))
        .unwrap_err()
        .contains("budget"));
}

#[test]
fn model_scope_refuses_oversized_context_before_model_call() {
    let scope = ModelScope {
        endpoint: "http://localhost:11434/v1".into(),
        model: "fixture".into(),
        max_calls: 1,
        max_request_chars: 1,
        max_elapsed_ms: 60_000,
    };
    let mut model = ScopedModel::new(ScriptedModel::new([]), scope).unwrap();
    assert!(model
        .chat(
            &[Message::User("too much".into())],
            &[],
            &AtomicBool::new(false)
        )
        .unwrap_err()
        .contains("budget"));
}
