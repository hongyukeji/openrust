//! 定义由应用发现并交给 Artisan 执行的计划任务。

use crate::contracts::config::Repository;

pub use crate::console::scheduling::{
    Event as Task, FilterResult, Schedule, TaskInfo, TaskOutput, TaskResult, Weekday,
};
#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::schedule_tasks as tasks;

/// 调度运行器通过类型化事件分发器发出的生命周期事件。
pub mod events {
    use super::{TaskInfo, TaskResult};

    #[derive(Clone, Debug)]
    #[non_exhaustive]
    pub struct ScheduledTaskStarting {
        pub task: TaskInfo,
    }

    #[derive(Clone, Debug)]
    #[non_exhaustive]
    pub struct ScheduledTaskSkipped {
        pub task: TaskInfo,
    }

    #[derive(Clone, Debug)]
    #[non_exhaustive]
    pub struct ScheduledTaskFinished {
        pub result: TaskResult,
    }

    #[derive(Clone, Debug)]
    #[non_exhaustive]
    pub struct ScheduledTaskFailed {
        pub result: TaskResult,
    }
}

#[doc(hidden)]
pub struct __Registration {
    pub crate_name: &'static str,
    pub name: fn() -> &'static str,
    pub define: fn(&mut Schedule, &dyn Repository),
}

inventory::collect!(__Registration);

pub(crate) fn discover(schedule: &mut Schedule, crates: &[&str], config: &dyn Repository) {
    let mut entries: Vec<_> = inventory::iter::<__Registration>
        .into_iter()
        .filter_map(|entry| {
            let index = crates.iter().position(|name| *name == entry.crate_name)?;
            Some((index, entry))
        })
        .collect();
    entries.sort_unstable_by_key(|(index, entry)| (*index, (entry.name)()));
    for (_, entry) in entries {
        (entry.define)(schedule, config);
    }
}
