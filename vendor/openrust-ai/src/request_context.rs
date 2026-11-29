use std::future::Future;

use http::{HeaderMap, HeaderValue};

pub const INVOCATION_HEADER: &str = "ai-invocation-id";
pub const MODEL_TURN_HEADER: &str = "ai-model-turn";
pub const PARENT_INVOCATION_HEADER: &str = "ai-parent-invocation-id";
pub const PARENT_MODEL_TURN_HEADER: &str = "ai-parent-model-turn";
pub const PARENT_TOOL_INVOCATION_HEADER: &str = "ai-parent-tool-invocation-id";

struct Context {
    invocation: String,
    step: usize,
    agent: Option<&'static str>,
}

tokio::task_local! {
    static ACTIVE: Context;
    static PARENT: Parent;
}

struct Parent {
    invocation: String,
    step: usize,
    tool_invocation: String,
}

pub(crate) async fn in_child<T>(tool_invocation: &str, operation: impl Future<Output = T>) -> T {
    match ACTIVE.try_with(|context| Parent {
        invocation: context.invocation.clone(),
        step: context.step,
        tool_invocation: tool_invocation.into(),
    }) {
        Ok(parent) => PARENT.scope(parent, operation).await,
        Err(_) => operation.await,
    }
}

pub(crate) async fn in_invocation<T>(
    invocation: &str,
    step: usize,
    operation: impl Future<Output = T>,
) -> T {
    let agent = ACTIVE
        .try_with(|context| {
            (context.invocation == invocation)
                .then_some(context.agent)
                .flatten()
        })
        .ok()
        .flatten();
    in_agent_invocation(invocation, step, agent, operation).await
}

pub(crate) async fn in_agent_invocation<T>(
    invocation: &str,
    step: usize,
    agent: Option<&'static str>,
    operation: impl Future<Output = T>,
) -> T {
    ACTIVE
        .scope(
            Context {
                invocation: invocation.into(),
                step,
                agent,
            },
            operation,
        )
        .await
}

pub(crate) fn agent_invocation() -> Option<(&'static str, String)> {
    ACTIVE
        .try_with(|context| {
            context
                .agent
                .map(|agent| (agent, context.invocation.clone()))
        })
        .ok()
        .flatten()
}

pub(crate) fn invocation_id() -> Option<String> {
    ACTIVE.try_with(|context| context.invocation.clone()).ok()
}

pub(crate) fn headers() -> Option<HeaderMap> {
    ACTIVE
        .try_with(|context| {
            let mut headers = HeaderMap::new();
            headers.insert(
                INVOCATION_HEADER,
                HeaderValue::from_str(&context.invocation).ok()?,
            );
            headers.insert(
                MODEL_TURN_HEADER,
                HeaderValue::from_str(&context.step.to_string()).ok()?,
            );
            if let Ok(Some(parent)) = PARENT.try_with(|parent| {
                (parent.invocation != context.invocation).then(|| {
                    [
                        (PARENT_INVOCATION_HEADER, parent.invocation.clone()),
                        (PARENT_MODEL_TURN_HEADER, parent.step.to_string()),
                        (
                            PARENT_TOOL_INVOCATION_HEADER,
                            parent.tool_invocation.clone(),
                        ),
                    ]
                })
            }) {
                for (name, value) in parent {
                    headers.insert(name, HeaderValue::from_str(&value).ok()?);
                }
            }
            Some(headers)
        })
        .ok()
        .flatten()
}
