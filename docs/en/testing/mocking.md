# Mocking

## Replacing a container instance {#mocking-objects}

Use `TestApp::instance` with an `Arc<T>` for a concrete service or an `Arc<dyn Trait>` for a service contract. The fixture finishes booting before this method replaces the binding. Install the substitute before sending the requests or running the commands that should use it.

To make a substitute available during provider registration and boot, call `app.app().swap(value)` or `app.app().swap_as(service)` before the first request or command. `swap` accepts a concrete value and returns its shared `Arc<T>`. Use `swap_as` to supply an existing `Arc<T>` or `Arc<dyn Trait>`. The substitute is scoped to this application. Services already constructed with the original instance keep it.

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

For event-specific assertions, see [Testing events](../digging-deeper/events.md#testing).

## Facade spies {#facade-spies}

Use `TestApp::spy` to replace a facade's service in one test application and record subsequent calls. Inside an active application scope, use the facade's `spy` method directly. Rust's replacement implements the same service trait and explicitly records the calls that the test should observe.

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

`received` returns arguments in call order. Chain `with` or `with_args` to filter by value or predicate, and use `once` or `times` to check counts. `should_not_have_received` checks that no call was recorded. A replacement may forward calls to a previously resolved service when the test needs its behavior.

## Interacting with time {#interacting-with-time}

`TestApp::travel_to` freezes the application clock at a `Date`. `freeze_time` uses the current instant, and `freeze_second` drops its fractional second. Use `travel(5).minutes().await?` to move forward or pass a negative number to move backward. Days, weeks, months and years follow the fixture's application timezone. `travel_back().await?` restores the system clock.

Use `app.app().travel_to(timestamp).travel(1.month()).freeze_second()` when working with the native `Application` API. It counts calendar units in UTC, works before boot, and uses the same fixture clock. Call `app.app().travel_back()` to restore the system clock. Import `openrust::time::ToSpan` for spans.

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

`travel_to_for`, `freeze_time_for` and `freeze_second_for` restore the previous clock when the future ends, including on error or cancellation. The fixture's clock is used by `Date::now`, `Date::today`, Eloquent model timestamps and signed URL expiry checks. HTTP requests and Artisan commands dispatched by the fixture share that clock.

Database and file session handlers still check stored session expiry against system time. Array sessions measure time since the last write with an elapsed-time clock. Array, database and file cache TTLs, independent processes, elapsed-time timers and external services also use their own clocks.
