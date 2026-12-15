# 主控台測試

## 執行命令

使用 `TestApp::artisan` 執行 Artisan，傳入 `artisan` 程式名稱之後的引數。它使用一般主控台核心，回傳結束代碼、標準輸出與標準錯誤。

```rust
use openrust::testing::TestApp;

#[tokio::test]
async fn reports_command_success_and_failure() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut test = TestApp::create(|builder| builder)?;
    let help = test.artisan(["help", "env"]).await;
    help.assert_successful();
    assert!(help.stdout.contains("env"));
    assert!(help.stderr.is_empty());

    let missing = test.artisan(["example:missing"]).await;
    missing.assert_exit_code(1);
    assert!(missing.stdout.is_empty());
    assert!(missing.stderr.contains("example:missing"));
    Ok(())
}
```

## 編排互動命令測試

從 `openrust::testing::prelude` 匯入 `MakesConsoleRequests`，在應用程式上呼叫 `command` 或 `command_args`，並在等待命令執行前宣告預期問題。

```rust,ignore
app.command("make:member")
    .expects_question("Name?", "Taylor")
    .expects_confirmation("Continue?", true)
    .await
    .assert_successful()
    .assert_asked("Name?");
```

`expects_choice` 和 `expects_multiselect` 接收選單中的選項值，`expects_password` 用於隱藏輸入。測試依序核對預期問題。沒有應答腳本時，命令使用可用的預設答案，缺少必填應答會執行失敗。使用 `sends_signal(Signal::Interrupt)` 安排測試訊號，命令註冊處理常式並讓出執行權後接收訊號。訊號僅在本次命令呼叫內生效。

## 檢查命令輸出

使用 `assert_successful` 驗證結束代碼 0，使用 `assert_exit_code` 驗證指定代碼，使用 `expects_output` 檢查標準輸出中的完整一列。需要檢查命令直接寫入程序的輸出時，透過子程序執行。

`exit_code()` 回傳程序結束代碼，`assert_exit_code` 的參數由 `i32` 改為 `u8`。與 Artisan 一致，超出 0 至 255 的狀態對應至 1，原始 `i32` 仍保留在 `status` 欄位。斷言失敗時會顯示結束狀態、標準輸出和標準錯誤。

參數解析錯誤的結束代碼由 1 改為 2，即使在靜默模式下也會寫入標準錯誤。`-q` 和 `-v` 不能同時使用，分別放在命令名稱前後也會報錯。靜默模式會隱藏說明輸出。

等待 `console.ask("Name?").required(true)` 回傳字串，原可選回傳值改用 `ask_optional`。非互動時，`ask`、`password` 和 `confirm` 需要明確預設值。測試中分別用 `expects_question`、`expects_password` 和 `expects_confirmation` 提供回答。`multiline()` 與 `autocomplete()` 不可同時使用。

擷取命令輸出時，`console.is_interactive()` 回傳 `false`，型別化提示使用指令碼回答或預設值，不讀取鍵盤。程序互動要求標準輸入和標準錯誤均連接終端。`verbose`、`very_verbose`、`debug` 分別從 `-v`、`-vv`、`-vvv` 開始向標準錯誤寫入純文字行，可用 `error_output()` 檢查。

`line()` 原樣輸出文字，樣式標記請用 `markup()`。空一行用 `new_line()`，多行用 `new_lines(count)?`。`ensure_written()?` 取出首個待處理的寫入錯誤，同一條串流後續寫入會被略過，另一條串流仍可使用。

`console.markup("<fg=sky-400>Ready</>")` 向標準輸出寫入帶樣式的一行。擷取輸出時會移除有效標籤，保留無效標籤。插入外部文字前請呼叫 `openrust::console::escape_markup`。可用 `console.ensure_written()` 檢查標記文字寫入錯誤。

`Console::info`、`step`、`success`、`warn`、`note` 和 `error` 寫入標準錯誤，回傳 `()`。靜默模式 `-q` 僅保留 `error`，顯示錯誤不改變結束代碼。擷取的訊息不含終端標記。需要帶樣式的標準輸出時，請用 `info_with`、`warn_with` 或 `error_with` 並指定輸出層級。

型別化提示回傳 `openrust::console::PromptError`。缺少輸入時比對 `NonInteractive`，設定衝突為 `InvalidConfiguration`，選單選項無效為 `InvalidChoice`，驗證失敗為 `InvalidAnswer`，終端讀寫失敗為 `Io`。透過 `ConsoleError` 傳遞 `Cancelled` 時結束代碼為 130，其他提示錯誤為 1。

使用 `--no-interaction`（`-n`）時，提示會記錄問題並使用預設值，不消耗指令碼回答。未使用的預期回答會使測試失敗。單獨使用靜默模式 `-q` 仍可接受指令碼回答。

將 `openrust::console::Choice::new(value, label)` 傳給 `Console::choice` 或 `multiselect`。測試中用 `expects_choice` 或 `expects_multiselect` 提供選項值而非標籤，列舉無需轉換為 JSON。多選結果按選單順序回傳。舊 JSON 介面改用 `choice_json`。
