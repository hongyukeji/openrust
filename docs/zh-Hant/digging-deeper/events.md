# 事件

擴充套件可以透過 `registrar.events().listen(listener)` 註冊監聽器，也可以用 `registrar.events().discover(env!("CARGO_CRATE_NAME"))` 只探索監聽器。完整的 crate 探索與此入口共用應用程式內的去重記錄。`with_events` 回呼在 Provider 啟動前執行，監聽器可以接收 `boot` 中派發的事件。

啟用 `inertia` feature 後，在手動實作 `broadcast::Broadcast` 時可實作 `broadcast_props()`，回傳以屬性名稱（如 `account.status`）為鍵的 JSON 物件，以攜帶 Inertia 即時屬性。即時廣播與佇列廣播使用相同的即時屬性酬載。

使用 `broadcast::event(value).to_others().await?` 排除發起請求的連線。目前請求的 `X-Socket-ID` 必須由點號分隔的兩組數字組成。請求外可使用 `.except_socket("123.456")`。使用 `.via(...)` 指定廣播連線，使用 `.on_connection(...)` 和 `.on_queue(...)` 指定投遞任務的佇列連線和名稱。未指定佇列選項時，優先使用已設定的 `broadcasting.queue_connection` 和 `broadcasting.queue`。

透過 `broadcast::public`、`broadcast::private` 或 `broadcast::presence` 直接向頻道傳送具名訊息。酬載須序列化為 JSON 物件。`send` 在活動交易提交後加入佇列，`send_now` 立即發布，兩者皆支援相同的 Socket 和連線選項。具名訊息沒有本機事件身分，可以使用 `BroadcastFake::broadcast_named` 檢查。

```rust
broadcast::private("exports.42")
    .send("export.progress", serde_json::json!({"percent": 75}))
    .to_others()
    .await?;
```

使用 `#[derive(event::Event)]` 與 `#[event(broadcast(private = "orders.{id}", name = "order.updated"))]` 宣告型別化廣播。頻道預留位置可參照私有欄位，模型欄位依設定的路由鍵格式化。例如，`private = "orders.{order}"` 使用 `Order` 模型的路由鍵。酬載包含公開欄位，支援 `#[event(rename = "order_id")]`，並省略標記 `#[event(skip)]` 的欄位。加入 `immediately` 透過廣播驅動程式直接傳送。動態頻道可用 `#[event(broadcast)]` 並實作 `openrust::broadcast::Broadcast::broadcast_on`。型別化廣播等待活動交易提交。`broadcast_when()` 傳回 false 或未傳回頻道時略過投遞，本機監聽器仍會執行。無效酬載或即時投遞失敗會在執行監聽器前終止派送。後續監聽器失敗時，已成功的廣播投遞仍然有效。

使用 `event::dispatch_background(event)?` 或派生的 `.dispatch_background()?` 在目前程序中背景派送事件。任務繼承呼叫端的應用程式作用域和 tracing span。存在活動交易時，所有監聽器（包括 `at_dispatch`）均等待交易提交，回滾則捨棄事件。應用程式關閉時拒絕新的背景派送。HTTP 服務收到關閉訊號後，進行中的請求與已接收的背景任務共用 `server.shutdown_timeout` 秒（預設 20 秒）的關閉期限。期限結束時取消剩餘工作。

使用 `Application::configure_at(base_path).with_events(|events, config| { ... })` 註冊額外的型別化監聽器。回呼接收應用程式 Dispatcher 和最終設定。應用程式首先註冊 Provider 監聽器，接著探索 `app` 監聽器，最後依宣告順序執行 Builder 回呼。現有編譯期 `DiscoverEvents` 清單使用 `with_event_manifest`。

型別化 `openrust::event` 介面支援包含 `Queueable` 欄位的佇列事件。實作 `QueuedListener`，在應用啟動時透過 `Dispatcher::listen_queued::<L>()` 註冊監聽器，並使用 `event::dispatch(event).await?` 派送事件。監聽器由佇列 Worker 執行並恢復模型，`should_queue` 在活動交易提交後判斷。測試中可透過 `queue::fake()` 檢查 `Queued<L>`，或透過 `RunsJobs::job(Queued::<L>::new(event))` 執行單次嘗試。

註冊式監聽器使用 `ListenerRegistry::listen_queued::<Created<M>>()` 和 `Created::<M>::event_name()`，更新事件使用對應的 `Updated<M>` 介面。兩者預設在交易提交後派發。Worker 重新讀取模型，不還原先前載入的關聯。事件還原時回報的無效承載資料不會重試。

