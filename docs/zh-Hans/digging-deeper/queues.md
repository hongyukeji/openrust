# 队列

## 生成任务类型 {#generating-job-classes}

`Queueable` 任务、事件或工作流中的模型来自其默认连接以外的具名连接时，载荷会保存连接名和主键。Worker 从各自的来源连接重新读取模型。来自默认连接的模型按主键保存。模型列表保留顺序和重复项，并跳过缺失记录。

在派生 `Queueable` 的输入结构体的固有 impl 上使用 `#[openrust::queue::job]` 声明任务。等待 `dispatch()` 入队并取得 `JobId`，或者等待 `dispatch_sync()` 通过同步队列执行。异步处理方法可接收 `Inject<T>`、`Section<T>` 和 `&Attempt`。当前属性支持 `name`、`queue`、`tries`、`max_errors`、`backoff`、`timeout`、`retry_for` 及 `fail_when_missing_models`。

使用 `debounce_for` 延迟派发，并按去抖 ID 保留最新任务。定义 `debounce_id(&self)` 区分记录，使用 `max_wait` 限制等待窗口。显式派发延迟优先，同步任务跳过去抖。处理器开始执行时重置等待窗口，中间件在进入处理器前释放任务时保留该窗口。

`max_wait` 按首次派发的应用时钟计算，支持 `500.milliseconds()` 等亚秒时长。达到期限后的首次派发不再额外等待。旧任务进入处理器或派发失败时，不能清除新任务已接管的记录。自定义缓存驱动需支持 `compare_and_swap`，并以零 TTL 表示条件删除。跨进程使用时，派发端和 Worker 需要共享缓存。

入队返回错误时，派发端会在仍持有防抖记录的情况下尝试恢复前一条任务的 UUID 和等待窗口。缓存与队列不共享事务。若连接在写入后断开，任务仍可能已经入队，处理器应按业务键去重。

Worker 只在缓存中存在另一个有效的任务 UUID 时跳过当前任务。默认情况下，通用队列读缓存失败时记录警告并继续执行；搜索同步遇到缓存服务错误时交由队列重试。

若默认 Redis 副本可能返回旧标识，在所有派发端和 Worker 同时设置 `QUEUE_DEBOUNCE_STORE=database` 和 `QUEUE_DEBOUNCE_FAIL_CLOSED=true`，并先迁移数据库缓存表。防抖 UUID 和等待窗口将通过指定缓存仓储读写，内建数据库仓储从写库读取。未指定仓储时沿用默认缓存。切换前先排空旧任务；已有键不会迁移，过期或清空指定仓储仍会丢失记录。

若队列先于缓存恢复时不能执行归属不明的任务，请在所有 Worker 设置 `QUEUE_DEBOUNCE_FAIL_CLOSED=true`。普通与隔离 Worker 在防抖标识缺失、无效或不可读时均按异常重试，不执行处理器或推进任务链。重试会消耗尝试次数；如果缓存已永久丢失或键已过期，须先按业务记录核对最新任务，再处置失败任务。此选项不能识别副本返回的过时但格式有效的 UUID。

派发端也开启严格模式后，入队前先写待确认标记，成功后才公布 UUID。相同键的派发者和 Worker 遇到待确认标记会短暂等待，约两秒仍未确认则报错。升级时先更新全部 Worker，再更新派发端。进程中断后，请暂停该键的派发，按权威业务记录和队列核对最新任务，再调用 `openrust::queue::recover_debounce_owner(&job, id).await?`。它只补回缺失的标识或确认同一任务的待定标记；已有相同标识也返回 `true`。返回 `false` 时重新核对，不要覆盖其他任务。此操作不派发任务，也不恢复已丢失的等待窗口。

队列服务启动时会检查默认连接、数据库队列表名、批次表名，以及使用 `database-uuids` 时的失败任务表名。表名支持 `table` 或 `schema.table`。任务名称在任务中必须唯一，回调名称在回调中必须唯一。遇到冲突可通过 `#[queue::job(name = "reports.export")]` 或 `#[queue::callback(name = "reports.finished")]` 指定名称。

启动前可将 `&openrust::config::queue::Queue` 传给 `openrust::queue::validate` 检查类型化配置。默认连接必须列在 `connections` 中，选用 `sync` 时也要声明。应用完全未配置队列时仍使用 `sync`。可在 `booted` 中更新队列配置或注册自定义驱动。回调执行完毕后，应用会核对最终配置和驱动注册情况，检查过程不会连接后端。注册名为 `database` 的自定义驱动时，由它的工厂读取配置中的 `table` 值。配置错误会阻止 HTTP、Artisan 和 Worker 启动。

类型化任务派发先解析连接和队列，再登记提交后回调。连接不存在时，派发会立即报错。事务内可以先取得任务 ID，最外层事务提交后，Worker 和队列替身才能看到任务。回滚到保存点会丢弃该保存点之后登记的任务。`queue::dispatch_sync` 立即执行，使用同一数据库连接的写入会参与当前事务。

调度器每次运行时借用已注册的任务，编码输入并选定派发目标，任务无需实现 `Clone`。修改默认连接会影响下一轮调度。已经发起、尚未执行的派发仍使用本轮选定的应用和目标。

使用 `queue::bulk((first, second)).on_connection("database").on_queue("emails").await?` 派发独立任务，按输入顺序取得任务 ID。省略 `on_queue` 时保留各任务的队列。可传入单个任务、任务元组或迭代器，不能传入批次，也不会创建批次记录。事务提交后才派发，回滚时不派发。即使在同一分组内，部分任务也可能在报错前已经入队。重试前应先核对已接收的任务。

使用数据库或 Redis 队列时，在事务中等待类型化任务派发或 `queue::bulk` 会保存当时的公开和隐藏日志上下文。事务中随后修改或新增的字段不会传给这些任务。隐藏字段也会随任务传输，请勿在其中存放凭据。

使用 `queue::chain((first, second)).then(more).await?` 派发类型化任务链。支持单个任务、任务元组和同类型任务的迭代器，可通过 `on_connection`、`on_queue` 选择链的连接和队列，并使用 `delay` 延迟首任务。后续去抖任务在前一任务成功后登记等待窗口。被替代的任务停止所属链。

应用测试中持有 `let fake = queue::fake();` 即可记录类型化任务派发。使用 `assert_pushed::<Job>()`、`assert_pushed_where::<Job>(...)`、`assert_pushed_times::<Job>(count)` 和 `assert_chained::<(First, Second)>()` 检查记录及路由。替身保留派发时的模型快照，事务内派发在提交后记录，释放替身后恢复上一层替身或真实队列。使用 `only::<Job>()` 和 `except::<Job>()` 选择记录的任务类型。

导入 `openrust::testing::RunsJobs` 后，使用 `app.job(job).attempt(2).await` 执行单次任务尝试，通过 `assert_succeeded`、`assert_released_after`、`assert_deleted` 或 `assert_failed` 断言结果。`in_batch()` 可检查批次任务追加及取消，`chain()` 可检查任务链修改。测试会恢复模型并运行中间件，且不会派发后续任务或调用失败钩子。使用 `app.callback(callback).then().await?`、`catch(error)` 或 `finally()` 执行回调，并可配置测试批次的任务计数及取消状态。

缺少必需模型且启用 `fail_when_missing_models` 时，单次执行应使用 `assert_failed_with::<queue::MissingModels>()` 替代 `QueueError` 断言。对 `error()` 中的错误向下转型后可读取 `model()` 和 `keys()`。默认删除策略使用 `assert_deleted()`。

类型化任务恢复缺行时，`QueueError::MissingModels` 携带模型名和主键。旧式任务和子进程返回的未注册模型仍需处理 `MissingModel(String)`。

模型列表格式错误或字节主键无效时，任务在查询模型前解码失败。错误会指出字段名，Worker 不会重试该载荷。

同一次任务执行中多次调用 `release`、`delete` 或 `fail`，且处理器返回 `Ok(())` 时，以最后一次请求为准。例如先调用 `fail` 再调用 `delete`，最终会删除任务。

链内批次在 `names()` 和断言诊断中均显示为 `batch`。请用 `batch(index)` 读取批次，`get::<J>(index)` 在该位置返回 `None`。

`assert_chained` 失败时会列出以预期任务开头的实际任务链，只显示任务名，不输出载荷。

使用 `queue::fake()` 时，`find_batch(id)` 的总数包含链上的每个任务。执行 `cancel_batch(id)` 后，重新查询批次即可读取取消时间，先前取得的快照不会改变。

批次计数字段和 `processed_jobs()` 由 `u32` 改为 `u64`。隔离回调支持完整范围，持久化计数仍须符合数据库有符号 32 位整数列的范围。

批次 JSON 改用下划线字段名：`total_jobs`、`pending_jobs`、`failed_jobs`、`processed_jobs`、`created_at`、`cancelled_at` 和 `finished_at`。未命名批次的 `name` 为 `null`，不再输出内部 `options`。`progress()` 返回 `u8` 百分比。

`app.job()` 使用默认连接名，不解析投递驱动。单次执行使用任务声明的队列，未声明时使用 `default`，不读取连接配置中的队列名。

`chain()` 和 `added_to_batch()` 记录本次尝试提出的操作，即使任务自行释放或返回错误也可断言。它们不能证明已投递。Worker 不会在释放或失败时提交这些追加操作。

处理方法可调用 `Attempt::prepend_to_chain` 或 `Attempt::append_to_chain`，传入单个类型化任务、元组或迭代器。前置任务保留传入顺序。新增步骤在本次尝试成功或显式删除自己时加入任务链，编码失败会使本次尝试进入终态失败。

类型化批次的 Worker 在确认预约前持久化成员结算，并在派发后续任务前记录新增链成员及后续任务。若 Worker 在该事务提交后退出，后续预约将确认已结算成员或继续派发已记录的后续任务，无需再次运行已完成的处理方法。

使用 `queue::chain(first).catch(callback).await?` 登记终态失败回调。在派生 `Queueable` 的输入类型的 impl 上使用 `#[openrust::queue::callback]`，定义异步 `catch(self, error: &openrust::Error)` 方法，也可声明接收自有捕获参数和错误引用的异步函数。Worker 执行回调时从数据库恢复模型字段，模型缺失默认跳过回调。

使用 `queue::batch([first, second]).name("Import").then(callback).await?` 创建类型化批次。等待后返回 `BatchId`，使用 `queue::find_batch(id).await?` 查询持久化进度。批次支持类型化 `then`、`catch` 和 `finally` 回调。数据库事务内的派发等待事务提交。

`QueueFake` 独立于任务类型选择记录批次。使用 `assert_batched`、`assert_batch_count` 和 `assert_nothing_batched` 检查批次，`PushedBatch` 提供任务、链步骤、路由及回调。`JobList::batch` 读取嵌套批次，`Pushed::chain_catch` 读取链失败回调，`CallbackList::get::<C>(index)` 使用派发时的模型快照恢复回调。替身有效期间，`queue::find_batch` 和 `queue::cancel_batch` 支持已记录的批次。

类型化批次可包含独立任务和任务链。使用 `queue::batch((first, queue::chain((second, third))))` 使第一个任务独立运行，另外两个依次执行。批次中的任务链不能指定首任务延迟。

批次也可作为任务链的一个步骤。使用 `queue::chain(first).then(queue::batch([second, third])).then(last)`，批次完成后继续任务链。以批次开始的任务链返回 `ChainDispatched::Batch(id)`，且不能设置首步骤延迟。

父批次的任务链可以包含子批次。子批次在父批次中计为一个成员，并在子批次完成后结算。

终态成员在结算事务中一并记录待执行回调及批次后续步骤。Worker 退出后，后续预约恢复剩余回调及续步。每个回调返回后才确认完成，因此在确认前中断的回调可能再次执行。外部副作用应具备幂等性。

子批次因成员失败而取消时，在其成员完成结算后，父批次将子批次步骤结算为失败，并保留错误消息供父批次失败回调使用。

批次成员失败时会取消批次并停止外层任务链，除非批次允许失败。外层任务链的失败回调收到原始任务错误。手动取消的批次在成员结算后停止剩余任务链。

运行中的任务可使用 `Attempt::batch_id` 获取批次 ID，并通过 `Attempt::add_to_batch` 在成功完成时加入类型化任务或任务链。释放本次尝试时舍弃新增成员。`Attempt::cancel_batch` 在尝试结束时请求取消批次，包括释放的尝试。

定义同步 `middleware(&self)` 方法，根据恢复后的任务数据选择中间件。可返回 `Middleware`、元组、可选中间件或 `MiddlewareGroup`。首个中间件通过 `Next::run().await` 包装后续中间件和处理方法。 在返回 `openrust::Result<()>` 的异步函数上使用 `#[openrust::queue::middleware]`。服务、配置分区与 `&Attempt` 位于 `Next` 前，拥有所有权的构造参数位于其后。

Artisan 在 `app/jobs` 下生成任务模块。队列任务携带可序列化数据并注册 Worker 所需的处理器。用 `--sync` 生成的任务在等待其 `dispatch` Future 时直接执行。`--test` 生成配套功能测试，`--force` 覆盖现有文件。

```sh
./artisan make:job SendReport --test
./artisan make:job LocalReport --sync
```

在应用中声明生成的模块，在服务提供者的 `boot` 方法调用 `register_jobs`。示例先执行本地任务，再派发队列任务。

