# 任務排程

安裝行程內週期任務前，可呼叫 `task::Ticks::validate()` 檢查本組任務的間隔是否為零、抖動是否達到或超過間隔、名稱是否為空或重複。應用程式啟動時還會檢查跨組重名和注入的服務。

## 定義排程

在 `app/console/mod.rs` 等參與編譯的應用程式模組中，用 `#[schedule::tasks]` 定義排程任務。應用程式骨架會自動探索這些函式。定義需要讀取已組裝的應用程式設定時，將 `&dyn openrust::contracts::config::Repository` 作為第二個參數。

`inspire` 的排程預設關閉。可手動執行 `./artisan inspire` 查看引語。如需每小時執行一次，取消 `app/console/mod.rs` 中範例的註解。用 `./artisan schedule:list --json` 核對清單，每分鐘執行 `./artisan schedule:run` 處理到期任務。

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(#[allow(unused_variables)] schedule: &mut Schedule) {
    // schedule.command("inspire").hourly();
}
```

在應用程式 Builder 上呼叫 `with_schedule`，可在定義任務時讀取最終設定。Provider 可呼叫 `app.register_services`，再透過 `registrar.schedule()` 登記任務。Artisan 依序收集 Provider 任務、自動探索的應用程式任務和 Builder 回呼。

應用程式在 `boot()` 中執行完 `booted` 回呼後，檢查已宣告任務的設定及注入的服務。無效宣告會回傳 `openrust::foundation::StartupError::Schedule`。

```rust
use openrust::Application;

let builder = Application::configure_at(".".into()).with_schedule(|schedule, config| {
    if config.boolean("reports.enabled").unwrap_or_default() {
        schedule.command("reports:send").hourly();
    }
});
```

如需傳遞任務註冊錯誤，使用 `with_schedule_fallible`。

```rust
use openrust::Application;

let builder = Application::configure().with_schedule_fallible(|schedule| {
    schedule.command("reports:send").daily_at("08:30")?.without_overlapping();
    Ok(())
});
```

用 `call` 登記可重複執行的非同步函式或閉包，傳回 `()` 或 `openrust::Result<()>`。回呼可接收 `Inject<T>` 和 `Section<T>`，排程器在每次執行時從應用程式解析參數。接收 `&Application` 和 `&mut Output` 的回呼使用 `call_with_output`。

```rust
use openrust::schedule::{self, Schedule};

#[schedule::tasks]
fn define_heartbeat(schedule: &mut Schedule) {
    schedule.call(|| async {}).name("heartbeat").every_minute();
}
```

向 `command` 傳入 Artisan 命令列。排程器依引號拆分參數，保留 `$HOME` 等字面值。任務檢查會拒絕語法錯誤及內建排程命令，Artisan 在靜態和動態命令登記後檢查目標名稱。用 `args` 原樣追加參數。測試環境之外，排程的 Artisan 命令在獨立程序中執行。

用 `exec` 執行可執行程式。需要重新導向或管道時，用 `shell` 執行可信任的指令碼。兩種任務均從應用程式根目錄啟動。

```rust
schedule.command("reports:send 'weekly digest'").args(["--format=csv"]);
schedule.exec("node").args(["scripts/report.js"]);
schedule.shell("node scripts/report.js > storage/logs/report.txt");
```

`command()` 只接受已註冊的完整命令名稱或明確宣告的別名，不能使用互動式縮寫。可以排程應用程式自訂的 `schedule:probe` 等命令，但 `command()` 和 `command_args()` 都不能呼叫內建排程命令。

### 排程佇列任務

用 `schedule.job(job)` 排程型別化任務。每次執行時重新序列化任務並產生新 ID。用 `on_connection` 和 `on_queue` 覆寫任務路由。手動建立的酬載用 `job_payload` 排程。

```rust
schedule.job(SendDigest { account_id: 42 })
    .on_connection("database")
    .on_queue("reports")
    .daily();
