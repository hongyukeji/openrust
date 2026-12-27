# 程序

## 執行程序 {#running-processes}

使用 `openrust::process::Process::new(["git", "status"])` 或 `process::run(["git", "status"])` 傳入字面參數。`Process::shell` 接收明確的 Shell 指令稿。Builder 相對路徑以應用程式根目錄為基準，支援 `env`、`envs`、`without_inheriting_env`、`on_output` 和結果的 `ensure_successful()`。既有門面可透過 `openrust::support::facades::Process` 使用。字串命令透過平台 Shell 執行。參數需要原樣傳入時，使用參數陣列。應用程式外使用 `openrust::process::Factory`。下方範例使用 Unix Shell。

```rust
use openrust::{process::Factory, time::ToSpan};

let processes = Factory::new();
let result = processes.command(["/bin/sh", "-c", r#"printf '%s' "$MODE""#])
    .env([("MODE", "test")])
    .timeout(2.seconds())
    .run()
    .await?
    .throw()?;
assert_eq!(result.output(), b"test");
```

用 `path` 設定工作目錄，用 `env` 和 `remove_env` 增刪環境變數，用 `input` 傳送位元組。預設逾時為 60 秒。`idle_timeout` 限制沒有輸出的時間，`forever` 取消總逾時。`exit_code` 可讀取非零結束代碼，`throw` 可將其轉成錯誤。

`timeout` 和 `idle_timeout` 均支援 `5.minutes()` 和 `30.seconds()` 等原生時間區間。零或負時長關閉相應時限。測試中的程序紀錄透過 `timeout()` 和 `idle_timeout()` 傳回選用精確時長以進行斷言。

## 非同步執行 {#running-asynchronously}

原生程序完成時發出包含程式名稱、結束碼及耗時的 Debug 追蹤事件。事件省略命令參數。

原生程序錯誤保留 `run`、`start`、`wait` 和 `stop` 的消費者呼叫位置。請在應用程式作用域內執行原生建構器。

原生輸出串流和回呼在跨次讀取時保留完整的 UTF-8 字元，串流結束時交付剩餘的不完整位元組序列。最終結果保留原始位元組。

原生程序建構器的 `quietly()` 不保留最終輸出，同時仍向輸出回呼或串流交付資料區塊。閒置時限繼續根據實際輸出計算。啟動失敗保留原始 I/O 錯誤，並附帶命令及工作目錄上下文。

原生 `ProcessResult` 提供命令列、可選的結束碼、透過 `output()` 和 `error_output()` 讀取的文字，以及透過 `output_bytes()` 和 `error_output_bytes()` 讀取的原始位元組。程序被訊號終止時沒有結束碼。執行失敗時，`ensure_successful()` 傳回包含結果的 `ProcessFailed`。超過執行時限時，可將應用程式錯誤向下轉型為 `ProcessTimedOut`，讀取已擷取的結果、時限及是否為閒置逾時。Factory 和 Facade 消費者使用 `FactoryProcessResult`，保留命令及位元組輸出方法。

只需要最終結果或 `on_output` 回呼時，使用 `run()`，它不會額外快取一份輸出串流。需要自行讀取輸出區塊時，使用 `start()`。

原生 `Process::start()` 傳回 `RunningProcess`。可透過 `chunks()` 一次性取得輸出串流，或用 `wait_until` 消費資料區塊直到符合條件。輸出串流包含剩餘的資料區塊，最終結果仍保留全部擷取的輸出。實際子程序結束後仍可讀取其程序 ID。程序替身的 `id()` 傳回 `None`。

主程序結束後，原生介面最多再讀取 100 毫秒的輸出。背景子程序可以繼續執行，繼承的管道不會讓 `wait()` 無限等待。呼叫 `wait()` 或 `stop()` 時會立即釋放尚未取走的輸出佇列。已透過 `chunks()` 取出的串流、`on_output` 回呼和最終結果的輸出擷取設定不受影響。

```rust
use openrust::{process::Process, stream::StreamExt};

let mut process = Process::new(["git", "status"]).start()?;
let mut chunks = process.chunks();
while let Some(output) = chunks.next().await {
    print!("{}", output.text());
}
let result = process.wait().await?.ensure_successful()?;
```

在 Unix 上使用 `signal(openrust::console::Signal::Terminate)` 傳送終止請求。原生控制代碼也支援帶寬限時間的 `stop`。釋放控制代碼會取消程序。

用 `start` 取得執行中的程序控制代碼。可讀取 `output` 和 `error_output`，或透過 `latest_output`、`latest_error_output` 取得未讀取的位元組。`start_with_output` 對每個可用的 stdout 或 stderr 區塊呼叫回呼。用 `wait` 等待結果，或用 `stop` 要求終止，寬限期結束後強制終止。執行中的程序或程序池的 `stop` 接受原生時間值，例如匯入 `openrust::time::ToSpan` 後使用 `1.second()`。macOS 和 Linux 會在完成、逾時或取消時清理程序群組。

用 `pool` 和 `concurrently` 並行執行具名子程序。`pipe` 把每一步成功程序的 stdout 當作下一步輸入，遇到失敗時停止。

### 等待輸出 {#waiting-for-output}

對擷取輸出的程序呼叫 `wait_until`，會逐區塊接收 stdout 和 stderr，直到述詞符合。符合時傳回 `true`，程序先結束時傳回 `false`。再次等待時會從未讀區塊繼續，若標記可能跨區塊，應累積位元組後再比對。用 `wait` 取得最終結束碼，或用 `wait_with_output` 觀察剩餘區塊。逾時可透過 `Error::result()` 讀取已擷取的結果。

