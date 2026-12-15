//! 在测试进程内推进持久化工作流。
// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。

use std::{
    collections::HashMap,
    fmt,
    future::IntoFuture,
    sync::{Mutex, MutexGuard, PoisonError},
};

use futures_util::future::BoxFuture;
use serde::Serialize;
use serde_json::Value;

use crate::{
    Application,
    queue::QueueFacade,
    workflow::{
        self, RunId, RunInfo, Status, StepInfo, Token, Workflow,
        store::{Created, Delivery, EntryStatus, Kind, NewRun},
    },
};

/// 在测试进程中运行工作流，直到持久化运行终止或暂停。
pub trait RunsWorkflows {
    fn workflow<W: Workflow>(&self, workflow: W) -> TestWorkflow<W>;
}

impl RunsWorkflows for Application {
    fn workflow<W: Workflow>(&self, workflow: W) -> TestWorkflow<W> {
        TestWorkflow {
            application: self.share(),
            workflow,
            replacements: HashMap::new(),
            tokens: Vec::new(),
        }
    }
}

/// 等待后保存并推进工作流，无需派发 Queue 任务。
#[must_use = "必须等待测试工作流才能执行"]
pub struct TestWorkflow<W> {
    application: Application,
    workflow: W,
    replacements: HashMap<String, String>,
    tokens: Vec<String>,
}

impl<W> fmt::Debug for TestWorkflow<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestWorkflow").finish_non_exhaustive()
    }
}

impl<W: Workflow> TestWorkflow<W> {
    /// 使用事先指定的步骤输出，跳过该步骤的业务操作。
    #[track_caller]
    pub fn with_step(mut self, name: impl Into<String>, output: impl Serialize) -> Self {
        let output = serde_json::to_string(&output).expect("替换步骤输出序列化失败");
        self.replacements.insert(name.into(), output);
        self
    }

    /// 在启动时领取 token，允许提前提交恢复值。
    pub fn claim(mut self, token: impl AsRef<str>) -> Self {
        self.tokens.push(token.as_ref().to_owned());
        self
    }

    async fn start(self) -> TestRun {
        let Self {
            mut application,
            workflow,
            replacements,
            tokens,
        } = self;
        application.boot().await.expect("测试应用启动失败");
        let id = application
            .scope(async move {
                workflow::__Registration::find(W::NAME).expect("工作流未注册");
                let connection = QueueFacade::connection(None).expect("工作流队列连接不可用");
                let queue = W::queue()
                    .unwrap_or_else(|| connection.default_queue())
                    .to_owned();
                let id = RunId::generate();
                let mut run = NewRun::__starting(
                    id,
                    W::NAME.to_owned(),
                    crate::queue::__queueable::store(
                        "workflow",
                        W::NAME,
                        &workflow,
                        &mut crate::queue::__queueable::ModelRows::new(),
                    )
                    .expect("工作流输入序列化失败")
                    .to_string(),
                    workflow::encode_context(
                        crate::log::context::Context::repository()
                            .expect("工作流上下文不可用")
                            .as_ref(),
                    )
                    .expect("工作流上下文序列化失败"),
                    (connection.get_connection_name(), queue),
                    workflow::now(),
                );
                run.tokens = tokens;
                match workflow::store()
                    .await
                    .expect("工作流存储不可用")
                    .create(run)
                    .await
                {
                    Ok(Created::Saved) => {}
                    Ok(Created::Taken { token, owner }) => {
                        panic!("工作流 token `{token}` 已被运行 {owner} 占用")
                    }
                    Ok(result) => panic!("无法创建工作流运行：{result:?}"),
                    Err(error) => panic!("无法创建工作流运行：{error}"),
                }
                id
            })
            .await;
        let run = TestRun {
            application,
            id,
            replacements,
            info: Mutex::new(None),
        };
        run.advance().await;
        run
    }
}

impl<W: Workflow> IntoFuture for TestWorkflow<W> {
    type Output = TestRun;
    type IntoFuture = BoxFuture<'static, TestRun>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.start())
    }
}

/// 持有测试运行的最新持久化快照，可推进、恢复并断言状态。
pub struct TestRun {
    application: Application,
    id: RunId,
    replacements: HashMap<String, String>,
    info: Mutex<Option<RunInfo>>,
}

impl fmt::Debug for TestRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state();
        let Some(info) = state.as_ref() else {
            return write!(f, "运行 {} 已从存储中删除", self.id);
        };
        write!(
            f,
            "工作流 `{}` 的运行 {} 状态为 {}",
            info.workflow(),
            info.id(),
            info.status()
        )?;
        if let Some(error) = info.error() {
            write!(f, "：{error}")?;
        }
        for step in info.steps() {
            write!(
                f,
                "\n  {} `{}` {}",
                step.kind().as_str(),
                step.name(),
                step.status().as_str()
            )?;
            if step.kind() == Kind::Step {
                write!(f, "，尝试 {} 次", step.tries())?;
            }
            if let Some(error) = step.error() {
                write!(f, "：{error}")?;
            }
        }
        Ok(())
    }
}

impl TestRun {
    pub const fn id(&self) -> RunId {
        self.id
    }