```rust
use crate::app::jobs::{local_report::LocalReport, send_report::SendReport};
use openrust::queue::{DispatchResult, QueueResult};

fn register_jobs() -> QueueResult<()> {
    SendReport::register()
}

async fn dispatch_reports() -> QueueResult<DispatchResult> {
    LocalReport.dispatch().await?;
    SendReport.dispatch().await
}
```

通过 `--batched` 生成可加入批次的任务。同时传入 `--sync` 时，Artisan 选择批次队列模板。

```sh
./artisan make:job BatchReport --batched --test
```

声明模块，并在服务提供者的 `boot` 方法调用 `BatchReport::register()`。生成的处理器跳过已取消的批次，`handle` 接收可选的批次 ID。

```rust
use crate::app::jobs::batch_report::BatchReport;
use openrust::{bus::Batch, queue::QueueResult, support::facades::Bus};

async fn dispatch_batch() -> QueueResult<Batch> {
    Bus::batch([BatchReport.payload()?, BatchReport.payload()?])
        .name("monthly reports")
        .on_queue("reports")
        .dispatch()
        .await
}
```

## 创建与派发任务

应用启动时通过 `QueueManager::register` 或 `Queue::register` 登记稳定的任务名。`JobHandler` 从 `Payload` 读取 JSON 数据，并通过 `JobContext` 获取连接、队列和尝试次数。使用 `Queue::dispatch` 将任务发送到已配置的连接。

```rust
use openrust::{
    queue::{DispatchOptions, DispatchResult, Payload, QueueResult},
    support::facades::Queue,
};

async fn dispatch_email(user_id: u64, connection: &str) -> QueueResult<DispatchResult> {
    let payload = Payload::new("emails.send", serde_json::json!({ "user_id": user_id }))?;
    let options = DispatchOptions {
        connection: Some(connection.into()),
        ..Default::default()
    };
    Queue::dispatch(payload, options, None).await
}
```

导入 `openrust::time::ToSpan`，使用 `DispatchOptions::default().delay(5.minutes())` 设定相对队列延迟。同一方法接受 `Timestamp` 或 `ZonedDateTime` 以指定绝对时间。数据库队列按数据库时钟保存相对延迟，并保留绝对时间戳。

### 队列模型关系 {#queued-model-relationships}

单个模型用 `ModelIdentifier::capture`，集合用 `ModelCollectionIdentifier::capture`。在任务的 Serde 字段中声明模型类型，将标识写入 `Payload`。JSON 保存带类型的键、数据库连接名和已加载的关系路径。在已注册的处理器中调用 `restore`。模型查询走写连接、跳过全局作用域，然后补加载已登记的关系。用 `Model::named_relations` 登记这些路径。派发前的关系查询约束不会保留。

用 `without_relations` 省略已捕获的关系路径，模型的默认关系仍会加载。单个模型缺失时返回 `DatabaseError::ModelNotFound`，由处理器决定如何处理。集合跳过缺失行，保留载荷中的顺序和重复键。

模型类型由编译时的处理器确定。队列继续使用现有 JSON 格式，由 Rust 类型解析模型。

```rust
use openrust::{
    database::eloquent::{Collection, Model, ModelCollectionIdentifier},
    queue::{Payload, QueueError, QueueResult},
};

pub fn report_payload<M: Model>(models: &Collection<M>) -> QueueResult<Payload> {
    let ids = ModelCollectionIdentifier::capture(models).map_err(execution)?;
    Payload::new("reports.generate", ids)
}

pub async fn restore_report_models<M: Model>(
    payload: &Payload,
) -> QueueResult<Collection<M>> {
    let ids: ModelCollectionIdentifier<M> = serde_json::from_value(payload.data().clone())
        .map_err(|_| QueueError::InvalidPayload)?;
    ids.restore().await.map_err(execution)
}

fn execution(source: openrust::database::DatabaseError) -> QueueError {
    QueueError::execution(source)
}
```

用 `QueueError::execution(error)` 包装任务执行错误，`QueueError::backend(error)` 包装后端错误。两者保留原始源对象，不要求源错误实现 Clone 或序列化。克隆 QueueError 会共享该源对象；直接构造变体时，source 字段接收 `Arc<dyn Error + Send + Sync>`。队列载荷格式保持不变。

#### 模型缺失 {#ignoring-missing-models}

任务依赖某个模型时，调用 `ModelIdentifier::restore_for_job().await?`。模型缺失时默认立即将任务标记为失败。派发时调用 `Payload::delete_when_missing_models()` 可静默确认该任务。两种情况都会释放唯一任务锁。静默确认会将该成员记为批次成功，并停止其任务链。其他数据库错误沿用原有处理。

```rust
use openrust::{
    database::eloquent::{Model, ModelIdentifier},
    queue::{Payload, QueueError, QueueResult},
};

pub fn make_job<M: Model>(id: ModelIdentifier<M>) -> QueueResult<Payload> {
    Ok(Payload::new("reports.generate", id)?.delete_when_missing_models())
}

pub async fn restore_job_model<M: Model>(payload: &Payload) -> QueueResult<M> {
    let id: ModelIdentifier<M> = serde_json::from_value(payload.data().clone())
        .map_err(|_| QueueError::InvalidPayload)?;
    id.restore_for_job().await
}
```

#### 自定义 Pivot 模型 {#queued-custom-pivots}

在自定义模型的 `Model::queueable_pivots` 方法登记可恢复的关系。对每个生成该模型的关系返回 `relation.queueable_pivot()`，沿用同一套中间表、键和时间戳配置。捕获和恢复仍使用模型标识接口。有主键时保存主键，否则保存两端键，多态 Pivot 还保存类型鉴别值。Worker 先匹配编译时登记的关系，再查表。恢复后仍可用原表和关系键更新或删除该记录。

一个 Pivot 集合使用同一个关系定义。恢复返回数据库匹配的记录，跳过缺失行及重复标识。Pivot 集合恢复时不重放捕获的关系路径。

```rust
use openrust::database::eloquent::{Model, QueueablePivot, relations::BelongsToMany};

pub fn queueable_membership<U: Model, R: Model>() -> QueueablePivot {
    BelongsToMany::<U, R>::new("role_user", "user_id", "role_id", "id", "id")
        .queueable_pivot()
}
```

## Bus 派发 {#bus-dispatch}

用 `Bus::dispatch(payload, options, transaction)` 或 `dispatch_to_queue` 派发已登记的队列任务。`dispatch_sync` 使用同步队列，保留任务中间件和事件。`dispatch_now` 在当前进程经应用的 `pipe_through` 管道调用已登记处理器。`bulk` 接收载荷与选项对，按顺序返回结果，遇到第一个错误即停止。用 `Bus::map` 登记处理器，用 `has_command_handler` 或 `get_command_handler` 查询。

在 HTTP 请求内等待 `Bus::dispatch_after_response(payload, options)` 完成登记，任务在终止阶段同步执行。可在应用装配时用 `without_dispatching_after_responses` 切换为立即执行。持久队列的 Worker 根据已登记的名称解析编译后的处理器，并解码 JSON 载荷。

## 唯一任务 {#unique-jobs}

使用 `#[queue::job(unique)]` 按任务类型去重，或用 `#[queue::job(unique_for = 1.hours())]` 限制持锁时间。定义 `fn unique_id(&self) -> u32` 可按记录区分任务，返回值也可用其他实现 `Display` 的类型。两种选项只能选一个，且不能与 `debounce_for` 一起使用。`dispatch_sync()` 跳过去重。`queue::fake()` 在当前替身中独立去重。

底层处理器可在 `JobHandler::unique_job(&self, payload: &Payload) -> Option<UniqueJob>` 返回唯一策略。`id` 在已注册的任务名内标识任务。派发进程和 Worker 分开运行时，将 `via` 设为 `redis` 等共享缓存仓储。`for_seconds` 可指定锁租期。重复派发返回 `DispatchResult::Duplicate`。

默认策略在重试期间保留锁，在成功或最终失败时释放。设置 `until_processing: true` 可在处理器执行前释放。活动事务中的唯一任务在提交后取得锁，显式指定 `after_commit: false` 会返回错误。批次任务按批次派发规则处理。

## 连接与预约

应用骨架默认使用 `QUEUE_CONNECTION=database`。运行 `./artisan migrate` 创建 `jobs` 表。`sync` 立即执行并返回处理结果，`database` 和 `redis` 将任务入队。连接可以配置默认队列和 `retry_after`。用 `Delay::For` 设置相对时长，或用 `Delay::Until` 指定绝对时间。

Redis 将正延迟和任务预约的截止时间向上取整到毫秒。零延迟的任务可以立即领取。

默认 `jobs` 表使用 `(queue, id)` 索引支持按序领取。在 PostgreSQL 上，Worker 会跳过其他 Worker 锁定的任务，用一条语句领取最早可执行且未锁定的任务。

持久化连接通过队列与任务契约提供 `pop`、`delete` 和 `release`。预约过期后，任务可以重新领取，旧句柄无法确认或释放新预约。Redis 的 `block_for` 单位为秒，`null` 立即返回，`0` 持续等待任务。

可通过 `DB_QUEUE_FAILED_CONNECTION` 和 `DB_QUEUE_FAILED_TABLE` 单独指定失败任务的连接和表，默认使用应用数据库和 `failed_jobs`。需要缩短 Redis 等待时间时，可将 `openrust::config::queue::RedisQueue::new().block_for(std::time::Duration::from_millis(250))` 包装为 `ConnectionConfig::Redis` 后序列化。整数形式的 `block_for` 仍以秒为单位。

### 注册自定义驱动 {#custom-queue-drivers}

需要异步初始化时，在 `with_services` 中用 `app.queue().extend("reports", |container, definition| async move { ... })` 注册工厂，返回实现 `openrust::contracts::queue::Queue` 的具体类型。应用在启动回调结束后检查驱动注册。首次队列操作在独立作用域内初始化连接，并发操作共享成功的初始化结果。工厂失败后，下次操作可重试。

检查异步驱动的 `clearable()` 能力或调用 `into_any()` 前，先用 `Queue::connection_async(Some("reports")).await?` 等待初始化并取得实际驱动。同步的 `Queue::connection` 可以在尚未连接后端时返回延迟初始化的句柄。

通过 `ConnectionConfig::custom("reports").queue("exports").settings(options)` 构建连接，加入 `openrust::config::queue::Queue`。在每个应用和 Worker 解析连接前调用 `services.queue().configure(config)`。用 `Queue::extend_typed` 或 `services.queue().extend` 注册工厂。通过 `definition.name()` 获取连接名、`definition.config()` 获取类型化配置、`definition.settings::<ReportOptions>()?` 借用原始对象。使用配置缓存时改用 `json_settings(options)?` 和 `definition.json_settings::<ReportOptions>()?`，通过 `definition.raw_config()` 读取原始 JSON。驱动名忽略 ASCII 大小写，连接名区分大小写。

在服务提供者中用 `Queue::extend("custom", connector)?` 注册连接工厂，再把 `config/queue.rs` 中命名连接的 `driver` 设为 `custom`。工厂接收应用容器、连接名和完整连接配置，并返回 `Arc<dyn openrust::contracts::queue::Queue>`。返回的连接名和默认队列需与配置一致。

连接按应用缓存。首次并发解析可能构建多个候选连接，因此工厂需要能安全重试。自定义队列驱动支持派发和预约。批次使用内置数据库、Redis、Beanstalkd 或 SQS 驱动。

对于连接和队列相同的连续普通任务，`queue::bulk` 先逐个发送 `JobQueueing`，再将整组交给驱动。默认的 `bulk` 按顺序调用 `push`，遇到第一个错误就停止。收到 `JobQueueing` 只能说明任务准备派发。

数据库和 Redis 驱动在写入成功后发送 `JobQueued`，其中包含驱动返回的任务 ID。此时监听器报错会记入日志，不会触发重试或切换到备用连接。数据库写入若仍在事务内，后续仍可能回滚。

## 其他队列连接 {#additional-queue-connections}

`null` 连接丢弃任务。`deferred` 在 HTTP 请求或 Artisan 命令成功后，在同一进程执行。`background` 在同一终止阶段启动独立 Artisan 进程。这些连接无持久预约，派发延时不影响执行。发起进程启动子进程后即可返回。发起进程退出后，后台任务仍可完成。Deferred 和 Background 支持唯一任务，要求活动的 HTTP 或 Artisan 生命周期。生命周期跳过任务或启动失败时释放锁。后台子进程在处理结束后释放锁。设置有限的 `for_seconds` 可在进程异常退出时回收锁。成功的 Worker 尝试也会执行本次登记的生命周期任务。发布时保持生产端和 Worker 的处理器名称与 JSON 字段兼容。PHP 序列化对象和闭包使用独立的线格式。

`deferred` 和 `background` 连接在生命周期回调执行时捕获公开和隐藏 Context，派发后的更新也会传给任务。配置提交后派发时，先等待事务提交。回滚或生命周期失败时，跳过 Context 捕获和任务执行。持久队列在派发时取快照。

在 Windows 上，后台任务通过 stdin 接收载荷。发起进程退出后，捕获端可从 stdout 和 stderr 读到 EOF，后台任务仍可继续运行。

按优先顺序配置 `failover.connections`。发布失败时尝试下一个连接，连接开始失败时派发 `QueueFailedOver`。Failover 连接从首选连接读取和预约。为持久后备连接单独启动 Worker。存储写入成功但确认失败时可能重复执行，任务处理器需保持幂等。

### Beanstalkd {#beanstalkd}

