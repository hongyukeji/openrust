# 佇列

## 產生工作型別 {#generating-job-classes}

`Queueable` 工作、事件或工作流程中的模型來自其預設連線以外的具名連線時，承載資料會保存連線名稱和主鍵。Worker 從各自的來源連線重新讀取模型。來自預設連線的模型按主鍵儲存。模型清單保留順序和重複項目，並略過遺失資料列。

在衍生 `Queueable` 的輸入結構體的固有 impl 上使用 `#[openrust::queue::job]` 宣告工作。等候 `dispatch()` 加入佇列並取得 `JobId`，或者等候 `dispatch_sync()` 透過同步佇列執行。非同步處理方法可接收 `Inject<T>`、`Section<T>` 和 `&Attempt`。目前屬性支援 `name`、`queue`、`tries`、`max_errors`、`backoff`、`timeout`、`retry_for` 及 `fail_when_missing_models`。

使用 `debounce_for` 延遲派送，並按去抖 ID 保留最新工作。定義 `debounce_id(&self)` 區分紀錄，使用 `max_wait` 限制等待視窗。明確派送延遲優先，同步工作略過去抖。處理器開始執行時重設等待視窗，中介軟體在進入處理器前釋放工作時保留該視窗。

入列回傳錯誤時，派送端若仍持有去抖紀錄，會嘗試還原前一筆工作的 UUID 和等待視窗。快取與佇列不共用交易。若連線在寫入後中斷，工作仍可能已經入列，處理器應依業務鍵去重。

`max_wait` 依首次派送的應用程式時鐘計算，支援 `500.milliseconds()` 等次秒時長。達到期限後的首次派送不再額外等待。舊工作進入處理器或派送失敗時，不能清除新工作已接管的紀錄。自訂快取驅動需支援 `compare_and_swap`，並以零 TTL 表示條件刪除。跨程序使用時，派送端與 Worker 需要共用快取。

Worker 只在快取中存在另一個有效的工作 UUID 時略過目前工作。預設情況下，一般佇列讀取快取失敗時記錄警告並繼續執行；搜尋同步遇到快取服務錯誤時交由佇列重試。

若預設 Redis 副本可能回傳舊識別碼，在所有派送端及 Worker 同時設定 `QUEUE_DEBOUNCE_STORE=database` 和 `QUEUE_DEBOUNCE_FAIL_CLOSED=true`，並先遷移資料庫快取表。去抖 UUID 與等待視窗將透過指定快取儲存區讀寫，內建資料庫儲存區從寫入端讀取。未指定時沿用預設快取。切換前先排空舊工作；既有鍵不會遷移，過期或清空指定儲存區仍會遺失紀錄。

若佇列早於快取恢復時不能執行歸屬不明的工作，請在所有 Worker 設定 `QUEUE_DEBOUNCE_FAIL_CLOSED=true`。一般與隔離 Worker 在去抖識別碼缺失、無效或無法讀取時均依例外重試，不執行處理器或推進工作鏈。重試會消耗嘗試次數；若快取已永久遺失或鍵已過期，須先依業務紀錄核對最新工作，再處理失敗工作。此選項無法辨識副本回傳的過時但格式有效的 UUID。

派送端也開啟嚴格模式後，入列前先寫入待確認標記，成功後才公布 UUID。相同鍵的派送端與 Worker 遇到待確認標記會短暫等待，約兩秒仍未確認則回報錯誤。升級時先更新全部 Worker，再更新派送端。程序中斷後，請暫停該鍵的派送，依權威業務紀錄與佇列核對最新工作，再呼叫 `openrust::queue::recover_debounce_owner(&job, id).await?`。它只補回缺失的識別碼或確認同一工作的待定標記；已有相同識別碼也回傳 `true`。回傳 `false` 時重新核對，不要覆寫其他工作。此操作不派送工作，也不還原已遺失的等待視窗。

佇列服務啟動時會檢查預設連線、資料庫佇列表名、批次表名，以及使用 `database-uuids` 時的失敗任務表名。表名支援 `table` 或 `schema.table`。任務名稱在任務中必須唯一，回呼名稱在回呼中必須唯一。遇到衝突可透過 `#[queue::job(name = "reports.export")]` 或 `#[queue::callback(name = "reports.finished")]` 指定名稱。

啟動前可將 `&openrust::config::queue::Queue` 傳給 `openrust::queue::validate` 檢查型別化設定。預設連線必須列在 `connections` 中，選用 `sync` 時也要宣告。應用程式完全未設定佇列時仍使用 `sync`。可在 `booted` 中更新佇列設定或註冊自訂驅動程式。回呼執行完畢後，應用程式會核對最終設定和驅動程式註冊情形，檢查過程不會連線至後端。註冊名為 `database` 的自訂驅動程式時，由它的工廠讀取設定中的 `table` 值。設定錯誤會阻止 HTTP、Artisan 和 Worker 啟動。

型別化任務派送先解析連線與佇列，再登記提交後回呼。連線不存在時，派送會立即回報錯誤。交易內可以先取得任務 ID，最外層交易提交後，Worker 和佇列替身才能看到任務。回復至儲存點會捨棄該儲存點之後登記的任務。`queue::dispatch_sync` 立即執行，使用相同資料庫連線的寫入會參與目前的交易。

排程器每次執行時借用已註冊的任務，編碼輸入並選定派送目標，任務無需實作 `Clone`。變更預設連線會影響下一輪排程。已發起、尚未執行的派送仍使用本輪選定的應用程式和目標。

使用 `queue::bulk((first, second)).on_connection("database").on_queue("emails").await?` 派送獨立任務，依輸入順序取得任務 ID。省略 `on_queue` 時保留各任務的佇列。可傳入單一任務、任務元組或迭代器，不能傳入批次，也不會建立批次紀錄。交易提交後才派送，回滾時不派送。即使在同一分組內，部分任務也可能在發生錯誤前已經入列。重試前應先核對已接收的任務。

使用資料庫或 Redis 佇列時，在交易中等待型別化任務派送或 `queue::bulk` 會保存當時的公開和隱藏日誌上下文。交易中隨後修改或新增的欄位不會傳給這些任務。隱藏欄位也會隨任務傳輸，請勿在其中存放憑證。

使用 `queue::chain((first, second)).then(more).await?` 派送型別化工作鏈。支援單一工作、工作元組及相同型別工作的迭代器，可透過 `on_connection`、`on_queue` 選擇工作鏈的連線和佇列，並使用 `delay` 延遲第一個工作。後續去抖工作在前一個工作成功後登記等待視窗。被取代的工作停止所屬工作鏈。

應用測試中持有 `let fake = queue::fake();` 即可記錄型別化工作派送。使用 `assert_pushed::<Job>()`、`assert_pushed_where::<Job>(...)`、`assert_pushed_times::<Job>(count)` 和 `assert_chained::<(First, Second)>()` 檢查記錄及路由。替身保留派送時的模型快照，交易內派送在提交後記錄，釋放替身後恢復上一層替身或真實佇列。使用 `only::<Job>()` 和 `except::<Job>()` 選擇記錄的工作型別。

匯入 `openrust::testing::RunsJobs` 後，使用 `app.job(job).attempt(2).await` 執行單次工作嘗試，透過 `assert_succeeded`、`assert_released_after`、`assert_deleted` 或 `assert_failed` 斷言結果。`in_batch()` 可檢查批次工作追加及取消，`chain()` 可檢查工作鏈修改。測試會恢復模型及執行中介軟體，且不會派送後續工作或呼叫失敗掛鉤。使用 `app.callback(callback).then().await?`、`catch(error)` 或 `finally()` 執行回呼，並可設定測試批次的工作計數及取消狀態。

缺少必要模型且啟用 `fail_when_missing_models` 時，單次執行應使用 `assert_failed_with::<queue::MissingModels>()` 取代 `QueueError` 斷言。對 `error()` 中的錯誤向下轉型後可讀取 `model()` 和 `keys()`。預設刪除策略使用 `assert_deleted()`。

型別化任務還原時若缺少資料列，`QueueError::MissingModels` 會攜帶模型名稱和主鍵。舊式任務和子程序傳回的未註冊模型仍需處理 `MissingModel(String)`。

模型清單格式錯誤或位元組主鍵無效時，任務會在查詢模型前解碼失敗。錯誤會指出欄位名稱，Worker 不會重試該承載資料。

同一次任務執行中多次呼叫 `release`、`delete` 或 `fail`，且處理器回傳 `Ok(())` 時，以最後一次請求為準。例如先呼叫 `fail` 再呼叫 `delete`，最終會刪除任務。

鏈內批次在 `names()` 和斷言診斷中均顯示為 `batch`。請用 `batch(index)` 讀取批次，`get::<J>(index)` 在該位置傳回 `None`。

`assert_chained` 失敗時會列出以預期任務開頭的實際任務鏈，只顯示任務名稱，不輸出承載資料。

使用 `queue::fake()` 時，`find_batch(id)` 的總數包含鏈上的每個任務。執行 `cancel_batch(id)` 後，重新查詢批次即可讀取取消時間，先前取得的快照不會改變。

批次計數欄位和 `processed_jobs()` 由 `u32` 改為 `u64`。隔離回呼支援完整範圍，持久化計數仍須符合資料庫有號 32 位元整數欄位的範圍。

批次 JSON 改用底線欄位名稱：`total_jobs`、`pending_jobs`、`failed_jobs`、`processed_jobs`、`created_at`、`cancelled_at` 和 `finished_at`。未命名批次的 `name` 為 `null`，不再輸出內部 `options`。`progress()` 傳回 `u8` 百分比。

`app.job()` 使用預設連線名稱，不解析投遞驅動程式。單次執行使用任務宣告的佇列，未宣告時使用 `default`，不讀取連線設定中的佇列名稱。

`chain()` 和 `added_to_batch()` 記錄本次嘗試提出的操作，即使工作自行釋放或傳回錯誤也能斷言。這些斷言不能證明已派送。Worker 不會在釋放或失敗時提交這些追加操作。

處理方法可呼叫 `Attempt::prepend_to_chain` 或 `Attempt::append_to_chain`，傳入單一型別化工作、元組或迭代器。前置工作保留傳入順序。新增步驟在本次嘗試成功或明確刪除自己時加入工作鏈，編碼失敗會使本次嘗試進入終態失敗。

型別化批次的 Worker 在確認保留前持久化成員結算，並在派送後續工作前記錄新增鏈成員及後續工作。若 Worker 在該交易提交後結束，後續保留將確認已結算成員或繼續派送已記錄的後續工作，無須再次執行已完成的處理方法。

使用 `queue::chain(first).catch(callback).await?` 登記終態失敗回呼。在衍生 `Queueable` 的輸入型別的 impl 上使用 `#[openrust::queue::callback]`，定義非同步 `catch(self, error: &openrust::Error)` 方法，也可宣告接收自有捕獲參數和錯誤參照的非同步函式。Worker 執行回呼時從資料庫還原模型欄位，模型缺失預設略過回呼。

使用 `queue::batch([first, second]).name("Import").then(callback).await?` 建立型別化批次。等待後傳回 `BatchId`，使用 `queue::find_batch(id).await?` 查詢持久化進度。批次支援型別化 `then`、`catch` 和 `finally` 回呼。資料庫交易內的派送須等待交易提交。

`QueueFake` 獨立於工作型別選擇記錄批次。使用 `assert_batched`、`assert_batch_count` 和 `assert_nothing_batched` 檢查批次，`PushedBatch` 提供工作、鏈步驟、路由及回呼。`JobList::batch` 讀取巢狀批次，`Pushed::chain_catch` 讀取鏈失敗回呼，`CallbackList::get::<C>(index)` 使用派送時的模型快照恢復回呼。替身有效期間，`queue::find_batch` 和 `queue::cancel_batch` 支援已記錄的批次。

型別化批次可包含獨立工作和工作鏈。使用 `queue::batch((first, queue::chain((second, third))))` 讓第一個工作獨立執行，另外兩個依序執行。批次中的工作鏈不能指定第一個工作的延遲。

批次也可作為工作鏈的一個步驟。使用 `queue::chain(first).then(queue::batch([second, third])).then(last)`，批次完成後繼續工作鏈。以批次開始的工作鏈傳回 `ChainDispatched::Batch(id)`，且不能設定第一個步驟的延遲。

父批次的工作鏈可以包含子批次。子批次在父批次中計為一個成員，並在子批次完成後結算。

終態成員在結算交易中一併記錄待執行回呼及批次後續步驟。Worker 結束後，後續保留恢復剩餘回呼及續步。每個回呼傳回後才確認完成，因此在確認前中斷的回呼可能再次執行。外部副作用應具備等冪性。

子批次因成員失敗而取消時，在其成員完成結算後，父批次將子批次步驟結算為失敗，並保留錯誤訊息供父批次失敗回呼使用。

批次成員失敗時會取消批次並停止外層工作鏈，除非批次允許失敗。外層工作鏈的失敗回呼收到原始工作錯誤。手動取消的批次在成員結算後停止剩餘工作鏈。