    pub fn info(&self) -> Option<RunInfo> {
        self.state().clone()
    }

    fn state(&self) -> MutexGuard<'_, Option<RunInfo>> {
        self.info.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 在当前应用时间推进工作流一次。
    pub async fn advance(&self) -> &Self {
        let id = self.id;
        let replacements = self.replacements.clone();
        let info = self
            .application
            .scope(async move {
                workflow::advance(id, replacements)
                    .await
                    .expect("工作流运行推进失败");
                workflow::find(id).await.expect("工作流运行读取失败")
            })
            .await;
        *self.state() = info;
        self
    }

    /// 提交类型化恢复值并推进运行。
    pub async fn resume<T: Serialize>(&self, token: impl Into<Token<T>>, value: T) -> &Self {
        let token = String::from(token.into());
        let value = serde_json::to_string(&value).expect("工作流恢复值序列化失败");
        let id = self.id;
        self.application
            .scope(async move {
                let delivery = workflow::store()
                    .await
                    .expect("工作流存储不可用")
                    .resume(&token, value)
                    .await
                    .expect("工作流 token 恢复失败");
                match delivery {
                    Delivery::Due(owner) | Delivery::Queued(owner) if owner == id => {}
                    Delivery::Due(owner) | Delivery::Queued(owner) => {
                        panic!("工作流 token `{token}` 属于运行 {owner}，当前运行 {id}")
                    }
                    _ => panic!(
                        "运行 {id} 未持有 token `{token}`，可以在启动时使用 claim() 提前领取"
                    ),
                }
            })
            .await;
        self.advance().await
    }

    fn read<T>(&self, read: impl FnOnce(&RunInfo) -> T) -> T {
        let info = self
            .info()
            .unwrap_or_else(|| panic!("工作流运行 {} 已从存储中删除", self.id));
        read(&info)
    }

    fn status(&self) -> Status {
        self.read(RunInfo::status)
    }

    fn step(&self, name: &str) -> Option<StepInfo> {
        self.read(|info| {
            info.steps()
                .iter()
                .find(|step| step.kind() == Kind::Step && step.name() == name)
                .cloned()
        })
    }

    #[track_caller]
    pub fn assert_completed(&self) -> &Self {
        assert_eq!(self.status(), Status::Completed, "工作流未完成\n{self:?}");
        self
    }

    #[track_caller]
    pub fn assert_completed_with(&self, expected: impl Serialize) -> &Self {
        self.assert_completed();
        let expected = serde_json::to_value(expected).expect("预期输出序列化失败");
        let output: Option<Value> =
            self.read(|info| info.output().expect("工作流输出不是有效 JSON"));
        assert_eq!(output, Some(expected), "工作流返回值不符");
        self
    }

    #[track_caller]
    pub fn assert_failed(&self) -> &Self {
        assert_eq!(self.status(), Status::Failed, "工作流未失败\n{self:?}");
        self
    }

    #[track_caller]
    pub fn assert_failed_with(&self, message: &str) -> &Self {
        self.assert_failed();
        let error = self.read(|info| info.error().unwrap_or_default().to_owned());
        assert!(
            error.contains(message),
            "工作流错误 `{error}` 不包含 `{message}`"
        );
        self
    }

    #[track_caller]
    pub fn assert_sleeping(&self) -> &Self {
        let sleeping = self.read(|info| {
            info.status() == Status::Waiting
                && info
                    .steps()
                    .iter()
                    .any(|step| step.kind() == Kind::Sleep && step.status() == EntryStatus::Pending)
        });
        assert!(sleeping, "工作流未休眠\n{self:?}");
        self
    }

    #[track_caller]
    pub fn assert_waiting_for(&self, token: impl AsRef<str>) -> &Self {
        let token = token.as_ref();
        let waiting = self.read(|info| {
            info.status() == Status::Waiting && info.waiting_for().any(|wait| wait == token)
        });
        assert!(waiting, "工作流未等待 `{token}`\n{self:?}");
        self
    }

    #[track_caller]
    pub fn assert_retrying(&self, name: &str) -> &Self {
        let retrying = self.status() == Status::Waiting
            && self
                .step(name)
                .is_some_and(|step| step.status() == EntryStatus::Pending);
        assert!(retrying, "步骤 `{name}` 未等待重试\n{self:?}");
        self
    }

    #[track_caller]
    pub fn assert_step_ran(&self, name: &str) -> &Self {
        assert!(
            self.step(name)
                .is_some_and(|step| step.status() == EntryStatus::Completed),
            "步骤 `{name}` 未完成\n{self:?}"
        );
        self
    }

    #[track_caller]
    pub fn assert_step_not_ran(&self, name: &str) -> &Self {
        assert!(
            self.step(name).is_none(),
            "步骤 `{name}` 已尝试执行\n{self:?}"
        );
        self
    }

    #[track_caller]
    pub fn assert_step_tries(&self, name: &str, count: u32) -> &Self {
        let tries = self.step(name).map_or(0, |step| step.tries());
        assert_eq!(tries, count, "步骤 `{name}` 的执行次数不符\n{self:?}");
        self
    }
}
