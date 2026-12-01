//! A reviewed destination and aggregate model-call/context/time budget.
use crate::{ChatModel, Message, ModelReply, ToolSpec};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ModelScope {
    pub endpoint: String,
    pub model: String,
    pub max_calls: usize,
    /// Aggregate serialized request characters, including tools and prior turns.
    pub max_request_chars: usize,
    pub max_elapsed_ms: u64,
}
pub struct ScopedModel<M> {
    inner: M,
    scope: ModelScope,
    calls: usize,
    chars: usize,
    started: Instant,
}
impl<M: ChatModel> ScopedModel<M> {
    pub fn new(inner: M, scope: ModelScope) -> Result<Self, String> {
        crate::http::parse_url(&scope.endpoint)?;
        if scope.model.trim().is_empty() || scope.model.chars().any(char::is_control) {
            return Err("model name is missing or invalid".into());
        }
        if inner
            .connection_identity()
            .is_some_and(|(endpoint, model)| endpoint != scope.endpoint || model != scope.model)
        {
            return Err("model destination differs from reviewed scope".into());
        }
        Ok(Self {
            inner,
            scope,
            calls: 0,
            chars: 0,
            started: Instant::now(),
        })
    }
}
impl<M: ChatModel> ChatModel for ScopedModel<M> {
    fn chat(
        &mut self,
        messages: &[Message],
        tools: &[ToolSpec],
        cancel: &AtomicBool,
    ) -> Result<ModelReply, String> {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if self
            .inner
            .connection_identity()
            .is_some_and(|(endpoint, model)| {
                endpoint != self.scope.endpoint || model != self.scope.model
            })
        {
            return Err("model destination changed since review".into());
        }
        let chars = crate::client::request_body(&self.scope.model, messages, tools)
            .to_string()
            .chars()
            .count();
        self.calls = self.calls.saturating_add(1);
        self.chars = self.chars.saturating_add(chars);
        let elapsed = self.started.elapsed();
        let budget = Duration::from_millis(self.scope.max_elapsed_ms);
        if self.calls > self.scope.max_calls
            || self.chars > self.scope.max_request_chars
            || elapsed >= budget
        {
            return Err("model call/context/time budget reached".into());
        }
        self.inner.limit_timeout(budget.saturating_sub(elapsed));
        let reply = self.inner.chat(messages, tools, cancel)?;
        if self.started.elapsed() >= budget {
            return Err("model time budget reached".into());
        }
        if reply.content.len().saturating_add(
            reply
                .tool_calls
                .iter()
                .map(|c| c.arguments.len() + c.name.len())
                .sum::<usize>(),
        ) > 262_144
        {
            return Err("model response budget reached".into());
        }
        Ok(reply)
    }
}
