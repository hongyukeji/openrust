//! 工作流终态事件。

use super::RunId;
use crate::contracts::events::Event;

/// 工作流运行被取消时派发。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct RunCancelled {
    pub run_id: RunId,
    pub workflow: String,
    pub reason: Option<String>,
}

impl RunCancelled {
    pub const NAME: &'static str = "RunCancelled";
}

impl Event for RunCancelled {
    fn name(&self) -> &str {
        Self::NAME
    }
}