```

用 `cron` 設定五欄位運算式，用 `daily_at` 設定每日的本地時間，用 `every_minute` 或 `every_ten_seconds` 等子分鐘頻率執行重複任務。排程時區依序取 `app.schedule_timezone`、`app.timezone`、UTC。用 `timezone` 覆寫單個任務的時區。用 `environments`、`when` 和 `skip` 限制執行條件。日光節約時間切換時，同一本地時間可能出現兩次，也可能被跳過。

### 非同步排程條件

`when` 的條件傳回 `true` 時允許執行任務，`skip` 的條件傳回 `true` 時略過任務。兩者接收傳回 `bool` 或 `openrust::Result<bool>` 的非同步述詞，並從應用程式解析 `Inject<T>` 和 `Section<T>`。排程器依序檢查時間窗口、`when` 和 `skip`。條件發生錯誤時，排程器會在任務啟動前回報失敗，並繼續處理其他任務。

```rust
schedule.command("reports:daily")
    .when(|| async { true })
    .skip(|| async { false });
```

接收 `&Application` 的同步條件使用 `when_app` 或 `skip_app`。排程器先檢查所有 `when` 和 `when_app`，再檢查 `skip` 和 `skip_app`。從任務群組繼承的條件也遵循這個順序。

用 `between("23:00", "04:00")` 限制任務在包含端點的 UTC 時間視窗內執行，用 `unless_between("23:00", "04:00")` 跳過視窗內的執行。視窗可以跨午夜，以 `schedule:run` 啟動時的分鐘為準，子分鐘重複執行也沿用該分鐘。排程群組內條件累積。無效的視窗時間會導致 Artisan 排程註冊失敗。

使用 `every_two_minutes()` 至 `every_thirty_minutes()`、`hourly()`、`hourly_at(15)` 或 `every_two_hours()` 至 `every_six_hours()` 設定常用分鐘與小時頻率。`weekdays()`、`weekends()`、`sundays()` 至 `saturdays()` 可與這些頻率及子分鐘重複執行組合。例如 `weekdays().hourly_at(15)` 在工作日的每小時第 15 分鐘執行。這些頻率與星期方法也可作為排程群組屬性。

日曆頻率使用 `weekly()`、`weekly_on(Weekday::Monday, "08:00")` 和 `days([Weekday::Monday, Weekday::Wednesday])`，其中 `Weekday` 從 `openrust::console::scheduling` 匯入。每月排程可用 `monthly()`、`monthly_on(15, "08:00")`、`days_of_month([1, 15]).at("09:30")`、`twice_monthly(1, 15, "08:00")` 或 `last_day_of_month("08:00")`。`quarterly()` 和 `yearly()` 在對應週期第一天的午夜執行，`quarterly_on(4, "14:00")` 和 `yearly_on(6, 1, "17:00")` 可指定日期與時間。這些方法使用任務設定的時區。原先每天兩次的預設時段使用 `twice_daily(1, 13)`，`twice_daily_at(1, 13, 15)` 還可指定分鐘。

### 維護模式 {#maintenance-mode}

應用程式進入[維護模式](../getting-started/configuration.md#maintenance-mode)後，預設略過排程工作。需要在維護期間執行的工作，可在 `Schedule::configure` 中呼叫 `even_in_maintenance_mode()`。

```rust
schedule.command("inspire").even_in_maintenance_mode();
```

子分鐘排程偵測到維護模式後，會在本次執行剩餘的時間繼續略過一般工作。執行 `./artisan up` 後，下一次 `./artisan schedule:run` 可以重新執行一般工作。

### 暫停排程工作 {#pausing-scheduled-tasks}

執行 `./artisan schedule:pause` 暫停排程器，執行 `./artisan schedule:resume` 或別名 `./artisan schedule:continue` 恢復。暫停狀態儲存在應用程式的預設快取。多個程序需要共用暫停狀態時，請使用相同的預設快取與命名空間。排程互斥鎖可透過 `schedule.use_cache(...)` 選擇快取。

在 `Schedule::configure` 中呼叫 `even_when_paused()`，可讓指定工作在暫停期間仍符合執行條件。

```rust
schedule.command("inspire").even_when_paused();
```

子分鐘排程在同一輪中可感知暫停與恢復，已開始的工作會繼續執行。可在 `Schedule::configure` 中呼叫 `schedule.do_not_allow_pausing()` 停用應用程式的暫停功能。可監聽 `openrust::console::events` 中的 `SchedulePaused`、`ScheduleResumed` 與 `ScheduledTaskSkipped`。

### 排程群組 {#schedule-groups}

在 `Schedule::configure` 中用 `group` 為多個任務設定共用的排程屬性。建立排程群組前至少設定一個屬性。

```rust
schedule
    .timezone(openrust::support::Date::timezone("Asia/Tokyo").expect("known IANA time zone"))
    .daily_at("17:00")?
    .group(|schedule| {
        schedule.command("inspire");
        Ok(())
    })?;