设置 `QUEUE_CONNECTION=beanstalkd`，并配置 `BEANSTALKD_QUEUE_HOST`、`BEANSTALKD_QUEUE_PORT`（默认 11300）、`BEANSTALKD_QUEUE` 和 `BEANSTALKD_QUEUE_RETRY_AFTER`。运行 `./artisan queue:work beanstalkd --queue=default`。每个队列映射到一个 tube，服务端管理任务延迟和预约到期。Worker 超时应短于预约有效期。可用连接配置的 `block_for` 启用阻塞预约。

确认和释放由持有预约的 TCP 会话执行。任务链分两次操作发布下一项和确认当前任务，两步之间崩溃可能重复发布后继任务。参考版本的 Beanstalkd 驱动同样未提供 `queue:clear`。

跨队列连接时，来源 Worker 按后继任务的连接、队列和延迟配置直接派发，再确认当前任务。目标派发和来源确认可以独立失败，任务处理器应保持幂等。

### Amazon SQS {#amazon-sqs}

通过 `openrust::config::queue::Queue::from_env(env)?` 构建类型化配置，在调用 `queue.into_value()?` 前用 `queue.add_connection("exports", SqsQueue::new().queue("exports"))` 添加命名连接。`AWS_ENDPOINT_URL_SQS` 优先于 `SQS_ENDPOINT`。托管队列以当前 `MANAGED_CLOUD_QUEUES_CONFIG` 中的队列清单、端点和凭据为准，缓存设置不会覆盖这些字段。

配置 `QUEUE_CONNECTION=sqs`、`SQS_PREFIX`、`SQS_QUEUE` 和 `AWS_DEFAULT_REGION`，也可以直接提供完整队列 URL。`SQS_SUFFIX` 只用于队列名，放在 `.fifo` 之前。凭据可由 AWS 凭据链提供，也可配置访问密钥、密钥和可选会话令牌。`SQS_ENDPOINT` 指定自定义服务端点。创建队列后运行 `./artisan queue:work sqs`。

FIFO 可用 `Payload::on_group` 和 `with_deduplication_id` 设置稳定标识。空的去重 ID 使用队列的内容去重配置。逐消息延时适用于标准队列。SQS 可见性超时控制重投递，Worker 超时应短于可见期。

类型化任务可使用 `queue::dispatch(job).on_group("orders").deduplication_id("order-42").await?`。去重 ID 仅对 SQS FIFO 队列生效。

SQS 标准队列将消息延迟向上取整到秒。延迟超过 15 分钟时，Worker 每次最多延迟 900 秒重新发送消息，并保留原定到期时间。FIFO 队列拒绝单条消息的正延迟。

用 `QueueManager::register_deduplicator` 注册具名回调，再在载荷上用 `with_deduplicator` 选择它。SQS FIFO 会传入序列化任务和解析后的队列 URL。返回稳定 ID，或返回 `None` 使用内容去重。在所有可能入队的进程中使用同名注册，包括派发链后继的 Worker。

设置 `SQS_OVERFLOW_ENABLED=true` 后，序列化大小达到 1 MiB 的载荷存入缓存，SQS 消息携带指针。通过 `SQS_OVERFLOW_STORE` 让生产者和 Worker 使用同一个共享缓存。设置 `SQS_OVERFLOW_ALWAYS=true` 后，小任务也使用指针。任务释放后保留载荷，成功确认后默认删除。可设置 `SQS_OVERFLOW_DELETE_AFTER_PROCESSING=false` 保留。

可选的 `SQS_OVERFLOW_TTL_SECONDS` 应覆盖投递延迟、重试和从死信队列重新投递所需的时间。过期机制可以回收发送结果不明或 FIFO 去重留下的载荷。设置 `SQS_OVERFLOW_FLUSH_ON_CLEAR=true` 后，清空队列会清空所选缓存。仅对该队列独占的缓存开启，例如独立的 Redis 数据库。

## 在数据库事务中派发

将活动事务作为 `Queue::dispatch` 的最后一个参数。连接开启 `after_commit` 时，任务在最外层提交后派发。可以通过 `DispatchOptions.after_commit` 覆盖连接配置。回滚会丢弃待派发任务。立即派发时，同一连接的数据库队列在事务内写入，sync 处理器可用 `JobContext::transaction` 访问当前事务。

在 `DispatchOptions` 或 `Payload` 上调用 `after_commit()` 或 `before_commit()` 可设置派发时机。显式派发选项优先于载荷设置。派发任务链时，将事务传给 `PendingChain::dispatch_in_transaction`。首任务可覆盖链设置。

### 事务发件箱 {#transactional-outbox}

需要审计 `stage_once` 消息的人工重放时，除 `outbox::ReceiptTable` 外还需迁移 `outbox::ReplayTable`。核对下游状态后，在业务事务外调用 `outbox.replay_once(key, data, request_id, actor, reason).await?`。它核对原路由和内容，在同一事务提交审计记录与中继任务，并保留原消息 UUID。结果未知时沿用相同的全局请求 ID 和审计字段，返回 `Staged::Existing` 时不会增加任务。换用新请求 ID 会再次投递，消费者收件箱仍会去重。操作人和原因按明文保存。

需要在提交结果不明时安全重试，可在源库注册 `openrust::queue::outbox::ReceiptTable` 迁移。在业务写入前调用 `route.stage_once(&mut tx, "tenant:1:order:43:created", &data).await?`。仅在返回 `Staged::New(id)` 时执行本次业务写入，然后一起提交；出错时回滚。`Staged::Existing(id)` 返回首次写入的 ID。业务键在同一收据表内全局唯一，包含租户、资源及事件标识，最长 1024 字节。相同键的路由或 JSON 内容不同会返回 `QueueError::OutboxKeyConflict`。

提交连接断开后，用 `route.receipt(key, &data).await?` 从独立写库会话核对。收据只说明源事务已提交，不代表下游处理成功。未查到时原事务可能仍在进行，使用原键重试 `stage_once`。保留收据覆盖全部重试窗口。`route.backlog().await?` 返回整个中继队列的待执行、延迟、已领取数量及最早等待时间。

若进程在业务提交后、派发前退出会丢失消息，可将数据库队列用作发件箱。生产端与中继进程启动时都注册固定路由：`let route = openrust::queue::outbox::Outbox::register(&openrust::queue::QueueFacade::manager()?, "database", "relay", "redis", "orders", "order.created")?;`。在业务事务内调用 `let id = route.stage(&mut tx, data).await?;`，将返回的消息 ID 和业务键一起保存，出错时回滚。源队列必须使用同一数据库连接及 `jobs` 表；即使开启 `after_commit`，中继任务也在事务内写入。提交结果未知时按业务键查询写库，不要直接重新调用 `stage`，每次调用都会生成新 ID。

运行 `./artisan queue:work database --queue=relay` 转发到目标队列，再用 `./artisan queue:work redis --queue=orders` 执行已注册的 `order.created` 处理器。中继最多尝试 12 次，失败后用 `queue:failed` 查看并用 `queue:retry` 重试。切换路由前排空旧任务。中继重投沿用下游 UUID，可能重复到达。消费者注册 `openrust::queue::outbox::InboxTable` 迁移后，在业务写入的同一事务中调用 `openrust::queue::outbox::claim(&mut tx, "orders", payload).await?`，仅返回 `true` 时写入。消费名称使用小写 ASCII 字母、数字和 `._:-`，最多 128 字节。保留去重记录直到不再重放；外部副作用仍需独立幂等键。

## 运行队列 Worker

运行 `./artisan queue:work database --stop-when-empty` 处理待执行任务并退出。`--once` 尝试一个任务。用 `--tries`、`--backoff` 和 `--timeout` 配置 Worker，任务可通过 `JobOptions` 覆盖。使用 `retry_for(20.minutes())` 将尝试次数上限改为从派发开始计算的重试期限。计划释放或重试超过期限时，任务进入失败流程。导入 `openrust::time::ToSpan` 后，可用 `JobOptions::default().timeout(3.seconds()).backoff([5.minutes(), 10.minutes()])` 设置原生时间区间。收到 SIGTERM 时，Worker 停止领取新任务并完成当前尝试。

冻结应用时钟后，`queue::fake()` 按该时钟记录距指定派发时刻的剩余时间。已过时刻的延迟为零，相对延迟保留原时长。

派发和 Worker 的重试检查均使用应用时钟。`retry_for` 从派发时开始计时，`JobOptions::retry_until` 指定绝对截止时间。两者同时设置时，以较早的期限为准。如果退避、主动释放或限流等待使下次尝试恰好到达或超过截止时间，Worker 会立即将任务标记为失败。本次尝试抛出的原始错误会传给失败处理器。

### 队列 Worker 与部署 {#queue-workers-and-deployment}

部署时运行重启命令。Worker 会完成当前任务并正常退出，随后由进程管理器启动新版 Worker。命令和 Worker 需要共用应用缓存，可使用数据库、Redis 或共享文件缓存。数组缓存只在当前进程生效。

```sh
./artisan queue:restart
```

#### 每轮启动新的 Worker 进程 {#listening-with-a-fresh-worker-process}

需要每次尝试重新启动应用时，使用 `queue:listen`。监听器每轮启动一个新的 `queue:work --once` 子进程，并转发其输出。

```sh
./artisan queue:listen database --queue=default --timeout=60
```

用 `--sleep` 设置空轮询等待，用 `--rest` 设置两次子进程启动间的休息时间。`--timeout` 限制子进程运行时长，设为零可取消进程期限。监听器收到退出信号后，会请求当前子进程停止并回收它。

#### 按 Worker 名称选择取件策略 {#selecting-jobs-for-a-named-worker}

在应用服务提供者中注册取件回调。回调接收 Worker 的取件操作和逗号分隔的队列列表。在 `queue:work` 或 `queue:listen` 上用 `--name` 选择回调。

```rust
use std::sync::Arc;
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_priority_worker() -> QueueResult<()> {
    Queue::pop_using("priority", Some(Arc::new(|pop, _queues| {
        Box::pin(async move { pop.pop_now(Some("critical")).await })
    })))
}
```

```sh
./artisan queue:work database --name=priority --once
```

返回 `None` 表示本轮没有任务。队列选择和暂停检查由回调控制。调用 `Queue::pop_using("priority", None)` 可恢复该名称的默认取件策略。

#### 维护期间运行 Worker {#workers-during-maintenance}

应用处于维护状态时，Worker 等待并保留队列中的任务。`queue:listen` 的每个子进程都会执行相同检查。需要在维护期间处理任务时使用 `--force`。

```sh
./artisan queue:work database --once --force
```

### Worker 状态与退出原因 {#worker-status-and-exit-reasons}

Worker 在运行时输出任务进度及暂停、恢复通知。`--json` 每行输出一条 JSON 记录。`--quiet` 或 `--silent` 会隐藏正常输出。

```sh
./artisan queue:work --json --stop-when-empty
```

正常退出时，`stopped` 记录包含原因、退出码和处理任务数。当前原因包括 `empty`、`empty_for`、`max_jobs`、`max_time`、`memory`、`timed_out`、`lost_connection`、`interrupted` 和 `restart_signal`。单次 Worker 输出任务记录并省略退出摘要。应用可监听 `WorkerStopping` 观察正常退出。

时间戳优先使用 `queue.output_timezone`，其次使用 `app.timezone` 或 UTC。内存用量目前输出为 `null`。

#### Worker 生命周期事件 {#worker-lifecycle-events}

守护 Worker 启动时派发 `WorkerStarting`，每次轮询前派发 `Looping`，轮询没有找到可用任务时派发 `WorkerIdle`。正常退出时派发 `WorkerStopping`。这些事件携带连接、队列和 Worker 选项。

同步 `Looping` 监听器可返回 `Some(ListenerResponse::Value(Box::new(false)))` 跳过当前轮询。Worker 等待后再试，并继续遵守退出限制。被跳过的轮询不会派发 `WorkerIdle`。事件分发使用第一个监听器响应，返回 `None` 可让后续监听器决定。

队列为空时，以下守护进程会依次派发启动、循环、空闲和退出事件。`--once` 不派发这些守护进程事件。

```sh
./artisan queue:work --json --stop-when-empty
```

#### 注册 Worker 回调 {#registering-worker-callbacks}

在应用服务提供者中注册队列回调。`Queue::before`、`after`、`exception_occurred` 和 `failing` 分别监听开始处理、处理完成、异常和终态失败。`starting`、`looping` 和 `stopping` 监听守护进程生命周期。

```rust
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_queue_callbacks() -> QueueResult<()> {
    Queue::failing(|event| {
        Box::pin(async move {
            eprintln!("{} failed: {}", event.job.id, event.exception);
            Ok(None)
        })
    })
}
```

回调通过应用事件分发器接收对应类型的事件。`looping` 回调可返回 `Some(ListenerResponse::Value(Box::new(false)))` 跳过本轮轮询。返回 `Ok(None)` 可继续调用后续回调。用 `Queue::when_job_runs_longer_than` 和 `Duration` 监听耗时超过阈值的尝试，回调接收任务快照和耗时。

#### 同步任务事件 {#synchronous-job-events}

`sync` 驱动在分发调用内依次发出 `JobProcessing`、`JobProcessed` 和 `JobAttempted`。后两个事件的耗时是处理器实际执行的毫秒数。事件快照的队列标签为 `sync`，驱动任务 ID 为空。可用载荷 UUID 标识任务。

