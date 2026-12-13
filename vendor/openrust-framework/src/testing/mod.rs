//! Application fixtures for Cargo integration tests.

use std::{
    panic::{AssertUnwindSafe, resume_unwind},
    sync::Arc,
};

use crate::contracts::{container::Container as _, foundation::Application as _};
use futures_util::FutureExt as _;

mod app;
mod assertable_json;
mod auth_assertions;
mod body_capture;
mod command;
mod database;
mod database_assertions;
mod database_migrations;
mod database_truncation;
pub(crate) mod exception_handler_fake;
mod facade_spy;
pub(crate) use exception_handler_fake::captures_test_response;
pub use exception_handler_fake::{ExceptionHandlerFake, ExceptionType};
pub mod json;
mod json_assertions;
mod redirect_assertions;
mod refresh_database;
mod server_test_slot;
mod sqlite_test_slot;
mod test_slot_baseline;
mod test_slot_lease;
pub(crate) use refresh_database::{RefreshDatabase, TestSeeder, TestSeeders};
mod request;
mod request_cookies;
pub(crate) use request_cookies::PlaintextRequestCookies;
mod request_dispatch;
mod response;
mod response_metadata;
mod session_assertions;
mod time;
mod view_data;
mod workflow;

pub use crate::queue::test_run::{RunsJobs, TestCallback, TestJob, TestJobResult};
pub use app::{ResponseCaptureOptions, TestApp};
pub use assertable_json::PhpAssertableJson;
pub use command::{MakesConsoleRequests, TestCommand, TestCommandResult};
pub use database::RefreshDatabaseOptions;
pub use database_assertions::{DatabaseAssertion, InteractsWithDatabase};
pub use database_migrations::DatabaseMigrationsOptions;
pub use database_truncation::{DatabaseTruncationOptions, DatabaseTruncationTables};
pub use facade_spy::{FacadeSpy, ReceivedCalls};
pub use json::AssertableJson;
pub use redirect_assertions::RedirectRoute;
#[doc(hidden)]
pub use redirect_assertions::{ByHandler, ByName};
pub(crate) use request::TestSessionSeed;
pub use request::{MakesHttpRequests, TestRequest};
pub use response::{ContentValues, ResponseTextExpectation, TestResponse};
pub use response_metadata::{ResponseOffset, ViewExpectation};
pub use session_assertions::SessionExpectation;
pub use time::Wormhole;
pub use view_data::ViewDataKey;
pub use workflow::{RunsWorkflows, TestRun, TestWorkflow};

#[doc(hidden)]
pub fn __run<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("无法建立测试运行时")
        .block_on(future)
}

#[doc(hidden)]
pub async fn __with_application<T>(
    mut application: crate::Application,
    test_name: &str,
    run: impl AsyncFnOnce(crate::Application) -> T,
) -> T {
    application.use_testing_environment();
    application
        .container()
        .instance(Arc::new(TestFakerSeed::from_name(test_name)))
        .unwrap_or_else(|error| panic!("设置测试数据随机种子失败：{error}"));
    let work = Box::pin(async {
        application
            .boot()
            .await
            .unwrap_or_else(|error| panic!("测试应用启动失败：{error}"));
        let test = run(application.share());
        application
            .scope(RefreshDatabase::run(&application, test))
            .await
            .unwrap_or_else(|error| panic!("测试数据库事务失败：{error}"))
    });
    let result = AssertUnwindSafe(work).catch_unwind().await;
    let cleanup = RefreshDatabase::release(&application).await;
    if result.is_err()
        && let Err(error) = &cleanup
    {
        eprintln!("回收测试库失败：{error}");
    }
    let value = result.unwrap_or_else(|panic| resume_unwind(panic));
    cleanup.unwrap_or_else(|error| panic!("回收测试库失败：{error}"));
    value
}

pub(crate) struct TestFakerSeed(pub(crate) u64);

impl TestFakerSeed {
    fn from_name(name: &str) -> Self {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in name.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        Self(hash)
    }
}

mod without_exception_handling;

pub(crate) mod parallel;
pub use parallel::{
    ParallelOptionsResolver, ParallelTestError, ParallelTestFuture, ParallelTesting,
    ParallelTestingFacade, ParallelTokenResolver,
};

/// 应用测试常用的类型与宏。
pub mod prelude {
    pub use super::{
        InteractsWithDatabase, MakesConsoleRequests, MakesHttpRequests, RunsJobs, RunsWorkflows,
        TestApp, TestCommand, TestCommandResult, TestRequest, TestResponse,
    };
    pub use crate::prelude::*;
    pub use crate::queue::Job as _;
    pub use serde_json::json;
}