```

巢狀群組繼承外層設定。巢狀群組和個別任務都可覆寫時區、頻率等設定。篩選條件會累積。暫時設定的屬性僅套用於下一次任務註冊。離開排程群組後恢復外層設定。

## 防止重疊與單機執行

具名前景非同步回呼可用 `event.without_overlapping_renewing(30.seconds())?`，在前置掛鉤前複核擁有權，每十秒續租。逾時、快取出錯或失去租約時停止輪詢回呼，並將任務標記為失敗。阻塞程式碼、獨立啟動的任務和已送出的外部操作無法隨之停止。需要拒絕舊持有者寫入時請搭配資料庫柵欄。此選項不適用於命令、背景程序或佇列任務。

`without_overlapping()` 在執行期間持有快取鎖，任務完成或發生錯誤後釋放。預設租期為 24 小時。匯入 `openrust::time::ToSpan` 後可用 `without_overlapping_for(10.minutes())?` 調整。也支援標準函式庫時長與整數分鐘，租期必須大於零。`on_one_runner()` 為每個事件在每分鐘選出一個執行者。回呼或佇列任務啟用互斥前，需要用 `name` 設定穩定且唯一的名稱。

同時啟用這兩個選項時，排程器在選舉前檢查重疊鎖。如果檢查時上一次執行仍持有鎖，同一分鐘內的後續排程可以在鎖釋放後參與選舉。

`on_one_server()` 仍可作為別名使用。任務和任務群組都可以透過 `environments(["production", "staging"])` 限定執行環境，空清單表示不限制。

選舉鎖和防重疊鎖的鍵現在包含分鐘內的重複間隔。新舊版本的鎖鍵不同，升級時先停止所有舊排程器，等待執行中的任務結束，再啟動新版本。

跨執行個體互斥要求所有執行者使用相同的共用快取儲存及命名空間。可使用應用程式預設的共用儲存，或用 `schedule.use_cache("redis")` 指定。

## 執行排程器

在系統排程器中每分鐘呼叫 `./artisan schedule:run`，也可以在終端機執行 `./artisan schedule:work`。常駐程序在每分鐘開始時啟動新的 `schedule:run` 程序，即使上一輪仍在執行。收到 SIGTERM 或 Ctrl+C 後停止啟動新程序，並等待已啟動的程序結束。用 `./artisan schedule:list` 查看運算式和下一次執行時間。`schedule:run --silent-when-idle` 隱藏沒有工作執行時的提示，`--whisper` 是它的別名。

要篩選清單，可為每個環境傳一次 `--environment`。能在任一指定環境執行的任務均會顯示，未限制環境的任務也會顯示。用 `--next` 依下次執行時間排序。時間預設依 `app.timezone` 顯示，可用 `--timezone` 指定 IANA 時區。清單採用任務下次 cron 觸發時的時區偏移轉換運算式。跨日時，一個運算式可能拆成多列。轉換無法保留行事曆規則時，清單顯示原運算式。任務仍依原排程設定觸發。

```sh
./artisan schedule:list --environment=staging --environment=production --next --timezone=Asia/Kolkata
```

使用 `--json` 輸出陣列，包含運算式、命令、描述、下次觸發時間、時區、互斥鎖狀態、重複間隔、適用環境和單伺服器旗標。空排程表輸出 `[]`。

```sh
./artisan schedule:list --json --next --timezone=UTC
```

終端清單顯示相對觸發時間、重複間隔及任務是否持有互斥鎖。使用 `-v` 可查看帶時區偏移的絕對時間及任務描述。Artisan 任務在詳細模式下會顯示目前執行檔路徑及 `artisan`。用 `--no-ansi` 移除終端色彩。JSON 輸出一律為純文字。

```sh
./artisan schedule:list -v --no-ansi
```

有子分鐘任務時，`schedule:run` 持續到當前分鐘結束。`./artisan schedule:interrupt` 透過所選快取儲存通知當前分鐘的重複迴圈結束。工作錯誤交由例外報告器處理，其他到期工作繼續執行。只要有一個工作失敗，`schedule:run` 就會以狀態碼 1 結束。獨立的常駐排程器繼續等待下一分鐘。

用 `./artisan schedule:test --name=reports:daily` 在前景立即執行選定任務。在互動式終端中可省略 `--name`，從已登記的任務中選擇。用 `./artisan schedule:clear-cache` 清除已登記任務的重疊鎖，包含共用 Redis 中的鎖。

### 依序執行工作 {#running-tasks-in-order}

到期工作依登記順序啟動，預設可以並行執行。對工作呼叫 `blocking()` 後，排程器會等該工作及其鉤子結束，再啟動後續工作。已啟動的工作繼續執行。在排程群組上呼叫 `blocking()` 會將它套用到群組內的每個工作。

```rust
schedule.call(refresh_catalog).blocking();
schedule.call(publish_catalog);
```

分鐘內重複工作到了下次執行時間時，如果上一次仍在執行，排程器會跳過這次觸發。排程器收到關閉訊號後會等待已啟動的工作結束。

### 測試排程工作 {#testing-scheduled-tasks}

排程器使用 `TestApp` 時鐘判斷工作是否到期，並計算 `schedule:list` 顯示的下次執行時間。明確設定的 `Schedule::use_clock` 優先。分鐘內重複工作生效時，`schedule:list` 會顯示下一次秒級觸發時間。分鐘內重複工作仍依實際經過的時間計時。詳見[控制測試時間](../testing/mocking.md#interacting-with-time)。

```rust
use openrust::{support::facades::Schedule, testing::TestApp};