執行中的工作可使用 `Attempt::batch_id` 取得批次 ID，並透過 `Attempt::add_to_batch` 在成功完成時加入型別化工作或工作鏈。釋放本次嘗試時捨棄新增成員。`Attempt::cancel_batch` 在嘗試結束時請求取消批次，包括釋放的嘗試。

定義同步 `middleware(&self)` 方法，根據恢復後的工作資料選擇中介層。可傳回 `Middleware`、元組、選用中介層或 `MiddlewareGroup`。首個中介層透過 `Next::run().await` 包裝後續中介層和處理方法。 在傳回 `openrust::Result<()>` 的非同步函式上使用 `#[openrust::queue::middleware]`。服務、設定區段與 `&Attempt` 位於 `Next` 前，擁有所有權的建構參數位於其後。

Artisan 在 `app/jobs` 下產生工作模組。佇列工作攜帶可序列化資料並註冊 Worker 所需的處理器。用 `--sync` 產生的工作在等待其 `dispatch` Future 時直接執行。`--test` 產生配套功能測試，`--force` 覆寫現有檔案。

```sh
./artisan make:job SendReport --test
./artisan make:job LocalReport --sync
```

在應用程式中宣告產生的模組，在服務提供者的 `boot` 方法呼叫 `register_jobs`。範例先執行本機工作，再派送佇列工作。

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

透過 `--batched` 產生可加入批次的工作。同時傳入 `--sync` 時，Artisan 會選擇批次佇列範本。

```sh
./artisan make:job BatchReport --batched --test
```

宣告模組，並在服務提供者的 `boot` 方法呼叫 `BatchReport::register()`。產生的處理器略過已取消的批次，`handle` 接收可選的批次 ID。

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

## 建立與派送工作

應用程式啟動時透過 `QueueManager::register` 或 `Queue::register` 登記穩定的工作名稱。`JobHandler` 從 `Payload` 讀取 JSON 資料，並透過 `JobContext` 取得連線、佇列和嘗試次數。使用 `Queue::dispatch` 將工作送往已設定的連線。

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

匯入 `openrust::time::ToSpan`，使用 `DispatchOptions::default().delay(5.minutes())` 設定相對佇列延遲。同一方法接受 `Timestamp` 或 `ZonedDateTime` 以指定絕對時間。資料庫佇列依資料庫時鐘保存相對延遲，並保留絕對時間戳記。

### 佇列模型關聯 {#queued-model-relationships}

單一模型用 `ModelIdentifier::capture`，集合用 `ModelCollectionIdentifier::capture`。在任務的 Serde 欄位宣告模型型別，將識別資料寫入 `Payload`。JSON 保存帶型別的鍵、資料庫連線名稱和已載入的關聯路徑。在已註冊的處理器呼叫 `restore`。模型查詢走寫入連線、略過全域作用域，再補載已登記的關聯。用 `Model::named_relations` 登記這些路徑。派送前的關聯查詢條件不會保留。

用 `without_relations` 省略擷取的關聯路徑，模型的預設關聯仍會載入。單一模型缺失時傳回 `DatabaseError::ModelNotFound`，由處理器決定如何處理。集合略過缺失資料列，保留承載資料中的順序和重複鍵。

模型型別由編譯時的處理器決定。佇列沿用既有 JSON 格式，由 Rust 型別解析模型。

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

用 `QueueError::execution(error)` 包裝任務執行錯誤，`QueueError::backend(error)` 包裝後端錯誤。兩者保留原始來源物件，不要求來源錯誤實作 Clone 或序列化。複製 QueueError 會共用該來源物件；直接建立變體時，source 欄位接收 `Arc<dyn Error + Send + Sync>`。佇列載荷格式維持不變。

#### 模型缺失 {#ignoring-missing-models}

任務依賴特定模型時，呼叫 `ModelIdentifier::restore_for_job().await?`。模型缺失時預設立即將任務標記為失敗。派送時呼叫 `Payload::delete_when_missing_models()` 可靜默確認該任務。兩種情況都會釋放唯一任務鎖。靜默確認會將該成員記為批次成功，並停止其任務鏈。其他資料庫錯誤沿用既有處理。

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

#### 自訂 Pivot 模型 {#queued-custom-pivots}

在自訂模型的 `Model::queueable_pivots` 方法登記可還原的關聯。對每個產生該模型的關聯傳回 `relation.queueable_pivot()`，沿用相同的中介表、鍵和時間戳記設定。擷取和還原仍使用模型識別介面。有主鍵時保存主鍵，否則保存兩端鍵，多型 Pivot 還會保存型別鑑別值。Worker 先比對編譯時登記的關聯，再查詢資料表。還原後仍可用原表和關聯鍵更新或刪除記錄。

一個 Pivot 集合使用相同的關聯定義。還原傳回資料庫符合條件的記錄，略過缺失資料列及重複識別。Pivot 集合還原時不會重新載入擷取的關聯路徑。

```rust
use openrust::database::eloquent::{Model, QueueablePivot, relations::BelongsToMany};

pub fn queueable_membership<U: Model, R: Model>() -> QueueablePivot {
    BelongsToMany::<U, R>::new("role_user", "user_id", "role_id", "id", "id")
        .queueable_pivot()
}
```

## Bus 派送 {#bus-dispatch}

用 `Bus::dispatch(payload, options, transaction)` 或 `dispatch_to_queue` 派送已登錄的佇列工作。`dispatch_sync` 使用同步佇列，保留工作中介軟體和事件。`dispatch_now` 在目前程序經應用程式的 `pipe_through` 管線呼叫已登錄的處理常式。`bulk` 接收承載資料與選項配對，依序傳回結果，遇到第一個錯誤即停止。用 `Bus::map` 登錄處理常式，用 `has_command_handler` 或 `get_command_handler` 查詢。

在 HTTP 請求內等待 `Bus::dispatch_after_response(payload, options)` 完成登錄，工作在終止階段同步執行。可在應用程式組裝時用 `without_dispatching_after_responses` 切換為立即執行。持久佇列的 Worker 依已登錄名稱解析編譯後的處理常式，並解碼 JSON 承載資料。

## 唯一工作 {#unique-jobs}

使用 `#[queue::job(unique)]` 依工作類型去重，或用 `#[queue::job(unique_for = 1.hours())]` 限制持鎖時間。定義 `fn unique_id(&self) -> u32` 可依記錄區分工作，傳回值也可使用其他實作 `Display` 的型別。兩種選項只能選一個，且不能與 `debounce_for` 一起使用。`dispatch_sync()` 跳過去重。`queue::fake()` 在目前替身中獨立去重。

底層處理器可在 `JobHandler::unique_job(&self, payload: &Payload) -> Option<UniqueJob>` 傳回唯一策略。`id` 在已註冊的工作名稱內識別工作。派送程序和 Worker 分開執行時，將 `via` 設為 `redis` 等共享快取儲存庫。`for_seconds` 可指定鎖租期。重複派送傳回 `DispatchResult::Duplicate`。

預設策略在重試期間保留鎖，在成功或最終失敗時釋放。設定 `until_processing: true` 可在處理常式執行前釋放。使用中交易的唯一工作在提交後取得鎖，明確指定 `after_commit: false` 會傳回錯誤。批次工作依批次派送規則處理。

## 連線與預約

應用程式骨架預設使用 `QUEUE_CONNECTION=database`。執行 `./artisan migrate` 建立 `jobs` 資料表。`sync` 立即執行並傳回處理結果，`database` 和 `redis` 將工作加入佇列。連線可以設定預設佇列和 `retry_after`。使用 `Delay::For` 設定相對時長，或使用 `Delay::Until` 指定絕對時間。

Redis 將正延遲和工作保留的截止時間向上取整至毫秒。零延遲的工作可以立即領取。

預設 `jobs` 資料表使用 `(queue, id)` 索引支援依序領取。在 PostgreSQL 上，Worker 會跳過其他 Worker 鎖定的工作，用一條陳述式領取最早可執行且未鎖定的工作。

持久化連線透過佇列與工作契約提供 `pop`、`delete` 和 `release`。預約到期後可重新領取工作，舊控制代碼無法確認或釋放新預約。Redis 的 `block_for` 以秒為單位，`null` 立即傳回，`0` 持續等待工作。

可透過 `DB_QUEUE_FAILED_CONNECTION` 和 `DB_QUEUE_FAILED_TABLE` 單獨指定失敗任務的連線與資料表，預設使用應用程式資料庫和 `failed_jobs`。需要縮短 Redis 等待時間時，可將 `openrust::config::queue::RedisQueue::new().block_for(std::time::Duration::from_millis(250))` 包裝為 `ConnectionConfig::Redis` 後序列化。整數形式的 `block_for` 仍以秒為單位。

### 註冊自訂驅動程式 {#custom-queue-drivers}

需要非同步初始化時，在 `with_services` 中用 `app.queue().extend("reports", |container, definition| async move { ... })` 註冊工廠，回傳實作 `openrust::contracts::queue::Queue` 的具體型別。應用程式在啟動回呼結束後檢查驅動程式註冊。首次佇列操作在獨立作用域內初始化連線，並行操作共用成功的初始化結果。工廠失敗後，下次操作可重試。

檢查非同步驅動程式的 `clearable()` 能力或呼叫 `into_any()` 前，先用 `Queue::connection_async(Some("reports")).await?` 等待初始化並取得實際驅動程式。同步的 `Queue::connection` 可在尚未連線至後端時回傳延遲初始化的控制代碼。

透過 `ConnectionConfig::custom("reports").queue("exports").settings(options)` 建立連線，加入 `openrust::config::queue::Queue`。在每個應用和 Worker 解析連線前呼叫 `services.queue().configure(config)`。用 `Queue::extend_typed` 或 `services.queue().extend` 註冊工廠。透過 `definition.name()` 取得連線名稱、`definition.config()` 取得型別化設定、`definition.settings::<ReportOptions>()?` 借用原始物件。使用設定快取時改用 `json_settings(options)?` 和 `definition.json_settings::<ReportOptions>()?`，透過 `definition.raw_config()` 讀取原始 JSON。驅動程式名稱忽略 ASCII 大小寫，連線名稱區分大小寫。

在服務提供者中以 `Queue::extend("custom", connector)?` 註冊連線工廠，再將 `config/queue.rs` 中具名連線的 `driver` 設為 `custom`。工廠接收應用程式容器、連線名稱和完整連線設定，並傳回 `Arc<dyn openrust::contracts::queue::Queue>`。傳回的連線名稱和預設佇列需與設定一致。

連線依應用程式快取。首次並行解析可能建立多個候選連線，因此工廠須能安全重試。自訂佇列驅動程式支援派送和預約。批次使用內建資料庫、Redis、Beanstalkd 或 SQS 驅動程式。

對於連線和佇列相同的連續一般任務，`queue::bulk` 先逐一發送 `JobQueueing`，再將整組交給驅動程式。預設的 `bulk` 依序呼叫 `push`，遇到第一個錯誤就停止。收到 `JobQueueing` 只能說明任務準備派送。

資料庫和 Redis 驅動程式在寫入成功後發送 `JobQueued`，其中包含驅動程式傳回的任務 ID。此時監聽器發生錯誤會記入日誌，不會觸發重試或切換至備用連線。資料庫寫入若仍在交易內，後續仍可能回滾。

## 其他佇列連線 {#additional-queue-connections}

`null` 連線捨棄工作。`deferred` 在 HTTP 請求或 Artisan 指令成功後，在同一程序執行。`background` 在同一終止階段啟動獨立 Artisan 程序。這些連線沒有持久預約，派送延遲不影響執行。發起程序啟動子程序後即可返回。發起程序結束後，背景工作仍可完成。Deferred 和 Background 支援唯一工作，需要使用中的 HTTP 或 Artisan 生命週期。生命週期略過工作或啟動失敗時釋放鎖。背景子程序在處理結束後釋放鎖。設定有限的 `for_seconds` 可在程序異常結束時回收鎖。成功的 Worker 嘗試也會執行本次登錄的生命週期工作。部署時維持生產端和 Worker 的處理常式名稱與 JSON 欄位相容。PHP 序列化物件和閉包使用獨立的線格式。

`deferred` 和 `background` 連線在生命週期回呼執行時擷取公開和隱藏 Context，派送後的更新也會傳給工作。設定提交後派送時，先等待交易提交。回復交易或生命週期失敗時，略過 Context 擷取和工作執行。持久佇列在派送時擷取快照。

在 Windows 上，背景工作透過 stdin 接收酬載。發起程序結束後，擷取端可從 stdout 和 stderr 讀到 EOF，背景工作仍能繼續執行。

依優先順序設定 `failover.connections`。發佈失敗時嘗試下一個連線，連線開始失敗時派送 `QueueFailedOver`。Failover 連線從首選連線讀取和預約。為持久備援連線單獨啟動 Worker。儲存寫入成功但確認失敗時可能重複執行，工作處理常式須維持冪等。