`Deleted<M>` 無法入列，因為 Worker 無法重新讀取已刪除的記錄。請在非佇列監聽器中擷取所需的欄位值，再以這些值派發獨立任務。

Worker 還原事件時若模型已不存在，預設刪除任務，不呼叫監聽器。在 `QueuedListenerOptions` 中設定 `fail_when_missing_models: true` 可改為記錄失敗。現有結構體常值須補上新欄位或使用 `..Default::default()`。

透過 `event::Dispatcher::current()?.listen(handler)` 註冊非同步型別化監聽函式，監聽函式接收 `Event<T>` 和選用的注入服務或設定區段。監聽器在活動交易提交後執行。使用 `listen_at_dispatch(handler)` 在交易內部執行監聽器。交易外的監聽器依註冊順序執行。

在交易內派發一般型別化事件時，所有即時監聽器成功後，才會登記廣播和其餘監聽器。即使呼叫端捕獲即時監聽器錯誤並提交交易，本次失敗的派發也不會留下待執行的廣播或一般型別化監聽器。提交後先廣播，再執行其餘監聽器。

使用 `#[derive(openrust::event::Event)]` 宣告型別化事件，透過 `.dispatch().await?` 派發事件值。事件型別上的 `#[event(at_dispatch)]` 使同步監聽器在派發時執行。使用 `#[event::listener]` 或 `#[event::listener(at_dispatch)]` 宣告非同步監聽函式。應用程式事件服務啟動時探索 `app` crate 內的監聽器。其他 crate 可透過應用程式 Dispatcher 的 `event::Dispatcher::discover("crate_name")` 入口註冊。每個應用程式僅探索同一 crate 一次。

使用 `#[event::listener(queued, queue = "people", tries = 2)]` 宣告非同步函式或固有 `impl` 形式的佇列監聽器。事件型別須實作 `Queueable`。佇列監聽函式接收 `Event<T>`、選用的注入服務或設定區段和 `&Attempt`。`impl` 形式宣告 `async fn handle`，可自訂 `should_queue`、`failed`、`middleware` 和需設定 `debounce_for` 的 `debounce_id`。使用 `connection` 和 `delay` 設定派發選項。巨集獨立於事件探索註冊對應的佇列 Worker 處理器。

使用具體模型型別監聽 `openrust::model::{Created, Updated, Deleted}`，例如 `Event<Created<User>>`。建立和更新事件的佇列監聽器依主鍵重新讀取模型。更新事件入列時僅保留變更欄名，不儲存欄位值。刪除事件使用同步監聽器，需要背景處理時請另行派發攜帶所需值的工作。`model::without_events(future).await` 僅在目前工作內暫停模型事件，寫入鉤子仍會執行。

將 `event::fake()` 回傳的替身保留到交易提交後。即使未註冊監聽器，替身也會記錄符合條件的模型事件。交易中的事件僅在最外層提交後記錄，回滾會捨棄待記錄的事件。

使用 `event::dispatch` 時，在事件型別上標註 `#[event(at_dispatch)]` 會讓佇列監聽器立即執行 `should_queue`，即使目前處於交易中。佇列連線仍可將實際入列延至提交後。未標註時，檢查會等待交易提交，回滾時略過。`dispatch_background` 一律等待交易提交。

## 產生事件與監聽器 {#generating-events-and-listeners}

使用 Artisan 產生事件和監聽器模組。`--event` 指定事件型別，`--queued` 透過佇列執行，`--test` 為監聽器產生配套功能測試。傳入 `--force` 可覆寫現有檔案。

```sh
./artisan make:event OrderPlaced
./artisan make:listener LogOrder
./artisan make:listener RecordOrder --event=OrderPlaced --test
./artisan make:listener QueueOrder --queued
./artisan make:listener NotifyOrder --event=OrderPlaced --queued
```

`--event` 接受 `OrderPlaced` 等 PascalCase 事件名稱、`App/Events/OrderPlaced` 等應用程式限定名稱，或 `crate::app::events::order_placed::OrderPlaced` 等 Rust 路徑。

在 Rust 模組樹中宣告產生的檔案，並在應用程式建構器的 `with_event_manifest` 中傳入 `openrust::foundation::events::DiscoverEvents::new(&[register_orders])`。未使用 `--event` 的佇列監聽器在註冊時指定事件型別。產生的事件透過 Serde 衍生佇列所需的序列化能力。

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