#[tokio::test]
async fn runs_a_task_with_a_frozen_clock() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder.with_artisan_commands(|_| Schedule::configure(|schedule| {
            schedule.do_not_allow_pausing();
            schedule.call_with_output(|_, output| Box::pin(async move {
                output.stdout.push_str("scheduled task ran\n");
                Ok(())
            })).every_minute();
            Ok(())
        }))
    })?;

    app.freeze_second().await?;
    app.artisan(["schedule:run"]).await
        .assert_successful()
        .expects_output("scheduled task ran");
    Ok(())
}
```

## 任務輸出 {#task-output}

用 `send_output_to` 覆寫檔案，用 `append_output_to` 附加。兩者都擷取排程 Artisan 命令與系統執行檔的標準輸出和標準錯誤，包含非零結束時的輸出。相對路徑以應用程式根目錄為基準。

```rust
schedule.command("reports:daily").send_output_to("storage/logs/daily.log");
schedule.command("reports:audit").append_output_to("storage/logs/audit.log");
```

用 `emailOutputTo(["ops@example.com"])` 在任務執行後寄送非空輸出。用 `emailOutputOnFailure(["ops@example.com"])` 僅在任務失敗時寄送，即使沒有輸出也會寄送。兩者使用應用程式的郵件服務。

## 任務鉤子 {#task-hooks}

用 `before`、`after`、`on_success` 和 `on_failure` 為個別任務或排程群組註冊鉤子。`before` 接收非同步回呼，可帶 `Inject<T>` 和 `Section<T>` 參數。完成鉤子的首個參數是 `Event<TaskResult>`，其後可接收注入的服務或設定區段。

```rust
use openrust::{event::Event, schedule::TaskResult};

schedule
    .command("inspire")
    .send_output_to("storage/logs/quote.log")
    .after(|result: Event<TaskResult>| async move {
        if let Some(output) = &result.output {
            let text = output.text().await?;
            assert!(!text.is_empty());
        }
        Ok(())
    });
