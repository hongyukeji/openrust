//! 定义由应用发现并交给 Artisan 执行的计划任务。

use crate::contracts::config::Repository;

pub use crate::console::scheduling::{
    FilterResult, Schedule, TaskInfo, TaskOutput, TaskResult, Weekday,
};
#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::schedule_tasks as tasks;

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
