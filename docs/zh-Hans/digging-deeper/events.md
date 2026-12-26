# 事件

扩展可以通过 `registrar.events().listen(listener)` 注册监听器，也可以用 `registrar.events().discover(env!("CARGO_CRATE_NAME"))` 只发现监听器。完整的 crate 发现与该入口共用应用内的去重记录。`with_events` 回调在 Provider 启动前执行，监听器可以接收 `boot` 中派发的事件。

启用 `inertia` feature 后，在手动实现 `broadcast::Broadcast` 时可实现 `broadcast_props()`，返回以属性名（如 `account.status`）为键的 JSON 对象，以携带 Inertia 实时属性。即时广播与队列广播使用相同的实时属性载荷。

使用 `broadcast::event(value).to_others().await?` 排除发起请求的连接。当前请求的 `X-Socket-ID` 必须由点号分隔的两组数字组成。请求外可使用 `.except_socket("123.456")`。使用 `.via(...)` 指定广播连接，使用 `.on_connection(...)` 和 `.on_queue(...)` 指定投递任务的队列连接和名称。未指定队列选项时，优先使用已配置的 `broadcasting.queue_connection` 和 `broadcasting.queue`。

通过 `broadcast::public`、`broadcast::private` 或 `broadcast::presence` 直接向频道发送具名消息。负载须序列化为 JSON 对象。`send` 在活动事务提交后入队，`send_now` 立即发布，两者均支持相同的 Socket 和连接选项。具名消息没有本地事件身份，可以使用 `BroadcastFake::broadcast_named` 检查。

```rust
broadcast::private("exports.42")
    .send("export.progress", serde_json::json!({"percent": 75}))
    .to_others()
    .await?;
```

使用 `#[derive(event::Event)]` 和 `#[event(broadcast(private = "orders.{id}", name = "order.updated"))]` 声明类型化广播。频道占位可引用私有字段，模型字段按配置的路由键格式化。例如，`private = "orders.{order}"` 使用 `Order` 模型的路由键。载荷包含公开字段，支持 `#[event(rename = "order_id")]`，并省略标记 `#[event(skip)]` 的字段。添加 `immediately` 通过广播驱动直接发送。动态频道可用 `#[event(broadcast)]` 并实现 `openrust::broadcast::Broadcast::broadcast_on`。类型化广播等待活动事务提交。`broadcast_when()` 返回 false 或未返回频道时跳过投递，本地监听器仍会运行。无效载荷或即时投递失败会在执行监听器前终止派发。后续监听器失败时，已经成功的广播投递仍然有效。

使用 `event::dispatch_background(event)?` 或派生的 `.dispatch_background()?` 在当前进程中后台派发事件。任务继承调用方的应用作用域和 tracing span。存在活动事务时，所有监听器（包括 `at_dispatch`）均等待事务提交，回滚则丢弃事件。应用关闭时拒绝新的后台派发。HTTP 服务收到关闭信号后，在途请求和已接收的后台任务共用 `server.shutdown_timeout` 秒（默认 20 秒）的关闭期限。期限结束时取消剩余工作。

使用 `Application::configure_at(base_path).with_events(|events, config| { ... })` 注册额外的类型化监听器。回调接收应用 Dispatcher 和最终配置。应用首先注册 Provider 监听器，然后发现 `app` 监听器，最后按声明顺序运行 Builder 回调。现有编译期 `DiscoverEvents` 清单使用 `with_event_manifest`。

类型化 `openrust::event` 接口支持包含 `Queueable` 字段的队列事件。实现 `QueuedListener`，在应用启动时通过 `Dispatcher::listen_queued::<L>()` 注册监听器，并使用 `event::dispatch(event).await?` 派发事件。监听器由队列 Worker 执行并恢复模型，`should_queue` 在活动事务提交后判断。测试中可通过 `queue::fake()` 检查 `Queued<L>`，或通过 `RunsJobs::job(Queued::<L>::new(event))` 执行单次尝试。