```rust
use openrust::{queue::QueueResult, support::facades::Queue};

fn register_sync_observer() -> QueueResult<()> {
    Queue::after(|event| {
        Box::pin(async move {
            if event.job.queue == "sync" {
                eprintln!("{}: {} ms", event.job.payload.uuid(), event.duration);
            }
            Ok(None)
        })
    })
}
```

失败时，驱动先发出 `JobExceptionOccurred`，再执行失败回调，随后依次发出 `JobFailed` 与 `JobAttempted`。如果处理前监听器拒绝本次尝试，任务处理器会被跳过，尝试事件的耗时为空。失败回调返回自己的错误时，尝试事件仍携带原始错误。

#### 任务预约事件 {#job-reservation-events}

监听 `JobPopping` 可观察 Worker 轮询，事件包含连接和所选队列。成功预约后、执行任务前派发 `JobPopped`。它携带只读快照，包括驱动任务 ID、队列、尝试次数和载荷。

`JobPopping` 监听器报错会在预约前终止命令。`JobPopped` 监听器报错会交给应用异常处理器。Worker 保留预约，驱动可在 `retry_after` 到期后重试任务。

队列为空时，下列命令会派发 `JobPopping` 后退出。成功预约任务时才会派发 `JobPopped`。

```sh
./artisan queue:work --json --once
```

#### 任务尝试事件 {#job-attempt-events}

`JobProcessing` 在执行前派发，`JobProcessed` 在任务成功返回后派发。任务主动释放时，随后派发 `JobReleased`。尝试发生异常时派发 `JobExceptionOccurred`，Worker 安排重试后派发 `JobReleasedAfterException`。永久失败记录写入并移除预约后，派发 `JobFailed`。

`JobAttempted` 在该次尝试的其他事件之后派发，提供 `successful()`、可选异常消息，以及实际开始执行时的毫秒耗时。事件携带只读任务快照。`JobProcessing` 监听器报错时按任务重试策略处理。其他监听器报错交给应用异常处理器，并保留队列操作的结果。

Worker 安排重试时会记录错误日志，不再向异常处理器重复报告。数据库或 Redis 断连仍会上报，即使自定义检测器允许 Worker 继续运行。

`JobTimedOut` 提供配置的超时值。OpenRust 取消异步任务 future，并应用 Worker 的重试策略，包括 `fail_on_timeout`。

超时导致任务最终失败时，类型化任务的 `failed` 和直接任务链的 `catch` 回调可用 `error.downcast_ref::<queue::JobTimedOut>()` 取得错误，再调用 `after()` 读取实际生效的时限。此错误与 `queue::events::JobTimedOut` 事件是不同类型。

超时导致批次失败时，类型化批次和嵌套任务链的 `catch` 回调也能取得 `queue::JobTimedOut`。待执行回调和续跑记录会保存时限，以便 Worker 重启后还原该错误。

默认队列有待处理任务时，运行一次尝试并打印状态。

```sh
./artisan queue:work --json --once --tries=2
```

#### 任务间隔与空闲退出 {#worker-rest-and-idle-timeout}

使用 `--rest` 设置任务执行之间的等待时间。使用 `--stop-when-empty-for` 时，队列为空且 Worker 连续指定秒数未处理任务，Worker 就会退出。空闲计时从启动开始，每次任务执行结束后重置。

```sh
./artisan queue:work --json --rest=1 --stop-when-empty-for=2
```

达到空闲时限时，退出原因为 `empty_for`。设为零可关闭空闲时限。`--stop-when-empty` 会在无可用任务时立即退出。设置空闲时限后，Redis 阻塞取任务最多等待剩余的空闲时间。

#### 限制 Worker 内存 {#worker-memory-limit}

`queue:work` 的默认上限为 128 MiB。守护进程在一次任务执行或轮询结束后检查进程常驻内存。达到上限时以退出码 `12` 和原因 `memory` 结束。当前任务会完成，待处理任务留在队列。平台能提供读数时，JSON 输出的 `memory` 单位为 MiB。

百分比以正值 `QUEUE_WORKER_MEMORY_LIMIT` 为基准，单位为 MiB。零或负值会关闭上限检查。单次 Worker 跳过上限检查。

```sh
./artisan queue:work --json --memory=128 --stop-when-empty
QUEUE_WORKER_MEMORY_LIMIT=256 ./artisan queue:work --json --memory=50% --stop-when-empty
```

#### 从连接中断恢复 {#worker-lost-connection}

守护进程在预约或处理任务时失去数据库或 Redis 连接，会报告异常，并以原因 `lost_connection` 和退出码 `0` 停止。进程管理器可以启动新的 Worker。无法确认完成的预约仍受驱动的重试窗口约束。

设置 `QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false` 可在识别到断连后继续运行。预约失败后，Worker 等待一秒再轮询。任务失败仍按配置的重试和失败策略处理。应用可以在服务提供者中绑定 `openrust::contracts::database::LostConnectionDetector` 契约，自定义识别规则。

```sh
QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false ./artisan queue:work --json --stop-when-empty
```

#### 任务异常次数上限 {#max-exceptions}

设置 `JobOptions::max_exceptions`，让任务在未处理异常或超时达到指定次数时失败。异常次数上限独立于尝试次数上限。主动释放和中间件处理异常后的释放均不消耗异常次数。

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    ..JobOptions::default()
};
```

Worker 在应用默认缓存中按任务 UUID 计数，计数器从首次异常起保留一天。独立 Worker 需要使用共享缓存才能读取同一计数。省略该选项时沿用原有尝试与超时规则。

##### 计入 Worker 崩溃 {#counting-worker-crashes}

为配置了 `max_exceptions` 的任务启用 `count_crashes_as_exceptions`，可把未完成的尝试纳入同一异常额度。Worker 在共享缓存中记录标记。预约到期后驱动重新投递，仍存在的标记计为一次异常。达到上限时，Worker 在再次调用处理器前记录失败。

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    count_crashes_as_exceptions: true,
    ..JobOptions::default()
};
```

正常成功、普通异常、主动释放及已处理的超时都会清除本次标记。标记一天后过期。独立 Worker 需要使用同一缓存存储和命名空间。

在 Windows 上，强制终止 Worker 会留下本次尝试的标记。预约到期后，下一 Worker 会按同一个任务 UUID 计入这次未完成的尝试。SQLite 队列使用文件缓存时，各 Worker 必须共享数据库和缓存目录。

Windows ARM64 已补验 MySQL 队列搭配文件缓存、Redis 队列搭配 Redis 缓存的崩溃恢复。

#### 按异常停止重试 {#stopping-retries-by-exception}

队列任务遇到特定错误需要直接失败时，在应用的 `with_exceptions` 回调中注册规则。`dont_retry` 匹配异常本身或来源链中的类型。`dont_retry_when` 按谓词判断异常。

```rust
use std::{io, num::ParseIntError};
use openrust::foundation::configuration::Exceptions;

fn configure_exceptions(exceptions: &mut Exceptions) {
    exceptions
        .dont_retry::<ParseIntError>()
        .dont_retry_when(|exception| {
            exception.downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::InvalidData)
        });
}
```

命中的异常进入正常的失败任务流程，仍可参与异常报告。未命中的异常沿用普通重试规则。独立执行器在原始类型仍可用时判断规则，再由父 Worker 结算预约。

#### 任务预约到期与超时 {#job-expirations-and-timeouts}

`queue:work --timeout` 默认 60 秒，任务可以覆盖此值。超时应短于队列连接的 `retry_after`，以便在超时 Worker 停止后，其他 Worker 能重新预约任务。

异步尝试超时后，守护进程取消该尝试，派发 `JobTimedOut`，并以退出码 `1` 和原因 `timed_out` 退出。达到尝试次数上限或启用 `fail_on_timeout` 时会写入失败记录。其余任务在当前租约到期后可重新预约。

使用 `QUEUE_WORKER_TIMED_OUT_EXIT_CODE` 可设置 0 到 255 的退出码。设置 `QUEUE_WORKER_KILL_ON_TIMEOUT=false` 可让守护进程继续运行并采用常规重试策略。单次 Worker 在一次尝试后退出，仍采用常规重试策略。Tokio 超时要求任务 future 在执行中让出控制权。

```sh
QUEUE_WORKER_TIMED_OUT_EXIT_CODE=124 ./artisan queue:work --json --timeout=60 --stop-when-empty
```

##### 阻塞任务的强制超时 {#hard-job-timeouts}

Rust Worker 在进入执行作用域前，将较大的任务尝试、链和批次 Future 固定在堆上，减小 Worker 栈上的轮询状态，适用于 Windows Debug 构建。任务回调和失败结算仍按既有顺序执行。

对于可能阻塞执行线程的任务，设置 `JobOptions::hard_timeout`。Artisan 在 Unix 进程组或 Windows Job Object 中隔离任务。Worker 保留预约，并将实际任务超时应用于执行进程，计时包含启动。到期后，Worker 终止进程树并等待执行进程退出，再派发 `JobTimedOut` 并结算失败或重试。

`JobContext::job_id()` 返回队列驱动分配的记录 ID。隔离执行的处理器和失败回调在同一次尝试中收到相同的记录 ID。未领取队列记录的同步处理器得到 `None`。要读取派发时分配的任务 ID，请使用 `Attempt::id()`。

任务调用 `attempt.delete()` 并成功返回时，Worker 报告 `WorkResult::Deleted`，Artisan 的 JSON `status` 为 `deleted`。任务链和批次仍按成功推进。穷举匹配 `WorkResult` 时需补充 `Deleted` 分支。

被新任务替代的防抖任务返回 `WorkResult::Debounced`（Artisan JSON 为 `debounced`），隔离进程也会跳过处理器。模型缺失且允许丢弃时返回 `WorkResult::MissingModels`（`missing_models`）。这两种结果都不会推进任务链。设置 `fail_when_missing_models` 的任务仍会失败。

类型化任务的载荷无法解码时，Worker 不再重试。恢复模型时的临时查询错误仍按重试策略处理。必需模型缺失时，任务本身无法恢复并执行 `failed`，但任务链的失败回调仍会执行。

发生异常后，Worker 按退避策略安排下一次尝试时返回 `WorkResult::Retrying`，记录警告，不将本次尝试作为最终失败上报。Artisan JSON 保留 `status: "released_after_exception"` 并增加 `retrying: true`。主动释放返回 `WorkResult::Released`，对应 `retrying: false`。

邮件、短信和通知共用 `openrust::queue::Placement`。调用 `placement.resolve(app.container(), connection, queue)` 分别解析连接和队列。显式值优先于发送方默认值，最后使用队列配置。解析时不会扣减延迟。

投递任务调用 `queue::delivery::settle(attempt, result)` 时，永久 HTTP 拒绝会立即失败，临时错误交给 Worker 重试。`delivery::refused` 接收 `openrust::Error`，标准 Rust 错误改用 `delivery::refused_source`。

使用 `queue:work --json` 时，主动释放的状态筛选条件应从 `status: "success"` 改为 `status: "released"`，`result` 仍为 `released`。批次取消后跳过的待处理成员报告为 `deleted`。

任务返回 `rate_limit::TooManyAttempts` 且允许重试时，Worker 按 `retry_after()` 释放任务，不使用普通退避时间，也不消耗异常次数。等待将达到重试期限或任务明确要求失败时，失败处理器收到原始限流错误。

工作流已记录运行失败时，Worker 显示推进失败并移除任务，不重试、不写入 `failed_jobs`，也不再次调用任务失败钩子。任务链停止，批次计入一次失败。如果错误导致工作流无法记录结果，仍按队列失败策略处理。

队列提前交付定时推进任务时，Worker 会在领取租约前检查工作流保存的唤醒时间。时间匹配时只重新排期，不执行步骤；如果运行已结束或计时器已被替换，则丢弃这次提前交付。

内置存储在领取定时任务租约时核对唤醒时间。旧排期返回 `Claim::Superseded`，不会修改运行状态。工作流运行表和步骤表都需在 `wake_at` 旁增加整数列 `wake_nanos`，用于区分同一秒内的不同排期。已有整秒时间填 `0`。自定义存储应覆盖 `Store::claim_for`，在同一个原子操作中完成检查和领取；默认实现先检查再调用 `claim`。

运行表还需增加整数列 `lease_nanos`，默认值为 `0`。Worker 领取和恢复时结合 `leased_until` 判断精确到期时间，租约使用系统时钟，不受工作流时钟影响。

自定义存储每次成功领取租约时都必须签发新令牌，可使用 `openrust::workflow::store::Lease::generate()`。即使清理旧运行后复用同一运行 ID，也必须拒绝持有旧令牌的 Worker 写入步骤、续租或结束新运行。

数据库存储可通过 `workflow::DatabaseStore` 引用。应用启动时已调用 `workflow::routes` 注册签名恢复路由。只有独立构建路由器时才需要手动调用，并使用 `?` 传播注册错误。

在解析任何存储之前，通过 `registrar.workflow().extend(...)` 注册工作流存储工厂。驱动名不区分大小写，同名驱动以最后一次注册为准，也可以覆盖 `memory` 或 `database`。应用启动时只校验配置，不创建存储。开始解析后不能再替换配置或工厂。

通过 `workflow::Manager::of(&container).store()?` 同步取得默认存储句柄，首次异步操作时才初始化驱动。同一应用内，该句柄与 `StoreManager::store(Some(name)).await?` 共享同名驱动实例。初始化失败后可重试。