## 註冊監聽器與訂閱者

在應用程式中宣告註冊函式，透過 `with_event_manifest(DiscoverEvents::new(&[register_orders]))` 接入。應用程式啟動時載入已編譯的清單。實作 `Subscriber` 後，可使用 `Event::subscribe` 成組註冊監聽器。執行 `./artisan event:list --event=orders --json` 查看註冊結果。

在清單中呼叫 `registry.listen_class::<OrderListener>("orders.created", Delivery::Sync)?` 註冊監聽器型別，也可以在應用程式作用域內呼叫 `Event::listen_class`。在應用程式容器中為該型別繫結工廠，非同步依賴可用 `bind_async`。派送到該監聽器時，框架從所屬應用程式的容器解析實例。缺少繫結會使派送失敗。使用 `Delivery::AfterCommit` 時，實例在派送時解析，交易成功提交後呼叫。

需要動態探索時，實作 `ShouldBeDiscovered`，用 `with_listener` 接入監聽器註冊。用 `with_event_manifest(discover_events())` 接入產生的清單。啟動時，探索條件讀取目前應用並決定是否註冊監聽器。條件回傳錯誤時，本次清單註冊失敗。透過 `Event::listen` 手動註冊的監聽器獨立於探索條件。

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

### 正式環境的事件探索 {#event-discovery-in-production}

事件快取是選用的部署最佳化。應用程式啟動時，如果快取與編譯清單相符，就會重用有條件監聽器的啟用結果。快取遺失、損毀或不相符時，啟動會重新計算條件，且不寫入檔案。手動監聽器與無條件註冊照常執行。

在部署環境執行 `./artisan event:cache`，將探索結果寫入 `storage/framework/cache/events.json`。用 `APP_EVENTS_CACHE` 指定絕對路徑或相對於應用程式根目錄的路徑。使用設定快取時，將此項設為服務的程序環境變數。啟動後可用 `get_cached_events_path()` 查詢解析後的路徑。部署新版或修改探索條件後，重新產生快取。執行 `./artisan event:clear` 刪除檔案，下次啟動時重新判斷條件。

