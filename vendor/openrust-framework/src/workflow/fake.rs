use std::{
    any::type_name,
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    Result, contracts::container::Container as _, fail, support::facades::current_container,
};

use super::Workflow;

/// 记录当前应用启动的工作流，持有返回值期间不写入存储或派发任务。
#[track_caller]
pub fn fake() -> WorkflowFake {
    let stack = stack().expect("workflow::fake() 需要已启动的应用上下文");
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    WorkflowFake { stack, recording }
}

/// 工作流启动记录及断言。释放后恢复上一层替身或真实启动行为。
#[must_use = "持有工作流替身，直到使用它的测试请求执行完毕"]
pub struct WorkflowFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl WorkflowFake {
    pub fn started<W: Workflow>(&self) -> Vec<W> {
        self.recording
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|start| start.workflow == W::NAME)
            .map(|start| {
                W::__assemble(start.input.clone(), &start.rows).unwrap_or_else(|error| {
                    panic!("工作流 `{}` 的输入无法恢复：{error}", type_name::<W>())
                })
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_started<W: Workflow>(&self) -> &Self {
        assert!(
            !self.started::<W>().is_empty(),
            "未启动工作流 `{}`，实际记录：{:?}",
            type_name::<W>(),
            self.names()
        );
        self
    }

    #[track_caller]
    pub fn assert_started_times<W: Workflow>(&self, expected: usize) -> &Self {
        assert_eq!(
            self.started::<W>().len(),
            expected,
            "工作流 `{}` 启动次数不符，实际记录：{:?}",
            type_name::<W>(),
            self.names()
        );
        self
    }

    #[track_caller]
    pub fn assert_started_where<W: Workflow>(&self, predicate: impl Fn(&W) -> bool) -> &Self {
        assert!(
            self.started::<W>().iter().any(predicate),
            "未启动符合条件的工作流 `{}`，实际记录：{:?}",
            type_name::<W>(),
            self.names()
        );
        self
    }

    #[track_caller]
    pub fn assert_nothing_started(&self) -> &Self {
        let names = self.names();
        assert!(names.is_empty(), "实际启动了工作流：{names:?}");
        self
    }

    fn names(&self) -> Vec<String> {
        self.recording
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|start| format!("{} on {}:{}", start.workflow, start.connection, start.queue))
            .collect()
    }
}

impl fmt::Debug for WorkflowFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkflowFake")
            .field("started", &self.names())
            .finish()
    }
}

impl Drop for WorkflowFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

#[derive(Default)]
pub(super) struct Fakes(Mutex<Vec<Arc<Recording>>>);

fn stack() -> Result<Arc<Fakes>> {
    let container = current_container().ok_or_else(|| fail("缺少工作流应用上下文"))?;
    Ok(container.make::<Fakes>()?)
}

pub(super) fn active() -> Result<Option<Arc<Recording>>> {
    let stack = stack()?;
    let recording = stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .last()
        .cloned();
    Ok(recording)
}

#[derive(Default)]
pub(super) struct Recording(Mutex<Vec<Start>>);

struct Start {
    workflow: &'static str,
    input: serde_json::Value,
    rows: crate::queue::__queueable::ModelRows,
    connection: String,
    queue: String,
}

impl Recording {
    pub(super) fn record(
        &self,
        workflow: &'static str,
        input: serde_json::Value,
        rows: crate::queue::__queueable::ModelRows,
        connection: String,
        queue: String,
    ) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Start {
                workflow,
                input,
                rows,
                connection,
                queue,
            });
    }
}