注册式监听器使用 `ListenerRegistry::listen_queued::<Created<M>>()` 和 `Created::<M>::event_name()`，更新事件使用对应的 `Updated<M>` 接口。两者默认在事务提交后派发。Worker 重新读取模型，不恢复此前加载的关联。事件恢复时报告的无效载荷不会重试。

`Deleted<M>` 不能入队，因为 Worker 无法重新读取已删除的记录。请在非队列监听器中提取需要的字段值，再用这些值派发单独的任务。

Worker 恢复事件时若模型已不存在，默认删除任务，不调用监听器。在 `QueuedListenerOptions` 中设置 `fail_when_missing_models: true` 可改为记录失败。现有结构体字面量须补上新字段或使用 `..Default::default()`。

通过 `event::Dispatcher::current()?.listen(handler)` 注册异步类型化监听函数，监听函数接收 `Event<T>` 和可选的注入服务或配置分区。监听器在活动事务提交后执行。使用 `listen_at_dispatch(handler)` 在事务内部执行监听器。事务外的监听器按注册顺序执行。

在事务内派发普通类型化事件时，所有即时监听器成功后，才会登记广播和其余监听器。即使调用方捕获即时监听器错误并提交事务，本次失败的派发也不会留下待执行的广播或普通类型化监听器。提交后先广播，再运行其余监听器。

使用 `#[derive(openrust::event::Event)]` 声明类型化事件，通过 `.dispatch().await?` 派发事件值。事件类型上的 `#[event(at_dispatch)]` 使同步监听器在派发时执行。使用 `#[event::listener]` 或 `#[event::listener(at_dispatch)]` 声明异步监听函数。应用事件服务启动时发现 `app` crate 内的监听器。其他 crate 可通过应用 Dispatcher 的 `event::Dispatcher::discover("crate_name")` 入口注册。每个应用仅发现同一 crate 一次。

使用 `#[event::listener(queued, queue = "people", tries = 2)]` 声明异步函数或固有 `impl` 形式的队列监听器。事件类型须实现 `Queueable`。队列监听函数接收 `Event<T>`、可选的注入服务或配置分区和 `&Attempt`。`impl` 形式声明 `async fn handle`，可自定义 `should_queue`、`failed`、`middleware` 和需配置 `debounce_for` 的 `debounce_id`。使用 `connection` 和 `delay` 设置派发选项。宏独立于事件发现注册对应的队列 Worker 处理器。

使用具体模型类型监听 `openrust::model::{Created, Updated, Deleted}`，例如 `Event<Created<User>>`。创建和更新事件的队列监听器按主键重新读取模型。更新事件入队时仅保留变更列名，不保存字段值。删除事件使用同步监听器，需要后台处理时请另行派发携带所需值的任务。`model::without_events(future).await` 仅在当前任务内暂停模型事件，写入钩子仍会执行。

将 `event::fake()` 返回的替身保留到事务提交后。即使没有注册监听器，替身也会记录匹配的模型事件。事务中的事件仅在最外层提交后记录，回滚会丢弃待记录的事件。

使用 `event::dispatch` 时，在事件类型上标注 `#[event(at_dispatch)]` 会让队列监听器立即执行 `should_queue`，即使当前处于事务中。队列连接仍可将实际入队推迟到提交后。未标注时，检查等待事务提交，回滚时跳过。`dispatch_background` 始终等待事务提交。

## 生成事件与监听器 {#generating-events-and-listeners}

用 Artisan 生成事件和监听器模块。`--event` 指定事件类型，`--queued` 通过队列执行，`--test` 为监听器生成配套功能测试。传入 `--force` 可覆盖现有文件。

```sh
./artisan make:event OrderPlaced
./artisan make:listener LogOrder
./artisan make:listener RecordOrder --event=OrderPlaced --test
./artisan make:listener QueueOrder --queued
./artisan make:listener NotifyOrder --event=OrderPlaced --queued
```

