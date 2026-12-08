//! 持久化工作流。

mod drivers;
mod erased_store;
mod id;
mod service_provider;
pub mod store;
mod tables;

pub(crate) use service_provider::WorkflowServiceProvider;

pub use drivers::{Drivers, StoreDefinition, StoreManager, store};
pub use erased_store::ErasedStore;
pub use id::{RunId, Status};
pub use tables::WorkflowTables;

/// 在应用迁移中注册默认的工作流存储表。
#[macro_export]
macro_rules! workflow_tables {
    () => {
        pub use $crate::workflow::WorkflowTables as Definition;
    };
}

pub use crate::workflow_tables as tables;