### Beanstalkd {#beanstalkd}

設定 `QUEUE_CONNECTION=beanstalkd`，並設定 `BEANSTALKD_QUEUE_HOST`、`BEANSTALKD_QUEUE_PORT`（預設 11300）、`BEANSTALKD_QUEUE` 和 `BEANSTALKD_QUEUE_RETRY_AFTER`。執行 `./artisan queue:work beanstalkd --queue=default`。每個佇列對應一個 tube，由伺服器管理工作延遲與預約到期。Worker 逾時應短於預約有效期。可用連線設定的 `block_for` 啟用阻塞預約。

確認和釋放由持有預約的 TCP 工作階段執行。工作鏈分兩次操作發佈下一項和確認目前工作，兩步之間當機可能重複發佈後繼工作。參考版本的 Beanstalkd 驅動程式同樣未提供 `queue:clear`。

跨佇列連線時，來源 Worker 按後繼工作的連線、佇列和延遲設定直接派送，再確認目前工作。目的端派送和來源確認可以獨立失敗，工作處理常式應保持冪等。

### Amazon SQS {#amazon-sqs}

透過 `openrust::config::queue::Queue::from_env(env)?` 建立型別化設定，在呼叫 `queue.into_value()?` 前用 `queue.add_connection("exports", SqsQueue::new().queue("exports"))` 加入具名連線。`AWS_ENDPOINT_URL_SQS` 優先於 `SQS_ENDPOINT`。託管佇列以目前 `MANAGED_CLOUD_QUEUES_CONFIG` 中的佇列清單、端點和憑證為準，快取設定不會覆寫這些欄位。

設定 `QUEUE_CONNECTION=sqs`、`SQS_PREFIX`、`SQS_QUEUE` 與 `AWS_DEFAULT_REGION`，也可直接提供完整佇列 URL。`SQS_SUFFIX` 只套用於佇列名稱，放在 `.fifo` 之前。憑證可由 AWS 憑證鏈提供，也可設定存取金鑰、祕密金鑰及選用的工作階段權杖。`SQS_ENDPOINT` 指定自訂服務端點。建立佇列後執行 `./artisan queue:work sqs`。

FIFO 可使用 `Payload::on_group` 和 `with_deduplication_id` 設定穩定識別碼。空白的去重 ID 使用佇列的內容去重設定。逐訊息延遲適用於標準佇列。SQS 可見性逾時控制重新投遞，Worker 逾時應短於可見期。

型別化任務可使用 `queue::dispatch(job).on_group("orders").deduplication_id("order-42").await?`。去重 ID 僅對 SQS FIFO 佇列生效。

SQS 標準佇列將訊息延遲向上取整至秒。延遲超過 15 分鐘時，Worker 每次最多延遲 900 秒重新傳送訊息，並保留原定到期時間。FIFO 佇列拒絕單則訊息的正延遲。

用 `QueueManager::register_deduplicator` 註冊具名回呼，再在酬載上用 `with_deduplicator` 選擇它。SQS FIFO 會傳入序列化工作和解析後的佇列 URL。傳回穩定 ID，或傳回 `None` 使用內容去重。在所有可能將工作加入佇列的程序中使用同名註冊，包括派送鏈後繼工作的 Worker。

設定 `SQS_OVERFLOW_ENABLED=true` 後，序列化大小達到 1 MiB 的承載資料存入快取，SQS 訊息攜帶指標。透過 `SQS_OVERFLOW_STORE` 讓生產者與 Worker 使用同一個共用快取。設定 `SQS_OVERFLOW_ALWAYS=true` 後，小型工作也使用指標。工作釋放後保留承載資料，成功確認後預設刪除。可設定 `SQS_OVERFLOW_DELETE_AFTER_PROCESSING=false` 保留。

選用的 `SQS_OVERFLOW_TTL_SECONDS` 應涵蓋投遞延遲、重試與從無法投遞的佇列重新投遞所需的時間。到期機制可回收傳送結果不明或 FIFO 去重留下的承載資料。設定 `SQS_OVERFLOW_FLUSH_ON_CLEAR=true` 後，清空佇列會清空所選快取。僅對該佇列獨占的快取啟用，例如獨立的 Redis 資料庫。

## 在資料庫交易中派送

將使用中的交易作為 `Queue::dispatch` 的最後一個參數。連線啟用 `after_commit` 時，工作於最外層提交後派送。可以使用 `DispatchOptions.after_commit` 覆寫連線設定。復原會捨棄待派送工作。立即派送時，同一連線的資料庫佇列在交易內寫入，sync 處理器可使用 `JobContext::transaction` 存取目前交易。

在 `DispatchOptions` 或 `Payload` 上呼叫 `after_commit()` 或 `before_commit()` 可設定派送時機。明確的派送選項優先於酬載設定。派送工作鏈時，將交易傳給 `PendingChain::dispatch_in_transaction`。首項工作可覆寫鏈設定。

### 交易寄件匣 {#transactional-outbox}

需要稽核 `stage_once` 訊息的手動重放時，除 `outbox::ReceiptTable` 外還須遷移 `outbox::ReplayTable`。核對下游狀態後，在業務交易外呼叫 `outbox.replay_once(key, data, request_id, actor, reason).await?`。它核對原路由與內容，在同一交易提交稽核紀錄與中繼工作，並保留原訊息 UUID。結果未知時沿用相同的全域請求 ID 與稽核欄位，回傳 `Staged::Existing` 時不會增加工作。換用新請求 ID 會再次投遞，消費者收件匣仍會去重。操作人與原因以明文儲存。

若要在提交結果不明時安全重試，可在來源資料庫註冊 `openrust::queue::outbox::ReceiptTable` 遷移。在業務寫入前呼叫 `route.stage_once(&mut tx, "tenant:1:order:43:created", &data).await?`。僅在回傳 `Staged::New(id)` 時執行本次業務寫入，然後一起提交；出錯時回復交易。`Staged::Existing(id)` 回傳首次寫入的 ID。業務鍵在同一收據表內全域唯一，包含租戶、資源及事件識別碼，最長 1024 位元組。相同鍵的路由或 JSON 內容不同會回傳 `QueueError::OutboxKeyConflict`。

提交連線中斷後，用 `route.receipt(key, &data).await?` 從獨立寫入連線核對。收據只說明來源交易已提交，不代表下游處理成功。未查到時原交易可能仍在進行，使用原鍵重試 `stage_once`。保留收據涵蓋全部重試期間。`route.backlog().await?` 回傳整個中繼佇列的待執行、延遲、已領取數量及最早等待時間。

若程序在交易提交後、派送前退出會遺失訊息，可用資料庫佇列作為寄件匣。在生產端和中繼程序啟動時註冊固定路由：`let route = openrust::queue::outbox::Outbox::register(&openrust::queue::QueueFacade::manager()?, "database", "relay", "redis", "orders", "order.created")?;`。在業務交易內呼叫 `let id = route.stage(&mut tx, data).await?;`，將訊息 ID 與業務鍵一併儲存，出錯時回滾。來源佇列須使用相同資料庫連線及 `jobs` 表；即使啟用 `after_commit` 也會在交易內寫入。提交結果未知時先依業務鍵查詢寫入端，每次呼叫 `stage` 都會產生新 ID。

執行 `./artisan queue:work database --queue=relay` 轉送，再以 `./artisan queue:work redis --queue=orders` 執行已註冊的 `order.created` 處理器。中繼最多嘗試 12 次，失敗後可用 `queue:failed` 查詢及 `queue:retry` 重試。切換路由前排空舊工作。重送沿用下游 UUID，可能重複抵達。消費端註冊 `openrust::queue::outbox::InboxTable` 遷移後，在業務寫入的同一交易中呼叫 `openrust::queue::outbox::claim(&mut tx, "orders", payload).await?`，僅回傳 `true` 時寫入。消費名稱限小寫 ASCII 字母、數字和 `._:-`，最多 128 位元組。保留去重紀錄直到不再重播；外部副作用仍需獨立冪等鍵。

## 執行佇列 Worker

執行 `./artisan queue:work database --stop-when-empty` 處理待執行工作並結束。`--once` 嘗試一個工作。使用 `--tries`、`--backoff` 和 `--timeout` 設定 Worker，工作可透過 `JobOptions` 覆寫。使用 `retry_for(20.minutes())` 將嘗試次數上限改為從派送開始計算的重試期限。計畫釋放或重試超過期限時，工作進入失敗流程。匯入 `openrust::time::ToSpan` 後，可用 `JobOptions::default().timeout(3.seconds()).backoff([5.minutes(), 10.minutes()])` 設定原生時間區間。收到 SIGTERM 時，Worker 停止領取新工作並完成目前嘗試。

凍結應用程式時鐘後，`queue::fake()` 依該時鐘記錄距指定派發時刻的剩餘時間。已過時刻的延遲為零，相對延遲保留原時長。

派送和 Worker 的重試檢查均使用應用程式時鐘。`retry_for` 從派送時開始計時，`JobOptions::retry_until` 指定絕對截止時間。兩者同時設定時，以較早的期限為準。如果退避、主動釋放或限流等待使下次嘗試恰好到達或超過截止時間，Worker 會立即將任務標記為失敗。本次嘗試拋出的原始錯誤會傳給失敗處理器。

### 佇列 Worker 與部署 {#queue-workers-and-deployment}

部署時執行重啟命令。Worker 會完成目前工作並正常結束，再由程序管理器啟動新版 Worker。命令和 Worker 需要共用應用程式快取，可使用資料庫、Redis 或共用檔案快取。陣列快取只在目前程序生效。

```sh
./artisan queue:restart
```

#### 每輪啟動新的 Worker 程序 {#listening-with-a-fresh-worker-process}

需要每次嘗試重新啟動應用程式時，使用 `queue:listen`。監聽器每輪啟動新的 `queue:work --once` 子程序，並轉送其輸出。

```sh
./artisan queue:listen database --queue=default --timeout=60
```

用 `--sleep` 設定空輪詢等待，用 `--rest` 設定兩次子程序啟動間的休息時間。`--timeout` 限制子程序執行時間，設為零可取消程序期限。監聽器收到結束訊號後，會要求目前子程序停止並回收它。

#### 依 Worker 名稱選擇取件策略 {#selecting-jobs-for-a-named-worker}

在應用程式服務提供者中註冊取件回呼。回呼接收 Worker 的取件操作和以逗號分隔的佇列清單。在 `queue:work` 或 `queue:listen` 上用 `--name` 選擇回呼。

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

傳回 `None` 代表本輪沒有工作。佇列選擇和暫停檢查由回呼控制。呼叫 `Queue::pop_using("priority", None)` 可恢復該名稱的預設取件策略。

#### 維護期間執行 Worker {#workers-during-maintenance}

應用程式處於維護狀態時，Worker 等待並保留佇列中的工作。`queue:listen` 的每個子程序都會執行相同檢查。需要在維護期間處理工作時使用 `--force`。

```sh
./artisan queue:work database --once --force
```

### Worker 狀態與結束原因 {#worker-status-and-exit-reasons}

Worker 在執行時輸出工作進度及暫停、恢復通知。`--json` 每行輸出一筆 JSON 記錄。`--quiet` 或 `--silent` 會隱藏一般輸出。

```sh
./artisan queue:work --json --stop-when-empty
```

正常結束時，`stopped` 記錄包含原因、結束代碼和已處理工作數。現有原因包括 `empty`、`empty_for`、`max_jobs`、`max_time`、`memory`、`timed_out`、`lost_connection`、`interrupted` 和 `restart_signal`。單次 Worker 輸出工作記錄並省略結束摘要。應用程式可監聽 `WorkerStopping` 觀察正常結束。

時間戳記優先使用 `queue.output_timezone`，其次使用 `app.timezone` 或 UTC。記憶體用量目前輸出為 `null`。

#### Worker 生命週期事件 {#worker-lifecycle-events}

常駐 Worker 啟動時派發 `WorkerStarting`，每次輪詢前派發 `Looping`，輪詢沒有找到可用工作時派發 `WorkerIdle`。正常結束時派發 `WorkerStopping`。這些事件帶有連線、佇列和 Worker 選項。

同步 `Looping` 監聽器可傳回 `Some(ListenerResponse::Value(Box::new(false)))` 略過目前的輪詢。Worker 等待後再試，並繼續遵守結束限制。略過的輪詢不會派發 `WorkerIdle`。事件分派採用第一個監聽器回應，傳回 `None` 可讓後續監聽器決定。

佇列為空時，下列常駐程序會依序派發啟動、循環、閒置及結束事件。`--once` 不派發這些常駐程序事件。

```sh
./artisan queue:work --json --stop-when-empty
```

#### 註冊 Worker 回呼 {#registering-worker-callbacks}

在應用程式服務提供者中註冊佇列回呼。`Queue::before`、`after`、`exception_occurred` 和 `failing` 分別監聽開始處理、處理完成、例外和最終失敗。`starting`、`looping` 和 `stopping` 監聽常駐程序生命週期。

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

