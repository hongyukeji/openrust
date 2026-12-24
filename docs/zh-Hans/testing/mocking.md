# 测试替身

## 替换容器实例 {#mocking-objects}

向 `TestApp::instance` 传入 `Arc<T>` 替换具体服务，或传入 `Arc<dyn Trait>` 替换服务契约。该方法在测试应用完成启动后替换绑定。发送需要使用替身的请求或执行相应命令之前，先安装替身。

如果 Provider 的注册或启动过程需要替身，请在第一次请求或命令之前调用 `app.app().swap(value)` 或 `app.app().swap_as(service)`。`swap` 接收具体值并返回共享的 `Arc<T>`。`swap_as` 接收已有的 `Arc<T>` 或 `Arc<dyn Trait>`。替身仅作用于当前应用。已用原实例构造的服务会继续持有该实例。

```rust
use std::sync::Arc;
use openrust::testing::TestApp;

#[tokio::test]
async fn replaces_a_service() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| builder)?;
    app.instance(Arc::new(String::from("test value"))).await?;

    assert_eq!(app.app().make::<String>().await?.as_str(), "test value");
    Ok(())
}
```

事件断言见[事件测试](../digging-deeper/events.md#testing)。

## 门面调用记录 {#facade-spies}

使用 `TestApp::spy` 在当前测试应用中替换门面服务并记录后续调用。已有应用作用域时，也可直接调用门面的 `spy`。Rust 替身实现相同的服务 trait，并显式记录测试需要检查的调用。

```rust
use std::sync::Arc;
use openrust::{
    container::ServiceKey,
    support::facades::Facade,
    testing::{FacadeSpy, TestApp},
};

trait Reporter: Send + Sync {
    fn send(&self, report: &str);
}

struct Reports;

impl Facade for Reports {
    type Service = dyn Reporter;

    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<dyn Reporter>()
    }
}

struct RecordingReporter(FacadeSpy<String>);

impl Reporter for RecordingReporter {
    fn send(&self, report: &str) {
        self.0.record("send", report.to_owned());
    }
}

#[tokio::test]
async fn records_reports() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| builder)?;
    let spy = app.spy::<Reports, _>(|calls| Arc::new(RecordingReporter(calls))).await?;

    app.app().make::<dyn Reporter>().await?.send("daily");
    spy.should_have_received("send").with("daily".to_owned()).once();
    Ok(())
}
```

`received` 按调用顺序返回参数。可用 `with` 按值筛选，或用 `with_args` 按回调筛选，再用 `once` 或 `times` 检查次数。`should_not_have_received` 断言方法未被调用。需要保留原服务的行为时，替身可以将调用转发给此前解析的实例。

## 控制测试时间 {#interacting-with-time}

`TestApp::travel_to` 将应用时钟冻结在给定的 `Date`。`freeze_time` 冻结当前时刻，`freeze_second` 冻结在当前整秒。用 `travel(5).minutes().await?` 向前移动，传负数可向后移动。天、周、月和年的计算使用测试应用的时区。调用 `travel_back().await?` 恢复系统时间。

使用原生 `Application` API 时，可调用 `app.app().travel_to(timestamp).travel(1.month()).freeze_second()`。它按 UTC 日历单位进行计算，支持启动前使用，并与测试夹具共用时钟。调用 `app.app().travel_back()` 恢复系统时间。导入 `openrust::time::ToSpan` 构造区间。

```rust
use openrust::{support::Date, testing::TestApp};

#[tokio::test]
async fn travels_five_minutes() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| builder)?;
    app.freeze_second_for(async |app, start| {
        let later = app.travel(5).minutes().await?;
        assert_eq!(later.as_date_time().timestamp().as_second(), start.as_date_time().timestamp().as_second() + 300);
        assert_eq!(Date::now(None)?, later);
        Ok(())
    }).await?;
    Ok(())
}
```

`travel_to_for`、`freeze_time_for` 和 `freeze_second_for` 会在 Future 结束后恢复之前的时钟，返回错误或取消也一样。`Date::now`、`Date::today`、Eloquent 模型时间戳和签名 URL 的过期检查都读取测试应用的时钟。由该测试应用发起的 HTTP 请求和 Artisan 命令共用这个时钟。

数据库及文件会话处理器仍按系统时间判断已存会话是否过期。数组会话用单调时钟计算距上次写入经过的时间。数组、数据库和文件缓存的 TTL，以及独立进程、耗时计时器和外部服务也各自使用自己的时钟。