`--event` 接受 `OrderPlaced` 等 PascalCase 事件名、`App/Events/OrderPlaced` 等应用限定名，或 `crate::app::events::order_placed::OrderPlaced` 等 Rust 路径。

在 Rust 模块树中声明生成的文件，并在应用构建器的 `with_event_manifest` 中传入 `openrust::foundation::events::DiscoverEvents::new(&[register_orders])`。未使用 `--event` 的队列监听器在注册时指定事件类型。生成的事件通过 Serde 派生队列所需的序列化能力。

```rust
use crate::app::{
    events::order_placed::OrderPlaced,
    listeners::{log_order, notify_order, queue_order, record_order},
};
use openrust::events::{EventResult, ListenerRegistry};

fn register_orders(registry: &mut ListenerRegistry) -> EventResult<()> {
    log_order::register(registry, OrderPlaced::NAME)?;
    record_order::register(registry, OrderPlaced::NAME)?;
    queue_order::register::<OrderPlaced>(registry, OrderPlaced::NAME)?;
    notify_order::register(registry, OrderPlaced::NAME)
}
```

## 注册监听器与订阅者

在应用中声明注册函数，通过 `with_event_manifest(DiscoverEvents::new(&[register_orders]))` 接入。应用启动时加载编译后的清单。实现 `Subscriber` 后，可用 `Event::subscribe` 成组登记监听器。运行 `./artisan event:list --event=orders --json` 查看注册结果。

在清单中调用 `registry.listen_class::<OrderListener>("orders.created", Delivery::Sync)?` 注册监听器类型，也可以在应用作用域内调用 `Event::listen_class`。在应用容器中为该类型绑定工厂，异步依赖可用 `bind_async`。派发到该监听器时，框架从所属应用的容器解析实例。缺少绑定会使派发失败。使用 `Delivery::AfterCommit` 时，实例在派发时解析，事务成功提交后调用。

需要动态发现时，实现 `ShouldBeDiscovered`，用 `with_listener` 接入监听器注册。用 `with_event_manifest(discover_events())` 接入生成的清单。启动时，发现条件读取当前应用并决定是否注册监听器。条件返回错误时，本次清单注册失败。通过 `Event::listen` 手动注册的监听器独立于发现条件。

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::{Event, Listener, ShouldBeDiscovered},
    events::{
        Delivery, EventContext, EventError, EventFuture, EventResult,
        ListenerRegistry, ListenerResponse, NamedEvent,
    },
    foundation::{Application, events::DiscoverEvents},
};

struct OrderListener;

impl ShouldBeDiscovered for OrderListener {
    fn should_be_discovered(app: &Application) -> EventResult<bool> {
        app.environment(Some("production".into()))
            .map(bool::from)
            .map_err(EventError::Unavailable)
    }
}

impl Listener for OrderListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event.downcast_ref::<NamedEvent<u64>>()
                .ok_or(EventError::InvalidPayload)?;
            Ok(Some(ListenerResponse::Value(Box::new(*event.payload()))))
        })
    }
}

fn register_orders(registry: &mut ListenerRegistry) -> EventResult<()> {
    registry.listen("orders.created", Arc::new(OrderListener), Delivery::Sync)
}