回呼透過應用程式事件分派器接收對應型別的事件。`looping` 回呼可傳回 `Some(ListenerResponse::Value(Box::new(false)))` 略過本輪輪詢。傳回 `Ok(None)` 可繼續呼叫後續回呼。用 `Queue::when_job_runs_longer_than` 和 `Duration` 監聽耗時超過閾值的嘗試，回呼接收工作快照和耗時。

#### 同步工作事件 {#synchronous-job-events}

`sync` 驅動程式在分派呼叫內依序發出 `JobProcessing`、`JobProcessed` 和 `JobAttempted`。後兩個事件的耗時是處理器實際執行的毫秒數。事件快照的佇列標籤為 `sync`，驅動程式工作 ID 為空。可使用酬載 UUID 識別工作。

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

失敗時，驅動程式先發出 `JobExceptionOccurred`，再執行失敗回呼，隨後依序發出 `JobFailed` 與 `JobAttempted`。如果處理前監聽器拒絕本次嘗試，工作處理器會被略過，嘗試事件的耗時為空。失敗回呼傳回自己的錯誤時，嘗試事件仍帶有原始錯誤。

#### 工作預約事件 {#job-reservation-events}

監聽 `JobPopping` 可觀察 Worker 輪詢，事件包含連線和所選佇列。成功預約後、執行工作前派發 `JobPopped`。它帶有唯讀快照，包括驅動程式工作 ID、佇列、嘗試次數和承載資料。

`JobPopping` 監聽器出錯會在預約前結束指令。`JobPopped` 監聽器出錯會交由應用程式例外處理器。Worker 保留預約，驅動程式可在 `retry_after` 到期後重試工作。

佇列為空時，下列指令會派發 `JobPopping` 後結束。成功預約工作時才會派發 `JobPopped`。

```sh
./artisan queue:work --json --once
```

#### 工作嘗試事件 {#job-attempt-events}

`JobProcessing` 在執行前派發，`JobProcessed` 在工作成功傳回後派發。工作主動釋放時，接著派發 `JobReleased`。嘗試發生例外時派發 `JobExceptionOccurred`，Worker 安排重試後派發 `JobReleasedAfterException`。永久失敗記錄寫入並移除預約後，派發 `JobFailed`。

`JobAttempted` 在該次嘗試的其他事件之後派發，提供 `successful()`、選用的例外訊息，以及實際開始執行時的毫秒耗時。事件攜帶唯讀工作快照。`JobProcessing` 監聽器出錯時按工作重試策略處理。其他監聽器出錯則交由應用程式例外處理器，並保留佇列操作的結果。

Worker 安排重試時會記錄錯誤日誌，不再向例外處理器重複報告。資料庫或 Redis 斷線仍會回報，即使自訂偵測器允許 Worker 繼續執行。

`JobTimedOut` 提供設定的逾時值。OpenRust 取消非同步工作 future，並套用 Worker 的重試策略，包括 `fail_on_timeout`。

逾時導致任務最終失敗時，型別化任務的 `failed` 和直接任務鏈的 `catch` 回呼可用 `error.downcast_ref::<queue::JobTimedOut>()` 取得錯誤，再呼叫 `after()` 讀取實際生效的時限。此錯誤與 `queue::events::JobTimedOut` 事件是不同型別。

逾時導致批次失敗時，型別化批次與巢狀任務鏈的 `catch` 回呼也能取得 `queue::JobTimedOut`。待執行回呼和續行紀錄會保存時限，以便 Worker 重新啟動後還原該錯誤。

預設佇列有待處理工作時，執行一次嘗試並列印狀態。

```sh
./artisan queue:work --json --once --tries=2
```

#### 工作間隔與閒置結束 {#worker-rest-and-idle-timeout}

使用 `--rest` 設定工作執行之間的等待時間。使用 `--stop-when-empty-for` 時，佇列為空且 Worker 連續指定秒數未處理工作，Worker 就會結束。閒置計時從啟動開始，每次工作執行結束後重設。

```sh
./artisan queue:work --json --rest=1 --stop-when-empty-for=2
```

達到閒置時限時，結束原因為 `empty_for`。設為零可關閉閒置時限。`--stop-when-empty` 會在沒有可用工作時立即結束。設定閒置時限後，Redis 阻塞取工作最多等待剩餘的閒置時間。

#### 限制 Worker 記憶體 {#worker-memory-limit}

`queue:work` 的預設上限為 128 MiB。常駐程序在一次工作執行或輪詢結束後檢查程序常駐記憶體。達到上限時以結束碼 `12` 和原因 `memory` 結束。目前工作會完成，待處理工作留在佇列。平台能提供讀數時，JSON 輸出的 `memory` 單位為 MiB。

百分比以正值 `QUEUE_WORKER_MEMORY_LIMIT` 為基準，單位為 MiB。零或負值會關閉上限檢查。單次 Worker 略過上限檢查。

```sh
./artisan queue:work --json --memory=128 --stop-when-empty
QUEUE_WORKER_MEMORY_LIMIT=256 ./artisan queue:work --json --memory=50% --stop-when-empty
```

#### 從連線中斷恢復 {#worker-lost-connection}

常駐程序在預約或處理工作時失去資料庫或 Redis 連線，會回報例外，並以原因 `lost_connection` 和結束碼 `0` 停止。程序管理員可以啟動新的 Worker。無法確認完成的預約仍受驅動程式的重試視窗約束。

設定 `QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false` 可在辨識到斷線後繼續執行。預約失敗後，Worker 等待一秒再輪詢。工作失敗仍依設定的重試和失敗策略處理。應用程式可在服務提供者中繫結 `openrust::contracts::database::LostConnectionDetector` 契約，自訂辨識規則。

```sh
QUEUE_WORKER_STOP_ON_LOST_CONNECTION=false ./artisan queue:work --json --stop-when-empty
```

#### 工作例外次數上限 {#max-exceptions}

設定 `JobOptions::max_exceptions`，讓工作在未處理例外或逾時達到指定次數時失敗。例外次數上限獨立於嘗試次數上限。主動釋放和中介軟體處理例外後的釋放均不消耗例外次數。

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    ..JobOptions::default()
};
```

Worker 在應用程式的預設快取中依工作 UUID 計數，計數器從首次例外起保留一天。獨立 Worker 需要使用共用快取才能讀取同一計數。省略此選項時沿用原有嘗試與逾時規則。

##### 計入 Worker 崩潰 {#counting-worker-crashes}

為設定了 `max_exceptions` 的工作啟用 `count_crashes_as_exceptions`，可將未完成的嘗試納入同一例外額度。Worker 在共用快取中記錄標記。預約到期後驅動程式重新投遞，仍存在的標記計為一次例外。達到上限時，Worker 在再次呼叫處理器前記錄失敗。

```rust
use openrust::queue::JobOptions;

