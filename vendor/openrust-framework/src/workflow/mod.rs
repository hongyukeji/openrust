//! 持久化工作流。

pub(crate) mod commands;
mod drivers;
mod erased_store;
pub mod events;
mod id;
mod info;
mod operations;
mod service_provider;
pub mod store;
mod tables;
mod token;

pub(crate) use service_provider::WorkflowServiceProvider;

pub use drivers::{Drivers, StoreDefinition, StoreManager, store};
pub use erased_store::ErasedStore;
pub use id::{RunId, Status};
pub use info::{RunInfo, StepInfo};
pub use operations::{PendingCancel, cancel, find, waiting_for};
pub use tables::WorkflowTables;
pub use token::Token;

/// 在应用迁移中注册默认的工作流存储表。
#[macro_export]
macro_rules! workflow_tables {
    () => {
        pub use $crate::workflow::WorkflowTables as Definition;
    };
}

pub use crate::workflow_tables as tables;