```rust
use openrust::{process::OutputStream, support::facades::Process};
use std::time::Duration;

let mut process = Process::command("printf 'ready\n' >&2; sleep 0.1; printf 'done'")?
    .timeout(Duration::from_secs(3))
    .start()?;
let mut diagnostic = Vec::new();
let ready = process.wait_until(|stream, chunk| {
    if stream == OutputStream::Stderr {
        diagnostic.extend_from_slice(chunk);
    }
    diagnostic.ends_with(b"ready\n")
}).await?;
assert!(ready);
assert_eq!(process.wait().await?.output(), b"done");
```

### 連接控制終端 {#tty}

在 Unix 上，`tty(true)` 將三個標準串流連接到控制終端。輸入和輸出直接經過終端，程序沒有輸出緩衝，也不呼叫輸出回呼。應用程式沒有控制終端時會傳回 `Error::TtyUnavailable`。`tty(false)` 恢復一般擷取模式。

附加程序加入終端的前景程序群組。終止操作作用於直接子程序。Unix 擷取模式的程序繼續使用獨立程序群組並按群組清理。

```rust
use openrust::support::facades::Process;

let result = Process::command("test -t 0 && test -t 1 && test -t 2 && printf 'terminal ready\n'")?
    .tty(true)
    .run()
    .await?
    .throw()?;
assert!(result.output().is_empty());
```

### 數值訊號 {#numeric-signals}

在 Unix 上可透過 `Signal::Raw` 向執行中的程序傳送平台訊號編號。執行下例前，將 `PROCESS_EXAMPLE_SIGNAL` 設為本機 `SIGUSR1` 的數值。

```rust
use openrust::{process::Signal, support::facades::Process};
use std::time::Duration;

let number: i32 = std::env::var("PROCESS_EXAMPLE_SIGNAL")?.parse()?;
let mut process = Process::command(
    "trap 'printf caught; exit 6' USR1; printf ready; while :; do sleep 0.02; done",
)?
.timeout(Duration::from_secs(4))
.start()?;
assert!(process.wait_until(|_, bytes| bytes == b"ready").await?);
process.signal(Signal::Raw(number)).await?;
let result = process.wait().await?;
assert_eq!(result.exit_code(), 6);
assert_eq!(result.output(), b"readycaught");
```

## 測試 {#testing}

原生程序及其呼叫紀錄的 `Debug` 表示包含命令、工作目錄、逾時時限與環境變數名稱，省略環境變數值和輸入位元組。

在應用程式上下文中保留 `process::fake()` 傳回的控制代碼，在其存續期間執行待測程式碼。替身記錄呼叫，預設對未匹配的命令傳回空的成功結果，釋放時恢復外層替身。首個匹配模式生效。參數陣列的模式匹配及精確斷言使用帶 Shell 引號的命令列。

```rust
use openrust::process::{self, Process};

let processes = process::fake()
    .with("import *", process::result().output("finished").exit_code(0))
    .with("status", process::sequence(["pending", "ready"]))
    .prevent_stray_processes();
let result = Process::new(["import", "data.csv"]).run().await?;
assert!(result.successful());
processes.assert_ran_where(|invocation| invocation.arguments().len() == 1);
processes.assert_ran("import data.csv");
```

使用 `timed_out()` 模擬執行逾時，使用 `failed_to_start(kind)` 模擬啟動失敗。序列耗盡後傳回錯誤。各應用程式執行個體的呼叫記錄彼此獨立。

fake 與呼叫記錄屬於各自的工廠。用 `prevent_stray_processes(true)` 讓未比對的呼叫在啟動可執行檔之前失敗。

```rust
use openrust::process::Factory;

let processes = Factory::new();
processes.fake_command("deploy *", Factory::result("deployed", "", 0));
processes.prevent_stray_processes(true);
let result = processes.run(["deploy", "preview"]).await?;
assert!(result.successful());
processes.assert_ran(|process, _| process.command == ["deploy", "preview"].into());
```

### 模擬程序腳本 {#scripted-fakes}

用 `Factory::describe()` 描述模擬程序的 ID、依順序出現的輸出行、`running()` 傳回 true 的檢查次數及結束碼。將建構後的結果註冊到 `fake_command` 或模擬序列。等待時依序播放輸出，訊號記錄在模擬程序本機。

```rust
use openrust::process::{Factory, OutputStream, Signal};

let processes = Factory::new();
processes.fake_command("worker", Factory::describe()
    .id(321)
    .runs_for(2)
    .error_output("ready")
    .output("finished")
    .exit_code(0)
    .result());
processes.prevent_stray_processes(true);

let mut worker = processes.start("worker")?;
assert_eq!(worker.id(), Some(321));
assert!(worker.wait_until(|stream, bytes| stream == OutputStream::Stderr && bytes == b"ready\n").await?);
worker.signal(Signal::Terminate).await?;
assert!(worker.has_received_signal(Signal::Terminate));
assert_eq!(worker.wait().await?.output(), b"finished\n");
```


## 順序斷言

呼叫 `assert_nothing_ran()` 要求目前沒有呼叫紀錄。`assert_not_ran(|process, result| ...)` 要求沒有紀錄符合條件。`assert_ran_in_order(&[&first, &second])` 同時檢查呼叫總數與順序；每個謂詞接收 `&RecordedProcess` 和 `Option<&FactoryProcessResult>`，失敗的模擬操作可能沒有結果。預期不符時斷言 panic。在應用作用域內也可透過 `Process` Facade 呼叫這些方法。