let options = JobOptions {
    max_tries: Some(0),
    max_exceptions: Some(3),
    count_crashes_as_exceptions: true,
    ..JobOptions::default()
};
```

正常成功、一般例外、主動釋放及已處理的逾時都會清除本次標記。標記一天後到期。獨立 Worker 需要使用相同的快取儲存與命名空間。

在 Windows 上，強制終止 Worker 會留下本次嘗試的標記。預約到期後，下一個 Worker 會依同一個任務 UUID 計入這次未完成的嘗試。SQLite 佇列使用檔案快取時，各 Worker 必須共用資料庫及快取目錄。

Windows ARM64 已補驗 MySQL 佇列搭配檔案快取、Redis 佇列搭配 Redis 快取的崩潰復原。

#### 依例外停止重試 {#stopping-retries-by-exception}

佇列工作遇到特定錯誤需要直接失敗時，在應用程式的 `with_exceptions` 回呼中註冊規則。`dont_retry` 比對例外本身或來源鏈中的型別。`dont_retry_when` 依條件函式判斷例外。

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

符合規則的例外進入正常的失敗工作流程，仍可參與例外回報。未符合的例外沿用一般重試規則。獨立執行器在原始型別仍可用時判斷規則，再由父 Worker 結算預約。

#### 工作預約到期與逾時 {#job-expirations-and-timeouts}

`queue:work --timeout` 預設為 60 秒，工作可覆寫此值。逾時應短於佇列連線的 `retry_after`，以便在逾時 Worker 停止後，由其他 Worker 重新預約工作。

非同步嘗試逾時後，常駐程序取消該次嘗試、派發 `JobTimedOut`，並以結束碼 `1` 和原因 `timed_out` 結束。達到嘗試次數上限或啟用 `fail_on_timeout` 時會寫入失敗記錄。其餘工作在目前租約到期後可重新預約。

使用 `QUEUE_WORKER_TIMED_OUT_EXIT_CODE` 可設定 0 到 255 的結束碼。設定 `QUEUE_WORKER_KILL_ON_TIMEOUT=false` 可讓常駐程序繼續執行並採用一般重試策略。單次 Worker 在一次嘗試後結束，仍採用一般重試策略。Tokio 逾時要求工作 future 在執行時交出控制權。

```sh
QUEUE_WORKER_TIMED_OUT_EXIT_CODE=124 ./artisan queue:work --json --timeout=60 --stop-when-empty
```

##### 阻塞工作的強制逾時 {#hard-job-timeouts}

Rust Worker 在進入執行作用域前，將較大的工作嘗試、鏈與批次 Future 固定在堆積上，減少 Worker 堆疊上的輪詢狀態，適用於 Windows Debug 建置。工作回呼與失敗結算仍依既有順序執行。

對於可能阻塞執行緒的工作，設定 `JobOptions::hard_timeout`。Artisan 在 Unix 程序群組或 Windows Job Object 中隔離工作。Worker 保留預約，並將實際工作逾時套用到執行程序，計時包含啟動。到期後，Worker 終止程序樹並等待執行程序退出，再派發 `JobTimedOut` 並結算失敗或重試。

`JobContext::job_id()` 回傳佇列驅動程式分配的記錄 ID。隔離執行的處理器和失敗回呼在同一次嘗試中收到相同的記錄 ID。未領取佇列記錄的同步處理器得到 `None`。要讀取派發時分配的任務 ID，請使用 `Attempt::id()`。

任務呼叫 `attempt.delete()` 並成功回傳時，Worker 回報 `WorkResult::Deleted`，Artisan 的 JSON `status` 為 `deleted`。任務鏈與批次仍按成功推進。窮舉比對 `WorkResult` 時需補上 `Deleted` 分支。

被新任務取代的防抖任務回傳 `WorkResult::Debounced`（Artisan JSON 為 `debounced`），隔離程序也會略過處理器。模型缺失且允許捨棄時回傳 `WorkResult::MissingModels`（`missing_models`）。這兩種結果均不會推進任務鏈。設定 `fail_when_missing_models` 的任務仍會失敗。

型別化任務的資料無法解碼時，Worker 不再重試。還原模型時的暫時查詢錯誤仍依重試策略處理。必要模型缺失時，任務本身無法還原並執行 `failed`，但任務鏈的失敗回呼仍會執行。

發生例外後，Worker 按退避策略安排下一次嘗試時回傳 `WorkResult::Retrying`，記錄警告，不將本次嘗試當作最終失敗回報。Artisan JSON 保留 `status: "released_after_exception"` 並新增 `retrying: true`。主動釋放回傳 `WorkResult::Released`，對應 `retrying: false`。

郵件、簡訊和通知共用 `openrust::queue::Placement`。呼叫 `placement.resolve(app.container(), connection, queue)` 分別解析連線與佇列。明確指定的值優先於傳送方預設值，最後使用佇列設定。解析時不會扣減延遲。

投遞任務呼叫 `queue::delivery::settle(attempt, result)` 時，永久 HTTP 拒絕會立即失敗，暫時錯誤交給 Worker 重試。`delivery::refused` 接收 `openrust::Error`，標準 Rust 錯誤改用 `delivery::refused_source`。

使用 `queue:work --json` 時，主動釋放的狀態篩選條件應從 `status: "success"` 改為 `status: "released"`，`result` 仍為 `released`。批次取消後略過的待處理成員回報為 `deleted`。

任務回傳 `rate_limit::TooManyAttempts` 且允許重試時，Worker 依 `retry_after()` 釋放任務，不使用一般退避時間，也不消耗例外次數。等待將達到重試期限或任務明確要求失敗時，失敗處理器收到原始限流錯誤。

工作流程已記錄執行失敗時，Worker 顯示推進失敗並移除任務，不重試、不寫入 `failed_jobs`，也不再次呼叫任務失敗掛鉤。任務鏈停止，批次計入一次失敗。若錯誤導致工作流程無法記錄結果，仍按佇列失敗策略處理。

佇列提前交付定時推進任務時，Worker 會在領取租約前檢查工作流程儲存的喚醒時間。時間相符時只重新排程，不執行步驟；若執行已結束或計時器已被替換，則捨棄這次提前交付。

內建儲存會在領取定時任務租約時核對喚醒時間。舊排程回傳 `Claim::Superseded`，不會修改執行狀態。工作流程執行表和步驟表都需在 `wake_at` 旁新增整數欄位 `wake_nanos`，用來區分同一秒內的不同排程。既有整秒時間填 `0`。自訂儲存應覆寫 `Store::claim_for`，在同一個原子操作中完成檢查和領取；預設實作先檢查再呼叫 `claim`。

執行資料表還需新增整數欄位 `lease_nanos`，預設值為 `0`。Worker 領取和復原時結合 `leased_until` 判斷精確到期時間，租約使用系統時鐘，不受工作流程時鐘影響。

自訂儲存每次成功取得租約時都必須核發新權杖，可使用 `openrust::workflow::store::Lease::generate()`。即使清除舊執行記錄後重複使用同一個執行 ID，也必須拒絕持有舊權杖的 Worker 寫入步驟、續租或結束新的執行。

資料庫儲存可透過 `workflow::DatabaseStore` 引用。應用程式啟動時已呼叫 `workflow::routes` 註冊簽章恢復路由。只有獨立建立路由器時才需要手動呼叫，並使用 `?` 傳遞註冊錯誤。

在解析任何儲存之前，透過 `registrar.workflow().extend(...)` 註冊工作流程儲存工廠。驅動程式名稱不區分大小寫，同名驅動程式以最後一次註冊為準，也可以覆寫 `memory` 或 `database`。應用程式啟動時只驗證設定，不建立儲存。開始解析後不能再替換設定或工廠。

透過 `workflow::Manager::of(&container).store()?` 同步取得預設儲存控制代碼，首次非同步操作時才初始化驅動程式。同一應用程式內，該控制代碼與 `StoreManager::store(Some(name)).await?` 共用同名驅動程式實例。初始化失敗後可重試。

復原權杖須精確比對。資料庫查詢權杖後、加鎖前若持有者發生變化，本次復原回傳 `Resumed::NotFound`，不會將值轉交新的執行個體。延遲回呼應為每次執行分配不同的權杖，因為重用後才發起的新投遞會交給目前的持有者。若資料庫定序忽略大小寫或尾端空格，請避免使用僅有這些差異的權杖。

工作流名稱、屬性名稱及值會逐字比對，包括大小寫及尾端空格。同一屬性不可指定互相衝突的值。依條件取消時，記憶體與資料庫儲存會在寫入前持鎖複核條件。程式中可使用 `openrust::workflow::cancel(id).matching(filter).await?`，其中 `filter` 是 `openrust::workflow::store::Filter`，單筆取消忽略 `limit`。自訂儲存預設先讀取再取消；需要原子複核時請在 `Store::cancel_matching` 中使用同一把鎖或交易。

輸入還原與執行共用相同租約截止時間。暫停後恢復時，Worker 先處理已到期的續租，再輪詢操作。續租出錯或逾時會停止本次推進，進入佇列例外路徑。請排程 `workflow:recover` 接管到期租約。停止 Future 無法撤銷外部副作用。

`workflow:recover` 為已到期的待執行和等待中執行個體保留掃描時的喚醒時間，`workflow:retry` 保留本次重試寫入的時間。若領取前排程已改變，Worker 會略過舊任務。已收到通知或租約失效的執行個體仍可立即喚醒，不必等到未來的排程時間。

定時推進在記錄步驟或登記等待時遇到儲存錯誤，成功釋放租約後會保留原喚醒時間。佇列可以重試同一任務，從日誌讀取已完成步驟的結果。若外部寫入成功但步驟結果未能儲存，重試可能再次執行該步驟，因此外部寫入應具備冪等性。

若儲存故障導致 Worker 無法釋放租約，其他 Worker 需要等租約到期才能接管。若新喚醒時間已儲存但訊息未能入列，重試舊任務無法補發新通知。請定期排程執行 `workflow:recover`，在到期後補發。使用 `./artisan workflow:recover --dry-run --json` 可預覽符合條件的執行個體，不會派送任務。

先用 `./artisan workflow:recover --dry-run --limit=100 --json` 預覽 `preview_ids`，移除 `--dry-run` 執行。`--limit` 限制掃描數量（1 至 10000），預設掃描全部。將執行結果中非空的 `next_cursor` 傳給下一次的 `--after=<ID>`。單筆派送失敗不阻塞後續執行，命令回傳 1，失敗編號列在 `failed_ids`。修復連線後從頭掃描，避免遺漏游標之前的失敗項目或新到期項目。

租約被占用後重新排程或收到通知後喚醒時，若重新讀取的執行已結束，就不再入列。定時重排還會略過已改期的任務。儲存驅動程式在取得租約時仍會核對排程。

工作流程推進資料無法解碼時，Worker 在取得租約前終止任務，不再重試。推進或安排下次喚醒時的錯誤在 Worker 程序內保留原始原因。

透過 `Process` 啟動的外部程式會繼承隔離邊界。Unix 程式可以建立新工作階段或程序群組脫離此邊界。Windows 在工作啟動前將執行程序加入 Job Object，並等待其中所有程序退出。強制逾時需要內建持久佇列的預約。已在 Windows 11 上使用 SQLite 驗證，並在 macOS 與 arm64 Linux 上使用 SQLite、MySQL 和 Redis 驗證。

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

### 回應 Worker 系統訊號 {#reacting-to-worker-signals}

在 Unix 上，向一個 Worker 常駐程序傳送 `SIGUSR2` 可暫停後續輪詢，傳送 `SIGCONT` 可恢復。Worker 會完成已預約的工作。這兩個訊號分別派發 `WorkerPausing` 和 `WorkerResuming`，共用佇列的暫停設定維持原樣。請使用編譯後 Worker 程序的 PID。

```sh
kill -s USR2 "$WORKER_PID"
kill -s CONT "$WORKER_PID"
kill -s TERM "$WORKER_PID"
```

Unix 上的 `SIGTERM`、`SIGQUIT` 和 `SIGINT` 請求正常停止，Windows 可用 Ctrl+C。常駐程序派發 `WorkerInterrupted`，等待目前工作完成，再派發 `WorkerStopping`。監聽器可讀取訊號編號、連線、佇列及 Worker 選項。已開始的驅動程式阻塞預約可能在暫停生效前傳回。

正常停止期間，資料庫驅動程式會等待已開始的領取操作完成。如果領取成功，Worker 會處理該工作再結束。

Redis 驅動程式也會完成已開始的領取。如果停止訊號在阻塞等待期間到達，Worker 會讀完該輪短輪詢，並恢復已取走但尚未用於領取工作的通知。

SQS 和 Cloud 驅動程式會取消仍在等待訊息的領取請求。SQS SDK 傳回訊息或 Cloud Agent 傳回成功回應標頭後，Worker 會讀完交付內容並處理工作，再結束。如果收到尚未到期的延遲工作，Worker 會完成重新入列並確認原收據。

Beanstalkd Worker 可以在等待領取時停止。收到 `RESERVED` 回應行後，Worker 會保留連線，完成工作讀取、處理和結算。容錯移轉連線採用首選驅動程式的領取行為。對於自訂驅動程式，Worker 在檢查關停時會接收已就緒的領取結果，並取消仍在等待的領取操作。

#### 通知執行中的工作 {#notifying-a-running-job}

實作 `Interruptible`，並從 `JobHandler::interruptible` 傳回該實作，即可接收 Worker 的結束訊號。回呼在目前工作的應用程式與記錄上下文中執行，應儘快傳回，以便工作完成。回呼成功後，Worker 派發 `JobInterrupted`，帶有訊號編號與唯讀工作快照。

逾時後，OpenRust 取消非同步嘗試，以 `SIGALRM` 的訊號編號呼叫回呼，再依工作的逾時失敗或重試策略處理。回呼出錯時，Worker 交由應用程式例外處理器回報，並繼續原有的結束或逾時處理。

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

### 暫停和恢復佇列 Worker {#pausing-and-resuming-queue-workers}

透過連線和佇列名稱暫停佇列。只寫佇列名稱時使用預設連線。Worker 會完成目前工作，此後略過已暫停的佇列，並繼續處理其他可用佇列。

```sh
./artisan queue:pause database:default
./artisan queue:continue database:default
```

使用 `--all` 暫停或恢復所有佇列。全域恢復保留個別設定的暫停狀態。`queue:continue` 是 `queue:resume` 的別名。

```sh
./artisan queue:pause --all
./artisan queue:resume --all
```

Worker 在工作之間及閒置時檢查共用快取。`--sleep` 控制閒置輪詢間隔。若要對某個應用程式關閉重啟和暫停輪詢，請在服務提供者的 `boot` 方法中呼叫 `Queue::without_interruption_polling()?`。 Redis Worker 設定了 `block_for` 時，會在阻塞取工作返回後再次檢查。若要讓閒置 Worker 及時回應控制訊號，請設定有限的阻塞時間。

#### 在應用程式碼中暫停佇列 {#pausing-queues-in-code}

在應用程式作用域內呼叫 Queue 門面。使用 `Ttl::Seconds` 指定時長，或用 `Ttl::Until` 指定絕對截止時間。暫停到期或明確呼叫 `Queue::resume` 後，Worker 可以繼續消費該佇列。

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

`QueuePaused`、`QueueResumed`、`QueuesPaused` 和 `QueuesResumed` 對應應用程式碼或 Artisan 發起的狀態變更。`WorkerQueuePaused` 和 `WorkerQueueResumed` 對應執行中的 Worker 觀察到的狀態變化。例如限時暫停到期後，Worker 下次檢查時會派發 `WorkerQueueResumed`。

## 編排背景工作 {#workflow-orchestration}

資料庫封存須另行遷移 `openrust::workflow::WorkflowArchiveTable`。在 `DatabaseStore` 呼叫 `store.archive_before(cutoff, 200).await?`，最多移動 200 個在 `cutoff` 之前結束的已完成或已取消執行個體。批量範圍為 1–10000。每個執行個體在 `workflow_archives` 寫入並核對快照後獨立提交；遇到已有 ID 會停止封存，不覆寫舊檔。封存保留原表尚存的輸入、上下文、屬性與步驟資料，應沿用原表的存取限制。用 `store.archived(id).await?` 讀取公開快照。失敗的執行個體仍可重試。`workflow:prune` 會直接刪除，清理範圍應避開待封存紀錄。

循序流程可在選擇性版本確認後，從 `handle` 回傳 `run.compensate_on_failure(forward, undo).await`，傳入兩個非同步區塊。具名步驟用盡重試並向上傳遞 `StepFailed` 時，先記錄補償決定，再將 `undo` 作為一個可重試步驟執行。例如用 `run.completed_step::<u64>("charge")?` 讀取已記錄的扣款收據，沒有收據時跳過退款。外部操作仍須使用冪等鍵。補償成功後仍回報原始失敗；手動重試只恢復補償，不再進入正向流程。取消、失去租約與步驟外的一般錯誤不會觸發補償。

用 `./artisan workflow:retry <id> <id> --dry-run --json` 預演批次重試。每個 ID 只檢查一次，不刪除失敗步驟，也不派送。移除 `--dry-run` 後執行重試。`accepted_ids` 在預演時列出符合條件的執行個體，執行時列出派送成功的執行個體。`pending_ids` 表示已恢復為待執行但派送失敗，請修復路由後使用 `workflow:recover`。出現待補派、遭拒或無效的 ID 時結束碼為 1。

升級工作流程時，在 `handle` 的第一項操作呼叫 `let version = run.definition_version(1, 2).await?;`，依回傳版本選擇業務分支。參數分別是最低支援版本與目前版本。空白日誌首次推進固定為 2，已有日誌但尚未固定版本的執行個體以 1 處理。版本寫入步驟日誌，重放時不隨部署改變。超出支援範圍、遺漏確認或替換保留步驟 `__openrust_definition_version_v1` 會使執行失敗。先升級全部 Worker，再啟用新版本；舊版本執行結束前保留對應分支。輸入反序列化發生在版本選擇之前，仍須相容舊輸入。

預設恢復連結和自訂 `Resume<T>` 處理器都驗證絕對網址簽章。重複的 `signature` 或 `expires` 參數、無效簽章及過期連結會回傳 403，不會消耗等待權杖。

即使 `app.signed_url_ignore` 列出 `workflow_token` 和 `workflow_value`，恢復處理器也會驗證這兩個參數。設定中其他追蹤參數仍可在簽章後附加。

預設恢復連結與自訂處理器的連結都會驗證來源。主機名稱不區分大小寫，HTTP 的預設連接埠 `80` 可以省略。改用其他主機或非預設連接埠會收到 `403`，原連結仍可用來恢復等待中的工作流程。

恢復連結保留目標查詢字串，附加的恢復參數採用表單編碼。空格編碼為 `+`，加號編碼為 `%2B`。簽章後請勿重新編碼連結。

依序準備、產生和發布報表等操作可使用[工作鏈](#job-chaining)。目前工作成功後，Worker 派送下一項。可獨立執行且需共用進度與完成回呼的工作可使用[工作批次](#job-batching)。工作需稍後開始時，可設定佇列延遲或使用[排程器](scheduling.md)。

`openrust::workflow::tables!()` 巨集定義應用程式遷移，用於建立五張持久化工作流程資料表。工作流程執行層支援重播具名步驟輸出與型別化等候。已註冊的工作流程可透過 `Workflow::start()` 啟動，並由佇列 Worker 推進。為輸入結構體衍生 `openrust::queue::Queueable`，並在固有 `impl` 上使用 `#[openrust::workflow::workflow]` 宣告工作流程。模型、選用模型和模型向量欄位按主鍵儲存，並在每次推進前讀取最新資料。必要模型或非空選用模型遺失會導致執行失敗，向量中遺失的模型將被省略。工作流程測試替身保留啟動時的模型快照。非同步 `handle(self, run: &Run)` 方法可依任意順序接收 `Inject<T>` 服務和 `Section<T>` 設定。`name` 和 `queue` 選項皆可省略。省略名稱時使用型別路徑，省略佇列時使用連線預設佇列。選用的非同步 `failed(self, error: &openrust::Error)` 方法在工作流程永久失敗時執行，並可接收 `Inject<T>` 和 `Section<T>` 相依項。使用 `workflow::resume_url(token, value)?` 產生固定值簽名連結，或使用 `workflow::webhook_url(token)?` 接收 JSON 正文。預設路由在執行接收值時傳回 202，無執行持有 token 時傳回 404，HEAD 請求不會恢復執行。透過 `ResumeUrl::respond(handler, parameters)` 將簽名連結指向應用程式處理器，其最後一個參數為 `Resume<T>`。使用 `expires` 設定有效期。工作鏈和批次追蹤工作執行。應用程式需要在工作間等候外部事件時，請持久化業務狀態和關聯 ID。確認事件後先檢查已儲存的狀態，再派送下一項，並確保重複投遞可安全處理。

