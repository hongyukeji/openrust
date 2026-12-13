# 上下文

在请求、命令、任务或应用作用域中，通过 `openrust::context` 为当前执行添加可序列化的数据。公开数据会进入日志上下文，隐藏数据通过 `get_hidden` 读取。

```rust
use openrust::context::{self, Context};

async fn record_tenant() {
    context::add("tenant", 42_u64);
    context::add_hidden("token", "secret");
    let scope = Context::current().expect("application context");
    tokio::spawn(scope.scope(async {
        assert_eq!(context::get::<u64>("tenant"), Some(42));
        assert!(context::has("tenant"));
        context::forget_hidden("token");
    })).await.unwrap();
}
```

`Context::current()` 在应用作用域之外返回 `None`。克隆上下文会共享同一执行作用域，`is_request()` 判断是否为 HTTP 请求。数据辅助函数在应用作用域之外触发 panic。`get` 和 `get_hidden` 在键缺失或无法反序列化为指定类型时返回 `None`；已保存的 JSON null 可通过 `get::<Option<T>>` 读取为 `Some(None)`。序列化失败会记录日志并保留已有值。`all` 返回公开数据，`forget` 移除公开键。

`Application::scope` 首次使用时启动应用，再在独立执行作用域中运行异步闭包或 Future。启动失败时会 panic。需要处理启动错误时，先调用 `boot().await`。即使在 HTTP 请求中嵌套调用，各次作用域的上下文数据、记忆化结果和作用域服务也各自独立。需要延续已有上下文时，通过 `Context::current()` 捕获，并使用其 `scope` 方法。

```rust
let url = app.scope(async || {
    openrust::url::to("/users")
}).await;
```

## 记忆化数据

使用 `openrust::once` 在请求、命令、任务或应用作用域中复用同一调用位置的异步计算结果。依赖键的数据使用 `once_for`。也可通过 `openrust::context` 调用这两个函数。

```rust
async fn squared(number: u64) -> u64 {
    openrust::once_for(number, |number| async move { number * number }).await
}
```

闭包不能捕获外部变量。结果必须可克隆，包括以 `Result` 返回的错误。并发调用共享同一次计算。如果所有等待者均已取消，下次调用会重新计算。计算发生 panic 时传播给等待者，下次调用可以重试。两个函数均需要应用上下文。

在异步函数上使用 `#[openrust::once]`，以函数的全部参数为键记忆化结果。参数须实现 `Hash`，并拥有所有权或具有静态生命周期。支持不接收 `self` 的关联函数。

```rust
#[openrust::once]
async fn display_name(id: u64, name: String) -> String {
    format!("{id}: {name}")
}
```

## 捕获上下文

在 HTTP 请求或 Artisan 命令中，通过 `Context` Facade 为当前执行添加数据。例如，中间件可以调用 `Context::add("trace_id", trace_id.into())?`。`add_many` 批量添加，`add_if` 保留已有值。键按字符串精确匹配。

键缺失或值为 JSON null 时，`get` 返回 `None`，可用 `has` 区分两种情况。`only` 和 `except` 读取子集，`forget` 移除键，`pull` 同时读取并移除。`push`、`pop` 和 `stack_contains` 操作 JSON 列表，比较使用严格相等。计数器使用带溢出检查的整数运算。

## 作用域上下文

`Context::scope(future, data, hidden).await` 在当前上下文之上叠加临时数据。同步回调使用 `scope_sync`。完成、报错、取消或 panic 后恢复外层字段。并发子作用域各自维护临时字段。

应用任务可以在 `Container::scope` 内从容器解析 `openrust::log::context::Repository`。不同的执行生命周期各用一个仓库。队列集成会接入自动传递和还原事件。

```rust
use openrust::log::{LogContext, context::Repository};

fn main() {
    let context = Repository::default();
    context.add("trace_id", "outer".into());
    context.add_hidden("job_token", "secret".into());

    context.scope_sync(
        || assert_eq!(context.get("trace_id"), Some("inner".into())),
        LogContext::from_iter([("trace_id".into(), "inner".into())]),
        LogContext::new(),
    );
    assert_eq!(context.get("trace_id"), Some("outer".into()));
    assert!(context.get("job_token").is_none());
    assert_eq!(context.get_hidden("job_token"), Some("secret".into()));
}
```

## 隐藏上下文

通过 `add_hidden`、`get_hidden` 和对应方法保存不应进入日志元数据的字段。公开 Context 字段作为第二个 JSON 对象追加到日志，排在单条日志字段之后。占位符替换只读取单条日志字段。

在编译后的参数注入元数据中使用 `openrust::container::attributes::Context::<T>::new(key)`。通过 `.hidden()` 读取隐藏字段，通过 `.with_default(value)` 或 `.with_default_using(factory)` 为缺失或 null 设置默认值。字段必须能反序列化为声明的 Rust 类型。 [日志](../the-basics/logging.md)

## 队列 Context

`Queue::dispatch` 在入队前捕获公开和隐藏 Context。Worker 在每次尝试的独立作用域中恢复它们。隐藏字段不会写入日志，但会进入队列载荷，可用 `dehydrating` 回调移除。应用启动时注册 `dehydrating` 和 `hydrated` 回调。

```rust
use openrust::support::facades::Context;

fn configure_queue_context() -> Result<(), openrust::log::context::ContextError> {
    Context::dehydrating(|context| context.forget_hidden("secret"))?;
    Context::hydrated(|context| context.add("hydrated", serde_json::json!(true)))?;
    Ok(())
}
```