fn discover_events() -> DiscoverEvents {
    DiscoverEvents::new(&[]).with_listener::<OrderListener>(register_orders)
}
```

### 生产环境的事件发现 {#event-discovery-in-production}

事件缓存是可选的部署优化。应用启动时，如果缓存与编译清单匹配，就复用有条件监听器的启用结果。缓存缺失、损坏或不匹配时，启动会重新计算条件，且不写入文件。手动监听器和无条件注册照常执行。

在部署环境执行 `./artisan event:cache`，将发现结果写入 `storage/framework/cache/events.json`。用 `APP_EVENTS_CACHE` 指定绝对路径或相对应用根目录的路径。使用配置缓存时，将此项设为服务的进程环境变量。启动后可用 `get_cached_events_path()` 查询解析后的路径。部署新构建或修改发现条件后，重新生成缓存。执行 `./artisan event:clear` 删除文件，下次启动时重新判断条件。

模型生命周期处理程序可在服务提供者启动时注册为 [Eloquent 观察者](../eloquent/getting-started.md#observers)。

## 派发事件

调用 `Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?`，也可派发实现 `contracts::events::Event` 的类型。精确匹配的监听器按注册顺序执行，随后执行匹配的通配符组。`ListenerResponse::Stop` 停止传播，`Event::until` 返回首个监听响应。

类型化事件可通过 `Event::interfaces()` 声明共享契约名称，并用 `Event::listen` 按该名称注册监听器。例如，订单事件可返回 `&["orders.lifecycle"]`，与其他订单事件共用监听器。精确契约监听器在事件自身的精确和通配监听器之后按声明顺序执行。处理器收到原始载荷，通配匹配使用实际派发的事件名。

## 数据库事务提交后派发

通过 `Event::dispatch_in_transaction` 显式传入当前事务。用 `Delivery::AfterCommit` 延后单个监听器，或实现 `ShouldDispatchAfterCommit` 并调用 `Event::dispatch_after_commit` 延后整个事件。保存点成功提交后，回调留到最外层提交执行。回滚会清除受影响范围内的回调。没有活动事务时立即执行。提交后的回调失败以 `DatabaseError::AfterCommit` 报告。

模型专属回调见[观察者与数据库事务](../eloquent/getting-started.md#observers-and-database-transactions)。

## 延迟派发事件 {#deferring-events}

用 `Event::defer(None, async { … })` 收集事件，在回调返回 `Ok` 后按顺序派发。传入 `Some(&["orders.created"])` 可只延迟指定名称。回调返回错误时丢弃待派发事件。延迟范围属于当前异步任务和应用。显式传入数据库事务时，使用上节的事务派发接口。

在延迟作用域内调用 HTTP 内核时，可以选择 `openrust::foundation::http::events` 中的 `RequestReceived::NAME` 和 `RequestHandled::NAME`。内核分别在请求开始和响应准备完成时捕获快照。回调返回前注册的监听器可以收到这些延迟事件。

## 测试 {#testing}

对于类型化事件，在应用作用域中安装 `event::fake()`，并在执行消费者期间持有返回的 `EventFake`。默认记录所有类型化事件，可链式调用 `only::<E>()` 和 `except::<E>()` 选择和排除类型。使用 `dispatched::<E>()` 获取类型化负载快照，并使用 `assert_dispatched`、`assert_dispatched_where`、`assert_dispatched_times`、`assert_not_dispatched`、`assert_not_dispatched_where` 或 `assert_nothing_dispatched` 检查派发记录。替身会拦截监听器、队列任务及类型化广播。事务中的派发在提交后记录，声明 `#[event(at_dispatch)]` 的事件在同步派发时立即记录。后台派发在获准执行后记录，事务中的后台派发还须等待提交。回滚会丢弃延迟的事件。释放替身后恢复先前的应用级替身。

HTTP 请求、Artisan 命令和应用作用域共享同一个活动的类型化事件替身。不同的应用实例分别记录各自的事件。

使用 `broadcast::fake()` 记录类型化广播，同时保持事件监听器运行。`BroadcastFake::broadcasted::<E>()` 和 `broadcast_named` 返回广播快照，包括广播名称、频道、JSON 负载、排除的 Socket ID、广播连接和是否通过队列投递。使用 `assert_broadcasted`、`assert_broadcasted_where`、`assert_broadcasted_times`、`assert_not_broadcasted` 和 `assert_nothing_broadcasted` 检查记录。为相应事件类型安装事件替身时，也会拦截广播本身。

并发请求共享所属应用的活动广播替身。释放嵌套替身后恢复仍然有效的外层替身，不同应用分别维护广播记录。带有 Inertia 实时属性的广播在替身记录和实际投递中具有一致的 `__inertia` 负载。