型別化設定 `openrust::config::workflow::Workflow` 定義具名存放設定。`WORKFLOW_STORE` 選擇預設存放區，`DB_WORKFLOW_CONNECTION` 指定資料庫連線。內建設定名稱為 `database` 和 `memory`，應用程式在 `booted` 回呼結束後驗證具名存放區設定，包括透過 `services.workflow().configure(...)` 提供的設定。`workflow` 設定區段須使用物件。使用 `./artisan config:show workflow` 檢視設定。`openrust::workflow::store::MemoryStore` 已實作應用程式程序內的公開 `Store` 契約。使用 `openrust::workflow::store().await?` 解析預設存放區，或使用 `StoreManager::store(Some(name))` 解析具名存放區。透過 `services.workflow().extend(...)` 註冊自訂驅動。`database` Store 將執行記錄、步驟記錄、等候及恢復值持久化到應用程式的工作流程資料表。執行層包含 `Run::step`、`Run::sleep`、`Run::sleep_until`、`Run::wait_for` 和 `Run::inbox_for`。使用 `workflow::resume(token, value).await?` 提交型別化恢復值，並在必要時派送喚醒工作。

用 `StoreConfig::custom("audit").settings(options)` 提供行程內參數。將儲存加入 `Workflow`，在解析任何儲存前透過 `services.workflow().configure(workflow)` 註冊。工廠用 `definition.settings::<Options>()?` 借用原物件。每個 Worker 必須單獨註冊。使用設定快取時改用 `json_settings(options)?` 和 `definition.json_settings::<Options>()?`。

使用 `openrust::workflow::find(id).await?` 讀取執行與步驟記錄，或使用 `openrust::workflow::waiting_for(token).await?` 尋找等候中的執行。傳回的 `RunInfo` 可以序列化為 JSON。使用 `openrust::workflow::cancel(id).reason("declined").await?` 取消進行中的執行，可以附帶取消理由。成功取消時傳回 `true` 並派送 `RunCancelled` 事件，重複取消傳回 `false`。

`openrust::workflow::Token<T>` 透過名稱標識預期的值型別，序列化為名稱字串，也可傳入 `waiting_for`。使用 `./artisan workflow:list --status=waiting --json`、`./artisan workflow:show <id> --json`、`./artisan workflow:cancel <id> --reason="declined"` 或 `./artisan workflow:prune --hours=24` 查詢及管理持久化執行記錄。清單與取消命令支援 `--name`、可重複的 `--attribute=NAME=VALUE` 篩選及 `--limit`。依篩選條件取消時，`--limit` 從最新的未結束執行開始計數。執行需要確認或提供 `--force`。

取消時，已經開始的步驟可以執行完畢。執行記錄維持取消狀態，步驟結束後工作流程停止推進。

如果 Worker 提前領取定時喚醒工作，會按原定時間重新入列。

使用 `./artisan workflow:retry <id>` 重試仍保留資料的失敗執行。將 `workflow:recover` 加入排程計畫，喚醒已逾期的執行，包括遺失原始佇列投遞的執行。重複恢復命令可能派送多個喚醒工作，租約領取與步驟記錄保護已完成的步驟免於重複執行。

在資料庫交易中啟動或恢復工作流程時，操作在交易提交後生效，交易回滾則捨棄本次操作。唯一啟動等候提交時傳回 `Started::Pending(id)`，恢復操作等候提交時傳回 `Resumed::Pending`。

在應用程式測試上下文中，使用 `workflow::fake()` 記錄工作流程啟動，期間不持久化執行或派發工作。傳送測試請求時持有傳回的 `WorkflowFake`。使用 `started::<W>()`、`assert_started::<W>()`、`assert_started_times::<W>(count)`、`assert_started_where::<W>(predicate)` 或 `assert_nothing_started()` 檢查記錄的輸入。交易內啟動在提交後記錄，回滾則捨棄。各應用程式獨立持有測試替身。釋放巢狀替身將恢復上一層替身，釋放最後一個替身將恢復實際啟動行為。

匯入 `openrust::testing::RunsWorkflows` 並等候 `app.workflow(input)`，即可在測試程序中儲存和推進工作流程。使用 `with_step(name, output)` 取代外部操作，使用 `claim(token)` 允許提前投遞。傳回的 `TestRun` 提供 `id()` 和 `info()`，呼叫 `advance().await` 或 `resume(token, value).await` 推進執行。推進休眠或重試前可調整應用程式時鐘。使用 `assert_completed_with`、`assert_failed_with`、`assert_sleeping`、`assert_waiting_for`、`assert_retrying`、`assert_step_ran`、`assert_step_not_ran` 和 `assert_step_tries` 斷言執行及步驟狀態。

每次推進都會恢復啟動時儲存的公開與隱藏日誌上下文。觸發恢復的請求繼續使用自己的上下文值。

具名休眠在重播時保留原始截止時間。限時等候在截止前未收到值時傳回 `None`。`Run::inbox_for` 依投遞順序讀取恢復值，啟動時預先領取 token 後，也能讀取首次等候前投遞的值。在應用程式排程計畫中註冊 `schedule.command("workflow:recover").every_minute()`，每分鐘恢復逾期執行。

## 工作鏈 {#job-chaining}

將已註冊的工作承載資料傳給 `Bus::chain`，在建構器上呼叫 `dispatch().await` 派送第一個工作。使用資料庫或 Redis 驅動時，Worker 在同一次儲存操作中確認目前工作成功並將下一項入列。重試或釋放時，工作鏈停在目前工作。工作最終失敗時，工作鏈停止。sync 驅動在目前程序內依序執行。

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

使用 `on_connection` 和 `on_queue` 選擇工作鏈的派送位置。`delay` 作用於第一個工作。派送前可用建構器的 `prepend` 和 `append` 調整順序。

在服務提供者的 `boot` 方法中以 `Bus::register_chain_callback` 按名稱註冊失敗回呼，再以 `catch("reports.failed")` 關聯。Worker 在自己的應用程式內解析回呼，並傳入失敗的工作承載資料和佇列錯誤。工作應確保副作用具冪等性，因為 Worker 遺失預約後可能再次執行工作。工作鏈回呼沒有獨立的重試紀錄。

### 工作鏈連線和佇列 {#chain-connection-queue}

使用 `PendingChain::on_connection` 和 `on_queue` 設定工作鏈的預設目標。在工作承載資料上呼叫同名方法可覆寫該工作的目標。後續工作仍使用鏈的預設值，除非它也設定了覆寫。鏈建構器和工作承載資料的 `delay` 皆接受原生時間值，例如匯入 `openrust::time::ToSpan` 後使用 `5.minutes()`，或傳入絕對 `Timestamp`。後續工作的相對延遲從前一項成功時開始計算。第一個工作的延遲優先於鏈建構器的延遲。

`all_on_connection` 和 `all_on_queue` 也可設定鏈的預設目標。在鏈建構器上呼叫 `without_delay()` 會將首項工作的預設延遲設為零。在工作酬載上呼叫則將該工作的延遲設為零。

```rust
use openrust::queue::{Delay, Payload};

fn route_job(job: Payload, connection: &str, queue: &str, delay: Delay) -> Payload {
    job.on_connection(connection).on_queue(queue).delay(delay)
}
```

Worker 使用承載資料儲存的連線、佇列和延遲派送後繼工作。同連線內，資料庫和 Redis 驅動程式支援原子交接；跨連線時派送和確認分開執行，程序當機可能導致再次投遞。

指定為 `sync` 的後繼工作在前一工作完成時，由來源 Worker 程序直接執行。Sync 忽略延遲。處理常式失敗會停止工作鏈並呼叫失敗回呼。

### 向目前工作鏈加入工作 {#adding-jobs-to-the-chain}

在工作處理器內，使用 `JobContext::prepend_to_chain` 讓新工作緊接目前工作執行，使用 `append_to_chain` 將新工作放到現有鏈尾。處理器成功後變更生效。失敗或釋放會捨棄本次嘗試的變更。

```rust
use openrust::queue::{JobContext, Payload, QueueResult};

fn edit_chain(context: &mut JobContext<'_>, before: Payload, after: Payload) -> QueueResult<()> {
    context.prepend_to_chain(before)?;
    context.append_to_chain(after)
}
```