恢复令牌须精确匹配。数据库查询令牌后、加锁前若持有者发生变化，本次恢复返回 `Resumed::NotFound`，不会把值转交新运行。延迟回调应为每次运行分配不同的令牌，因为复用后才发起的新投递会交给当前持有者。若数据库排序规则忽略大小写或尾部空格，请避免使用仅有这些差别的令牌。

工作流名称、属性名和属性值按原文匹配，包括大小写和尾部空格。同一属性不能指定互相冲突的值。按条件取消时，内存和数据库存储会在写入前持锁复核条件。代码中可用 `openrust::workflow::cancel(id).matching(filter).await?`，其中 `filter` 是 `openrust::workflow::store::Filter`，单条取消忽略 `limit`。自定义存储默认先读取再取消；需要原子复核时请在 `Store::cancel_matching` 中使用同一把锁或事务。

输入恢复和执行共享同一租约截止时间。暂停后恢复时，Worker 先处理已到期的续租，再轮询操作。续租报错或超时会停止本次推进，进入队列异常路径。请调度 `workflow:recover` 接管过期租约。停止 Future 无法撤销外部副作用。

`workflow:recover` 为已到期的待执行和等待中运行保留扫描时的唤醒时间，`workflow:retry` 保留本次重试写入的时间。如果领取前排期已经改变，Worker 会跳过旧任务。已收到通知或租约失效的运行仍可立即唤醒，无需等到未来的定时点。

定时推进在记录步骤或登记等待时遇到存储错误，成功释放租约后会保留原唤醒时间。队列可以重试同一任务，从日志读取已完成步骤的结果。若外部写入成功但步骤结果未能保存，重试可能再次执行该步骤，因此外部写入应具备幂等性。

若存储故障导致 Worker 无法释放租约，其他 Worker 需要等租约到期才能接管。若新唤醒时间已保存但消息未能入队，重试旧任务无法补发新通知。请定期调度 `workflow:recover`，在到期后补发。使用 `./artisan workflow:recover --dry-run --json` 可预览符合条件的运行，不会派发任务。

先用 `./artisan workflow:recover --dry-run --limit=100 --json` 预览 `preview_ids`，去掉 `--dry-run` 执行。`--limit` 限制扫描数量（1 至 10000），默认扫描全部。将执行结果中非空的 `next_cursor` 传给下一次的 `--after=<ID>`。单条派发失败不阻塞后续运行，命令返回 1，失败编号列在 `failed_ids`。修复连接后从头扫描，避免漏掉游标之前的失败项或新到期项。

租约被占用后重排或收到通知后唤醒时，若重新读取的运行已结束，就不再入队。定时重排还会跳过已改期的任务。存储驱动在领取租约时仍会核对排期。

工作流推进载荷无法解码时，Worker 在领取租约前终止任务，不再重试。推进或安排下次唤醒时的错误在 Worker 进程内保留原始原因。

通过 `Process` 启动的外部程序继承隔离边界。Unix 程序可以通过创建新会话或进程组脱离此边界。Windows 在任务启动前将执行进程加入 Job Object，并等待其中的所有进程退出。强制超时需要内置持久队列的预约。已在 Windows 11 上使用 SQLite 验证，并在 macOS 和 arm64 Linux 上使用 SQLite、MySQL 和 Redis 验证。

```rust
use std::time::Duration;
use openrust::queue::JobOptions;

let options = JobOptions {
    timeout: Some(Duration::from_secs(10)),
    hard_timeout: true,
    ..JobOptions::default()
};
```

```sh
./artisan queue:work --json --timeout=60 --tries=2 --stop-when-empty
```

### 响应 Worker 系统信号 {#reacting-to-worker-signals}

在 Unix 上，向一个 Worker 守护进程发送 `SIGUSR2` 可暂停后续轮询，发送 `SIGCONT` 可恢复。Worker 会完成已预约的任务。这两个信号分别派发 `WorkerPausing` 和 `WorkerResuming`，共享队列的暂停设置保持原样。请使用编译后 Worker 进程的 PID。

```sh
kill -s USR2 "$WORKER_PID"
kill -s CONT "$WORKER_PID"
kill -s TERM "$WORKER_PID"
```

Unix 上的 `SIGTERM`、`SIGQUIT` 和 `SIGINT` 请求优雅退出，Windows 可用 Ctrl+C。守护进程派发 `WorkerInterrupted`，等待当前任务完成，再派发 `WorkerStopping`。监听器可读取信号编号、连接、队列及 Worker 选项。已开始的驱动阻塞预约可能在暂停生效前返回。

优雅退出期间，数据库驱动会等待已开始的领取操作完成。如果领取成功，Worker 会处理该任务再退出。

Redis 驱动也会完成已开始的领取。如果关停信号在阻塞等待期间到达，Worker 会读完该轮短轮询，并恢复已取走但尚未用于领取任务的通知。

SQS 和 Cloud 驱动会取消仍在等待消息的领取请求。SQS SDK 返回消息或 Cloud Agent 返回成功响应头后，Worker 会读完交付内容并处理任务，再退出。如果收到尚未到期的延迟任务，Worker 会完成重新入队并确认原回执。

Beanstalkd Worker 可以在等待领取时停止。收到 `RESERVED` 响应行后，Worker 会保留连接，完成任务读取、处理和结算。故障转移连接采用首选驱动的领取行为。对于自定义驱动，Worker 在检查关停时会接收已就绪的领取结果，并取消仍在等待的领取操作。

#### 通知运行中的任务 {#notifying-a-running-job}

实现 `Interruptible`，并从 `JobHandler::interruptible` 返回该实现，即可接收 Worker 的退出信号。回调运行在当前任务的应用和日志上下文中，应尽快返回，以便任务完成。回调成功后，Worker 派发 `JobInterrupted`，携带信号编号和只读任务快照。

超时后，OpenRust 取消异步尝试，以 `SIGALRM` 的信号编号调用回调，再按任务的超时失败或重试策略处理。回调报错时，Worker 交给应用异常处理器报告，并继续原有的退出或超时处理。

```rust
use openrust::{
    contracts::queue::{Interruptible, JobHandler},
    queue::{JobContext, Payload, QueueFuture, QueueResult},
};

struct ProcessPodcast;

impl Interruptible for ProcessPodcast {
    fn interrupted(&self, signal: i32) -> QueueResult<()> {
        println!("ProcessPodcast received signal {signal}");
        Ok(())
    }
}

impl JobHandler for ProcessPodcast {
    fn interruptible(&self) -> Option<&dyn Interruptible> {
        Some(self)
    }

    fn handle<'a>(
        &'a self,
        _context: &'a mut JobContext<'_>,
        _payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async { Ok(()) })
    }
}
```

### 暂停和恢复队列 Worker {#pausing-and-resuming-queue-workers}

通过连接和队列名称暂停队列。只写队列名时使用默认连接。Worker 会完成当前任务，此后跳过已暂停的队列，并继续处理其他可用队列。

```sh
./artisan queue:pause database:default
./artisan queue:continue database:default
```

用 `--all` 暂停或恢复所有队列。全局恢复保留单独设置的暂停状态。`queue:continue` 是 `queue:resume` 的别名。

```sh
./artisan queue:pause --all
./artisan queue:resume --all
```

Worker 在任务之间及空闲时检查共享缓存。`--sleep` 控制空闲轮询间隔。若要对某个应用关闭重启和暂停轮询，在服务提供者的 `boot` 方法中调用 `Queue::without_interruption_polling()?`。 Redis Worker 配置了 `block_for` 时，会在阻塞取任务返回后再次检查。需要空闲 Worker 及时响应控制信号时，请配置有限的阻塞时长。

#### 在应用代码中暂停队列 {#pausing-queues-in-code}

在应用作用域内调用 Queue 门面。使用 `Ttl::Seconds` 指定时长，或用 `Ttl::Until` 指定绝对截止时间。暂停到期或显式调用 `Queue::resume` 后，Worker 可以继续消费该队列。

```rust
use openrust::{cache::Ttl, queue::QueueResult, support::facades::Queue};

async fn pause_default_queue() -> QueueResult<()> {
    let connection = Queue::connection(None)?;
    let name = connection.get_connection_name();
    Queue::pause_for(&name, "default", Ttl::Seconds(3)).await?;
    assert!(Queue::is_paused(&name, "default").await?);
    assert_eq!(Queue::get_paused_queues(&name, &["low", "default"]).await?, ["default"]);
    Ok(())
}
```

`QueuePaused`、`QueueResumed`、`QueuesPaused` 和 `QueuesResumed` 对应应用代码或 Artisan 发起的状态修改。`WorkerQueuePaused` 和 `WorkerQueueResumed` 对应运行中的 Worker 观察到的状态变化。例如限时暂停到期后，Worker 下次检查时会派发 `WorkerQueueResumed`。

## 编排后台任务 {#workflow-orchestration}

数据库归档需单独迁移 `openrust::workflow::WorkflowArchiveTable`。在 `DatabaseStore` 上调用 `store.archive_before(cutoff, 200).await?`，最多迁移 200 个在 `cutoff` 之前结束的已完成或已取消运行。批量范围为 1–10000。每个运行在 `workflow_archives` 中写入并核对快照后独立提交；遇到已有 ID 会停止归档，不覆盖旧档。归档保留原表尚存的输入、上下文、属性和步骤数据，应沿用原表的访问限制。用 `store.archived(id).await?` 读取公开快照。失败运行仍可重试。`workflow:prune` 会直接删除，清理范围应避开待归档记录。

串行流程可在可选的版本确认后，从 `handle` 返回 `run.compensate_on_failure(forward, undo).await`，传入两个异步块。具名步骤用尽重试并向上传递 `StepFailed` 时，先记录补偿决定，再将 `undo` 作为一个可重试步骤执行。例如用 `run.completed_step::<u64>("charge")?` 读取已记录的扣款回执，没有回执时跳过退款。外部操作仍须使用幂等键。补偿成功后运行仍报告原始失败；人工重试只恢复补偿，不再进入正向流程。取消、丢失租约及步骤外的一般错误不会触发补偿。

用 `./artisan workflow:retry <id> <id> --dry-run --json` 预演批量重试。每个 ID 只检查一次，不删除失败步骤，也不派发。移除 `--dry-run` 后执行重试。`accepted_ids` 在预演时列出符合条件的运行，执行时列出派发成功的运行。`pending_ids` 表示已恢复为待执行但派发失败，请修复路由后使用 `workflow:recover`。出现待补派、被拒绝或无效的 ID 时退出码为 1。

升级工作流时，在 `handle` 的第一项操作调用 `let version = run.definition_version(1, 2).await?;`，按返回版本选择业务分支。参数分别是最低支持版本和当前版本。空日志首次推进固定为 2，已有日志但尚未固定版本的运行按 1 处理。版本写入步骤日志，重放时不会随部署改变。超出支持范围、遗漏确认或替换保留步骤 `__openrust_definition_version_v1` 会使运行失败。先升级全部 Worker，再启用新版本；旧版本运行结束前保留相应分支。输入反序列化发生在版本选择之前，仍须兼容旧输入。

默认恢复链接和自定义 `Resume<T>` 处理器都校验绝对 URL 签名。重复的 `signature` 或 `expires` 参数、无效签名及过期链接会返回 403，不会消耗等待令牌。

即使 `app.signed_url_ignore` 列出了 `workflow_token` 和 `workflow_value`，恢复处理器也会校验它们。配置中其他追踪参数仍可在签名后追加。

默认恢复链接和自定义处理器的链接都包含来源校验。主机名不区分大小写，HTTP 的默认端口 `80` 可以省略。改用其他主机或非默认端口会收到 `403`，原链接仍可用于恢复等待中的工作流。

恢复链接保留目标查询串，追加的恢复参数采用表单编码。空格编码为 `+`，加号编码为 `%2B`。签名后请勿重新编码链接。

