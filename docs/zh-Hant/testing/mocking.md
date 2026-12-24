# 測試替身

## 替換容器實例 {#mocking-objects}

向 `TestApp::instance` 傳入 `Arc<T>` 替換具體服務，或傳入 `Arc<dyn Trait>` 替換服務契約。此方法在測試應用程式完成啟動後替換綁定。傳送需要使用替身的請求或執行相應命令之前，先安裝替身。

如果 Provider 的註冊或啟動過程需要替身，請在第一次請求或指令之前呼叫 `app.app().swap(value)` 或 `app.app().swap_as(service)`。`swap` 接收具體值並傳回共享的 `Arc<T>`。`swap_as` 接收既有的 `Arc<T>` 或 `Arc<dyn Trait>`。替身只作用於目前的應用程式。已用原實例建構的服務會繼續持有該實例。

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

事件斷言請見[事件測試](../digging-deeper/events.md#testing)。

## 門面呼叫記錄 {#facade-spies}

使用 `TestApp::spy` 在目前的測試應用程式中替換門面服務，並記錄後續呼叫。已有應用程式作用域時，也能直接呼叫門面的 `spy`。Rust 替身實作相同的服務 trait，並明確記錄測試需要檢查的呼叫。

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

`received` 依呼叫順序傳回參數。可以用 `with` 依值篩選，或用 `with_args` 依回呼篩選，再用 `once` 或 `times` 檢查次數。`should_not_have_received` 斷言方法未被呼叫。需要保留原服務行為時，替身可以把呼叫轉送給先前解析出的實例。

## 控制測試時間 {#interacting-with-time}

`TestApp::travel_to` 將應用程式時鐘凍結在指定的 `Date`。`freeze_time` 凍結目前時刻，`freeze_second` 凍結在目前整秒。使用 `travel(5).minutes().await?` 向前移動，傳入負數可向後移動。天、週、月和年的計算使用測試應用程式的時區。呼叫 `travel_back().await?` 還原系統時間。

使用原生 `Application` API 時，可呼叫 `app.app().travel_to(timestamp).travel(1.month()).freeze_second()`。它依 UTC 日曆單位進行計算，支援啟動前使用，並與測試夾具共用時鐘。呼叫 `app.app().travel_back()` 還原系統時間。匯入 `openrust::time::ToSpan` 建構區間。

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

`travel_to_for`、`freeze_time_for` 和 `freeze_second_for` 會在 Future 結束後還原原有時鐘，傳回錯誤或取消也一樣。`Date::now`、`Date::today`、Eloquent 模型時間戳記和簽章 URL 的過期檢查都讀取測試應用程式的時鐘。由該測試應用程式發出的 HTTP 請求和 Artisan 命令共用此時鐘。

資料庫及檔案工作階段處理器仍依系統時間判斷已儲存的工作階段是否過期。陣列工作階段用單調時鐘計算距上次寫入經過的時間。陣列、資料庫和檔案快取的 TTL，以及獨立程序、耗時計時器和外部服務也各自使用自己的時鐘。