每次呼叫接收一個工作承載資料或待派送批次。插入批次遵循[工作鏈中的批次](#batches-within-chains)規則。若目前工作鏈已屬於某個批次，可插入工作承載資料來擴充該批次。新工作共用批次 ID，Worker 在記錄目前工作成功時一併儲存新增數量和後繼。使用批次鏈的執行期間變更前，請執行 `./artisan migrate`。

### 依條件派送工作鏈 {#conditional-chain-dispatch}

條件為真時可用 `dispatch_if` 派送，條件為假時可用 `dispatch_unless` 派送。兩者都接受布林值或回傳布林值的閉包。等待派送 Future 時，閉包只執行一次。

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

略過時回傳 `None`，派送成功時回傳 `Some(DispatchResult)`。略過的工作鏈不會解析佇列連線或執行工作。

## 工作批次 {#job-batching}

佇列儲存沿用框架結構。`jobs` 儲存資料庫待處理工作，`failed_jobs` 儲存失敗工作，`job_batches` 儲存批次計數和回呼選項，`job_batch_jobs` 記錄型別化批次成員狀態。既有部署升級前，應先以原版本 Worker 處理完待發佈記錄和轉送工作。本次變更保留舊資料表及資料，確認不再使用並備份後再清理。

### 按需選擇佇列表

預設的 `openrust::queue::tables!()` 一次建立四張資料表。新專案首次遷移前，若只需要資料庫佇列和失敗記錄，可用以下兩個指令產生獨立遷移。先從遷移目錄移出預設的 `0001_01_01_000002_create_jobs_table.rs`。透過 Redis 傳送工作時可省略第一個指令。只有在應用程式、Worker 和維護指令都不使用某項儲存時，才省略對應的遷移。

```bash
./artisan make:queue-table
./artisan make:queue-failed-table
```

日後啟用批次處理時，執行 `./artisan make:queue-batches-table` 同時產生批次與成員兩張資料表的遷移。每次產生後重新建置應用程式，再執行 `./artisan migrate`。已套用組合遷移的專案應保留原遷移與紀錄。切換佇列驅動程式不會建立或刪除資料表。

新建的 `failed_jobs` 資料表會為 `failed_at` 建立索引，供定期清理使用。既有資料表若缺少以該欄位開頭的索引，可在升級遷移中執行 `CREATE INDEX failed_jobs_failed_at_index ON failed_jobs (failed_at)`。

### 升級 MySQL 批次表

新建批次表使用 `LONGTEXT` 儲存失敗 ID 和選項。既有 MySQL 或 MariaDB 應用程式先備份，在批次連線上用 `SHOW CREATE TABLE job_batches` 確認實際表名、欄位屬性和註解。如果仍為 `TEXT`，請在獨立的升級遷移中擴充容量。下例使用預設表名和可空限制，實際執行時請保留原字元集、定序、預設值和註解。

```sql
ALTER TABLE job_batches
    MODIFY failed_job_ids LONGTEXT NOT NULL,
    MODIFY options LONGTEXT NULL;
```

升級後核對批次數和 JSON 內容。回復應用程式版本時可以保留較寬的欄位。縮小欄位前先用 `OCTET_LENGTH` 確認每個值不超過 65,535 位元組。SQLite 和 PostgreSQL 無須變更欄位型別。

### 派發批次

執行 `./artisan migrate` 建立 `job_batches` 批次資料表。在應用程式啟動時註冊工作處理器，再透過 `Bus::batch` 一起派送這些工作。

手動建立的承載資料批次可使用 `Bus::batch(jobs).track_members().dispatch().await?`。請先遷移 `job_batch_jobs`。每個工作都需要獨立的 UUID。再次投遞同一批次已結算的工作時，Worker 會略過處理器，不會重複扣減剩餘數量。如果工作在業務提交後、批次結算前中斷，處理器仍須確保業務寫入具備冪等性。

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

執行 `./artisan queue:work database --queue=batch --stop-when-empty` 處理批次。用 `Bus::find_batch(&id)` 讀取目前狀態，用 `Bus::cancel_batch(&id)` 主動取消批次。工作最終失敗時預設取消批次。透過 `allow_failures()` 允許批次繼續，透過 `SkipIfBatchCancelled` 略過已取消批次的工作。失敗工作在重試成功前仍計入待處理數。

資料庫佇列與批次儲存庫須使用相同 SQL 連線，批次和入列操作在同一交易提交。派送到 Redis 時，在 `dispatch()` 前呼叫 `on_connection("redis")`。

### 批次中的工作鏈 {#chains-and-batches}

在待派送批次上使用 `add_chain` 加入一組依序執行的工作。它對應框架`Bus::batch` 裡的巢狀陣列。所有成員共用批次 ID、連線和佇列。批次統計每個成員，首次入列只放入各鏈的第一個工作。多個 Worker 可以平行處理不同的工作鏈。

```rust
use openrust::{bus::PendingBatch, queue::Payload, support::facades::Bus};

fn batched_chains(
    left: impl IntoIterator<Item = Payload>,
    right: impl IntoIterator<Item = Payload>,
) -> PendingBatch {
    Bus::batch([]).add_chain(left).add_chain(right)
}
```

在建構器上呼叫 `dispatch().await` 派送。批次派送後，可用 `Batch::add_chain(...).await` 加入工作鏈。工作最終失敗會停止所在的鏈。即使批次允許失敗，鏈中尚未執行的工作仍維持待處理狀態。重試失敗的工作可恢復該鏈。

### 工作鏈中的批次 {#batches-within-chains}

使用 `append_batch` 或 `prepend_batch` 將待派送批次加入工作鏈。Worker 執行到該步驟時派送批次。批次預設繼承工作鏈的連線和佇列，也可以個別設定。兩個階段都支援 Redis 及與批次儲存庫共用連線的資料庫佇列。

在型別化 `queue::chain` 中，`queue::batch` 分別繼承外層工作鏈明確設定的 `on_connection` 和 `on_queue`。批次的覆寫設定僅適用於該批次。工作鏈未指定的設定沿用預設連線或工作的預設佇列。`QueueFake` 可查看首個批次和已記錄工作鏈中各批次的繼承設定，包括巢狀鏈內的批次。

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

批次進入最終回呼階段後，外層工作鏈繼續。批次允許失敗時，仍可進入該階段並繼續。取消批次會停止外層工作鏈。工作失敗導致批次取消時，外層工作鏈的 `catch` 回呼會收到失敗的批次工作和錯誤。

續鏈資訊與批次回呼一起序列化到 `job_batches.options`，在最終回呼階段直接派送。回呼失敗寫入應用程式日誌，不另外存入待發佈佇列。

### 向批次新增工作 {#adding-jobs-to-batches}

可在工作處理器或其他應用程式入口呼叫 `Batch::add`。它沿用批次的佇列和連線選項，批次仍存在時會回傳更新後的快照。新增工作會增加工作總數和待處理數，並清除完成時間。已取消的批次保留取消狀態。每個新增工作會取得新的佇列 UUID。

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

新增工作沿用初次派送的流程。派送失敗會復原批次計數，但外部佇列可能已接收部分工作，處理常式須能處理部分發佈和重複投遞。

### 發佈批次至 Redis {#redis-batches}

透過 `.on_connection("redis")` 使用 Redis 批次。批次狀態和回呼選項儲存在 `job_batches`，工作直接推入 Redis。派送失敗向呼叫端傳回錯誤並復原 SQL 批次交易。Redis 寫入和 SQL 提交相互獨立：Worker 可能在 SQL 提交前取得工作，部分發佈或後續提交失敗也可能留下沒有批次記錄的工作，業務處理常式須考慮這些邊界。

### 向獨立資料庫發佈批次 {#cross-database-batches}

以 `queue.batching.database` 選擇批次狀態連線，再以 `on_connection` 選擇資料庫佇列。目的端只需要 `jobs` 資料表，Worker 使用共用的 `job_batches` 儲存庫。同一 SQL 連線時，批次變更和工作入列共用交易；獨立連線分別提交，可能部分發佈。以 `queue:work <connection>` 消費目的端佇列。

### 向 Beanstalkd 或 SQS 發佈批次 {#external-batches}

透過 `Bus::batch(jobs).on_connection("beanstalkd")` 或 `.on_connection("sqs")` 選擇驅動程式。發佈端和 Worker 使用相同的 SQL 批次儲存庫設定，在批次交易內傳送工作。SQS 使用 `SendMessageBatch`，每次最多 10 則訊息，訊息本文總計最多 1 MiB。

SQS 部分失敗時停止後續分塊並傳回錯誤；Beanstalkd 直接傳回傳送錯誤。SQL 交易復原，外部服務已接收的工作仍然存在。不再維護發佈 outbox 或復原指令。

FIFO 批次預設依序列化工作產生去重 ID，明確去重設定仍然生效。SQS 去重受服務時間視窗限制，無法使 SQL 與外部佇列原子提交。

型別化批次將成員狀態儲存在 `job_batch_jobs`，並透過 `job_batches` 資料列鎖更新計數。取消批次會略過待處理成員及其剩餘工作鏈步驟。業務處理常式可能在當機後再次執行，業務副作用應使用應用程式冪等鍵。

透過 `queue:retry-batch` 重試失敗成員並成功後，先前略過的工作鏈成員重新進入待處理狀態。`queue:prune-batches` 同時清理批次及持久化成員記錄。

### 批次回呼 {#batch-callbacks}

在應用程式和 Worker 的 Provider 啟動時，使用穩定名稱註冊回呼。批次持久保存這些名稱，獨立 Worker 可依名稱解析。回呼接收批次快照，適用時也會收到工作最終失敗的訊息。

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

`before` 在入列前接收初始快照，`progress` 用於終態進度，`then` 在待處理數歸零時執行，`catch` 處理首次最終失敗，`finally` 在所有工作都有終態時執行。`on_failure` 允許失敗並為每次最終失敗註冊回呼。回呼出錯會寫入日誌，Worker 繼續處理。Worker 在 SQL 狀態提交後呼叫回呼，若程序在提交和呼叫之間退出，該次回呼可能遺失。

### 批次事件 {#batch-events}

從 `openrust::bus::events` 為 `BatchDispatched`、`BatchStarted`、`BatchFinished` 和 `BatchCanceled` 註冊監聽器。每個事件都帶有批次快照，工作失敗導致取消時還會帶有失敗訊息。在 Provider 的 `boot` 中呼叫註冊函式。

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

事件在狀態提交後派送。`BatchStarted` 在首個工作達到終態時觸發，`BatchFinished` 在待處理工作歸零時觸發。不同 Worker 的監聽器可能並行執行，重新投遞可能重複觸發回呼和業務副作用。

### 重試批次失敗工作 {#batch-failures}

傳入一個或多個批次 ID，將失敗儲存中仍可重試的工作放回原連線和佇列。同一 SQL 連線中的重新入列和刪除失敗紀錄在一筆交易內提交。工作重試成功後，Worker 清除該工作的失敗 ID。設定為略過已取消批次的工作仍會遵守取消狀態。

```sh
./artisan queue:retry-batch "$BATCH_ID"
```

使用共用快取時，可以加上 `--isolated`，讓相同批次 ID 清單的並行指令略過執行。使用 `--isolated=12` 可在鎖被占用時回傳結束碼 12。

### 清理批次 {#pruning-batches}

定期執行此指令可刪除已完成超過 24 小時的批次。透過 `--hours` 修改已完成批次的保留期限。也可以透過 `--unfinished` 和 `--cancelled` 分別指定未完成和已取消批次的保留時數。這兩個選項都從批次建立時間起算。指令會分別顯示每條規則刪除的紀錄數，批次的投遞紀錄會隨批次一起清理。

```sh
./artisan queue:prune-batches
./artisan queue:prune-batches --hours=48 --unfinished=72 --cancelled=36
```

## 工作中介軟體 {#job-middleware}

透過 `JobHandler::middleware` 傳回中介軟體。使用 `JobNext::run` 繼續執行，或以 `JobContext::release` 安排下一次嘗試。釋放延遲接受原生時間區間，例如匯入 `openrust::time::ToSpan` 後使用 `5.minutes()`，也接受標準函式庫的 `Duration`。

產生的中介層位於 `app/jobs/middleware`，其處理器將承載資料與上下文交給下一步。

```sh
./artisan make:job-middleware GuardReport --test
```

宣告中介層模組，並在產生工作的 `impl JobHandler` 中加入以下方法以啟用中介層。

```rust
impl JobHandler for ProcessReport {
    fn middleware(&self) -> Vec<std::sync::Arc<dyn openrust::queue::middleware::JobMiddleware>> {
        vec![std::sync::Arc::new(crate::app::jobs::middleware::guard_report::GuardReport)]
    }
}
```

### 佇列限流 {#rate-limiting}

在服務提供者中註冊具名工作限流器，並從工作處理器的中介軟體清單傳回 `RateLimited`。策略接收佇列承載資料，可傳回單個 `Limit`、多個限額或 `Limit::none()`。找不到策略或策略傳回無限制時，工作繼續執行。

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

達到限額後，工作預設在剩餘視窗再加三秒後可重新預約。使用 `release_after` 可覆寫延遲，使用 `dont_release` 則略過處理器並確認該工作。釋放仍會消耗一次嘗試。`RateLimitedWithRedis::new("job-budget").connection("default")` 在指定 Redis 連線上原子套用限額。

### 防止工作重疊 {#preventing-job-overlaps}

用 `WithoutOverlapping` 讓修改同一資源的工作循序執行。預設只有註冊名稱和鎖鍵相同的工作競爭同一把鎖。用 `shared()` 讓不同工作共用鎖鍵，用 `with_prefix` 區分鎖的命名空間。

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

發生競爭時預設立即釋放工作。用 `release_after` 指定相對延遲或絕對時間，或用 `dont_release` 確認工作並略過處理器。預設鎖租約由快取驅動程式決定。可設定 `expire_after`，讓原 Worker 在釋放鎖前停止時，其他 Worker 能在租約到期後取得鎖。

### 例外節流 {#throttling-exceptions}

工作依賴的服務可能連續失敗時，使用 `ThrottlesExceptions`。符合條件的例外會消耗失敗額度，成功執行會清零。額度用完後，Worker 略過處理器，將工作釋放到視窗到期後重試。快取版本會在等待時間上額外加三秒。

```rust
use openrust::queue::middleware::ThrottlesExceptions;

fn job_exception_throttle() -> ThrottlesExceptions {
    ThrottlesExceptions::new(10, 300)
        .by("billing-service")
        .backoff(1)
        .report()
}
```

用 `by` 讓多種工作共用失敗額度，或用 `by_job` 依工作 UUID 分別計數。`backoff` 設定達到門檻前的退避分鐘數，`backoff_when` 可依例外計算。`when` 選擇參與節流的例外，`report_when` 透過應用程式的例外處理器回報。`delete_when` 確認並刪除工作，`fail_when` 記錄終態失敗。兩個條件都符合時優先刪除。

用 `ThrottlesExceptionsWithRedis::new(10, 300).connection("default")` 選擇 Redis 連線。`when` 和 `report_when` 的第二個參數是 `ExceptionThrottleLimiter`，提供快取服務，或 Redis 視窗的剩餘額度與到期時間戳記。

### 依例外判定工作失敗 {#fail-on-exception}

在 `JobHandler::middleware` 登錄 `FailOnException::for_exception::<FatalError>()`，比對錯誤因果鏈中的指定型別。使用 `FailOnException::new(|error, payload| …)` 可依錯誤與工作資料判斷。符合時在本次嘗試記入最終失敗並執行失敗回呼。其他例外沿用一般重試策略。

### 釋放工作 {#releasing-jobs}

從處理器的中介軟體清單傳回 `Release::when` 或 `Release::unless`，依條件延後工作並略過處理器。用 `Duration` 指定延遲，用 `Duration::ZERO` 讓工作立即可再次預約。釋放會消耗一次嘗試。

```rust
use std::time::Duration;
use openrust::queue::middleware::Release;

fn defer_when_unavailable(available: bool) -> Release {
    Release::unless(available, Duration::from_secs(30))
}
```

### 略過工作 {#skipping-jobs}

使用 `Skip::when` 或 `Skip::unless`，依條件確認工作並略過處理器。兩種中介軟體均接受布林值或傳回布林值的閉包，條件在建構中介軟體時求值一次。

```rust
use openrust::queue::middleware::Skip;

fn skip_when_cancelled(cancelled: bool) -> Skip {
    Skip::when(|| cancelled)
}
```

## 失敗工作

執行 `./artisan migrate` 建立 `failed_jobs`。使用 `./artisan queue:failed --json` 查看失敗記錄，以 `./artisan queue:retry <uuid>` 將工作重新送至原連線與佇列。`queue:forget` 和 `queue:flush` 可移除失敗記錄。逾時會取消目前的 Rust future，工作需自行管理在該 future 外啟動的作業。

將 `queue.failed.driver` 設為 `database-uuids`，可將失敗工作儲存至資料庫。選用 `null` 時捨棄失敗記錄。`queue.failed.database` 的連線名稱須為字串，省略或設為 `null` 時使用預設連線。應用程式啟動時檢查這些設定，內建失敗工作提供者在解析儲存區時也會檢查。

### 失敗工作的清理 {#cleaning-up-after-failed-jobs}

實作 `JobHandler::failed`，在工作最終失敗時清理。Worker 確認保留並處理批次和鏈失敗後，將原始酬載、佇列中繼資料與最終錯誤傳給回呼。還有重試機會時，回呼等到最終失敗才執行。同步工作在傳回錯誤前執行回呼。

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

Worker 回呼在新的應用程式作用域中執行，並還原分派時的日誌內容。Worker 會回報回呼錯誤，並繼續發出工作失敗事件。同步工作會將回呼錯誤傳回呼叫端。若清理需要在程序當機後復原，請持久化清理意圖，並確保操作具冪等性。

使用 `make:job` 產生的佇列工作，可以直接在工作的 `failed` 方法撰寫清理邏輯。處理器會先反序列化原始酬載，再呼叫該方法。

### 重試失敗工作 {#retrying-failed-jobs}

使用 `database-uuids` 時，並行重試到 Redis、Beanstalkd 或 SQS 會先在資料庫交易中領取未變更的失敗紀錄，再投遞。投遞遭拒時回滾領取。若佇列已接受訊息但確認遺失，或資料庫提交結果未知，請先依原工作 UUID 核對再重試。外部佇列與資料庫不共用交易。依佇列篩選失敗工作時區分大小寫。

用 `queue:failed` 查看失敗 ID。向 `queue:retry` 傳入一個或多個 ID，或依佇列名稱選擇失敗工作。用 `all` 重試所有佇列的失敗工作。儲存驅動程式提供數字 ID 時，可重複使用 `--range` 指定包含兩端的區間。預設資料庫驅動程式提供 UUID。

```sh
./artisan queue:retry --queue=emails
./artisan queue:retry all
```

工作回到原連線和原佇列，並重新計算嘗試次數。命令會回報找不到的 ID，並繼續處理其餘 ID。應用程式在嘗試入列前發出 `JobRetryRequested`，事件包含原始失敗記錄。

#### 更新重試截止時間 {#refreshing-a-retry-deadline}

在 `make:job` 產生的佇列工作中覆寫 `retry_until`，計算絕對截止時間。產生的工作建立酬載時會呼叫此方法，Artisan 手動重試失敗工作時會再次呼叫。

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

手動重試時會收到上次的截止時間。傳回該值可保留截止時間，傳回 `None` 可清除。Worker 自動重試使用工作中保存的截止時間。自訂 `JobHandler` 在 Artisan 更新截止時間時會收到原始工作酬載。回呼傳回錯誤時，指令停止並保留失敗記錄。

#### 依群組重試已儲存的失敗記錄 {#retrying-a-group-of-stored-failures}

自訂失敗工作驅動程式可以覆寫 `find_for_retry`，將指令 ID 解析成串流。未知 ID 傳回 `None`，存在但已無失敗記錄的群組傳回空串流。

```rust
use openrust::queue::{QueueResult, failed::{FailedJob, FailedJobRetryStream}};

fn retry_entries<'a>(
    rows: impl Iterator<Item = QueueResult<(String, FailedJob)>> + Send + 'a,
) -> FailedJobRetryStream<'a> {
    Box::pin(futures_util::stream::iter(rows))
}
```

每筆記錄與儲存鍵一併傳回。Artisan 使用儲存鍵回報進度並刪除失敗記錄，每入列一筆才讀取下一筆。讀取或入列失敗時，指令停止讀取後續記錄。

### 清理過期失敗工作 {#pruning-failed-jobs}

執行 `queue:prune-failed` 刪除超過 24 小時的失敗記錄。可用 `--hours` 設定其他保留時間。

```sh
./artisan queue:prune-failed --hours=48
```

命令輸出刪除筆數。資料庫失敗工作儲存會分批刪除，恰好等於截止時間或更新的記錄會保留。此命令要求目前的失敗工作儲存支援依時間清理。

## 清除佇列工作 {#clearing-jobs-from-queues}

用 `queue:clear` 刪除指定資料庫或 Redis 佇列中待執行、延遲和已預約的工作。省略連線名稱或 `--queue` 時使用對應設定的預設值。多個佇列名稱以逗號分隔。

```sh
./artisan queue:clear database --queue=emails,reports
```

命令輸出刪除數量。已執行中的處理器仍可能繼續執行，但其預約已移除。失敗工作和批次記錄由各自的命令管理。

正式環境需要在終端機確認，或為明確的非互動操作傳入 `--force`。應用程式可以在服務提供者中呼叫 `ClearCommand::prohibit(true)` 禁用此命令，禁用時 `--force` 也無法執行。

## 監控佇列 {#monitoring-your-queues}

每次呼叫 `pop_using` 回呼都會建立獨立的容器與 Facade 作用域，包括未領取到工作的輪詢。作用域服務與隱藏日誌上下文不會與外層命令或下一次輪詢共用。需要跨輪詢保留的排程狀態請明確儲存在回呼中。

Worker 預設依優先順序檢查佇列。使用 `./artisan queue:work --queue=high,default,low --round-robin`，每次從上次成功領取的下一個佇列開始掃描，跳過空佇列與暫停的佇列。每個 Worker 獨立記錄位置，結束後重設。輪替分配的是領取機會，不保證執行時間相等。自訂 `pop_using` 回呼自行決定順序。

執行 `queue:monitor` 並傳入逗號分隔的佇列名稱或 `connection:queue`。省略連線名稱時使用應用程式預設連線。`--max` 預設為 1000。達到或超過門檻時輸出 `ALERT` 並派發 `QueueBusy`，其餘佇列輸出 `OK`。

```sh
./artisan queue:monitor database:emails,reports --max=100 --json
```

命令輸出總數、待執行、延遲和已預約數量。JSON 中最早待執行工作使用 Unix 時間戳記，文字輸出顯示等待時間。升級前缺少建立時間的 Redis 工作，可能使 `oldest_pending` 傳回 `null`。

`queue::manager().connection_names()` 依名稱排序列出已設定的連線。驅動程式無法分別計數時，`sizes` 回傳 `None`。資料庫和 Redis 佇列將延遲已到期或預約已過期的工作計入待執行數。Redis 從就緒清單的第一筆工作讀取 `oldest_pending`。在 Worker 將到期工作移入該清單前，即使 `pending` 大於零，時間戳記也可能是 `None`。

`sizes` 和 `queue:monitor --json` 以 `approximate: true` 標記 SQS 估計值。透過 Cloud 或以 SQS 為主要後端的容錯移轉連線讀取時，也會保留此標記。

```rust
use openrust::queue;

let manager = queue::manager();
if let Some(sizes) = manager.sizes(manager.default_connection(), "emails").await? {
    println!("{}/{}", sizes.pending, sizes.total());
}
```

## 佇列監聽器

透過 `ListenerRegistry::listen_queued::<YourEvent>` 登記可序列化的事件與穩定的監聽器 ID。Worker 在其應用程式內解析監聽器。監聽器的 `after_commit` 可將加入佇列的動作延後至交易提交後。

## 託管佇列

`Cloud` 門面讀取應用的環境快照。`hosted()` 和啟動流程使用相同的 `MANAGED_CLOUD` 布林解析。`1`、`true`、`on` 和 `yes` 都可啟用託管模式。未設定或值為空時關閉。`uses_managed_queues()` 獨立檢查 `queue.connections.cloud.driver`，不依賴預設佇列連線。`queue()` 回傳實際的託管 SQS 連線，`is_managed_queue("priority")` 嚴格比對設定中的佇列名稱。

Cloud 巨集同步執行，擁有所有權的參數和回傳值只要求 `Any`；`Rc<Cell<_>>` 等執行緒區域值保留在呼叫執行緒。應用會跨 Worker 共用登錄表，因此登錄回呼仍須滿足 `Send + Sync`。

託管應用可透過 `MANAGED_CLOUD_QUEUES_CONFIG` 提供以下 JSON 設定。巢狀的 `connection` 重用現有 SQS 驅動；`queues` 宣告託管佇列名稱。憑證由每個應用程序自行讀取，不寫入工作負載。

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

只有 `queue:work` 中相符的單佇列領取會啟用 Agent；一般呼叫與多佇列 Worker 使用 SQS。Agent 接收 `processed` 或 `released` 結果並負責 SQS 結算。結果回報的 HTTP 4xx 保留請求錯誤，連線故障及 HTTP 5xx 視為 Agent 失聯。Unix 系統支援 Unix Agent 傳輸，其他系統可直接使用 SQS。跨程序憑證快取與異常關聯報告尚未提供；真實託管投遞另行驗收。

託管佇列事件透過 `MANAGED_CLOUD_LOG_SOCKET` 輸出逐行 JSON，預設位址為 `unix:///tmp/cloud-init.sock`，也支援 `tcp://host:port`。事件包括 `queued`、`started`、`processed`、`released`、`failed`；完成事件包含 `duration_ms` 與 UTC 微秒時間。傳輸故障回傳 false，不中斷佇列操作；取消部分寫入會關閉該連線，下一事件重新連線。

`queue:work` 守護程序在再次領取或停止時輸出目前工作的完成事件；可重試的逾時輸出 `released` 並以 124 結束，保留 SQS 預留。`--once` 不派發守護程序停止事件。託管 Worker 內可透過 `Cloud::queue()?.processing_job_details()?` 讀取目前佇列、嘗試次數與開始時間，無活動工作時回傳 `None`。同一應用的並行 Worker 分別保留處理狀態。

### 託管失敗工作 {#managed-failed-jobs}

`cloud` 連線的終態失敗會傳送 `failed_job` 事件，包含 UUID v7、負載、嘗試次數與處理時間；其他連線繼續使用原有失敗工作儲存。託管記錄不重複寫入一般失敗工作資料表。原生錯誤預覽保留最多 1001 個 Unicode 字元，暫不提供異常關聯 ID。

透過正常命令重試託管下載連結：

```sh
./artisan queue:retry 'https://cloud.example.test/signed-failed-jobs'
./artisan queue:work cloud --queue=default
```

下載使用應用金鑰環與所選加密演算法。`Cloud-Payload-Version`、`Cloud-Encryption-Cipher` 請求標頭僅包含協定版本與演算法名稱，不傳送金鑰。版本 1 分頁負載使用 `data` 與 `links.self`／`links.next`，相容舊版單筆負載；按需讀取下一頁，僅確認已迭代的記錄，確認快取依應用執行範圍隔離。HTTP 403 立即停止，其他請求錯誤最多嘗試十次，以 500 毫秒起指數退避。

原生公開型別 `foundation::cloud::FailedJobProvider::find` 與儲存介面的 `find_for_retry` 回傳正式重試串流，包含頁面／記錄組合鍵。介面的單筆 `find` 遇到託管 URL 會明確拒絕，不將分頁截斷為一筆。負載承載原生排隊工作，不執行其他語言序列化的工作；本機協定驗收不代表已通過真實託管平台部署認證。

一般失敗記錄支援按佇列清理及可選計數、裁剪：

```sh
./artisan queue:flush --queue=emails --hours=24
./artisan queue:flush --queue=emails --hours=0.5
```

保留小時數支援小數與負數；字面值 `--hours=0` 關閉時間篩選，`--hours=0.0` 則以目前時間為界。顯式空佇列名稱仍篩選空佇列。第三方儲存透過 `flush_queue`／`flush_before` 提供佇列或絕對時間清理能力；不支援的組合明確回報錯誤，避免誤刪全部記錄。

```rust
use openrust::queue::console::FlushFailedCommand;

// 在應用服務提供者的 boot 中設定。
FlushFailedCommand::prohibit(true)?;
```

禁止標記依應用隔離；命令顯示警告並成功結束，在解析儲存與處理保留小時數前生效。