依次准备、生成和发布报表等操作可使用[任务链](#job-chaining)。当前任务成功后，Worker 派发下一项。可独立运行且需要共享进度和完成回调的任务可使用[任务批次](#job-batching)。任务需要稍后开始时，可配置队列延迟或使用[调度器](scheduling.md)。

`openrust::workflow::tables!()` 宏定义应用迁移，用于建立五张持久化工作流表。工作流运行层支持重放具名步骤输出与类型化等待。已注册的工作流可通过 `Workflow::start()` 启动，并由队列 Worker 推进。为输入结构体派生 `openrust::queue::Queueable`，并在固有 `impl` 上使用 `#[openrust::workflow::workflow]` 声明工作流。模型、可选模型和模型向量字段按主键保存，并在每次推进前读取最新数据。必需模型或非空可选模型缺失会导致运行失败，向量中缺失的模型将被省略。工作流测试替身保留启动时的模型快照。异步 `handle(self, run: &Run)` 方法可按任意顺序接收 `Inject<T>` 服务和 `Section<T>` 配置。`name` 和 `queue` 选项均可省略。省略名称时使用类型路径，省略队列时使用连接默认队列。可选的异步 `failed(self, error: &openrust::Error)` 方法在工作流永久失败时执行，并可接收 `Inject<T>` 和 `Section<T>` 依赖。使用 `workflow::resume_url(token, value)?` 生成固定值签名链接，或使用 `workflow::webhook_url(token)?` 接收 JSON 正文。默认路由在运行接收值时返回 202，无运行持有 token 时返回 404，HEAD 请求不会恢复运行。通过 `ResumeUrl::respond(handler, parameters)` 将签名链接指向应用处理器，其最后一个参数为 `Resume<T>`。使用 `expires` 设置有效期。任务链和批次跟踪任务执行。应用需要在任务间等待外部事件时，请持久化业务状态和关联 ID。确认事件后先检查已存状态，再派发下一项，并确保重复投递可安全处理。

类型化配置 `openrust::config::workflow::Workflow` 定义具名存储设置。`WORKFLOW_STORE` 选择默认存储，`DB_WORKFLOW_CONNECTION` 指定数据库连接。内置配置名称为 `database` 和 `memory`，应用在 `booted` 回调结束后校验具名存储设置，包括通过 `services.workflow().configure(...)` 提供的配置。`workflow` 配置段须使用对象。使用 `./artisan config:show workflow` 查看配置。`openrust::workflow::store::MemoryStore` 已实现应用进程内的公开 `Store` 契约。使用 `openrust::workflow::store().await?` 解析默认存储，或使用 `StoreManager::store(Some(name))` 解析具名存储。通过 `services.workflow().extend(...)` 注册自定义驱动。`database` Store 将运行、步骤记录、等待及恢复值持久化到应用的工作流表。运行层包含 `Run::step`、`Run::sleep`、`Run::sleep_until`、`Run::wait_for` 和 `Run::inbox_for`。使用 `workflow::resume(token, value).await?` 提交类型化恢复值，并在需要时派发唤醒任务。

用 `StoreConfig::custom("audit").settings(options)` 提供进程内参数。把存储加入 `Workflow`，在解析任何存储前通过 `services.workflow().configure(workflow)` 注册。工厂用 `definition.settings::<Options>()?` 借用原对象。每个 Worker 必须单独注册。使用配置缓存时改用 `json_settings(options)?` 和 `definition.json_settings::<Options>()?`。

使用 `openrust::workflow::find(id).await?` 读取运行及步骤记录，或使用 `openrust::workflow::waiting_for(token).await?` 查找等待中的运行。返回的 `RunInfo` 可以序列化为 JSON。使用 `openrust::workflow::cancel(id).reason("declined").await?` 取消活跃运行，可以附带取消理由。成功取消时返回 `true` 并派发 `RunCancelled` 事件，重复取消返回 `false`。

`openrust::workflow::Token<T>` 通过名称标识预期的值类型，序列化为名称字符串，也可传入 `waiting_for`。使用 `./artisan workflow:list --status=waiting --json`、`./artisan workflow:show <id> --json`、`./artisan workflow:cancel <id> --reason="declined"` 或 `./artisan workflow:prune --hours=24` 查询及管理持久化运行记录。列表和取消命令支持 `--name`、可重复的 `--attribute=NAME=VALUE` 筛选及 `--limit`。按筛选条件取消时，`--limit` 从最新的未结束运行开始计数。执行需要确认或提供 `--force`。

取消时，已经开始的步骤可以执行完毕。运行保持取消状态，步骤结束后工作流停止推进。

如果 Worker 提前领取定时唤醒任务，会按原定时间重新入队。

使用 `./artisan workflow:retry <id>` 重试仍保留数据的失败运行。将 `workflow:recover` 加入调度计划，唤醒已逾期的运行，包括丢失原始队列投递的运行。重复恢复命令可能派发多个唤醒任务，租约领取和步骤日志保护已完成的步骤免于重复执行。

在数据库事务中启动或恢复工作流时，操作在事务提交后生效，事务回滚则丢弃本次操作。唯一启动等待提交时返回 `Started::Pending(id)`，恢复操作等待提交时返回 `Resumed::Pending`。

在应用测试上下文中，使用 `workflow::fake()` 记录工作流启动，期间不持久化运行或派发任务。发送测试请求时持有返回的 `WorkflowFake`。使用 `started::<W>()`、`assert_started::<W>()`、`assert_started_times::<W>(count)`、`assert_started_where::<W>(predicate)` 或 `assert_nothing_started()` 检查记录的输入。事务内启动在提交后记录，回滚则丢弃。各应用独立持有测试替身。释放嵌套替身将恢复上一层替身，释放最后一个替身将恢复真实启动行为。

导入 `openrust::testing::RunsWorkflows` 并等待 `app.workflow(input)`，即可在测试进程中保存和推进工作流。使用 `with_step(name, output)` 替换外部操作，使用 `claim(token)` 允许提前投递。返回的 `TestRun` 提供 `id()` 和 `info()`，调用 `advance().await` 或 `resume(token, value).await` 推进运行。推进休眠或重试前可调整应用时钟。使用 `assert_completed_with`、`assert_failed_with`、`assert_sleeping`、`assert_waiting_for`、`assert_retrying`、`assert_step_ran`、`assert_step_not_ran` 和 `assert_step_tries` 断言运行及步骤状态。

每次推进都会恢复启动时保存的公开及隐藏日志上下文。触发恢复的请求继续使用自己的上下文值。

具名休眠在重放时保留原始截止时间。限时等待在截止前未收到值时返回 `None`。`Run::inbox_for` 按投递顺序读取恢复值，启动时预先领取 token 后，也能读取首次等待前投递的值。在应用调度计划中注册 `schedule.command("workflow:recover").every_minute()`，每分钟恢复逾期运行。

## 任务链 {#job-chaining}

将已注册的任务载荷传给 `Bus::chain`，在构建器上调用 `dispatch().await` 派发首个任务。使用数据库或 Redis 驱动时，Worker 在同一次存储操作中确认当前任务成功并将下一项入队。重试或释放时，任务链停在当前任务。任务最终失败时，任务链停止。sync 驱动在当前进程内依次执行。

```rust
use openrust::{
    bus::PendingChain,
    queue::Payload,
    support::facades::Bus,
};

fn report_chain(prepare: Payload, generate: Payload, publish: Payload) -> PendingChain {
    Bus::chain([prepare, generate, publish]).on_queue("reports")
}
```

用 `on_connection` 和 `on_queue` 选择任务链的投递位置。`delay` 作用于首个任务。派发前可用构建器的 `prepend` 和 `append` 调整顺序。

在服务提供者的 `boot` 方法中用 `Bus::register_chain_callback` 按名称注册失败回调，再用 `catch("reports.failed")` 关联。Worker 在自己的应用内解析回调，并传入失败的任务载荷和队列错误。任务应保证副作用幂等，因为 Worker 丢失预约后可能再次执行任务。任务链回调没有独立的重试记录。

### 任务链连接和队列 {#chain-connection-queue}

用 `PendingChain::on_connection` 和 `on_queue` 设置任务链的默认目标。在任务载荷上调用同名方法可覆盖该任务的目标。后继任务仍使用链的默认值，除非它也设置了覆盖。链构建器和任务载荷的 `delay` 均接受原生时间值，例如导入 `openrust::time::ToSpan` 后使用 `5.minutes()`，或传入绝对 `Timestamp`。后继任务的相对延迟从前项成功时开始计算。首任务的延迟优先于链构建器的延迟。

`all_on_connection` 和 `all_on_queue` 也可设置链的默认目标。在链构建器上调用 `without_delay()` 会将首任务的默认延迟设为零。在任务载荷上调用则将该任务的延迟设为零。

```rust
use openrust::queue::{Delay, Payload};

fn route_job(job: Payload, connection: &str, queue: &str, delay: Delay) -> Payload {
    job.on_connection(connection).on_queue(queue).delay(delay)
}
```

Worker 使用载荷中保存的连接、队列和延迟派发后继任务。同连接内，数据库和 Redis 驱动支持原子交接；跨连接时派发和确认分开执行，进程崩溃可能导致再次投递。

指定为 `sync` 的后继任务在前一任务完成时，由来源 Worker 进程直接执行。Sync 忽略延迟。处理器失败会停止任务链并调用失败回调。

### 向当前任务链添加任务 {#adding-jobs-to-the-chain}

在任务处理器内，使用 `JobContext::prepend_to_chain` 让新任务紧接当前任务执行，使用 `append_to_chain` 将新任务放到现有链尾。处理器成功后修改生效。失败或释放会丢弃本次尝试的修改。

```rust
use openrust::queue::{JobContext, Payload, QueueResult};

fn edit_chain(context: &mut JobContext<'_>, before: Payload, after: Payload) -> QueueResult<()> {
    context.prepend_to_chain(before)?;
    context.append_to_chain(after)
}
```

每次调用接收一个任务载荷或待派发批次。插入批次遵循[任务链中的批次](#batches-within-chains)规则。若当前链已属于某个批次，可插入任务载荷来扩展该批次。新任务共享批次 ID，Worker 在记录当前任务成功时一并保存新增数量和后继。使用批次链的运行时修改前，请执行 `./artisan migrate`。

### 按条件派发任务链 {#conditional-chain-dispatch}

条件为真时可用 `dispatch_if` 派发，条件为假时可用 `dispatch_unless` 派发。两者都接收布尔值或返回布尔值的闭包。等待派发 Future 时，闭包只执行一次。

```rust
use openrust::{
    bus::PendingChain,
    queue::{DispatchResult, QueueResult},
};

async fn dispatch_chain_if(
    chain: PendingChain,
    enabled: bool,
) -> QueueResult<Option<DispatchResult>> {
    chain.dispatch_if(enabled).await
}
```

跳过时返回 `None`，派发成功时返回 `Some(DispatchResult)`。跳过的任务链不会解析队列连接或执行任务。

## 任务批次 {#job-batching}

队列存储沿用框架结构。`jobs` 保存数据库待处理任务，`failed_jobs` 保存失败任务，`job_batches` 保存批次计数和回调选项，`job_batch_jobs` 记录类型化批次的成员状态。已有部署升级前，应先用原版本 Worker 处理完待发布记录和转发任务。本次变更保留旧表及数据，确认不再使用并备份后再清理。

### 按需选择队列表

默认的 `openrust::queue::tables!()` 一次创建四张表。新项目首次迁移前，如果只需要数据库普通队列和失败记录，可以用下面两条命令生成独立迁移。先从迁移目录移出默认的 `0001_01_01_000002_create_jobs_table.rs`。使用 Redis 传输任务时可以省略第一条。仅在应用、Worker 和维护命令均不使用某项存储时才省略对应迁移。

```bash
./artisan make:queue-table
./artisan make:queue-failed-table
```

以后启用批处理时，运行 `./artisan make:queue-batches-table` 同时生成批次和成员两张表的迁移。每次生成后重新构建应用，再运行 `./artisan migrate`。已有组合迁移的项目应保留原迁移和账本。切换队列驱动不会创建或删除数据表。

新建的 `failed_jobs` 表按 `failed_at` 建立索引，供定期清理使用。已有表若缺少以该列开头的索引，可以在升级迁移中执行 `CREATE INDEX failed_jobs_failed_at_index ON failed_jobs (failed_at)`。

### 升级 MySQL 批次表

新建批次表使用 `LONGTEXT` 保存失败 ID 和选项。已有 MySQL 或 MariaDB 应用先备份，在批次连接上用 `SHOW CREATE TABLE job_batches` 核对实际表名、列属性和注释。如果仍为 `TEXT`，请在独立升级迁移中扩容。下例使用默认表名和可空约束，实际执行时保留原字符集、排序规则、默认值和注释。

```sql
ALTER TABLE job_batches
    MODIFY failed_job_ids LONGTEXT NOT NULL,
    MODIFY options LONGTEXT NULL;
```

升级后核对批次数和 JSON 内容。回退应用版本时可以保留宽列。缩窄列前先用 `OCTET_LENGTH` 确认每个值不超过 65,535 字节。SQLite 和 PostgreSQL 无须更改列类型。

### 派发批次

运行 `./artisan migrate` 创建 `job_batches` 批次表。在应用启动时注册任务处理器，再通过 `Bus::batch` 一起派发这些任务。

对于手动创建的载荷批次，可以使用 `Bus::batch(jobs).track_members().dispatch().await?`。先迁移 `job_batch_jobs`。每个任务需要独立的 UUID。再次投递同一批次中已经结算的任务时，Worker 跳过处理器，不重复扣减剩余数量。如果任务在业务提交后、批次结算前中断，处理器仍须保证业务写入幂等。

```rust
use openrust::{
    bus::Batch,
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

async fn dispatch_reports() -> QueueResult<Batch> {
    Bus::batch([
        Payload::new("reports.generate", "summary")?,
        Payload::new("reports.generate", "detail")?,
    ])
    .name("monthly reports")
    .on_queue("batch")
    .dispatch()
    .await
}
```

运行 `./artisan queue:work database --queue=batch --stop-when-empty` 处理批次。用 `Bus::find_batch(&id)` 读取当前状态，用 `Bus::cancel_batch(&id)` 主动取消批次。任务最终失败时默认取消批次。通过 `allow_failures()` 允许批次继续，通过 `SkipIfBatchCancelled` 跳过已取消批次的任务。失败任务在重试成功前仍计入待处理数。

数据库队列与批次仓库须使用同一 SQL 连接，批次和入队操作在同一事务提交。派发到 Redis 时，在 `dispatch()` 前调用 `on_connection("redis")`。

### 批次中的任务链 {#chains-and-batches}

在待派发批次上用 `add_chain` 加入一组顺序执行的任务。它对应框架`Bus::batch` 里的嵌套数组。所有成员共用批次 ID、连接和队列。批次统计每个成员，初次入队只放入各链的首任务。多个 Worker 可以并行处理不同的任务链。

```rust
use openrust::{bus::PendingBatch, queue::Payload, support::facades::Bus};

fn batched_chains(
    left: impl IntoIterator<Item = Payload>,
    right: impl IntoIterator<Item = Payload>,
) -> PendingBatch {
    Bus::batch([]).add_chain(left).add_chain(right)
}
```

在构建器上调用 `dispatch().await` 派发。批次派发后，可用 `Batch::add_chain(...).await` 追加任务链。任务最终失败会停止所在的链。即使批次允许失败，链中尚未执行的任务仍保持待处理状态。重试失败任务可恢复该链。

### 任务链中的批次 {#batches-within-chains}

用 `append_batch` 或 `prepend_batch` 将待派发批次加入任务链。Worker 执行到该步骤时派发批次。批次默认继承任务链的连接和队列，也可以单独配置。两个阶段都支持 Redis 以及与批次仓库共用连接的数据库队列。

在类型化 `queue::chain` 中，`queue::batch` 分别继承外层任务链显式设置的 `on_connection` 和 `on_queue`。批次的覆盖设置仅用于该批次。任务链未指定的设置沿用默认连接或任务的默认队列。`QueueFake` 可查看首个批次和已记录任务链中各批次的继承设置，包括嵌套链内的批次。

```rust
use openrust::{
    bus::{PendingBatch, PendingChain},
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

fn release_chain(first: Payload, batch: PendingBatch, last: Payload) -> QueueResult<PendingChain> {
    Ok(Bus::chain([first]).append_batch(batch)?.append(last))
}
```

批次进入最终回调阶段后，外层任务链继续。批次允许失败时，仍可进入该阶段并继续。取消批次会停止外层链。任务失败导致批次取消时，外层链的 `catch` 回调会收到失败的批次任务和错误。

续链信息与批次回调一起序列化到 `job_batches.options`，在最终回调阶段直接派发。回调失败写入应用日志，不另外存入待发布队列。

### 向批次追加任务 {#adding-jobs-to-batches}

可在任务处理器或其他应用入口调用 `Batch::add`。它沿用批次的队列和连接选项，并在批次仍存在时返回更新后的快照。追加会增加任务总数和待处理数，并清除完成时间。已取消的批次保留取消状态。每个追加任务获得新的队列 UUID。

```rust
use openrust::{
    bus::Batch,
    queue::{Payload, QueueResult},
    support::facades::Bus,
};

async fn append_report(id: &str, report: &str) -> QueueResult<Option<Batch>> {
    let Some(batch) = Bus::find_batch(id).await? else {
        return Ok(None);
    };
    batch.add([Payload::new("reports.generate", report)?]).await
}
```

追加任务沿用初次派发的流程。派发失败会回滚批次计数，但外部队列可能已经接收部分任务，处理器需能处理部分发布和重复投递。

### 向 Redis 发布批次 {#redis-batches}

通过 `.on_connection("redis")` 使用 Redis 批次。批次状态和回调选项保存在 `job_batches`，任务直接推入 Redis。派发失败向调用方返回错误并回滚 SQL 批次事务。Redis 写入和 SQL 提交相互独立：Worker 可能在 SQL 提交前取到任务，部分发布或后续提交失败也可能留下没有批次记录的任务，业务处理器需考虑这些边界。

### 向独立数据库发布批次 {#cross-database-batches}

用 `queue.batching.database` 选择批次状态连接，再用 `on_connection` 选择数据库队列。目标只需要 `jobs` 表，Worker 使用共享的 `job_batches` 仓库。同一 SQL 连接时，批次变更和任务入队共享事务；独立连接分别提交，可能部分发布。用 `queue:work <connection>` 消费目标队列。

### 向 Beanstalkd 或 SQS 发布批次 {#external-batches}

通过 `Bus::batch(jobs).on_connection("beanstalkd")` 或 `.on_connection("sqs")` 选择驱动。发布端和 Worker 使用同一 SQL 批次仓库配置，在批次事务内发送任务。SQS 使用 `SendMessageBatch`，每次最多 10 条消息，消息体总计最多 1 MiB。

SQS 部分失败时停止后续分块并返回错误；Beanstalkd 直接返回发送错误。SQL 事务回滚，外部服务已经接收的任务仍然存在。不再维护发布 outbox 或恢复命令。

FIFO 批次默认根据序列化任务生成去重 ID，显式去重设置仍然生效。SQS 去重受服务时间窗口限制，不能使 SQL 与外部队列原子提交。

类型化批次将成员状态保存在 `job_batch_jobs`，并通过 `job_batches` 行锁更新计数。取消批次会跳过待处理成员及其剩余链步骤。业务处理器可能在崩溃后再次执行，业务副作用应使用应用幂等键。

通过 `queue:retry-batch` 重试失败成员并成功后，此前跳过的链成员重新进入待处理状态。`queue:prune-batches` 同时清理批次及持久化成员记录。

### 批次回调 {#batch-callbacks}

在应用和 Worker 的 Provider 启动时，用稳定名称注册回调。批次持久化这些名称，独立 Worker 可按名称解析。回调接收批次快照，适用时也会收到任务最终失败的消息。

```rust
use openrust::{
    bus::Batch,
    log::Log,
    queue::{Payload, QueueError, QueueFuture, QueueResult},
    support::facades::Bus,
};

fn report_complete<'a>(batch: &'a Batch, _: Option<&'a str>) -> QueueFuture<'a, QueueResult<()>> {
    Box::pin(async move {
        let context = serde_json::Map::from_iter([("batch_id".into(), batch.id.clone().into())]);
        Log::info("Reports batch completed", &context)
            .map_err(|source| QueueError::execution(source))
    })
}

fn register_batch_callbacks() -> QueueResult<()> {
    Bus::register_batch_callback("reports.completed", report_complete)
}

async fn dispatch_with_callbacks() -> QueueResult<Batch> {
    Bus::batch([Payload::new("reports.generate", "documentation")?])
        .name("report export")
        .on_queue("reports")
        .then("reports.completed")
        .dispatch()
        .await
}
```

`before` 在入队前接收初始快照，`progress` 用于终态进度，`then` 在待处理数归零时运行，`catch` 处理首次最终失败，`finally` 在全部任务都有终态时运行。`on_failure` 允许失败并为每次最终失败注册回调。回调出错会写日志，Worker 继续处理。Worker 在 SQL 状态提交后调用回调，若进程在提交和调用之间退出，该次回调可能丢失。

### 批次事件 {#batch-events}

从 `openrust::bus::events` 为 `BatchDispatched`、`BatchStarted`、`BatchFinished` 和 `BatchCanceled` 注册监听器。每个事件携带批次快照，任务失败引起取消时还会携带失败消息。在 Provider 的 `boot` 中调用注册函数。

```rust
use std::sync::Arc;
use openrust::{
    bus::events::BatchFinished,
    contracts::events::{Event as Payload, Listener},
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    log::Log,
    support::facades::Event,
};

struct ReportBatchFinished;

impl Listener for ReportBatchFinished {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Payload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<BatchFinished>() {
                let context = serde_json::Map::from_iter([
                    ("batch_id".into(), event.batch.id.clone().into()),
                ]);
                let _ = Log::info("Batch finished", &context);
            }
            Ok(None)
        })
    }
}

fn register_batch_events() -> EventResult<()> {
    Event::listen(BatchFinished::NAME, Arc::new(ReportBatchFinished), Delivery::Sync)
}
```

事件在状态提交后派发。`BatchStarted` 在首个任务达到终态时触发，`BatchFinished` 在待处理任务归零时触发。不同 Worker 的监听器可能并发执行，重新投递可能重复触发回调和业务副作用。

### 重试批次失败任务 {#batch-failures}

传入一个或多个批次 ID，将失败存储中仍可重试的任务放回原连接和队列。同一 SQL 连接中的重新入队和删除失败记录在一笔事务内提交。任务重试成功后，Worker 清除该任务的失败 ID。配置为跳过已取消批次的任务仍会遵守取消状态。

```sh
./artisan queue:retry-batch "$BATCH_ID"
```

使用共享缓存时，可以加上 `--isolated`，使相同批次 ID 列表的并发命令跳过执行。使用 `--isolated=12` 可在锁被占用时返回退出码 12。

### 清理批次 {#pruning-batches}

定期运行此命令可删除已完成超过 24 小时的批次。通过 `--hours` 修改已完成批次的保留期限。还可以通过 `--unfinished` 和 `--cancelled` 分别指定未完成和已取消批次的保留小时数。这两个选项都从批次创建时间起算。命令分别输出每条规则删除的记录数，批次的投递记录会随批次一起清理。

```sh
./artisan queue:prune-batches
./artisan queue:prune-batches --hours=48 --unfinished=72 --cancelled=36
```

## 任务中间件 {#job-middleware}

通过 `JobHandler::middleware` 返回中间件。用 `JobNext::run` 继续执行，或用 `JobContext::release` 安排下一次尝试。释放延迟接受原生时间区间，例如导入 `openrust::time::ToSpan` 后使用 `5.minutes()`，也接受标准库的 `Duration`。

生成的中间件位于 `app/jobs/middleware`，其处理器将载荷与上下文交给下一步。

```sh
./artisan make:job-middleware GuardReport --test
```

声明中间件模块，并在生成任务的 `impl JobHandler` 中加入以下方法以启用中间件。

```rust
impl JobHandler for ProcessReport {
    fn middleware(&self) -> Vec<std::sync::Arc<dyn openrust::queue::middleware::JobMiddleware>> {
        vec![std::sync::Arc::new(crate::app::jobs::middleware::guard_report::GuardReport)]
    }
}
```

### 队列限流 {#rate-limiting}

在服务提供者中注册命名任务限流器，并从任务处理器的中间件清单返回 `RateLimited`。策略接收队列载荷，可返回单个 `Limit`、多个限额或 `Limit::none()`。找不到策略或策略返回无限制时，任务继续执行。

```rust
use openrust::{
    cache::{CacheResult, rate_limiting::Limit},
    queue::middleware::RateLimited,
    support::facades::RateLimiter,
};

fn register_job_budget() -> CacheResult<()> {
    RateLimiter::for_job("job-budget", |job| {
        Limit::per_minute(1).by(job.data().as_str().unwrap_or_default())
    })
}

fn job_rate_limit() -> RateLimited {
    RateLimited::new("job-budget")
}
```

达到限额后，任务默认在剩余窗口再加三秒后可重新预约。使用 `release_after` 可覆盖延迟，使用 `dont_release` 则跳过处理器并确认该任务。释放仍消耗一次尝试。`RateLimitedWithRedis::new("job-budget").connection("default")` 在指定 Redis 连接上原子应用限额。

### 防止任务重叠 {#preventing-job-overlaps}

用 `WithoutOverlapping` 让修改同一资源的任务串行执行。默认只有注册名和锁键相同的任务竞争同一把锁。用 `shared()` 让不同任务共享锁键，用 `with_prefix` 区分锁的命名空间。

```rust
use std::time::Duration;
use openrust::queue::middleware::WithoutOverlapping;

fn account_lock(account_id: u64) -> WithoutOverlapping {
    WithoutOverlapping::new(account_id.to_string())
        .with_prefix("account-update:")
        .shared()
        .release_after(Duration::from_secs(15))
        .expire_after(Duration::from_secs(120))
}
```

发生竞争时默认立即释放任务。用 `release_after` 指定相对延迟或绝对时间，或用 `dont_release` 确认任务并跳过处理器。默认锁租约由缓存驱动决定。可设置 `expire_after`，使原 Worker 在释放锁前停止时，其他 Worker 能在租约到期后取得锁。

### 异常节流 {#throttling-exceptions}

任务依赖的服务可能连续报错时，使用 `ThrottlesExceptions`。匹配的异常消耗失败额度，成功执行会清零。额度用完后，Worker 跳过处理器，把任务释放到窗口到期后重试。缓存版本会在等待时间上额外加三秒。

```rust
use openrust::queue::middleware::ThrottlesExceptions;

fn job_exception_throttle() -> ThrottlesExceptions {
    ThrottlesExceptions::new(10, 300)
        .by("billing-service")
        .backoff(1)
        .report()
}
```

用 `by` 让多种任务共享失败额度，或用 `by_job` 按任务 UUID 单独计数。`backoff` 设置达到阈值前的退避分钟数，`backoff_when` 可按异常计算。`when` 选择参与节流的异常，`report_when` 通过应用异常处理器报告。`delete_when` 确认并删除任务，`fail_when` 记录终态失败。两个条件都命中时优先删除。

用 `ThrottlesExceptionsWithRedis::new(10, 300).connection("default")` 选择 Redis 连接。`when` 和 `report_when` 的第二个参数是 `ExceptionThrottleLimiter`，提供缓存服务，或 Redis 窗口的剩余额度和到期时间戳。

### 按异常判定任务失败 {#fail-on-exception}

在 `JobHandler::middleware` 登记 `FailOnException::for_exception::<FatalError>()`，匹配错误因果链中的指定类型。使用 `FailOnException::new(|error, payload| …)` 可按错误和任务数据判断。匹配时在本次尝试记入最终失败并执行失败回调。其他异常沿用正常重试策略。

### 释放任务 {#releasing-jobs}

从处理器的中间件清单返回 `Release::when` 或 `Release::unless`，按条件延迟任务并跳过处理器。用 `Duration` 指定延迟，用 `Duration::ZERO` 让任务立即可再次预约。释放会消耗一次尝试。

```rust
use std::time::Duration;
use openrust::queue::middleware::Release;

fn defer_when_unavailable(available: bool) -> Release {
    Release::unless(available, Duration::from_secs(30))
}
```

### 跳过任务 {#skipping-jobs}

使用 `Skip::when` 或 `Skip::unless`，按条件确认任务并跳过处理器。两种中间件均接受布尔值或返回布尔值的闭包，条件在构造中间件时求值一次。

```rust
use openrust::queue::middleware::Skip;

fn skip_when_cancelled(cancelled: bool) -> Skip {
    Skip::when(|| cancelled)
}
```

## 失败任务

运行 `./artisan migrate` 创建 `failed_jobs`。用 `./artisan queue:failed --json` 查看失败记录，用 `./artisan queue:retry <uuid>` 将任务重新送到原连接和队列。`queue:forget` 和 `queue:flush` 可移除失败记录。超时会取消当前 Rust future，任务需要自行管理它在该 future 外启动的工作。

将 `queue.failed.driver` 设为 `database-uuids`，可将失败任务保存到数据库。选用 `null` 时丢弃失败记录。`queue.failed.database` 的连接名必须是字符串，省略或设为 `null` 时使用默认连接。应用启动时检查这些配置，内置失败任务提供器在解析存储时也会检查。

### 失败任务的清理 {#cleaning-up-after-failed-jobs}

实现 `JobHandler::failed`，在任务最终失败时清理。Worker 确认预约并处理批次和链失败后，将原始载荷、队列元数据和终态错误传给回调。还有重试机会时，回调等到最终失败才执行。同步任务在返回错误前执行回调。

```rust
use openrust::contracts::queue::JobHandler;
use openrust::queue::{JobContext, Payload, QueueError, QueueFuture, QueueResult};

struct ProcessUpload;

impl JobHandler for ProcessUpload {
    fn handle<'a>(
        &'a self,
        _context: &'a mut JobContext<'_>,
        _payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async { Err(QueueError::InvalidPayload) })
    }

    fn failed<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        error: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            eprintln!("{} on {}: {error}", payload.uuid(), context.queue());
            Ok(())
        })
    }
}
```

Worker 回调在新的应用作用域中运行，并恢复分发时的日志上下文。Worker 会报告回调错误，并继续发出任务失败事件。同步任务会将回调错误返回给调用方。若清理需要在进程崩溃后恢复，请持久化清理意图，并保证操作幂等。

使用 `make:job` 生成的队列任务，可以直接在任务的 `failed` 方法编写清理逻辑。处理器会先反序列化原始载荷，再调用该方法。

### 重试失败任务 {#retrying-failed-jobs}

使用 `database-uuids` 时，并发重试到 Redis、Beanstalkd 或 SQS 会先在数据库事务中领取未变更的失败记录，再投递。投递被拒绝时回滚领取。若队列已接受消息但确认丢失，或数据库提交结果未知，请先按原任务 UUID 核对再重试。外部队列和数据库不共享事务。按队列筛选失败任务时区分大小写。

用 `queue:failed` 查看失败 ID。向 `queue:retry` 传入一个或多个 ID，或按队列名选择失败任务。用 `all` 重试所有队列的失败任务。存储驱动提供数字 ID 时，可重复使用 `--range` 指定包含两端的区间。默认数据库驱动提供 UUID。

```sh
./artisan queue:retry --queue=emails
./artisan queue:retry all
```

任务回到原连接和原队列，并重新计算尝试次数。命令会报告找不到的 ID，并继续处理其余 ID。应用在尝试入队前发出 `JobRetryRequested`，事件包含原始失败记录。

#### 刷新重试截止时间 {#refreshing-a-retry-deadline}

在 `make:job` 生成的队列任务中覆写 `retry_until`，计算绝对截止时间。生成的任务创建载荷时会调用此方法，Artisan 手工重试失败任务时会再次调用。

```rust
use std::time::{Duration, SystemTime};
use openrust::queue::QueueResult;

struct ProcessUpload;

impl ProcessUpload {
    fn retry_until(&self, _previous: Option<SystemTime>) -> QueueResult<Option<SystemTime>> {
        Ok(SystemTime::now().checked_add(Duration::from_secs(300)))
    }
}
```

手工重试时会收到上次的截止时间。返回该值可保留截止时间，返回 `None` 可清除。Worker 自动重试使用任务中保存的截止时间。自定义 `JobHandler` 在 Artisan 刷新截止时间时会收到原始任务载荷。回调返回错误时，命令停止并保留失败记录。

#### 按组重试已存储的失败记录 {#retrying-a-group-of-stored-failures}

自定义失败任务驱动可以覆写 `find_for_retry`，把命令 ID 解析为流。未知 ID 返回 `None`，存在但已无失败记录的分组返回空流。

```rust
use openrust::queue::{QueueResult, failed::{FailedJob, FailedJobRetryStream}};

fn retry_entries<'a>(
    rows: impl Iterator<Item = QueueResult<(String, FailedJob)>> + Send + 'a,
) -> FailedJobRetryStream<'a> {
    Box::pin(futures_util::stream::iter(rows))
}
```

每条记录与存储键一起返回。Artisan 用存储键报告进度并删除失败记录，每入队一条才读取下一条。读取或入队失败时，命令停止读取后续记录。

### 清理过期失败任务 {#pruning-failed-jobs}

运行 `queue:prune-failed` 删除超过 24 小时的失败记录。可用 `--hours` 设置其他保留时长。

```sh
./artisan queue:prune-failed --hours=48
```

命令输出删除条数。数据库失败任务存储分批删除，恰好等于截止时间或更新的记录会保留。该命令要求当前失败任务存储支持按时间清理。

## 清理队列任务 {#clearing-jobs-from-queues}

用 `queue:clear` 删除指定数据库或 Redis 队列中待执行、延迟和已预约的任务。省略连接名或 `--queue` 时使用对应配置的默认值。多个队列名用逗号分隔。

```sh
./artisan queue:clear database --queue=emails,reports
```

命令输出删除数量。已经运行的处理器仍可能继续执行，但其预约已移除。失败任务和批次记录由各自的命令管理。

生产环境需要在终端确认，或为明确的非交互操作传入 `--force`。应用可以在服务提供者中调用 `ClearCommand::prohibit(true)` 禁用该命令，禁用时 `--force` 也无法执行。

## 监控队列 {#monitoring-your-queues}

每次调用 `pop_using` 回调都会创建独立的容器和 Facade 作用域，包括未领取到任务的轮询。作用域服务和隐藏日志上下文不会与外层命令或下一次轮询共享。需要跨轮询保留的调度状态请显式保存在回调中。

Worker 默认按优先顺序检查队列。使用 `./artisan queue:work --queue=high,default,low --round-robin`，每次从上次成功领取的下一队列开始扫描，跳过空队列和暂停的队列。每个 Worker 独立记录位置，退出后重置。轮转分配的是领取机会，不保证执行时间相等。自定义 `pop_using` 回调自行决定顺序。

运行 `queue:monitor` 并传入逗号分隔的队列名或 `connection:queue`。省略连接名时使用应用默认连接。`--max` 默认为 1000。达到或超过阈值时输出 `ALERT` 并派发 `QueueBusy`，其余队列输出 `OK`。

```sh
./artisan queue:monitor database:emails,reports --max=100 --json
```

命令输出总数、待执行、延迟和已预约数量。JSON 中最早待执行任务使用 Unix 时间戳，文本输出显示等待时长。升级前缺少创建时间的 Redis 任务，可能使 `oldest_pending` 返回 `null`。

`queue::manager().connection_names()` 按名称排序列出已配置连接。驱动无法分别计数时，`sizes` 返回 `None`。数据库和 Redis 队列将延迟已到期或预约已过期的任务计入待执行数。Redis 从就绪列表的首项读取 `oldest_pending`。在 Worker 将到期任务移入该列表前，即使 `pending` 大于零，时间戳也可能是 `None`。

`sizes` 和 `queue:monitor --json` 用 `approximate: true` 标记 SQS 估算值。通过 Cloud 或首选后端为 SQS 的故障转移连接读取时也会保留此标记。

```rust
use openrust::queue;

let manager = queue::manager();
if let Some(sizes) = manager.sizes(manager.default_connection(), "emails").await? {
    println!("{}/{}", sizes.pending, sizes.total());
}
```

## 队列监听器

通过 `ListenerRegistry::listen_queued::<YourEvent>` 登记可序列化的事件及稳定的监听器 ID。Worker 在其应用内解析监听器。监听器的 `after_commit` 可将入队推迟到事务提交后。

## 托管队列

`Cloud` 门面读取应用的环境快照。`hosted()` 和启动流程使用相同的 `MANAGED_CLOUD` 布尔解析。`1`、`true`、`on` 和 `yes` 都可启用托管模式。未设置或值为空时关闭。`uses_managed_queues()` 独立检查 `queue.connections.cloud.driver`，不依赖默认队列连接。`queue()` 返回实际的托管 SQS 连接，`is_managed_queue("priority")` 严格匹配配置中的队列名。

Cloud 宏同步执行，拥有所有权的参数和返回值只要求 `Any`；`Rc<Cell<_>>` 等线程局部值保留在调用线程。应用会跨 Worker 共享注册表，因此注册回调仍须满足 `Send + Sync`。

托管应用可通过 `MANAGED_CLOUD_QUEUES_CONFIG` 提供以下 JSON 配置。嵌套的 `connection` 复用现有 SQS 驱动；`queues` 声明托管队列名。凭据由每个应用进程自行读取，不写入任务载荷。

```json
{
  "driver": "cloud",
  "queues": ["default", "priority"],
  "connection": {
    "region": "us-east-1",
    "queue": "default",
    "prefix": "https://sqs.us-east-1.amazonaws.com/123456789012",
    "after_commit": false
  },
  "agent": {"enabled": true, "socket": "/run/cloud-agent.sock"}
}
```

```rust
use openrust::support::facades::Cloud;

let managed = Cloud::uses_managed_queues()?;
let priority = Cloud::is_managed_queue("priority")?;
let queue = Cloud::queue()?;
let name = queue.get_connection_name();
let normalized = queue.normalize_queue(Some("priority"))?;
```

```sh
./artisan queue:work cloud --queue=priority
```

只有 `queue:work` 中匹配的单队列领取会启用 Agent；普通调用及多队列 Worker 使用 SQS。Agent 接收 `processed` 或 `released` 结果并负责 SQS 结算。结果上报的 HTTP 4xx 保留请求错误，连接故障和 HTTP 5xx 视为 Agent 失联。Unix 系统支持 Unix Agent 传输，其他系统可直接使用 SQS。跨进程凭据缓存和异常关联报告尚未提供；真实托管投递另行验收。

托管队列事件通过 `MANAGED_CLOUD_LOG_SOCKET` 输出逐行 JSON，默认地址为 `unix:///tmp/cloud-init.sock`，也支持 `tcp://host:port`。事件包括 `queued`、`started`、`processed`、`released`、`failed`；完成事件带有 `duration_ms` 和 UTC 微秒时间。传输故障返回 false，不中断队列操作；取消部分写入会关闭该连接，下一事件重新建连。

`queue:work` 守护进程在再次领取或停止时输出当前任务的完成事件；可重试的超时输出 `released` 并以 124 退出，保留 SQS 预留。`--once` 不派发守护进程停止事件。托管 Worker 内可通过 `Cloud::queue()?.processing_job_details()?` 读取当前队列、尝试次数和开始时间，无活动任务时返回 `None`。同一应用的并发 Worker 分别保留处理状态。

### 托管失败任务 {#managed-failed-jobs}

`cloud` 连接的终态失败会发送 `failed_job` 事件，包含 UUID v7、载荷、尝试次数和处理时间；其他连接继续使用原有失败任务存储。托管记录不重复写入普通失败任务表。原生错误预览保留最多 1001 个 Unicode 字符，暂不提供异常关联 ID。

通过正常命令重试托管下载链接：

```sh
./artisan queue:retry 'https://cloud.example.test/signed-failed-jobs'
./artisan queue:work cloud --queue=default
```

下载使用应用密钥环及所选加密算法。`Cloud-Payload-Version`、`Cloud-Encryption-Cipher` 请求头只包含协议版本和算法名，不发送密钥。版本 1 的分页载荷使用 `data` 和 `links.self`／`links.next`，兼容旧版单条载荷；按需读取下一页，只确认已迭代的记录，确认缓存按应用执行域隔离。HTTP 403 立即停止，其他请求错误最多尝试十次，以 500 毫秒起指数退避。

原生公开类型 `foundation::cloud::FailedJobProvider::find` 和存储接口的 `find_for_retry` 返回正式重试流，带有页面／记录组合键。接口的单条 `find` 遇到托管 URL 会明确拒绝，不把分页截断为一条。载荷承载原生排队任务，不执行其他语言序列化的任务；本地协议验收不代表已通过真实托管平台部署认证。

普通失败记录支持按队列清理及可选计数、裁剪：

```sh
./artisan queue:flush --queue=emails --hours=24
./artisan queue:flush --queue=emails --hours=0.5
```

保留小时数支持小数和负数；字面量 `--hours=0` 关闭时间过滤，`--hours=0.0` 则以当前时间为界。显式空队列名仍筛选空队列。第三方存储通过 `flush_queue`／`flush_before` 提供队列或绝对时间清理能力；不支持的组合明确报错，避免误删全部记录。

```rust
use openrust::queue::console::FlushFailedCommand;

// 在应用服务提供者的 boot 中设置。
FlushFailedCommand::prohibit(true)?;
```

禁止标记按应用隔离；命令显示警告并成功退出，在解析存储和处理保留小时数前生效。