`TestApp::fake_events` 在当前测试应用记录选中的事件分发。处于应用作用域时也可调用 `Event::fake`。传空切片选中所有事件，传入事件全名限定范围，或调用 `except` 让指定事件继续交给监听器。

```rust
use openrust::{
    contracts::events::Dispatcher as _,
    events::{Dispatcher, EventContext, NamedEvent},
    testing::TestApp,
};
use std::sync::Arc;

#[tokio::test]
async fn records_order_events() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| builder)?;
    let fake = app.fake_events(&["orders.created"]).await?;
    let dispatcher = app.app().make::<Dispatcher>().await?;
    dispatcher.dispatch(
        Arc::new(NamedEvent::new("orders.created", 42_u64)),
        &mut EventContext::new(),
    ).await?;

    fake.assert_dispatched_times("orders.created", 1)
        .assert_not_dispatched("orders.cancelled");
    Ok(())
}
```

被 fake 的事件跳过监听器、队列和广播。提交后分发的事件在事务提交后才记录，回滚会丢弃事件。用 `dispatched` 取得已记录的负载并检查具体类型。替身随测试应用释放，也可通过再次安装 fake 替换。

选中所有事件时，替身也会记录 `TransactionBeginning`、`TransactionRolledBack` 等数据库事务生命周期事件。验证回滚丢弃某个延迟派发的应用事件时，可在安装替身时只选择该事件，或用 `assert_not_dispatched` 断言该事件名。

### 作用域内的事件替身 {#scoped-event-fakes}

在应用作用域内，`Event::fake_for` 使用临时替身执行异步回调，并返回回调的结果。空列表选择所有事件。`Event::fake_except_for` 允许列出的事件交给监听器，其余事件由替身记录。若要在整个应用中使用相同的排除规则，可调用 `Event::fake_except`，直到安装另一个替身。

```rust
use openrust::{events::NamedEvent, support::facades::Event};

let order_id = Event::fake_for(
    async {
        Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?;
        Ok(42_u64)
    },
    &["orders.created"],
).await?;
assert_eq!(order_id, 42);
```

作用域随回调的 Future 生效，并绑定对应的分发器。嵌套作用域在结束时恢复外层替身，返回错误或取消也一样。并发请求与单独派生的任务使用各自的作用域或应用级替身。

### 按事件负载筛选 {#matching-event-payloads}

在应用作用域内，`Event::fake_when` 按事件全名或接收事件的回调选择事件。`Event::fake_for_when` 在异步回调内应用相同规则。名称列表为空时，由筛选回调决定。`except` 和 `except_when` 让符合排除规则的事件继续交给常规监听器，即使替身已选中该事件。

```rust
use openrust::{contracts::events::Event as Payload, events::NamedEvent, support::facades::Event};

let is_priority = |event: &dyn Payload| {
    event.name() == "orders.created"
        && event.downcast_ref::<NamedEvent<u64>>()
            .is_some_and(|order| *order.payload() >= 42)
};
let fake = Event::fake_when(&[], is_priority)?;
Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?;
Event::dispatch(NamedEvent::new("orders.created", 17_u64)).await?;

fake.assert_dispatched_once("orders.created")
    .assert_dispatched_where("orders.created", is_priority)
    .assert_not_dispatched_where("orders.created", |event| !is_priority(event));
```

用 `dispatched_where` 按派发顺序读取符合条件的负载。带 `Where` 的方法接收筛选回调，按名称的方法沿用现有签名。

## 暂存事件

`Dispatcher::push(Arc<dyn Event>)` 暂存事件，`flush(name, context)` 派发对应的 `_pushed` 监听器。重复 flush 会再次派发，需用 `forget_pushed` 显式清除；这与 `defer`、事务提交后派发不同。应用中的暂存数据随请求／队列作用域隔离；作用域内清除不会删除其他请求的共享监听器。
