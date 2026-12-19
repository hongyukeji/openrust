//! 持久化工作流。

mod advance;
pub(crate) mod commands;
mod drivers;
mod erased_store;
pub mod events;
mod fake;
mod id;
mod info;
mod operations;
mod registration;
mod run;
mod service_provider;
mod start;
pub mod store;
mod tables;
mod token;
mod url;

pub(crate) use service_provider::WorkflowServiceProvider;

#[doc(hidden)]
pub use advance::{Advanced, advance, encode_context, now};
pub use drivers::{Drivers, StoreDefinition, StoreManager, store};
#[doc(hidden)]
pub use drivers::{Factories, Manager};
pub use erased_store::ErasedStore;
pub use fake::{WorkflowFake, fake};
pub use id::{RunId, Status};
pub use info::{RunInfo, StepInfo};
#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::workflow;
pub use operations::{PendingCancel, Resumed, cancel, find, resume, waiting_for};
pub use registration::{__Registration, Workflow};
#[doc(hidden)]
pub use registration::{__WorkflowResult, __resolve_dependency};
pub use run::{
    CurrentStep, Inbox, Run, Sleep, Step, StepFailed, TimedWait, Wait, current_step, fatal,
    retry_after,
};
pub use start::{PendingStart, Started};
pub use store::DatabaseStore;
pub use tables::{WorkflowArchiveTable, WorkflowTables};
pub use token::Token;
#[doc(hidden)]
pub use url::TakesResume;
#[doc(hidden)]
pub use url::routes;
pub use url::{Resume, ResumeUrl, resume_url, webhook_url};

/// 在应用迁移中注册默认的工作流存储表。
#[macro_export]
macro_rules! workflow_tables {
    () => {
        pub use $crate::workflow::WorkflowTables as Definition;
    };
}

pub use crate::workflow_tables as tables;