模型生命週期處理程式可在服務提供者啟動時註冊為 [Eloquent 觀察者](../eloquent/getting-started.md#observers)。

## 派送事件

呼叫 `Event::dispatch(NamedEvent::new("orders.created", 42_u64)).await?`，也可派送實作 `contracts::events::Event` 的型別。精確比對的監聽器依註冊順序執行，接著執行符合的萬用字元群組。`ListenerResponse::Stop` 停止傳播，`Event::until` 傳回第一個監聽回應。

型別化事件可透過 `Event::interfaces()` 宣告共用契約名稱，並用 `Event::listen` 依該名稱註冊監聽器。例如，訂單事件可回傳 `&["orders.lifecycle"]`，與其他訂單事件共用監聽器。精確契約監聽器在事件本身的精確與萬用字元監聽器之後依宣告順序執行。處理程式收到原始承載資料，萬用字元比對使用實際派送的事件名稱。

## 資料庫交易提交後派送

透過 `Event::dispatch_in_transaction` 明確傳入目前交易。使用 `Delivery::AfterCommit` 延後單一監聽器，或實作 `ShouldDispatchAfterCommit` 並呼叫 `Event::dispatch_after_commit` 延後整個事件。儲存點成功提交後，回呼保留至最外層提交時執行。復原會清除受影響範圍內的回呼。沒有使用中的交易時立即執行。提交後的回呼失敗會以 `DatabaseError::AfterCommit` 回報。

模型專屬回呼見[觀察者與資料庫交易](../eloquent/getting-started.md#observers-and-database-transactions)。

## 延遲派送事件 {#deferring-events}

以 `Event::defer(None, async { … })` 收集事件，在回呼傳回 `Ok` 後依序派送。傳入 `Some(&["orders.created"])` 可僅延遲指定名稱。回呼傳回錯誤時捨棄待派送事件。延遲範圍屬於目前的非同步工作和應用程式。明確傳入資料庫交易時，使用上一節的交易派送介面。

在延遲作用域內呼叫 HTTP 核心時，可以選擇 `openrust::foundation::http::events` 中的 `RequestReceived::NAME` 與 `RequestHandled::NAME`。核心分別在請求開始與回應準備完成時擷取快照。在回呼傳回前註冊的監聽器可以收到這些延遲事件。

## 測試 {#testing}

對於型別化事件，在應用程式作用域中安裝 `event::fake()`，並在執行消費者期間持有傳回的 `EventFake`。預設記錄所有型別化事件，可鏈式呼叫 `only::<E>()` 和 `except::<E>()` 選取和排除型別。使用 `dispatched::<E>()` 取得型別化酬載快照，並使用 `assert_dispatched`、`assert_dispatched_where`、`assert_dispatched_times`、`assert_not_dispatched`、`assert_not_dispatched_where` 或 `assert_nothing_dispatched` 檢查派送記錄。替身會攔截監聽器、佇列任務及型別化廣播。交易中的派送在提交後記錄，宣告 `#[event(at_dispatch)]` 的事件在同步派送時立即記錄。背景派送在獲准執行後記錄，交易中的背景派送還須等待提交。復原會捨棄延後的事件。釋放替身後還原先前的應用程式層級替身。

HTTP 請求、Artisan 命令和應用程式作用域共用同一個活動的型別化事件替身。不同的應用程式執行個體分別記錄各自的事件。

使用 `broadcast::fake()` 記錄型別化廣播，同時保持事件監聽器執行。`BroadcastFake::broadcasted::<E>()` 和 `broadcast_named` 傳回廣播快照，包括廣播名稱、頻道、JSON 酬載、排除的 Socket ID、廣播連線和是否透過佇列投遞。使用 `assert_broadcasted`、`assert_broadcasted_where`、`assert_broadcasted_times`、`assert_not_broadcasted` 和 `assert_nothing_broadcasted` 檢查記錄。為相應事件型別安裝事件替身時，也會攔截廣播本身。

並行請求共用所屬應用程式的活動廣播替身。釋放巢狀替身後還原仍然有效的外層替身，不同應用程式分別維護廣播記錄。帶有 Inertia 即時屬性的廣播在替身記錄和實際投遞中具有一致的 `__inertia` 酬載。

`TestApp::fake_events` 在目前的測試應用程式記錄選定的事件派發。處於應用程式作用域時也可呼叫 `Event::fake`。傳入空切片以選取所有事件，傳入完整事件名稱限定範圍，或呼叫 `except` 讓指定事件繼續交給監聽器。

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

被 fake 的事件會略過監聽器、佇列及廣播。提交後派發的事件在交易提交後才記錄，回復會捨棄事件。使用 `dispatched` 取得記錄的酬載並檢查具體型別。替身隨測試應用程式釋放，也可透過再次安裝 fake 替換。

選取所有事件時，替身也會記錄 `TransactionBeginning`、`TransactionRolledBack` 等資料庫交易生命週期事件。驗證復原是否捨棄某個延遲派發的應用程式事件時，可在安裝替身時只選取該事件，或使用 `assert_not_dispatched` 驗證該事件名稱。

### 作用域內的事件替身 {#scoped-event-fakes}

在應用程式作用域內，`Event::fake_for` 使用暫時替身執行非同步回呼，並傳回回呼的結果。空清單會選取所有事件。`Event::fake_except_for` 允許列出的事件交給監聽器，其餘事件由替身記錄。若要在整個應用程式使用相同的排除規則，可呼叫 `Event::fake_except`，直到安裝另一個替身。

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

作用域隨回呼的 Future 生效，並繫結對應的分發器。巢狀作用域結束時會還原外層替身，傳回錯誤或取消也一樣。並行請求與獨立衍生的工作使用各自的作用域或應用程式層級的替身。

### 依事件酬載篩選 {#matching-event-payloads}

在應用程式作用域內，`Event::fake_when` 依事件全名或接收事件的回呼選取事件。`Event::fake_for_when` 在非同步回呼內套用相同規則。名稱清單為空時，由篩選回呼決定。`except` 和 `except_when` 讓符合排除規則的事件繼續交給一般監聽器，即使替身已選取該事件。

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

使用 `dispatched_where` 依派發順序讀取符合條件的酬載。帶有 `Where` 的方法接收篩選回呼，依名稱的方法沿用現有簽章。

## 暫存事件

`Dispatcher::push(Arc<dyn Event>)` 暫存事件，`flush(name, context)` 派發對應的 `_pushed` 監聽器。重複 flush 會再次派發，需用 `forget_pushed` 明確清除；這與 `defer`、交易提交後派發不同。應用程式中的暫存資料依請求／佇列作用域隔離；作用域內清除不會刪除其他請求的共享監聽器。