```

`before` 失敗時略過任務，排程器仍依任務結果呼叫型別化完成鉤子。完成鉤子依註冊順序執行，前一個完成鉤子失敗後，後續鉤子仍讀取原始任務結果。`TaskResult` 提供 `succeeded()`、`exit_code`、`error`、`duration` 及已設定的輸出檔案。輸出檔案支援 `path()`、`text()`、`bytes()` 和 `stream()`。巢狀群組繼承外層鉤子。

接收 `&Application` 和 `&mut Output` 的回呼使用 `before_io`、`after_io`、`on_success_io` 和 `on_failure_io`。`then` 是 `after_io` 的別名。

用 `then_with_output`、`on_success_with_output` 或 `on_failure_with_output` 讓鉤子的第三個參數接收輸出位元組。第二個參數傳入 `true` 時略過空輸出。指定輸出檔案時，鉤子讀取完整檔案，附加模式也包含先前執行的內容。

### URL 探測 {#pinging-urls}

用 `ping_before`、`then_ping`、`ping_on_success` 和 `ping_on_failure` 在對應鉤子傳送 HTTP GET 請求。`If` 變體依序接收布林值和 URL。請求失敗會回報例外，排程繼續執行。

## 背景任務 {#background-tasks}

對排程命令或執行檔呼叫 `run_in_background()`。OpenRust 在同一應用程式執行檔的獨立程序中執行任務及後置鉤子。父程序先執行前置鉤子，可在任務仍執行時結束。與 `without_overlapping()` 一起使用時，選擇檔案或 Redis 等共用快取。

在任務或任務群組上呼叫 `user("account")`，可在 Unix 上以指定帳號執行 Artisan 命令和執行檔。排程器的帳號需要透過非互動式 `sudo` 切換至指定帳號的權限。指定帳號需要能存取應用程式目錄並寫入設定的輸出檔案。背景工作的完成鉤子也以該帳號執行，需要能存取共用快取。回呼和分派佇列工作在排程器程序中執行。Windows 使用排程器的帳號執行命令。

子程序完成任務並釋放鎖後派送 `ScheduledBackgroundTaskFinished`。事件攜帶任務和結束碼，也涵蓋任務失敗。應用程式組裝時為 `console.scheduled_background_task_finished` 註冊監聽器。

在 Windows ARM64 上，背景子程序使用同一個應用程式執行檔。命令成功、以非零代碼結束或後置鉤子失敗後，檔案快取和 Redis 快取均可釋放重疊鎖。父程序結束後，呼叫端即可從其 stdout 和 stderr 讀到 EOF，背景任務可以繼續執行。

## 事件 {#events}

透過 `Event<ScheduledTaskFailed>` 等型別監聽 `openrust::schedule::events` 中的排程事件。`ScheduledTaskStarting` 和 `ScheduledTaskSkipped` 提供 `task`。完成掛鉤和解鎖之後，`ScheduledTaskFinished` 提供 `result`，任務失敗時隨後以相同結果派發 `ScheduledTaskFailed`。篩選器或取得鎖定時發生錯誤只派發 `ScheduledTaskFailed`。型別化監聽器發生錯誤會使排程命令失敗，但不會中斷其他任務。

下文介紹 `openrust::console::events` 中的事件。

從 `openrust::console::events` 匯入排程事件型別，並在應用程式組裝作用域註冊監聽器。範例使用自訂的 `ScheduleEvents` 監聽器，以及將註冊錯誤轉為 `ConsoleError` 的 `console_error`。

```rust
let listener = Arc::new(ScheduleEvents::default());
for name in [
    "console.scheduled_task_starting",
    "console.scheduled_task_finished",
    "console.scheduled_task_failed",
    "console.scheduled_task_skipped",
] {
    Event::listen(name, listener.clone(), Delivery::Sync).map_err(console_error)?;
}
```

前景任務執行前派送 `ScheduledTaskStarting`。命令執行結束時派送 `ScheduledTaskFinished`，結束碼非零時接著派送 `ScheduledTaskFailed`。執行拋錯時，開始事件之後派送失敗事件。完成和失敗事件攜帶耗時 `Duration`，失敗事件也會攜帶例外。

任務因篩選條件、暫停、單機選舉或重疊鎖定而跳過時派送 `ScheduledTaskSkipped`。

## 長任務回呼

用 `Schedule::when_task_runs_longer_than(Duration, callback)` 監聽執行時間嚴格大於門檻的已完成或失敗任務。相等不觸發，失敗事件沒有 runtime 時也不觸發。回呼接收任務與 Duration；不會增加另一套計時器。背景父程序完成事件與背景子程序後續完成事件依實際事件分別處理。
